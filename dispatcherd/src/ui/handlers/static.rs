use crate::AppState;
use axum::{
    Router,
    extract::Request,
    http,
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "src/ui/static/"]
struct StaticAssets;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{*path}", get(asset))
        .layer(middleware::from_fn(static_cache_headers))
}

async fn asset(uri: axum::http::Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches("/");
    match StaticAssets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            Response::builder()
                .header(axum::http::header::CONTENT_TYPE, mime.as_ref())
                .body(axum::body::Body::from(content.data.into_owned()))
                .unwrap()
        }
        None => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

async fn static_cache_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let mut response = next.run(req).await;

    let extension = std::path::Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let cache_value = match extension.as_deref() {
        Some("woff2" | "woff") => "public, max-age=31536000, immutable",
        Some("css" | "js") => "public, max-age=60, must-revalidate",
        _ => "public, max-age=300",
    };

    response
        .headers_mut()
        .insert(http::header::CACHE_CONTROL, cache_value.parse().unwrap());
    response
}
