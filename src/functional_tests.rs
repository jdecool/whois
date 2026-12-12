mod registry;

use std::ops::Deref;

use laravel::Application;
use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests, TestResponse};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::{app::services::rdap::RdapClient, application};
use registry::Registry;

const API: &str = "/api/v1/rdap";

struct TestApp {
    app: Application,
}

impl Deref for TestApp {
    type Target = Application;

    fn deref(&self) -> &Application {
        &self.app
    }
}

impl TestApp {
    async fn snapshots(&self) -> Vec<(String, Value)> {
        self.scope(async || {
            db::table("registration_snapshots")
                .select(["domain", "fields"])
                .order_by("id")
                .get()
                .await
                .unwrap()
        })
        .await
    }
}

/// A test application whose database is the SQLite file at `path`.
fn configure(path: &std::path::Path) -> ApplicationBuilder {
    with_database_url(&format!("sqlite://{}?mode=rwc", path.display()))
}

fn with_database_url(url: &str) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("APP_URL", "http://127.0.0.1:8000")
        .with_env("DATABASE_URL", url)
}

/// An application whose migrated database rolls back what the test wrote.
fn app(registry: &Registry) -> TestApp {
    // In memory, each test migrates a database of its own: numbered file copies are shared between
    // tests, and a test could reuse one before the previous test's rollback released it.
    let builder = with_database_url("sqlite::memory:").refresh_database();
    TestApp {
        app: application(builder, registry.client()).create(),
    }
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

#[tokio::test]
async fn successful_web_and_api_lookups_record_a_snapshot_only_when_the_registration_changes() {
    let registry = Registry::start().await;
    let app = app(&registry);
    // SQLite keeps timestamps to the microsecond, and some clocks tick in nanoseconds.
    app.freeze_second();
    app.get("/lookup/example.net").await.assert_ok();
    app.get("/lookup/example.net").await.assert_ok();
    app.get(format!("{API}?domain=example.net"))
        .await
        .assert_ok();
    app.get(format!("{API}?domain=www.example.li"))
        .await
        .assert_ok();
    for failed in [
        "/lookup/missing.com",
        "/lookup/broken.com",
        "/lookup/localhost",
    ] {
        app.get(failed).await;
    }
    app.get(format!("{API}?domain=missing.com")).await;

    let fields = json!({
        "handle": "EXAMPLE-001",
        "registrar": "Example Registrar",
        "statuses": ["active"],
        "nameservers": ["ns1.example.net", "ns2.example.net"],
        "events": [{"eventAction": "registration", "eventDate": "2020-01-01T00:00:00Z"}]
    });
    assert_eq!(
        app.snapshots().await,
        [
            ("example.net".to_owned(), fields.clone()),
            ("example.li".to_owned(), fields),
        ]
    );
    let (rdap, captured_at): (Value, Timestamp) = app
        .scope(async || {
            db::table("registration_snapshots")
                .select(["rdap", "captured_at"])
                .filter(col("domain").eq("example.net"))
                .first()
                .await
                .unwrap()
                .unwrap()
        })
        .await;
    assert_eq!(rdap, registry::record());
    assert_eq!(
        captured_at,
        app.scope(async || laravel::now().timestamp()).await
    );
}

#[tokio::test]
async fn a_changed_registration_adds_a_snapshot_and_migrating_again_keeps_it() {
    let registry = Registry::start().await;
    let app = app(&registry);
    app.get("/lookup/example.net").await.assert_ok();
    let mut changed = app
        .resolve::<RdapClient>()
        .await
        .lookup("example.net")
        .await
        .unwrap();
    changed.statuses.push("client hold".to_owned());
    app.scope(async || {
        crate::app::services::registration_history::record("example.net", &changed).await;
        crate::app::services::registration_history::record("example.net", &changed).await;
    })
    .await;
    app.command("migrate --force").await.assert_successful();
    let snapshots = app.snapshots().await;
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[1].1["statuses"], json!(["active", "client hold"]));
}

#[tokio::test]
async fn lookups_still_succeed_when_the_database_is_unusable() {
    let registry = Registry::start().await;
    let directory =
        std::env::temp_dir().join(format!("whois-rdap-test-dir-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let app = application(configure(&directory), registry.client()).create();
    app.get("/lookup/example.net")
        .await
        .assert_ok()
        .assert_see("Example Registrar");
    app.get(format!("{API}?domain=example.net"))
        .await
        .assert_ok();
    let _ = std::fs::remove_dir(&directory);
}
