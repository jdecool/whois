use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::http::handlers::domain_lookup;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_errors(|errors, _| {
            errors
                .render(domain_lookup::invalid_submission)
                .render(domain_lookup::expired_submission);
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
