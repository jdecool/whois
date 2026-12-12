use serde_json::json;

use super::*;

fn registration(statuses: &[&str], events: &[(&str, &str)], registrar: &str) -> Registration {
    Registration {
        unicode_name: None,
        registrar: Some(registrar.to_owned()),
        dates: events
            .iter()
            .map(|(action, date)| Event {
                event_action: (*action).to_owned(),
                event_date: (*date).to_owned(),
            })
            .collect(),
        statuses: statuses.iter().map(|status| (*status).to_owned()).collect(),
        nameservers: vec!["ns1.example.net".to_owned()],
        source: "rdap.example".to_owned(),
        rdap: json!({"handle": "EXAMPLE-001", "port43": "whois.example"}),
    }
}

fn fields(registration: &Registration) -> Value {
    serde_json::to_value(Fields::of(registration)).unwrap()
}

#[test]
fn keeps_the_compared_fields_and_ignores_status_order_and_database_updates() {
    let first = registration(
        &["client transfer prohibited", "active"],
        &[
            ("registration", "2020-01-01T00:00:00Z"),
            (DATABASE_UPDATE, "2026-01-01T00:00:00Z"),
        ],
        "Example Registrar",
    );
    let second = registration(
        &["active", "client transfer prohibited"],
        &[
            ("registration", "2020-01-01T00:00:00Z"),
            (DATABASE_UPDATE, "2026-06-01T00:00:00Z"),
        ],
        "Example Registrar",
    );
    assert_eq!(
        fields(&first),
        json!({
            "handle": "EXAMPLE-001",
            "registrar": "Example Registrar",
            "statuses": ["active", "client transfer prohibited"],
            "nameservers": ["ns1.example.net"],
            "events": [{"eventAction": "registration", "eventDate": "2020-01-01T00:00:00Z"}]
        })
    );
    assert_eq!(fields(&first), fields(&second));
}

#[test]
fn a_changed_registrar_or_event_changes_the_fields() {
    let base = registration(&["active"], &[], "Example Registrar");
    let transferred = registration(&["active"], &[], "Other Registrar");
    let renewed = registration(
        &["active"],
        &[("expiration", "2030-01-01T00:00:00Z")],
        "Example Registrar",
    );
    assert_ne!(fields(&base), fields(&transferred));
    assert_ne!(fields(&base), fields(&renewed));
}
