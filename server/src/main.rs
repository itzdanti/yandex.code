/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod providers;
mod tray;

use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::cors::CorsLayer;

use crate::config::{Config, load_config, resolve_config_path};
use crate::providers::{ChatMessage, chat, list_models};

pub const SERVER_NAME: &str = "Yandex.Code Server";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LISTEN_ADDR: &str = "127.0.0.1:44983";

pub struct AppState {
    pub config_path: PathBuf,
    pub http: reqwest::Client,
    pub started_at: Instant,
}

#[derive(Debug, Deserialize)]
struct CommandRequest {
    #[serde(rename = "type")]
    command_type: String,
    #[serde(default)]
    messages: Vec<ChatMessage>,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

type CommandResponse = (StatusCode, Json<Value>);

fn ok(command: &str, result: Value) -> CommandResponse {
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "type": command, "result": result })),
    )
}

fn err(status: StatusCode, command: &str, message: impl Into<String>) -> CommandResponse {
    (
        status,
        Json(json!({ "ok": false, "type": command, "error": message.into() })),
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn log_line(config_path: &Path, message: &str) {
    let Some(directory) = config_path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(directory);
    let log_path = directory.join("server.log");
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
    {
        use std::io::Write;
        let _ = writeln!(file, "[{secs}] {message}");
    }
}

fn config_summary(cfg: &Config) -> Value {
    let providers: Vec<Value> = cfg
        .providers
        .iter()
        .map(|(name, provider)| {
            json!({
                "name": name,
                "kind": provider.kind,
                "base_url": provider.base_url,
                "model": provider.model,
                "has_key": !provider.api_key.trim().is_empty(),
                "active": *name == cfg.active,
            })
        })
        .collect();
    json!({
        "active": cfg.active,
        "model": cfg.providers.get(&cfg.active).map(|provider| provider.model.clone()).unwrap_or_default(),
        "providers": providers,
    })
}

async fn root() -> impl IntoResponse {
    Json(json!({
        "name": SERVER_NAME,
        "version": VERSION,
        "listen": LISTEN_ADDR,
        "endpoints": ["/health", "/api/info", "/api/command"],
    }))
}

async fn health() -> impl IntoResponse {
    Json(json!({ "ok": true, "name": SERVER_NAME, "version": VERSION }))
}

async fn info(State(state): State<Arc<AppState>>) -> CommandResponse {
    match load_config(&state.config_path) {
        Ok(cfg) => ok("info", config_summary(&cfg)),
        Err(error) => err(StatusCode::INTERNAL_SERVER_ERROR, "info", error),
    }
}

async fn command(
    State(state): State<Arc<AppState>>,
    Json(request): Json<CommandRequest>,
) -> CommandResponse {
    let command_type = request.command_type.trim().to_ascii_lowercase();
    log_line(&state.config_path, &format!("command: {command_type}"));

    match command_type.as_str() {
        "ping" => ok("ping", json!({ "pong": true, "time": now_ms() })),

        "status" | "config" => match load_config(&state.config_path) {
            Ok(cfg) => {
                let mut result = config_summary(&cfg);
                if let Value::Object(map) = &mut result {
                    map.insert("name".into(), json!(SERVER_NAME));
                    map.insert("version".into(), json!(VERSION));
                    map.insert("listen".into(), json!(LISTEN_ADDR));
                    map.insert(
                        "uptime_secs".into(),
                        json!(state.started_at.elapsed().as_secs()),
                    );
                    map.insert(
                        "config_path".into(),
                        json!(state.config_path.display().to_string()),
                    );
                }
                ok(&command_type, result)
            }
            Err(error) => err(StatusCode::INTERNAL_SERVER_ERROR, &command_type, error),
        },

        "models" => {
            let cfg = match load_config(&state.config_path) {
                Ok(cfg) => cfg,
                Err(error) => {
                    return err(StatusCode::INTERNAL_SERVER_ERROR, "models", error);
                }
            };
            let provider_name = request
                .provider
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| cfg.active.clone());
            let Some(provider) = cfg.providers.get(&provider_name) else {
                return err(
                    StatusCode::BAD_REQUEST,
                    "models",
                    format!("unknown provider: {provider_name}"),
                );
            };
            match list_models(&state.http, provider).await {
                Ok(models) => ok(
                    "models",
                    json!({ "provider": provider_name, "models": models }),
                ),
                Err(error) => err(StatusCode::BAD_GATEWAY, "models", error),
            }
        }

        "chat" => {
            let cfg = match load_config(&state.config_path) {
                Ok(cfg) => cfg,
                Err(error) => {
                    return err(StatusCode::INTERNAL_SERVER_ERROR, "chat", error);
                }
            };
            let provider_name = request
                .provider
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| cfg.active.clone());
            let Some(provider) = cfg.providers.get(&provider_name) else {
                return err(
                    StatusCode::BAD_REQUEST,
                    "chat",
                    format!("unknown provider: {provider_name}"),
                );
            };

            let mut messages = request.messages.clone();
            if messages.is_empty() {
                if let Some(prompt) = request
                    .prompt
                    .as_ref()
                    .filter(|text| !text.trim().is_empty())
                {
                    messages.push(ChatMessage {
                        role: "user".to_string(),
                        content: prompt.clone(),
                    });
                }
            }
            if messages.is_empty() {
                return err(StatusCode::BAD_REQUEST, "chat", "empty messages");
            }
            if !cfg.system_prompt.trim().is_empty()
                && !messages.iter().any(|message| message.role == "system")
            {
                messages.insert(
                    0,
                    ChatMessage {
                        role: "system".to_string(),
                        content: cfg.system_prompt.clone(),
                    },
                );
            }

            let model = request
                .model
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| provider.model.clone());
            if model.trim().is_empty() {
                return err(
                    StatusCode::BAD_REQUEST,
                    "chat",
                    format!("provider {provider_name} has no model configured"),
                );
            }

            match chat(&state.http, provider, &model, &messages).await {
                Ok(content) => ok(
                    "chat",
                    json!({ "content": content, "provider": provider_name, "model": model }),
                ),
                Err(error) => err(StatusCode::BAD_GATEWAY, "chat", error),
            }
        }

        other => err(
            StatusCode::BAD_REQUEST,
            other,
            format!("unknown command type: {other}"),
        ),
    }
}

fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/api/info", get(info))
        .route("/api/command", post(command))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn tune_fresh_ollama_model(state: &AppState) {
    let Ok(mut cfg) = load_config(&state.config_path) else {
        return;
    };
    let Some(provider) = cfg.providers.get("ollama") else {
        return;
    };
    if provider.model != config::DEFAULT_OLLAMA_MODEL {
        return;
    }
    let Ok(models) = list_models(&state.http, provider).await else {
        return;
    };
    let Some(first) = models.into_iter().next() else {
        return;
    };
    if first == config::DEFAULT_OLLAMA_MODEL {
        return;
    }
    if let Some(provider) = cfg.providers.get_mut("ollama") {
        provider.model.clone_from(&first);
    }
    match config::save_config(&state.config_path, &cfg) {
        Ok(()) => log_line(
            &state.config_path,
            &format!("fresh install: ollama model set to {first}"),
        ),
        Err(error) => log_line(&state.config_path, &format!("config save error: {error}")),
    }
}

fn main() {
    let config_path = resolve_config_path();
    let fresh_config = !config_path.exists();
    if let Err(error) = load_config(&config_path) {
        log_line(&config_path, &format!("config error: {error}"));
    }

    let listener = match StdTcpListener::bind(LISTEN_ADDR) {
        Ok(listener) => listener,
        Err(error) => {
            let message = format!(
                "Не удалось занять {LISTEN_ADDR}: {error}\n\nВозможно, Yandex.Code Server уже запущен."
            );
            log_line(&config_path, &message);
            tray::show_fatal(&message);
            return;
        }
    };
    let _ = listener.set_nonblocking(true);

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(320))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let state = Arc::new(AppState {
        config_path: config_path.clone(),
        http,
        started_at: Instant::now(),
    });

    let server_state = Arc::clone(&state);
    let server_thread = std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                log_line(&server_state.config_path, &format!("runtime error: {error}"));
                return;
            }
        };
        runtime.block_on(async move {
            let listener = match tokio::net::TcpListener::from_std(listener) {
                Ok(listener) => listener,
                Err(error) => {
                    log_line(&server_state.config_path, &format!("listener error: {error}"));
                    return;
                }
            };
            log_line(
                &server_state.config_path,
                &format!("listening on http://{LISTEN_ADDR}"),
            );
            if fresh_config {
                tune_fresh_ollama_model(&server_state).await;
            }
            let app = router(Arc::clone(&server_state));
            if let Err(error) = axum::serve(listener, app).await {
                log_line(&server_state.config_path, &format!("server error: {error}"));
            }
        });
    });

    log_line(&config_path, "server started");
    tray::run_tray(config_path);
    let _ = server_thread.join();
}
