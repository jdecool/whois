use std::collections::HashMap;

use laravel::cache;
use laravel::container::singleton;
use laravel::errors::Status;
use laravel::http::StatusCode;
use laravel::http::client::{Client, PendingRequest, reqwest};
use laravel::stream::TryStreamExt;
use laravel::task;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::{Host, Url};

const BOOTSTRAP: &str = "https://data.iana.org/rdap/dns.json";
const DIRECTORY_KEY: &str = "rdap-directory";
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
// SWITCH runs RDAP for .ch and .li without registering it in the IANA directory.
const UNLISTED_SERVICES: &[(&str, &str)] = &[
    ("ch", "https://rdap.nic.ch/"),
    ("li", "https://rdap.nic.li/"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Status)]
pub enum LookupError {
    #[error("Enter a valid domain name or URL, such as example.com.")]
    #[status(400)]
    InvalidDomain,
    #[error("No known HTTPS RDAP service answers for this extension.")]
    #[status(422)]
    UnsupportedExtension,
    #[error("The RDAP service found no record for this domain.")]
    #[status(404)]
    NotFound,
    #[error("The RDAP service is temporarily unavailable. Try again in a moment.")]
    #[status(502)]
    Unavailable,
}

impl LookupError {
    /// The status that `#[status]` registers with the error handler, for the pages and API errors
    /// that render a lookup error with more than its message.
    pub fn status(self) -> StatusCode {
        laravel::Error::from(self).status()
    }
}

pub fn registered_domain(input: &str) -> Result<String, LookupError> {
    let invalid = LookupError::InvalidDomain;
    if input
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return Err(invalid);
    }
    let url = if input.contains("://") {
        Url::parse(input)
    } else {
        Url::parse(&format!("https://{input}"))
    }
    .map_err(|_| invalid)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid);
    }
    let Some(Host::Domain(host)) = url.host() else {
        return Err(invalid);
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    if host.len() > 253
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(invalid);
    }

    let mut candidate = host;
    loop {
        let suffix = psl::suffix_str(candidate).ok_or(invalid)?;
        if psl::suffix(candidate.as_bytes()).and_then(|suffix| suffix.typ())
            != Some(psl::Type::Private)
        {
            let prefix = host
                .strip_suffix(suffix)
                .and_then(|prefix| prefix.strip_suffix('.'))
                .ok_or(invalid)?;
            let label = prefix
                .rsplit('.')
                .next()
                .filter(|label| !label.is_empty())
                .ok_or(invalid)?;
            return Ok(format!("{label}.{suffix}"));
        }
        candidate = suffix
            .split_once('.')
            .map(|(_, parent)| parent)
            .ok_or(invalid)?;
    }
}

#[derive(Deserialize)]
struct Bootstrap {
    services: Vec<(Vec<String>, Vec<Url>)>,
}

pub struct RdapClient {
    http: Client,
}

#[singleton]
async fn rdap_client() -> laravel::Result<RdapClient> {
    Ok(RdapClient::new())
}

impl RdapClient {
    pub fn new() -> Self {
        let http = Client::new()
            .connect_timeout(3.seconds())
            .user_agent(concat!("whois-rdap/", env!("CARGO_PKG_VERSION")))
            .configure_transport(|transport| {
                transport
                    .https_only(true)
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        if attempt.previous().len() < 4
                            && attempt.url().scheme() == "https"
                            && attempt
                                .previous()
                                .first()
                                .is_some_and(|origin| origin.origin() == attempt.url().origin())
                        {
                            attempt.follow()
                        } else {
                            attempt.stop()
                        }
                    }))
            });
        Self { http }
    }

    async fn endpoints(&self, extension: &str) -> Result<Vec<Url>, LookupError> {
        let directory = self
            .cached_directory()
            .await
            .map_err(|_| LookupError::Unavailable)?;
        directory
            .get(extension)
            .filter(|urls| !urls.is_empty())
            .cloned()
            .or_else(|| unlisted(extension))
            .ok_or(LookupError::UnsupportedExtension)
    }

    /// The directory, loaded at most once a day.
    async fn cached_directory(&self) -> laravel::Result<HashMap<String, Vec<Url>>> {
        if let Some(directory) = cache::get(DIRECTORY_KEY).await? {
            return Ok(directory);
        }
        // Lookups that miss together wait for one load instead of each loading the directory, and
        // the lock outlasts that load's 6-second limit.
        cache::lock(DIRECTORY_KEY, 10.seconds())?
            .block(6.seconds())
            .get(async || {
                cache::remember(DIRECTORY_KEY, 24.hours(), async || {
                    Ok(self.directory().await?)
                })
                .await
            })
            .await
    }

    /// The HTTPS RDAP services of each extension in the IANA directory.
    async fn directory(&self) -> Result<HashMap<String, Vec<Url>>, LookupError> {
        let bootstrap: Bootstrap = match fetch(self.http.get(BOOTSTRAP)).await {
            Some((status, body)) if status.is_success() => {
                serde_json::from_slice(&body).map_err(|_| LookupError::Unavailable)?
            }
            _ => return Err(LookupError::Unavailable),
        };
        let mut endpoints = HashMap::<_, Vec<Url>>::new();
        for (extensions, urls) in bootstrap.services {
            for extension in extensions {
                endpoints
                    .entry(extension)
                    .or_default()
                    .extend(urls.iter().filter(|url| url.scheme() == "https").cloned());
            }
        }
        Ok(endpoints)
    }

    pub async fn lookup(&self, domain: &str) -> Result<Registration, LookupError> {
        let (_, extension) = domain.rsplit_once('.').ok_or(LookupError::InvalidDomain)?;
        for mut endpoint in self.endpoints(extension).await? {
            let Ok(mut path) = endpoint.path_segments_mut() else {
                continue;
            };
            path.pop_if_empty().push("domain").push(domain);
            drop(path);
            let source = endpoint.host_str().unwrap_or_default().to_owned();
            let request = self
                .http
                .get(endpoint)
                .accept("application/rdap+json, application/json");
            let Some((status, body)) = fetch(request).await else {
                continue;
            };
            if status == StatusCode::NOT_FOUND {
                return Err(LookupError::NotFound);
            }
            if status.is_success()
                && let Ok(document) = serde_json::from_slice::<Value>(&body)
                && let Ok(record) = DomainRecord::deserialize(&document)
                && record.object_class_name == "domain"
            {
                return Ok(Registration::from_record(record, source, document));
            }
        }
        Err(LookupError::Unavailable)
    }
}

