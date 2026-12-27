//! The tablet page and all the files it loads from the computer.

use axum::Router;
use axum::http::header::CONTENT_TYPE;
use axum::response::Html;
use axum::routing::get;

use crate::icons;

pub fn routes() -> Router {
    let page = |content_type: &'static str, body: &'static [u8]| {
        get(move || async move { ([(CONTENT_TYPE, content_type)], body) })
    };
    let icons_js = page("text/javascript", icons::module().leak().as_bytes());
    Router::new()
        .route("/", get(|| async { Html(include_str!("../web/index.html")) }))
        .route("/style.css", page("text/css", include_bytes!("../web/style.css")))
        .route("/app.js", page("text/javascript", include_bytes!("../web/app.js")))
        .route("/ink.js", page("text/javascript", include_bytes!("../web/ink.js")))
        .route("/selection.js", page("text/javascript", include_bytes!("../web/selection.js")))
        .route("/png.js", page("text/javascript", include_bytes!("../web/png.js")))
        .route("/toolbar.js", page("text/javascript", include_bytes!("../web/toolbar.js")))
        .route("/text.js", page("text/javascript", include_bytes!("../web/text.js")))
        .route("/icons.js", icons_js)
        .route("/favicon.svg", page("image/svg+xml", include_bytes!("../assets/logo/app-icon-small.svg")))
        .route("/lockup.svg", page("image/svg+xml", include_bytes!("../assets/logo/lockup-on-dark.svg")))
        .route("/museo-moderno.woff2", page("font/woff2", include_bytes!("../assets/fonts/museo-moderno.woff2")))
}
