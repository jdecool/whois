use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response, StatusCode, header, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::{net::TcpListener, task::JoinHandle};
use tokio_rustls::{TlsAcceptor, rustls};

use crate::app::services::rdap::RdapClient;

pub(super) struct Registry {
    base: String,
    certificate: reqwest::Certificate,
    paths: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl Registry {
    pub(super) async fn start() -> Self {
        let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into(), "localhost".into()])
            .expect("generate fixture certificate");
        let certificate = reqwest::Certificate::from_der(cert.cert.der()).unwrap();
        let tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der())
                    .into(),
            )
            .unwrap();
        let tls = TlsAcceptor::from(Arc::new(tls));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("https://{}", listener.local_addr().unwrap());
        let paths = Arc::new(Mutex::new(Vec::new()));
        let requests = Arc::clone(&paths);
        let fixture_base = base.clone();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let tls = tls.clone();
                let base = fixture_base.clone();
                let requests = Arc::clone(&requests);
                tokio::spawn(async move {
                    let Ok(stream) = tls.accept(stream).await else {
                        return;
                    };
                    let service = service_fn(|request: Request<Incoming>| {
                        let path = request.uri().path();
                        requests.lock().unwrap().push(path.to_owned());
                        let response = response_for(&base, path, &request);
                        async { Ok::<_, Infallible>(response) }
                    });
                    let _ = http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Self {
            base,
            certificate,
            paths,
            task,
        }
    }

    pub(super) fn client(&self) -> RdapClient {
        let unlisted: reqwest::Url = format!("{}/unlisted/", self.base).parse().unwrap();
        RdapClient::for_testing(
            format!("{}/bootstrap", self.base),
            ["li", "net"]
                .into_iter()
                .map(|extension| (extension.to_owned(), vec![unlisted.clone()]))
                .collect(),
            self.certificate.clone(),
        )
    }

    pub(super) fn paths(&self) -> Vec<String> {
        self.paths.lock().unwrap().clone()
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(super) fn record() -> Value {
    json!({
        "objectClassName": "domain",
        "ldhName": "example.com",
        "handle": "EXAMPLE-001",
        "unicodeName": "exämple.com",
        "entities": [
            {"roles": ["registrant"], "handle": "Registrant"},
            {"roles": ["registrar"], "handle": "Fallback", "vcardArray": [
                "vcard", [["fn", {}, "text", "Example Registrar"]]
            ]}
        ],
        "events": [{"eventAction": "registration", "eventDate": "2020-01-01T00:00:00Z"}],
        "status": ["active"],
        "nameservers": [
            {"ldhName": "NS2.EXAMPLE.NET"},
            {"ldhName": "NS1.EXAMPLE.NET"},
            {"unicodeName": "ns1.example.net"}
        ],
        "secureDNS": {"delegationSigned": false},
        "extension": {"field": true}
    })
}

fn response_for(base: &str, path: &str, request: &Request<Incoming>) -> Response<Full<Bytes>> {
    let (status, body) = match path {
        "/bootstrap" => (
            StatusCode::OK,
            json!({"services": [
                [["com", "net"], [format!("{base}/primary/"), format!("{base}/backup/")]],
                [["org"], [format!("http://{}/insecure/", base.trim_start_matches("https://"))]]
            ]})
            .to_string(),
        ),
        "/primary/domain/example.com" => (StatusCode::SERVICE_UNAVAILABLE, String::new()),
        "/primary/domain/missing.com" => (StatusCode::NOT_FOUND, String::new()),
        "/primary/domain/broken.com" => (StatusCode::OK, r#"{"objectClassName":"entity"}"#.into()),
        "/backup/domain/broken.com" => (StatusCode::OK, "invalid JSON".into()),
        "/primary/domain/large.com" => (
            StatusCode::OK,
            format!(
                r#"{{"objectClassName":"domain","padding":"{}"}}"#,
                "x".repeat(2 * 1024 * 1024)
            ),
        ),
        "/primary/domain/exact-limit.com" => (
            StatusCode::OK,
            format!(
                r#"{{"objectClassName":"domain","padding":"{}"}}"#,
                "x".repeat(2 * 1024 * 1024 - r#"{"objectClassName":"domain","padding":""}"#.len())
            ),
        ),
        "/primary/domain/redirect.com" => return redirect("/backup/domain/example.com"),
        "/primary/domain/redirect-limit.com" => return redirect("/redirect/one"),
        "/redirect/one" => return redirect("/redirect/two"),
        "/redirect/two" => return redirect("/redirect/three"),
        "/redirect/three" => return redirect("/backup/domain/example.com"),
        "/primary/domain/cross-origin.com" => {
            return redirect(&format!(
                "{}/backup/domain/example.com",
                base.replace("127.0.0.1", "localhost")
            ));
        }
        "/backup/domain/example.com"
        | "/primary/domain/example.net"
        | "/unlisted/domain/example.li"
            if request
                .headers()
                .get(header::ACCEPT)
                .is_some_and(|accept| accept == "application/rdap+json, application/json") =>
        {
            (StatusCode::OK, record().to_string())
        }
        _ => (StatusCode::SERVICE_UNAVAILABLE, String::new()),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/rdap+json")
        .body(Full::new(Bytes::from(body)))
        .unwrap()
}

fn redirect(location: &str) -> Response<Full<Bytes>> {
    Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, location)
        .body(Full::default())
        .unwrap()
}
