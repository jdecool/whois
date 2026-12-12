mod app;
mod config;
#[cfg(test)]
mod functional_tests;
mod routes;

use app::services::rdap::RdapClient;
use laravel::{Application, foundation::ApplicationBuilder};
use std::process::ExitCode;

laravel::db::migrations!(fn migrations = "database/migrations");

fn main() -> ExitCode {
    match RdapClient::new() {
        Ok(rdap) => application(Application::configure(), rdap).run(),
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn application(builder: ApplicationBuilder, rdap: RdapClient) -> ApplicationBuilder {
    builder
        .with_migrations(migrations())
        .with_config(|config, env| {
            // Laravel discovers config sections only in a crate named `app`, and this one is a binary.
            config.discover(env!("CARGO_CRATE_NAME"), env);
        })
        .with_services(move |services| {
            services.instance(rdap);
        })
        .with_errors(|errors, _| {
            errors
                .render(app::http::controllers::domain_lookup::invalid_submission)
                .render(app::http::controllers::domain_lookup::expired_submission);
        })
        .with_views(|views, _| {
            views.namespace("whois", laravel::embed!("resources/views"));
        })
        .with_routing(|routing, _| {
            routing.assets("whois", laravel::embed!("resources/assets"));
            routing.health("/up").web(routes::web::register);
            routing.api(routes::api::register);
        })
}
