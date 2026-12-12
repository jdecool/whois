use laravel::model::row;

use crate::app::models::PublicLookup;

const LIMIT: u64 = 10;

/// Move the domain to the top of the recent lookups.
///
/// A storage failure is reported rather than returned, because it must never block a lookup.
pub(crate) async fn record(domain: &str) {
    let lookup = row!([PublicLookup {
        domain,
        looked_up_at: laravel::now().timestamp(),
    }]);
    let result =
        PublicLookup::upsert(lookup, [PublicLookup::domain], [PublicLookup::looked_up_at]).await;
    if let Err(error) = result {
        laravel::report(error);
    }
}

/// The most recent public lookups, newest first, or none when they cannot be read.
pub(crate) async fn latest() -> Vec<PublicLookup> {
    PublicLookup::query()
        .order_by(PublicLookup::looked_up_at.desc())
        .limit(LIMIT)
        .get()
        .await
        .unwrap_or_else(|error| {
            laravel::report(error);
            Vec::new()
        })
}
