use laravel::routing::Router;

use crate::app::http::controllers::domain_lookup;

pub(crate) fn register(routes: &mut Router) {
    routes.get("/", domain_lookup::home);
    routes.get("/lookup", domain_lookup::search);
    routes.post("/lookup", domain_lookup::submit);
    routes.get("/lookup/{domain}", domain_lookup::show);
}
