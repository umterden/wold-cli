//! A stand-in for Wold that knows just enough for the tests.

use std::sync::{Arc, Mutex};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

const CHARGE: i64 = 1_200;
const ALLOWANCE: i64 = 5_000_000;

pub struct World {
    pub url: String,
    pub me: Me,
    state: Shared,
}

pub struct Me {
    pub key: String,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    key: String,
    /// Each with what it does: "ok", "echo" or "break".
    models: Vec<(String, String)>,
    /// The model of every answer, in order.
    used: Vec<String>,
}

type Refusal = (StatusCode, Json<Value>);

impl World {
    pub async fn start() -> Self {
        let key = format!("wold_{}", "t3st".repeat(10));
        let state = Shared::default();
        state.0.lock().unwrap().key.clone_from(&key);
        let router = Router::new()
            .route("/v1/models", get(models))
            .route("/v1/usage", get(usage))
            .route("/v1/receipt", get(receipt))
            .route("/v1/messages", post(message))
            .route("/v1/chat/completions", post(chat))
            .with_state(state.clone());
        let url = serve(router).await;
        Self {
            url,
            me: Me { key },
            state,
        }
    }

    pub async fn model(&self, id: &str, does: &[&str]) {
        let mut known = self.state.0.lock().unwrap();
        known.models.push((id.into(), does[0].into()));
    }

    pub async fn flex(&self, id: &str, does: &str) {
        self.model(id, &[does]).await;
    }
}

/// Runs until the test ends.
pub async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    format!("http://{address}")
}

impl Shared {
    fn check(&self, headers: &HeaderMap) -> Result<(), Refusal> {
        let wanted = format!("Bearer {}", self.0.lock().unwrap().key);
        if headers
            .get(header::AUTHORIZATION)
            .is_some_and(|given| *given == *wanted)
        {
            return Ok(());
        }
        let error = json!({ "error": { "message": "Bu anahtar geçerli değil." } });
        Err((StatusCode::UNAUTHORIZED, Json(error)))
    }

    /// Counts an answer and says what the model does.
    fn answer(&self, body: &Value) -> String {
        let id = body["model"].as_str().unwrap();
        let mut known = self.0.lock().unwrap();
        let does = known.models.iter().find(|m| m.0 == id).unwrap().1.clone();
        known.used.push(id.to_owned());
        does
    }
}

async fn models(State(state): State<Shared>) -> Json<Value> {
    let known = state.0.lock().unwrap();
    let list: Vec<Value> = known
        .models
        .iter()
        .map(|(id, _)| {
            json!({ "id": id, "name": id, "context_tokens": 128_000, "max_output_tokens": 16_000,
                "flex": id.ends_with("-flex"), "price_usd_per_million_tokens": { "output": "1" } })
        })
        .collect();
    Json(json!({ "data": list }))
}

async fn usage(State(state): State<Shared>, headers: HeaderMap) -> Result<Json<Value>, Refusal> {
    state.check(&headers)?;
    let used = CHARGE * state.0.lock().unwrap().used.len() as i64;
    Ok(Json(json!({ "limit_micro": ALLOWANCE, "used_micro": used,
        "used_today_micro": used, "renews_on": "2027-01-01" })))
}

#[derive(serde::Deserialize)]
struct Since {
    /// The clock of this server is the number of answers so far.
    since: Option<usize>,
}

async fn receipt(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(Since { since }): Query<Since>,
) -> Result<Json<Value>, Refusal> {
    state.check(&headers)?;
    let known = state.0.lock().unwrap();
    let work = &known.used[since.unwrap_or(0)..];
    let receipt = work.last().map(|id| {
        let requests = work.len() as i64;
        let charge = CHARGE * requests;
        json!({ "running": false, "charge_micro": charge, "input_tokens": 10 * requests,
            "cached_input_tokens": 0, "output_tokens": 5 * requests, "failed": 0, "hidden": 0,
            "models": [{ "id": id, "requests": requests, "charge_micro": charge }] })
    });
    Ok(Json(json!({ "now": known.used.len(), "receipt": receipt })))
}

/// The format of Anthropic.
async fn message(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, Refusal> {
    state.check(&headers)?;
    state.answer(&body);
    Ok(Json(
        json!({ "content": [{ "type": "text", "text": "Selam" }] }),
    ))
}

/// The format of OpenAI, piece by piece.
async fn chat(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<([(header::HeaderName, &'static str); 1], String), Refusal> {
    state.check(&headers)?;
    let does = state.answer(&body);
    let question = body["messages"].as_array().unwrap().last().unwrap();
    let text = if does == "echo" {
        question["content"].clone()
    } else {
        "Selam".into()
    };
    let piece = json!({ "choices": [{ "delta": { "content": text } }] });
    let end = if does == "break" {
        ""
    } else {
        "data: [DONE]\n\n"
    };
    let stream = format!("data: {piece}\n\n{end}");
    Ok(([(header::CONTENT_TYPE, "text/event-stream")], stream))
}
