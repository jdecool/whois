use laravel::http::client::{self, FakeResponse, HttpFake, Request};
use serde_json::{Value, json};

pub(super) const BOOTSTRAP: &str = "https://data.iana.org/rdap/dns.json";
pub(super) const REGISTRY: &str = "https://rdap.registry.test";

/// Answers the IANA directory and the registries' RDAP services with canned responses.
///
/// Call it inside the application, whose outgoing requests it answers while it lives.
pub(super) fn fake() -> HttpFake {
    client::fake().with("*", respond).prevent_stray_requests()
}

/// The URLs the application requested, in order.
pub(super) fn requested(registry: &HttpFake) -> Vec<String> {
    registry
        .sent()
        .iter()
        .map(|request| request.url().to_owned())
        .collect()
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

fn respond(request: &Request) -> FakeResponse {
    let url = request.url();
    let path = url.strip_prefix(REGISTRY).unwrap_or(url);
    let (status, body) = match path {
        BOOTSTRAP => (
            200,
            json!({"services": [
                [["com", "net"], [format!("{REGISTRY}/primary/"), format!("{REGISTRY}/backup/")]],
                [["org"], ["http://rdap.registry.test/insecure/"]],
                [["ch"], [format!("{REGISTRY}/ch/")]]
            ]})
            .to_string(),
        ),
        "/primary/domain/example.com" => (503, String::new()),
        "/primary/domain/missing.com" => (404, String::new()),
        "/primary/domain/broken.com" => (200, r#"{"objectClassName":"entity"}"#.into()),
        "/backup/domain/broken.com" => (200, "invalid JSON".into()),
        "/primary/domain/large.com" => (
            200,
            format!(
                r#"{{"objectClassName":"domain","padding":"{}"}}"#,
                "x".repeat(2 * 1024 * 1024)
            ),
        ),
        "/primary/domain/exact-limit.com" => (
            200,
            format!(
                r#"{{"objectClassName":"domain","padding":"{}"}}"#,
                "x".repeat(2 * 1024 * 1024 - r#"{"objectClassName":"domain","padding":""}"#.len())
            ),
        ),
        "/backup/domain/example.com"
        | "/primary/domain/example.net"
        | "/ch/domain/example.ch"
        | "https://rdap.nic.li/domain/example.li"
            if request.has_header("accept", "application/rdap+json, application/json") =>
        {
            (200, record().to_string())
        }
        _ => (503, String::new()),
    };
    client::response()
        .status(status)
        .header("content-type", "application/rdap+json")
        .body(body)
}
