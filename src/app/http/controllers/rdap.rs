use laravel::http::{IntoResponse, Request, Response};
use laravel::prelude::*;
use laravel::validation::ValidationError;
use serde_json::json;

use crate::app::http::requests::domain_lookup::{api_input, validate_input};
use crate::app::http::resources::registration::RegistrationResource;
use crate::app::services::rdap::{self, LookupError, RdapClient};
use crate::app::services::registration_history;

pub(crate) async fn show(
    client: Inject<RdapClient>,
    request: Request,
) -> laravel::Result<Response> {
    let input = match api_input(request.uri().query().unwrap_or_default()) {
        Ok(input) => input,
        Err(message) => return Ok(api_error(LookupError::InvalidDomain, message)),
    };

    let input = input.trim();
    match validate_input(input).await {
        Ok(()) => {}
        Err(ValidationError::Invalid(errors)) => {
            let error = LookupError::InvalidDomain;
            let messages = errors.errors();
            let message = messages.get("domain").and_then(|messages| messages.first());
            return Ok(api_error(
                error,
                message.map_or(error.message(), String::as_str),
            ));
        }
        Err(ValidationError::Failed(error)) => return Err(error),
    }

    let domain = match rdap::registered_domain(input) {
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
