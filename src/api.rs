//! `POST /v1/ask`: lets other services, such as ones on Azure, ask questions with a key.

use crate::{Chat, Message, Mode, Out, gemini::Gemini};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::sync::{Semaphore, mpsc};

const MAX_QUESTION: usize = 8000;
/// Each question makes several Gemini calls, so keep a caller from piling them up.
const AT_ONCE: usize = 4;
const TIME_LIMIT: Duration = Duration::from_secs(120);

pub struct Api {
    gemini: Arc<Gemini>,
    pub key: Option<String>,
    slots: Semaphore,
}

#[derive(Deserialize)]
pub struct Ask {
    pub question: String,
    #[serde(default = "check")]
    pub mode: Mode,
}

fn check() -> Mode {
    Mode::Check
}

impl Api {
    pub fn new(gemini: Arc<Gemini>, key: Option<String>) -> Self {
        Self { gemini, key, slots: Semaphore::new(AT_ONCE) }
    }

    /// Checks the question, waits its turn and answers it. Shared by the API and MCP.
    pub async fn answer(&self, ask: Ask) -> Result<Value, (StatusCode, String)> {
        if ask.question.trim().is_empty() || ask.question.chars().count() > MAX_QUESTION {
            return Err((StatusCode::BAD_REQUEST, "The question must be 1 to 8000 characters.".into()));
        }
        let Ok(_slot) = self.slots.try_acquire() else {
            return Err((StatusCode::TOO_MANY_REQUESTS, "Too many questions at once. Try again shortly.".into()));
        };
        match tokio::time::timeout(TIME_LIMIT, run(&self.gemini, ask)).await {
            Ok(result) => result.map_err(|message| (StatusCode::BAD_GATEWAY, message)),
            Err(_) => Err((StatusCode::GATEWAY_TIMEOUT, "The answer took too long. Try again.".into())),
        }
    }
}

pub fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}

/// Accepts `Authorization: Bearer <key>` or `x-api-key: <key>`.
pub fn allowed(headers: &HeaderMap, key: &str) -> bool {
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let given = text(header::AUTHORIZATION.as_str())
        .and_then(|v| v.strip_prefix("Bearer "))
        .or_else(|| text("x-api-key"))
        .unwrap_or("");
    // Compare every byte, so timing doesn't reveal how much of a guess was right.
    given.len() == key.len() && given.bytes().zip(key.bytes()).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

pub async fn ask(State(api): State<Arc<Api>>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(key) = &api.key else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "The API is off. Set HEINJI_API_KEY and restart HEINJI?!.");
    };
    if !allowed(&headers, key) {
        return error(StatusCode::UNAUTHORIZED, "Missing or wrong API key.");
    }
    let Ok(ask) = serde_json::from_slice::<Ask>(&body) else {
        return error(StatusCode::BAD_REQUEST, "Send JSON like {\"question\": \"...\", \"mode\": \"check\"}. Mode is check or research.");
    };
    match api.answer(ask).await {
        Ok(answer) => Json(answer).into_response(),
        Err((status, message)) => error(status, &message),
    }
}

async fn run(gemini: &Gemini, ask: Ask) -> Result<Value, String> {
    let chat = Chat { mode: ask.mode, messages: vec![Message { role: "user".into(), text: ask.question }] };
    let (tx, mut rx) = mpsc::channel::<axum::body::Bytes>(64);
    let collect = async {
        let (mut text, mut sources, mut done) = (String::new(), json!([]), Value::Null);
        while let Some(line) = rx.recv().await {
            let mut event: Value = serde_json::from_slice(&line).unwrap_or_default();
            match event["t"].as_str() {
                Some("text") => text.push_str(event["v"].as_str().unwrap_or("")),
                Some("restart") => text.clear(),
                Some("replace") => text = event["v"].as_str().unwrap_or("").into(),
                Some("sources") => sources = event["v"].take(),
                Some("done") => done = event,
                _ => {}
            }
        }
        (text, sources, done)
    };
    let work = async {
        let out = Out(tx); // dropped at the end, which finishes `collect`
        gemini.answer(&chat, &out).await
    };
    let (result, (text, sources, done)) = tokio::join!(work, collect);
    result?;
    let (verdict, answer) = split_verdict(&text);
    let cited: Vec<Value> = sources
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(i, _)| cites(answer, i + 1))
        .map(|(i, s)| json!({"number": i + 1, "title": s["title"], "url": s["url"], "site": s["site"], "type": s["kind"], "note": s["note"]}))
        .collect();
    Ok(json!({
        "verdict": verdict, "answer": answer, "sources": cited,
        "model": done["model"], "search": done["via"], "ms": done["ms"],
    }))
}

/// True if the text cites source `n`, as `[n]` or inside a list like `[1, n]`.
fn cites(text: &str, n: usize) -> bool {
    text.split('[')
        .skip(1)
        .filter_map(|part| part.split_once(']'))
        .any(|(inside, _)| inside.split(',').any(|x| x.trim().parse() == Ok(n)))
}

fn split_verdict(text: &str) -> (Option<&str>, &str) {
    let text = text.trim();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    match first.trim_matches(|c: char| c == '*' || c.is_whitespace()).strip_prefix("VERDICT:") {
        Some(v) => (Some(v.trim_matches(|c: char| "*.".contains(c) || c.is_whitespace())), rest.trim()),
        None => (None, text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_key_is_allowed() {
        let with = |name: &'static str, value: &str| HeaderMap::from_iter([(name.parse().unwrap(), value.parse().unwrap())]);
        assert!(allowed(&with("authorization", "Bearer secret"), "secret"));
        assert!(allowed(&with("x-api-key", "secret"), "secret"));
        for h in [with("authorization", "Bearer secre"), with("authorization", "secret"), with("x-api-key", "Secret"), HeaderMap::new()] {
            assert!(!allowed(&h, "secret"));
        }
    }

    #[test]
    fn verdicts_and_citations() {
        assert_eq!(split_verdict("VERDICT: Mostly false\n\nWhy [1]."), (Some("Mostly false"), "Why [1]."));
        assert_eq!(split_verdict("**VERDICT: True**\nYes"), (Some("True"), "Yes"));
        assert_eq!(split_verdict("Hello"), (None, "Hello"));
        assert!(cites("a [1][3]", 3) && cites("a [1, 2]", 2) && !cites("a [12]", 2));
    }
}
