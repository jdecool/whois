use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::ValidationError;
use laravel::view::View;

use crate::app::http::requests::domain_lookup::{Search, validate_input};
use crate::app::services::rdap::{self, RdapClient, Registration};
use crate::app::services::registration_history;

pub(crate) async fn home() -> View {
    page("", "", None, None)
}

pub(crate) async fn search(Query(search): Query<Search>) -> laravel::Result<Response> {
    let input = search.domain.as_deref().unwrap_or("").trim();
    match validate_input(input).await {
        Ok(()) => {}
        Err(ValidationError::Invalid(errors)) => {
            let message = errors.errors()["domain"].first().map(String::as_str);
            return Ok((StatusCode::BAD_REQUEST, page(input, "", None, message)).into_response());
        }
        Err(ValidationError::Failed(error)) => return Err(error),
    }

    Ok(match rdap::registered_domain(input) {
        Ok(domain) => Redirect::to(result_path(&domain)).into_response(),
        Err(error) => {
            (error.status(), page(input, "", None, Some(error.message()))).into_response()
        }
    })
}

pub(crate) async fn show(
    Params(input): Params<String>,
    client: Inject<RdapClient>,
    request: Request,
) -> Response {
    let domain = match rdap::registered_domain(&input) {
        Ok(domain) => domain,
        Err(error) => {
            return (
                error.status(),
                page(&input, "", None, Some(error.message())),
            )
                .into_response();
        }
    };
    let path = result_path(&domain);
    if request.uri().path() != path {
        return Redirect::to(path).into_response();
    }

    match client.lookup(&domain).await {
        Ok(registration) => {
            registration_history::record(&domain, &registration).await;
            page(&domain, &domain, Some(registration), None).into_response()
        }
        Err(error) => (
            error.status(),
            page(&domain, &domain, None, Some(error.message())),
        )
            .into_response(),
    }
}

fn result_path(domain: &str) -> String {
    format!("/lookup/{domain}")
}

fn page(
    input: &str,
    domain: &str,
    registration: Option<Registration>,
    error: Option<&str>,
) -> View {
    view(
        "whois::lookup",
        data! { input, domain, registration, error },
    )
}