fn unlisted(extension: &str) -> Option<Vec<Url>> {
    UNLISTED_SERVICES
        .iter()
        .find(|(unlisted, _)| *unlisted == extension)
        .map(|(_, url)| vec![Url::parse(url).expect("valid unlisted RDAP service URL")])
}

/// The response's status, with its body when successful, or `None` when the request fails, the
/// response takes longer than 6 seconds, or the body exceeds `MAX_RESPONSE_BYTES`.
async fn fetch(request: PendingRequest) -> Option<(StatusCode, Vec<u8>)> {
    // A streamed body can stop at the size limit, but its timeout limits each read, not the whole.
    let read = async {
        let response = request.stream().await.ok()?;
        let status = response.status();
        let mut body = Vec::new();
        if response.successful() {
            let mut chunks = response.chunks();
            while let Some(chunk) = chunks.try_next().await.ok()? {
                if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                    return None;
                }
                body.extend_from_slice(&chunk);
            }
        }
        Some((status, body))
    };
    task::timeout(6.seconds(), read).await.ok().flatten()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DomainRecord {
    object_class_name: String,
    unicode_name: Option<String>,
    #[serde(default)]
    entities: Vec<Entity>,
    #[serde(default)]
    events: Vec<Event>,
    #[serde(default)]
    status: Vec<String>,
    #[serde(default)]
    nameservers: Vec<Nameserver>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entity {
    handle: Option<String>,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    vcard_array: Value,
}

impl Entity {
    fn name(&self) -> Option<String> {
        let properties = self.vcard_array.get(1)?.as_array()?;
        // Some registries, such as SWITCH, name the registrar only in `org`.
        ["fn", "org"].into_iter().find_map(|kind| {
            properties
                .iter()
                .filter(|property| property.get(0).and_then(Value::as_str) == Some(kind))
                .filter_map(|property| property.get(3)?.as_str())
                .find(|name| !name.trim().is_empty())
                .map(str::to_owned)
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Event {
    pub(crate) event_action: String,
    pub(crate) event_date: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Nameserver {
    ldh_name: Option<String>,
    unicode_name: Option<String>,
}

#[derive(Serialize)]
pub struct Registration {
    pub(crate) unicode_name: Option<String>,
    pub(crate) registrar: Option<String>,
    pub(crate) dates: Vec<Event>,
    pub(crate) statuses: Vec<String>,
    pub(crate) nameservers: Vec<String>,
    pub(crate) source: String,
    pub(crate) rdap: Value,
}

impl Registration {
    fn from_record(record: DomainRecord, source: String, rdap: Value) -> Self {
        let registrar = record
            .entities
            .iter()
            .find(|entity| entity.roles.iter().any(|role| role == "registrar"))
            .and_then(|entity| entity.name().or_else(|| entity.handle.clone()));
        let mut nameservers: Vec<_> = record
            .nameservers
            .into_iter()
            .filter_map(|server| server.unicode_name.or(server.ldh_name))
            .map(|name| name.to_lowercase())
            .collect();
        nameservers.sort_unstable();
        nameservers.dedup();

        Self {
            unicode_name: record.unicode_name,
            registrar,
            dates: record.events,
            statuses: record.status,
            nameservers,
            source,
            rdap,
        }
    }
}

#[cfg(test)]
mod tests;
