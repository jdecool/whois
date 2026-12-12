use laravel::http::middleware::TokenMismatch;
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::{InvalidInput, invalid};
use laravel::view::View;
use serde::Serialize;

use crate::app::http::requests::domain_lookup::{Search, Submission, Submitted};
use crate::app::models::PublicLookup;
use crate::app::services::rdap::{self, RdapClient, Registration};
use crate::app::services::{recent_lookups, registration_history};

#[derive(Default, Serialize)]
struct Page<'a> {
    input: &'a str,
    domain: &'a str,
    registration: Option<Registration>,
    /// Why the lookup of a valid domain failed; invalid input goes through the error bag instead.
    failure: Option<&'a str>,
    private: bool,
    recent: Vec<PublicLookup>,
}

pub(crate) async fn home() -> View {
    page(Page {
        recent: recent_lookups::latest().await,
        ..Page::default()
    })
}

/// Kept for browser search shortcuts and existing links; it counts as neither a public nor a
/// private lookup.
pub(crate) async fn search(request: Request) -> laravel::Result<Response> {
    let input = match request.query::<Search>().await {
        Ok(search) => search.domain,
        Err(error) => {
            let Some(errors) = error.downcast_ref::<InvalidInput>() else {
                return Err(error);
            };
            // The input is blank or too long to be worth showing again.
            let page = page(Page::default()).with_errors(errors);
            return Ok((StatusCode::BAD_REQUEST, page).into_response());
        }
    };
    Ok(match rdap::registered_domain(&input) {
        Ok(domain) => Redirect::to(result_path(&domain)).into_response(),
        Err(error) => invalid_page(&input, error),
    })
}

pub(crate) async fn submit(Valid(submission): Valid<Submission>) -> laravel::Result<Response> {
    let domain = match rdap::registered_domain(&submission.domain) {
        Ok(domain) => domain,
        Err(error) => invalid!(domain => error.message()),
    };
    let path = result_path(&domain);
    let submitted = Submitted {
        domain,
        private: submission.private,
    };
    Ok(Redirect::to(path)
        .status(StatusCode::SEE_OTHER)
        .with(Submitted::SESSION_KEY, submitted)
        .into_response())
}

/// Sends an invalid submission to the home form rather than back, because a form sent from a
/// result page would otherwise show that page's record, looked up again, under the error.
pub(crate) fn invalid_submission(
    errors: &InvalidInput,
    request: &Request,
    _: StatusCode,
) -> Option<Response> {
    if request.method().as_str() != "POST" || request.uri().path() != "/lookup" {
        return None;
    }
    Some(
        Redirect::to("/")
            .with_errors(errors)
            .with_input(request)
            .into_response(),
    )
}

/// Sends a submission whose CSRF check failed, such as from a form left open until its session
/// expired, to its result page instead of an error page. Without the flash, the lookup counts
/// nowhere, so a lookup meant to be private never appears in the recent lookups.
pub(crate) fn expired_submission(
    _: &TokenMismatch,
    request: &Request,
    _: StatusCode,
) -> Option<Response> {
    if request.uri().path() != "/lookup" {
        return None;
    }
    let submission = request.parse::<Submission>().ok()?;
    let domain = rdap::registered_domain(submission.domain.trim()).ok()?;
    Some(
        Redirect::to(result_path(&domain))
            .status(StatusCode::SEE_OTHER)
            .into_response(),
    )
}

pub(crate) async fn show(
    Params(input): Params<String>,
    client: Inject<RdapClient>,
    request: Request,
) -> Response {
    let domain = match rdap::registered_domain(&input) {
        Ok(domain) => domain,
        Err(error) => return invalid_page(&input, error),
    };
    let path = result_path(&domain);
    if request.uri().path() != path {
        return Redirect::to(path).into_response();
    }

    // Flashed by the form for this render only, so a refresh or a shared link counts nowhere, and
    // matched to the domain, because another tab may have submitted a different one since.
    let submitted = request
        .session()
        .ok()
        .and_then(|session| session.get::<Submitted>(Submitted::SESSION_KEY))
        .filter(|submitted| submitted.domain == domain);
    let private = submitted
        .as_ref()
        .is_some_and(|submitted| submitted.private);
    match client.lookup(&domain).await {
        Ok(registration) => {
            registration_history::record(&domain, &registration).await;
            if submitted.is_some_and(|submitted| !submitted.private) {
                recent_lookups::record(&domain).await;
            }
            page(Page {
                input: &domain,
                domain: &domain,
                registration: Some(registration),
                private,
                ..Page::default()
            })
            .into_response()
        }
        Err(error) => {
            let page = page(Page {
                input: &domain,
                domain: &domain,
                failure: Some(error.message()),
                private,
                ..Page::default()
            });
            (error.status(), page).into_response()
        }
    }
}

/// The form showing why the input names no domain that can be looked up.
fn invalid_page(input: &str, error: rdap::LookupError) -> Response {
    let errors = InvalidInput::new().with("domain", error.message());
    let page = page(Page {
        input,
        ..Page::default()
    });
    (error.status(), page.with_errors(errors)).into_response()
}

fn result_path(domain: &str) -> String {
    format!("/lookup/{domain}")
}

fn page(page: Page) -> View {
    view("whois::lookup", page)
}
