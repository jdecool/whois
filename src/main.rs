mod app;
#[cfg(test)]
mod functional_tests;
mod routes;

use app::services::rdap::RdapClient;
use laravel::{Application, foundation::ApplicationBuilder};
use std::net::SocketAddr;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: SocketAddr = std::env::var("WHOIS_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:8000".into())
        .parse()?;
    application(Application::configure(), address, RdapClient::new()?)
        .serve(address)
        .await?;
    Ok(())
}

fn application(builder: ApplicationBuilder, address: SocketAddr, rdap: RdapClient) -> Application {
    builder
        .with_config(move |config, env| {
            if env.get::<String>("APP_URL").is_none() {
                config.app.url = format!("http://{address}");
            }
        })
        .with_services(move |services| {
            services.instance(rdap);
        })
        .with_views(|views, _| {
            views.namespace("whois", laravel::embed!("resources/views"));
        })
        .with_routing(|routing, _| {
            routing.assets("whois", laravel::embed!("resources/assets"));
            routing.health("/up").routes(routes::web::register);
            routing.api(routes::api::register);
        })
        .create()
}
