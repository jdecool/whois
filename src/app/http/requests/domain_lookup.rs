use std::borrow::Cow;

use laravel::validation::{Rule, Rules, ValidationError};
use serde_json::{Map, Value};
use url::form_urlencoded;

#[laravel::query]
pub(crate) struct Search {
    pub(crate) domain: Option<String>,
}

pub(crate) fn api_input(query: &str) -> Result<Cow<'_, str>, &'static str> {
    let mut domains = form_urlencoded::parse(query.as_bytes())
        .filter_map(|(name, value)| (name == "domain").then_some(value));
    let input = domains.next().unwrap_or_default();
    if domains.next().is_some() {
        return Err("Specify the domain parameter only once.");
    }
    Ok(input)
}

pub(crate) async fn validate_input(input: &str) -> Result<(), ValidationError> {
    let rules = Rules::new().field(
        "domain",
        [
            Rule::required().message("Enter a domain name or URL."),
            Rule::max_length(2048).message("Enter no more than 2,048 characters."),
        ],
    );
    let values = Map::from_iter([("domain".into(), Value::from(input))]);
    rules.validate(&values).await
}

#[cfg(test)]
mod tests;
