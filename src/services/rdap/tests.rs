use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, header};
use hyper_util::rt::TokioIo;
use laravel::http::client::{self, HttpFake};
use laravel::task;
use serde_json::json;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_rustls::{TlsAcceptor, rustls};

use super::*;

#[test]
fn normalizes_to_the_registry_domain() {
    for (input, expected) in [
        ("example.com", "example.com"),
        (
            "http://WWW.Example.COM.:8080/path?q=1#fragment",
            "example.com",
        ),
        ("www.example.co.uk", "example.co.uk"),
        ("my.user.blogspot.com", "blogspot.com"),
        ("https://www.bücher.de/", "xn--bcher-kva.de"),
        ("www.example-domain.com", "example-domain.com"),
    ] {
        assert_eq!(registered_domain(input), Ok(expected.to_owned()), "{input}");
    }
}

#[test]
fn rejects_inputs_without_a_valid_registrable_domain() {
    let long_label = format!("{}.example.com", "a".repeat(64));
    let long_host = format!("{0}.{0}.{0}.{1}.com", "a".repeat(63), "b".repeat(58));
    for input in [
        "",
        "localhost",
        "co.uk",
        "127.0.0.1",
        "[::1]",
        "https://",
        "ftp://example.com",
        "https://user@example.com",
        "https://:pass@example.com",
        "www.example.com/a b",
        "www.example.com/a\tb",
        "www.example.com\\path",
        "www..example.com",
        "-bad.example.com",
        "bad-.example.com",
        "bad_.example.com",
        long_label.as_str(),
        long_host.as_str(),
    ] {
        assert_eq!(
            registered_domain(input),
            Err(LookupError::InvalidDomain),
            "{input}"
        );
    }
}

#[test]
fn permits_the_dns_length_boundaries() {
    let host = format!("{0}.{0}.{0}.{1}.com", "a".repeat(63), "b".repeat(57));
    assert_eq!(host.len(), 253);
    assert_eq!(
        registered_domain(&host),
        Ok(format!("{}.com", "b".repeat(57)))
    );
}

#[test]
fn uses_first_nonblank_formatted_registrar_name() {
    let document = json!({
        "objectClassName": "domain",
        "entities": [
            {"roles": ["registrant"], "handle": "WRONG"},
            {"roles": ["billing", "registrar"], "handle": "FALLBACK", "vcardArray": [
                "vcard", [
                    ["org", {}, "text", "Wrong property"],
                    ["fn", {}, "text"],
                    ["fn", {}, "text", 123],
                    ["fn", {}, "text", "  "],
                    ["fn", {}, "text", "Actual name"],
                    ["fn", {}, "text", "Second name"]
                ]
            ]},
            {"roles": ["registrar"], "handle": "SECOND"}
        ],
        "nameservers": [
            {"ldhName": "NS2.EXAMPLE.COM"},
            {"unicodeName": "BÜCHER.EXAMPLE.COM", "ldhName": "XN--BCHER-KVA.EXAMPLE.COM"},
            {"ldhName": "ns2.example.com"},
            {}
        ]
    });
    let record = DomainRecord::deserialize(&document).unwrap();
    let registration =
        Registration::from_record(record, "rdap.example.com".into(), document.clone());

    assert_eq!(registration.registrar.as_deref(), Some("Actual name"));
    assert_eq!(
        registration.nameservers,
        ["bücher.example.com", "ns2.example.com"]
    );
    assert_eq!(registration.rdap, document);
}

#[test]
fn uses_the_organization_when_the_registrar_has_no_formatted_name() {
    let document = json!({
        "objectClassName": "domain",
        "entities": [
            {"roles": ["registrar"], "handle": "REG-123", "vcardArray": [
                "vcard", [
                    ["version", {}, "text", "4.0"],
                    ["fn", {}, "text", " "],
                    ["org", {}, "text", "Example Registrar SA"]
                ]
            ]}
        ]
    });
    let record = DomainRecord::deserialize(&document).unwrap();
    let registration = Registration::from_record(record, "rdap.example.com".into(), document);
    assert_eq!(
        registration.registrar.as_deref(),
        Some("Example Registrar SA")
    );
}

