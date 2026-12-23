//! An MCP server, so AI apps can use HEINJI?! as a tool. It runs over HTTP at `/mcp`,
//! using the same key as the API, or over standard input with `heinji mcp`.

use crate::{
    Mode,
    api::{Api, Ask, allowed, error},
};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Newest first. A client asking for anything else is offered the newest.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

fn tools() -> Value {
    let source = json!({
        "type": "object",
        "properties": {
            "number": {"type": "integer", "description": "The [n] used in the answer"},
            "title": {"type": "string"},
            "url": {"type": "string"},
            "site": {"type": "string"},
            "type": {"type": ["string", "null"]},
            "note": {"type": ["string", "null"], "description": "A caution or label, such as a preprint warning"},
        },
        "required": ["number", "title", "url"],
    });
    let output = json!({
        "type": "object",
        "properties": {
            "verdict": {"type": ["string", "null"], "description": "True, Mostly true, Mixed, Mostly false, False or Unproven. Null for research."},
            "answer": {"type": "string", "description": "Markdown with [n] citations"},
            "sources": {"type": "array", "items": source},
            "model": {"type": ["string", "null"]},
            "search": {"type": ["string", "null"]},
            "ms": {"type": ["integer", "null"]},
        },
        "required": ["answer", "sources"],
    });
    let tool = |name: &str, title: &str, about: &str, field: &str, field_about: &str| {
        json!({
            "name": name,
            "title": title,
            "description": about,
            "inputSchema": {
                "type": "object",
                "properties": {field: {"type": "string", "minLength": 1, "maxLength": 8000, "description": field_about}},
                "required": [field],
                "additionalProperties": false,
            },
            "outputSchema": output,
            "annotations": {"readOnlyHint": true, "openWorldHint": true},
        })
    };
    json!([
        tool(
            "fact_check", "Fact-check a claim",
            "Checks one claim against vetted sources and returns a verdict, an explanation and the sources cited. \
             Takes about 5 to 15 seconds. Weak on breaking news.",
            "claim", "The claim, quote or statistic to check, with enough context to stand alone",
        ),
        tool(
            "research", "Research a question",
            "Answers a question from sources such as Wikipedia, journal articles, MedlinePlus and World Bank data, with citations. \
             Takes about 5 to 15 seconds. Weak on breaking news.",
            "question", "The question to answer, with enough context to stand alone",
        ),
    ])
}

/// Answers one message. Notifications and replies from the client get none.
async fn handle(api: &Api, message: Value) -> Option<Value> {
    let fail = |id: Value, code: i32, text: &str| Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}}));
    let Some(method) = message["method"].as_str() else {
        // A reply to a request we never sent needs no answer. Anything else is malformed.
        let reply = message.get("result").is_some() || message.get("error").is_some();
        return if reply { None } else { fail(Value::Null, -32600, "Invalid request") };
    };
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            json!({
                "protocolVersion": VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "heinji", "title": "HEINJI?!", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Use fact_check for a specific claim and research for an open question. \
                    Pass on the sources with the answer, and say so when the verdict is Unproven or no sources were cited.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let (mode, field) = match params["name"].as_str() {
                Some("fact_check") => (Mode::Check, "claim"),
                Some("research") => (Mode::Research, "question"),
                _ => return fail(id, -32602, "Unknown tool"),
            };
            let Some(question) = params["arguments"][field].as_str() else {
                return fail(id, -32602, &format!("Missing argument: {field}"));
            };
            match api.answer(Ask { question: question.into(), mode }).await {
                Ok(answer) => json!({"content": [{"type": "text", "text": readable(&answer)}], "structuredContent": answer}),
                Err((_, problem)) => json!({"content": [{"type": "text", "text": problem}], "isError": true}),
            }
        }
        _ => return fail(id, -32601, "Method not found"),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn readable(answer: &Value) -> String {
    let mut text = String::new();
    if let Some(verdict) = answer["verdict"].as_str() {
        text.push_str(&format!("Verdict: {verdict}\n\n"));
    }
    text.push_str(answer["answer"].as_str().unwrap_or(""));
    let sources = answer["sources"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    text.push_str(if sources.is_empty() { "\n\nNo sources were cited. Verify this before relying on it." } else { "\n\nSources:" });
    for s in sources {
        let get = |k: &str| s[k].as_str().unwrap_or("");
        let note = if get("note").is_empty() { String::new() } else { format!(", {}", get("note")) };
        text.push_str(&format!("\n[{}] {} ({}{note}) {}", s["number"], get("title"), get("site"), get("url")));
    }
    text
}

pub async fn http(State(api): State<Arc<Api>>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(key) = &api.key else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "MCP is off. Set HEINJI_API_KEY and restart HEINJI?!.");
    };
    if !allowed(&headers, key) {
        return error(StatusCode::UNAUTHORIZED, "Missing or wrong API key.");
    }
    let Ok(message) = serde_json::from_slice::<Value>(&body) else {
        let problem = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}});
        return (StatusCode::BAD_REQUEST, Json(problem)).into_response();
    };
    match handle(&api, message).await {
        Some(reply) => Json(reply).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// One JSON message per line on standard input and output. Nothing else may be printed there.
pub async fn stdio(api: Arc<Api>) {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        while let Some(reply) = rx.recv().await {
            if out.write_all(format!("{reply}\n").as_bytes()).await.is_err() || out.flush().await.is_err() {
                break;
            }
        }
    });
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let (api, tx) = (api.clone(), tx.clone());
        // Questions take a while, so keep reading while they run.
        tokio::spawn(async move {
            let reply = match serde_json::from_str(&line) {
                Ok(message) => handle(&api, message).await,
                Err(_) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}})),
            };
            if let Some(reply) = reply {
                let _ = tx.send(reply);
            }
        });
    }
    drop(tx); // the writer ends once the questions still running have replied
    let _ = writer.await;
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(message: Value) -> Option<Value> {
        let api = Api::new(Arc::new(crate::gemini::Gemini::new(reqwest::Client::new(), None, None)), None);
        handle(&api, message).await
    }

    #[tokio::test]
    async fn protocol() {
        let init = |v: &str| json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": v}});
        assert_eq!(ask(init("2025-06-18")).await.unwrap()["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(ask(init("1999-01-01")).await.unwrap()["result"]["protocolVersion"], VERSIONS[0]);
        assert!(ask(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await.is_none());
        let list = ask(json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list"})).await.unwrap();
        assert_eq!((list["id"].as_str(), list["result"]["tools"].as_array().unwrap().len()), (Some("a"), 2));
        assert_eq!(ask(json!({"jsonrpc": "2.0", "id": 2, "method": "nope"})).await.unwrap()["error"]["code"], -32601);
        assert_eq!(ask(json!([])).await.unwrap()["error"]["code"], -32600);
    }

    #[tokio::test]
    async fn bad_calls() {
        let call = |params: Value| json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
        assert_eq!(ask(call(json!({"name": "x"}))).await.unwrap()["error"]["code"], -32602);
        assert_eq!(ask(call(json!({"name": "research", "arguments": {}}))).await.unwrap()["error"]["code"], -32602);
        // No Gemini key here, so a valid call reports the problem as a tool error.
        assert_eq!(ask(call(json!({"name": "research", "arguments": {"question": "Hi"}}))).await.unwrap()["result"]["isError"], true);
    }
}
