mod api;
mod gemini;
mod library;
mod mcp;

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio::sync::mpsc;

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Research,
    Check,
}

#[derive(Deserialize, Clone)]
pub struct Message {
    pub role: String,
    pub text: String,
}

#[derive(Deserialize)]
pub struct Chat {
    pub mode: Mode,
    pub messages: Vec<Message>,
}

/// Sends events to the browser, one JSON object per line.
#[derive(Clone)]
pub struct Out(mpsc::Sender<Bytes>);

impl Out {
    /// Err means the browser went away, so the caller should stop working.
    pub async fn send(&self, event: Value) -> Result<(), String> {
        self.0
            .send(Bytes::from(format!("{event}\n")))
            .await
            .map_err(|_| "closed".into())
    }
}

/// Environment first, then `.env` in the current or project folder.
fn setting(name: &str) -> Option<String> {
    let clean = |v: &str| {
        let v = v.trim().trim_matches('"').to_string();
        (!v.is_empty()).then_some(v)
    };
    std::env::var(name).ok().and_then(|v| clean(&v)).or_else(|| {
        [".env", concat!(env!("CARGO_MANIFEST_DIR"), "/.env")]
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .find_map(|file| {
                file.lines()
                    .filter_map(|l| l.split_once('='))
                    .find(|(k, _)| k.trim() == name)
                    .and_then(|(_, v)| clean(v))
            })
    })
}

async fn chat(State(app): State<Arc<gemini::Gemini>>, Json(req): Json<Chat>) -> Response {
    if req.messages.last().is_none_or(|m| m.text.trim().is_empty()) {
        return (StatusCode::BAD_REQUEST, "Empty message").into_response();
    }
    let (tx, rx) = mpsc::channel(64);
    let out = Out(tx);
    tokio::spawn(async move {
        if let Err(message) = app.answer(&req, &out).await {
            let _ = out.send(json!({"t": "error", "v": message})).await;
        }
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async {
        rx.recv().await.map(|b| (Ok::<_, Infallible>(b), rx))
    });
    (
        [
            (header::CONTENT_TYPE, "application/x-ndjson"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

/// Only answer requests addressed to this computer, so that a website using
/// DNS rebinding cannot spend the user's API quota.
async fn local_only(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.split(':').next())
        .unwrap_or("");
    if host != "localhost" && host != "127.0.0.1" {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

async fn font(Path(name): Path<String>) -> Response {
    let body: &'static [u8] = match name.as_str() {
        "shrikhand.woff2" => include_bytes!("../ui/fonts/shrikhand.woff2"),
        "anek.woff2" => include_bytes!("../ui/fonts/anek.woff2"),
        "anek-ext.woff2" => include_bytes!("../ui/fonts/anek-ext.woff2"),
        "anek-devanagari.woff2" => include_bytes!("../ui/fonts/anek-devanagari.woff2"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let headers = [(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "max-age=31536000, immutable")];
    (headers, body).into_response()
}

fn asset(kind: &'static str, body: &'static str) -> Response {
    const CSP: &str = "default-src 'self'; img-src 'self' data:; frame-ancestors 'none'";
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONTENT_SECURITY_POLICY, CSP),
        ],
        body,
    )
        .into_response()
}

#[tokio::main]
async fn main() {
    let port = setting("PORT").and_then(|p| p.parse().ok()).unwrap_or(7878u16);
    // Wikipedia allows about 10 requests a minute, or 200 if the app gives a contact.
    let agent = match setting("CONTACT") {
        Some(contact) => format!("Heinji/0.1 ({contact})"),
        None => "Heinji/0.1 (local research app)".into(),
    };
    let http = reqwest::Client::builder()
        .user_agent(agent)
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(60))
        .build()
        .expect("HTTP client");
    let key = setting("GEMINI_API_KEY");
    if key.is_none() {
        eprintln!("No GEMINI_API_KEY found. Add it to .env and restart.");
    }
    let app = Arc::new(gemini::Gemini::new(http, key, setting("GEMINI_MODEL")));

    if std::env::args().nth(1).as_deref() == Some("mcp") {
        return mcp::stdio(Arc::new(api::Api::new(app, None))).await;
    }

    // Only this computer can connect unless HOST says otherwise (for example 0.0.0.0 in a container).
    let host = setting("HOST").unwrap_or_else(|| "127.0.0.1".into());
    let local = host == "127.0.0.1" || host == "localhost";
    let api_key = setting("HEINJI_API_KEY");
    if !local && api_key.as_ref().is_none_or(|k| k.len() < 32) {
        eprintln!("HOST is open to other computers, so HEINJI_API_KEY must be set to at least 32 characters.");
        std::process::exit(1);
    }
    let public = Router::new()
        .route("/v1/ask", post(api::ask))
        .route("/mcp", post(mcp::http))
        .route("/health", get(|| async { "ok" }))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(Arc::new(api::Api::new(app.clone(), api_key)));

    let page = Router::new()
        .route("/", get(|| async { asset("text/html; charset=utf-8", include_str!("../ui/index.html")) }))
        .route("/style.css", get(|| async { asset("text/css; charset=utf-8", include_str!("../ui/style.css")) }))
        .route("/app.js", get(|| async { asset("text/javascript; charset=utf-8", include_str!("../ui/app.js")) }))
        .route("/fonts/{name}", get(font))
        .route("/api/chat", post(chat))
        .layer(middleware::from_fn(local_only))
        .with_state(app);
    // The chat page has no login, so it is never served to other computers.
    let routes = if local { public.merge(page) } else { public };

    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .unwrap_or_else(|e| panic!("Port {port} is unavailable ({e}). Set PORT to another number."));
    if local {
        println!("HEINJI?! is running at http://localhost:{port}");
        // "localhost" resolves to IPv6 first on Windows; answering there avoids a delay.
        if let Ok(v6) = tokio::net::TcpListener::bind(("::1", port)).await {
            tokio::spawn(axum::serve(v6, routes.clone()).into_future());
        }
    } else {
        println!("HEINJI?! API is listening on {host}:{port}");
    }
    axum::serve(listener, routes).await.expect("server");
}
