use laravel::model::model;
use laravel::time::Timestamp;

/// A domain in the recent lookups, with the time of its latest public lookup.
#[model]
pub(crate) struct PublicLookup {
    pub(crate) id: i64,
    pub(crate) domain: String,
    pub(crate) looked_up_at: Timestamp,
}
