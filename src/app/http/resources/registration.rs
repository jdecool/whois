use serde::Serialize;
use serde_json::Value;

use crate::app::services::rdap::Registration;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RegistrationResource {
    domain: String,
    unicode_name: Option<String>,
    registrar: Option<String>,
    events: Vec<EventResource>,
    statuses: Vec<String>,
    nameservers: Vec<String>,
    source: String,
    rdap: Value,
}

#[derive(Serialize)]
struct EventResource {
    action: String,
    date: String,
}

impl RegistrationResource {
    pub(crate) fn new(domain: String, registration: Registration) -> Self {
        Self {
            domain,
            unicode_name: registration.unicode_name,
            registrar: registration.registrar,
            events: registration
                .dates
                .into_iter()
                .map(|event| EventResource {
                    action: event.event_action,
                    date: event.event_date,
                })
                .collect(),
            statuses: registration.statuses,
            nameservers: registration.nameservers,
            source: registration.source,
            rdap: registration.rdap,
        }
    }
}
