use std::collections::HashMap;
use std::time::{Duration, Instant};

use laravel::container::singleton;
use laravel::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;
use url::{Host, Url};

const BOOTSTRAP: &str = "https://data.iana.org/rdap/dns.json";
const DIRECTORY_TTL: Duration = Duration::from_secs(86_400);
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
// SWITCH runs RDAP for .ch and .li without registering it in the IANA directory.
const UNLISTED_SERVICES: &[(&str, &str)] = &[
    ("ch", "https://rdap.nic.ch/"),
    ("li", "https://rdap.nic.li/"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupError {
    InvalidDomain,
    UnsupportedExtension,
    NotFound,
    Unavailable,
}

impl LookupError {
    pub fn status(self) -> StatusCode {
        match self {
            Self::InvalidDomain => StatusCode::BAD_REQUEST,
            Self::UnsupportedExtension => StatusCode::UNPROCESSABLE_ENTITY,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Unavailable => StatusCode::BAD_GATEWAY,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidDomain => "Enter a valid domain name or URL, such as example.com.",
            Self::UnsupportedExtension => "No known HTTPS RDAP service answers for this extension.",
            Self::NotFound => "The RDAP service found no record for this domain.",
            Self::Unavailable => {
                "The RDAP service is temporarily unavailable. Try again in a moment."
            }
        }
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

struct Directory {
    endpoints: HashMap<String, Vec<Url>>,
    loaded_at: Instant,
}

pub struct RdapClient {
    http: reqwest::Client,
    bootstrap_url: String,
    directory: Mutex<Option<Directory>>,
    unlisted: HashMap<String, Vec<Url>>,
}

#[singleton]
async fn rdap_client() -> laravel::Result<RdapClient> {
    Ok(RdapClient::new()?)
}

impl RdapClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: Self::http_builder().build()?,
            bootstrap_url: BOOTSTRAP.to_owned(),
            directory: Mutex::new(None),
            unlisted: UNLISTED_SERVICES
                .iter()
                .map(|(extension, url)| {
                    (
                        (*extension).to_owned(),
                        vec![Url::parse(url).expect("valid unlisted RDAP service URL")],
                    )
                })
                .collect(),
        })
    }

    fn http_builder() -> reqwest::ClientBuilder {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .connect_timeout(Duration::from_secs(3))
            .user_agent(concat!("whois-rdap/", env!("CARGO_PKG_VERSION")))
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
    }

    async fn endpoints(&self, extension: &str) -> Result<Vec<Url>, LookupError> {
        let mut cache = self.directory.lock().await;
        if cache
            .as_ref()
            .is_none_or(|directory| directory.loaded_at.elapsed() >= DIRECTORY_TTL)
        {
            let response = self
                .http
                .get(&self.bootstrap_url)
                .send()
                .await
                .map_err(|_| LookupError::Unavailable)?
                .error_for_status()
                .map_err(|_| LookupError::Unavailable)?;
            let bootstrap: Bootstrap = read_json(response).await?;
            let mut endpoints = HashMap::<_, Vec<Url>>::new();
            for (extensions, urls) in bootstrap.services {
                for extension in extensions {
                    endpoints
                        .entry(extension)
                        .or_default()
                        .extend(urls.iter().filter(|url| url.scheme() == "https").cloned());
                }
            }
            *cache = Some(Directory {
                endpoints,
                loaded_at: Instant::now(),
            });
        }

        cache
            .as_ref()
            .and_then(|directory| directory.endpoints.get(extension))
            .filter(|urls| !urls.is_empty())
            .or_else(|| self.unlisted.get(extension))
            .cloned()
            .ok_or(LookupError::UnsupportedExtension)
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
            let Ok(response) = self
                .http
                .get(endpoint)
                .header("Accept", "application/rdap+json, application/json")
                .send()
                .await
            else {
                continue;
            };
            if response.status() == StatusCode::NOT_FOUND {
                return Err(LookupError::NotFound);
            }
            if response.status().is_success()
                && let Ok(document) = read_json::<Value>(response).await
                && let Ok(record) = DomainRecord::deserialize(&document)
                && record.object_class_name == "domain"
            {
                return Ok(Registration::from_record(record, source, document));
            }
        }
        Err(LookupError::Unavailable)
    }
}

async fn read_json<T: serde::de::DeserializeOwned>(
    mut response: reqwest::Response,
) -> Result<T, LookupError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| LookupError::Unavailable)?
    {
        if bytes.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(LookupError::Unavailable);
        }
        bytes.extend(chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| LookupError::Unavailable)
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
