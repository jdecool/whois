mod registry;

use laravel::Application;
use laravel::testing::{MakesHttpRequests, TestResponse};
use serde_json::json;

use crate::{app::services::rdap::RdapClient, application};
use registry::Registry;

const API: &str = "/api/v1/rdap";
const BASE_URL: &str = "127.0.0.1:8000";

fn app(registry: &Registry) -> Application {
    application(
        Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_env("APP_URL", format!("http://{BASE_URL}")),
        BASE_URL.parse().unwrap(),
        registry.client(),
    )
}

fn assert_api_error(response: &TestResponse, status: u16, code: &str, message: &str) {
    response
        .assert_status(status)
        .assert_header_contains("content-type", "application/json")
        .assert_exact_json(json!({ "error": { "code": code, "message": message } }));
}

#[tokio::test]
async fn api_returns_the_normalized_record_and_preserves_the_registry_document() {
    let registry = Registry::start().await;
    let app = app(&registry);
    app.get(format!(
        "{API}?domain=%20https%3A%2F%2Fwww.example.com%2Fpath%20"
    ))
    .await
    .assert_ok()
    .assert_header_contains("content-type", "application/json")
    .assert_exact_json(json!({
        "domain": "example.com",
        "unicodeName": "exämple.com",
        "registrar": "Example Registrar",
        "events": [{"action": "registration", "date": "2020-01-01T00:00:00Z"}],
        "statuses": ["active"],
        "nameservers": ["ns1.example.net", "ns2.example.net"],
        "source": "127.0.0.1",
        "rdap": registry::record()
    }));
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/primary/domain/example.com",
            "/backup/domain/example.com"
        ]
    );
}

#[tokio::test]
async fn api_uses_an_unlisted_rdap_service_only_when_the_directory_has_none() {
    let registry = Registry::start().await;
    let app = app(&registry);
    app.get(format!("{API}?domain=www.example.li"))
        .await
        .assert_ok()
        .assert_json_path("domain", "example.li")
        .assert_json_path("registrar", "Example Registrar");
    app.get(format!("{API}?domain=example.net"))
        .await
        .assert_ok();
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/unlisted/domain/example.li",
            "/primary/domain/example.net",
        ]
    );
}

#[tokio::test]
async fn api_rejects_invalid_input_without_contacting_the_registry() {
    let registry = Registry::start().await;
    let app = app(&registry);
    let too_long = format!("?domain={}", "a".repeat(2049));
    for (query, message) in [
        ("", "Enter a domain name or URL."),
        ("?domain=%20%20", "Enter a domain name or URL."),
        (
            "?domain=example.com&domain=example.net",
            "Specify the domain parameter only once.",
        ),
        (
            "?domain=127.0.0.1",
            "Enter a valid domain name or URL, such as example.com.",
        ),
        (too_long.as_str(), "Enter no more than 2,048 characters."),
    ] {
        assert_api_error(
            &app.get(format!("{API}{query}")).await,
            400,
            "invalid_domain",
            message,
        );
    }
    assert!(registry.paths().is_empty());
}

#[tokio::test]
async fn api_translates_registry_failures_to_stable_errors() {
    let registry = Registry::start().await;
    let app = app(&registry);
    for domain in ["example.org", "example.fr"] {
        assert_api_error(
            &app.get(format!("{API}?domain={domain}")).await,
            422,
            "unsupported_extension",
            "No known HTTPS RDAP service answers for this extension.",
        );
    }
    assert_api_error(
        &app.get(format!("{API}?domain=missing.com")).await,
        404,
        "not_found",
        "The RDAP service found no record for this domain.",
    );
    for domain in ["broken.com", "large.com", "cross-origin.com"] {
        assert_api_error(
            &app.get(format!("{API}?domain={domain}")).await,
            502,
            "rdap_unavailable",
            "The RDAP service is temporarily unavailable. Try again in a moment.",
        );
    }
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/primary/domain/missing.com",
            "/primary/domain/broken.com",
            "/backup/domain/broken.com",
            "/primary/domain/large.com",
            "/backup/domain/large.com",
            "/primary/domain/cross-origin.com",
            "/backup/domain/cross-origin.com",
        ]
    );
}