#[test]
fn ships_a_valid_url_for_each_unlisted_rdap_service() {
    for extension in ["ch", "li"] {
        assert_eq!(
            unlisted(extension).unwrap()[0].scheme(),
            "https",
            "{extension}"
        );
    }
    assert_eq!(unlisted("com"), None);
}

#[test]
fn uses_the_handle_when_the_registrar_has_no_formatted_name() {
    for vcard in [
        json!(null),
        json!(["vcard", "invalid"]),
        json!(["vcard", []]),
    ] {
        let document = json!({
            "objectClassName": "domain",
            "entities": [
                {"roles": ["registrar"], "handle": "REG-123", "vcardArray": vcard}
            ]
        });
        let record = DomainRecord::deserialize(&document).unwrap();
        let registration = Registration::from_record(record, "rdap.example.com".into(), document);
        assert_eq!(registration.registrar.as_deref(), Some("REG-123"));
    }
}

/// An application, for the client's cache, HTTP client and fake.
fn app() -> laravel::Application {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .create()
}

/// A registry on local HTTPS and HTTP ports. The HTTP client fake answers before the transport,
/// so only a real server can show which redirects the transport follows.
struct Registry {
    urls: Urls,
    address: SocketAddr,
    certificate: reqwest::Certificate,
    servers: [JoinHandle<()>; 2],
}

/// What each connection needs to answer and record a request.
#[derive(Clone)]
struct Urls {
    https: String,
    http: String,
    paths: Arc<Mutex<Vec<String>>>,
}

impl Registry {
    async fn start() -> Self {
        let cert = rcgen::generate_simple_self_signed(vec![
            "127.0.0.1".into(),
            "localhost".into(),
            "data.iana.org".into(),
        ])
        .unwrap();
        let tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der())
                    .into(),
            )
            .unwrap();
        let https = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = https.local_addr().unwrap();
        let urls = Urls {
            https: format!("https://{address}"),
            http: format!("http://{}", http.local_addr().unwrap()),
            paths: Arc::default(),
        };
        let tls = TlsAcceptor::from(Arc::new(tls));
        Self {
            servers: [
                serve(https, Some(tls), urls.clone()),
                serve(http, None, urls.clone()),
            ],
            urls,
            address,
            certificate: reqwest::Certificate::from_der(cert.cert.der()).unwrap(),
        }
    }

    /// Answers the IANA directory, listing this registry, and lets requests reach the registry.
    fn fake(&self) -> HttpFake {
        let https = &self.urls.https;
        let directory = json!({"services": [[
            ["com"],
            [format!("{https}/primary/"), format!("{https}/backup/")]
        ]]});
        client::fake()
            .with(BOOTSTRAP, directory)
            .allow_stray_requests([format!("{https}/*")])
            .prevent_stray_requests()
    }

    /// The production client, trusting this registry's certificate, and sending to it the
    /// requests for the IANA directory that no fake answers.
    fn client(&self) -> RdapClient {
        let (address, certificate) = (self.address, self.certificate.clone());
        RdapClient {
            http: RdapClient::new()
                .http
                .configure_transport(move |transport| {
                    transport
                        .no_proxy()
                        .resolve("data.iana.org", address)
                        .add_root_certificate(certificate.clone())
                }),
        }
    }

    fn paths(&self) -> Vec<String> {
        self.urls.paths.lock().unwrap().clone()
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        for server in &self.servers {
            server.abort();
        }
    }
}

fn serve(listener: TcpListener, tls: Option<TlsAcceptor>, urls: Urls) -> JoinHandle<()> {
    task::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (tls, urls) = (tls.clone(), urls.clone());
            task::spawn(async move {
                match tls {
                    Some(tls) => {
                        if let Ok(stream) = tls.accept(stream).await {
                            connection(stream, urls).await;
                        }
                    }
                    None => connection(stream, urls).await,
                }
            });
        }
    })
}

