use laravel::prelude::*;

use crate::http::handlers::pages;

pub fn routes(route: &mut Router) {
    route.get("/", pages::serve_web_app);
    route.get("/{*path}", pages::serve_web_app);
}
