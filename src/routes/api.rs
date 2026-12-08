use laravel::routing::Router;

use crate::app::http::controllers::{api_docs, rdap};

pub(crate) fn register(routes: &mut Router) {
    routes.get("/v1/rdap", rdap::show);
    routes.get("/docs", api_docs::index);
    routes.get("/openapi.yaml", api_docs::openapi);
}