async fn connection(stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static, urls: Urls) {
    let service = service_fn(|request: Request<Incoming>| {
        let path = request.uri().path();
        urls.paths.lock().unwrap().push(path.to_owned());
        let response = respond(path, &request, &urls);
        async { Ok::<_, Infallible>(response) }
    });
    let _ = http1::Builder::new()
        .serve_connection(TokioIo::new(stream), service)
        .await;
}

fn respond(path: &str, request: &Request<Incoming>, urls: &Urls) -> Response<String> {
    let redirect = |location: &str| {
        Response::builder()
            .status(302)
            .header(header::LOCATION, location)
            .body(String::new())
            .unwrap()
    };
    let record = "/backup/domain/example.com";
    match path {
        "/rdap/dns.json" => Response::new(
            json!({"services": [[["com"], [format!("{}/backup/", urls.https)]]]}).to_string(),
        ),
        "/primary/domain/redirect.com" | "/redirect/three" => redirect(record),
        "/primary/domain/redirect-limit.com" => redirect("/redirect/one"),
        "/redirect/one" => redirect("/redirect/two"),
        "/redirect/two" => redirect("/redirect/three"),
        "/primary/domain/cross-origin.com" => redirect(&format!(
            "{}{record}",
            urls.https.replace("127.0.0.1", "localhost")
        )),
        "/primary/domain/insecure.com" => redirect(&format!("{}{record}", urls.http)),
        "/backup/domain/example.com"
            if request
                .headers()
                .get(header::ACCEPT)
                .is_some_and(|accept| accept == "application/rdap+json, application/json") =>
        {
            Response::new(json!({"objectClassName": "domain"}).to_string())
        }
        _ => Response::builder().status(503).body(String::new()).unwrap(),
    }
}

#[laravel::test(app = app)]
async fn follows_same_origin_redirects_up_to_three_times() {
    let registry = Registry::start().await;
    let _fake = registry.fake();
    let client = registry.client();
    assert!(client.lookup("redirect.com").await.is_ok());
    assert_eq!(
        client.lookup("redirect-limit.com").await.err(),
        Some(LookupError::Unavailable)
    );
    assert_eq!(
        registry.paths(),
        [
            "/primary/domain/redirect.com",
            "/backup/domain/example.com",
            "/primary/domain/redirect-limit.com",
            "/redirect/one",
            "/redirect/two",
            "/redirect/three",
            "/backup/domain/redirect-limit.com",
        ]
    );
}

#[laravel::test(app = app)]
async fn refuses_redirects_to_another_origin_or_to_http() {
    let registry = Registry::start().await;
    let _fake = registry.fake();
    let client = registry.client();
    for domain in ["cross-origin.com", "insecure.com"] {
        assert_eq!(
            client.lookup(domain).await.err(),
            Some(LookupError::Unavailable),
            "{domain}"
        );
    }
    assert_eq!(
        registry.paths(),
        [
            "/primary/domain/cross-origin.com",
            "/backup/domain/cross-origin.com",
            "/primary/domain/insecure.com",
            "/backup/domain/insecure.com",
        ]
    );
}

#[laravel::test(app = app)]
async fn concurrent_lookups_on_a_cold_cache_load_the_directory_once() {
    let registry = Registry::start().await;
    // No fake: it would answer at once, where the server's answer lets the lookups overlap.
    let client = registry.client();
    let lookups = task::join!(
        client.lookup("example.com"),
        client.lookup("example.com"),
        client.lookup("example.com"),
    );
    assert!(lookups.0.is_ok() && lookups.1.is_ok() && lookups.2.is_ok());
    let paths = registry.paths();
    let loads = paths.iter().filter(|path| *path == "/rdap/dns.json");
    assert_eq!(loads.count(), 1, "{paths:?}");
}
