use serde::{Deserialize, Serialize};
use url::form_urlencoded;

/// The domain in a search shortcut or an API call.
#[laravel::query]
pub(crate) struct Search {
    #[validate(
        bail,
        required.message("Enter a domain name or URL."),
        max_length(2048).message("Enter no more than 2,048 characters.")
    )]
    pub(crate) domain: String,
}

/// The lookup form.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct Submission {
    #[validate(
        bail,
        required.message("Enter a domain name or URL."),
        max_length(2048).message("Enter no more than 2,048 characters.")
    )]
    pub(crate) domain: String,
    #[serde(default)]
    pub(crate) private: bool,
}

/// A form submission's domain and privacy choice, flashed to its result page.
#[derive(Serialize, Deserialize)]
pub(crate) struct Submitted {
    pub(crate) domain: String,
    pub(crate) private: bool,
}

impl Submitted {
    pub(crate) const SESSION_KEY: &str = "lookup";
}

/// The API contract rejects a repeated parameter, where `Search` would silently keep the last one.
pub(crate) fn repeats_domain(query: &str) -> bool {
    form_urlencoded::parse(query.as_bytes())
        .filter(|(name, _)| name == "domain")
        .nth(1)
        .is_some()
}

#[cfg(test)]
mod tests;
