use laravel::model::model;
use laravel::time::Timestamp;

/// A domain in the recent lookups, with the time of its latest public lookup.
#[model]
pub struct PublicLookup {
    pub id: i64,
    pub domain: String,
    pub looked_up_at: Timestamp,
}