#[tokio::test]
async fn api_handles_same_origin_registry_redirects_and_the_response_size_boundary() {
    let registry = Registry::start().await;
    let app = app(&registry);
    app.get(format!("{API}?domain=redirect.com"))
        .await
        .assert_ok();
    let response = app.get(format!("{API}?domain=exact-limit.com")).await;
    response.assert_ok();
    let json = response.json();
    assert_eq!(json["rdap"]["padding"].as_str().unwrap().len(), 2_097_111);
    for key in ["registrar", "unicodeName"] {
        assert_eq!(json.get(key), Some(&serde_json::Value::Null));
    }
    for key in ["events", "nameservers", "statuses"] {
        assert_eq!(json[key], json!([]));
    }
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/primary/domain/redirect.com",
            "/backup/domain/example.com",
            "/primary/domain/exact-limit.com",
        ]
    );
}

#[tokio::test]
async fn api_stops_following_registry_redirects_at_the_limit() {
    let registry = Registry::start().await;
    let app = app(&registry);
    assert_api_error(
        &app.get(format!("{API}?domain=redirect-limit.com")).await,
        502,
        "rdap_unavailable",
        "The RDAP service is temporarily unavailable. Try again in a moment.",
    );
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/primary/domain/redirect-limit.com",
            "/redirect/one",
            "/redirect/two",
            "/redirect/three",
            "/backup/domain/redirect-limit.com",
        ]
    );
}

#[tokio::test]
async fn web_and_api_share_the_directory_and_refresh_it_after_expiry() {
    let registry = Registry::start().await;
    let app = app(&registry);
    app.get("/lookup/example.net")
        .await
        .assert_ok()
        .assert_see("Example Registrar")
        .assert_see("ns1.example.net")
        .assert_see("EXAMPLE-001");
    app.get(format!("{API}?domain=example.net"))
        .await
        .assert_ok();
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/primary/domain/example.net",
            "/primary/domain/example.net",
        ]
    );
    app.resolve::<RdapClient>()
        .await
        .expire_directory_for_testing()
        .await;
    app.get(format!("{API}?domain=example.net"))
        .await
        .assert_ok();
    assert_eq!(
        registry.paths(),
        [
            "/bootstrap",
            "/primary/domain/example.net",
            "/primary/domain/example.net",
            "/bootstrap",
            "/primary/domain/example.net",
        ]
    );
}

#[tokio::test]
async fn web_routes_validate_redirect_and_serve_embedded_assets() {
    let registry = Registry::start().await;
    let app = app(&registry);
    app.get("/")
        .await
        .assert_ok()
        .assert_see("Domain lookup")
        .assert_see("href=\"/api/docs\"");
    app.get("/lookup?domain=www.example.co.uk")
        .await
        .assert_redirect_to("/lookup/example.co.uk");
    app.get("/lookup/www.example.co.uk")
        .await
        .assert_redirect_to("/lookup/example.co.uk");
    app.get("/lookup")
        .await
        .assert_status(400)
        .assert_see("Enter a domain name or URL.");
    app.get("/lookup?domain=localhost")
        .await
        .assert_status(400)
        .assert_see("Enter a valid domain name or URL");
    app.get("/lookup/localhost")
        .await
        .assert_status(400)
        .assert_see("Enter a valid domain name or URL");
    app.get("/up").await.assert_ok();
    app.get("/vendor/whois/style.css")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/css");
    app.get("/api/docs")
        .await
        .assert_ok()
        .assert_see_html("<elements-api");
    app.get("/api/openapi.yaml")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "application/yaml")
        .assert_see("/api/v1/rdap:");
    assert!(registry.paths().is_empty());
    app.get("/lookup/missing.com")
        .await
        .assert_status(404)
        .assert_see("The RDAP service found no record for this domain.");
}
