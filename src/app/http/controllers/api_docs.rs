use laravel::http::{IntoResponse, header};
use laravel::prelude::*;
use laravel::view::View;

pub(crate) async fn index() -> View {
    view("whois::api-docs", data! {})
}

pub(crate) async fn openapi() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/yaml; charset=utf-8")],
        include_str!("../../../../docs/openapi.yaml"),
    )
}
