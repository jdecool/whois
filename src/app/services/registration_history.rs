use laravel::db;
use serde::Serialize;
use serde_json::Value;

use crate::app::services::rdap::{Event, Registration};

// Registries refresh this date on every answer, so it never marks a registration change.
const DATABASE_UPDATE: &str = "last update of RDAP database";

/// The registration data that, when it changes, starts a new registration snapshot.
#[derive(Serialize)]
struct Fields<'a> {
    handle: Option<&'a str>,
    registrar: Option<&'a str>,
    statuses: Vec<&'a str>,
    // `Registration` already lowercases and sorts name servers.
    nameservers: &'a [String],
    events: Vec<&'a Event>,
}

impl<'a> Fields<'a> {
    fn of(registration: &'a Registration) -> Self {
        let mut statuses: Vec<_> = registration.statuses.iter().map(String::as_str).collect();
        statuses.sort_unstable();
        Self {
            handle: registration.rdap.get("handle").and_then(Value::as_str),
            registrar: registration.registrar.as_deref(),
            statuses,
            nameservers: &registration.nameservers,
            events: registration
                .dates
                .iter()
                .filter(|event| event.event_action != DATABASE_UPDATE)
                .collect(),
        }
    }
}

/// Add a registration snapshot when the registration differs from the domain's latest one.
///
/// A storage failure is reported rather than returned, because it must never block a lookup.
pub(crate) async fn record(domain: &str, registration: &Registration) {
    if let Err(error) = store(domain, registration).await {
        laravel::report(error);
    }
}

async fn store(domain: &str, registration: &Registration) -> laravel::Result<()> {
    let fields = db::Json(Fields::of(registration));
    let rdap = &registration.rdap;
    let captured_at = laravel::now().timestamp();
    // One statement keeps concurrent lookups of an unchanged domain from both inserting. The query
    // builder could insert from this SELECT only as a raw FROM source, which is still raw SQL, so
    // `db::query!` keeps the whole statement in one place with its values bound.
    db::query!(
        "INSERT INTO registration_snapshots (domain, fields, rdap, captured_at)
         SELECT {domain}, {fields}, {rdap}, {captured_at}
         WHERE (SELECT fields FROM registration_snapshots WHERE domain = {domain}
                ORDER BY id DESC LIMIT 1) IS NOT {fields}"
    )
    .insert()
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
