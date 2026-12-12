use laravel::http::{IntoResponse, Request, Response};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::json;

use crate::app::http::requests::domain_lookup::{Search, repeats_domain};
use crate::app::http::resources::registration::RegistrationResource;
use crate::app::services::rdap::{self, LookupError, RdapClient};
use crate::app::services::registration_history;

pub(crate) async fn show(
    client: Inject<RdapClient>,
    request: Request,
) -> laravel::Result<Response> {
    let invalid = LookupError::InvalidDomain;
    if repeats_domain(request.uri().query().unwrap_or_default()) {
        return Ok(api_error(
            invalid,
            "Specify the domain parameter only once.",
        ));
    }
    let search = match request.query::<Search>().await {
        Ok(search) => search,
        Err(error) => {
            let Some(errors) = error.downcast_ref::<InvalidInput>() else {
                return Err(error);
            };
            let message = errors.errors().values().flatten().next();
            return Ok(api_error(
                invalid,
                message.map_or(invalid.message(), String::as_str),
            ));
        }
    };

    let domain = match rdap::registered_domain(&search.domain) {
        Ok(domain) => domain,
        Err(error) => return Ok(api_error(error, error.message())),
    };
    let registration = match client.lookup(&domain).await {
        Ok(registration) => registration,
        Err(error) => return Ok(api_error(error, error.message())),
    };
    registration_history::record(&domain, &registration).await;

    Ok(Json(RegistrationResource::new(domain, registration)).into_response())
}

fn api_error(error: LookupError, message: &str) -> Response {
    let code = match error {
        LookupError::InvalidDomain => "invalid_domain",
        LookupError::UnsupportedExtension => "unsupported_extension",
        LookupError::NotFound => "not_found",
        LookupError::Unavailable => "rdap_unavailable",
    };
    (
        error.status(),
        Json(json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}
