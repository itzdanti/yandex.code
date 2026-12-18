/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::ProviderConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

fn endpoint(base_url: &str, path: &str) -> String {
    format!("{}/{}", base_url.trim_end_matches('/'), path.trim_start_matches('/'))
}

fn body_snippet(text: &str) -> String {
    let trimmed = text.trim();
    let mut snippet: String = trimmed.chars().take(400).collect();
    if trimmed.chars().count() > 400 {
        snippet.push_str("...");
    }
    snippet
}

async fn read_error(response: reqwest::Response) -> String {
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if text.trim().is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}: {}", body_snippet(&text))
    }
}

pub async fn chat(
    client: &reqwest::Client,
    provider: &ProviderConfig,
    model: &str,
    messages: &[ChatMessage],
) -> Result<String, String> {
    if provider.kind.eq_ignore_ascii_case("ollama") {
        chat_ollama(client, provider, model, messages).await
    } else {
        chat_openai(client, provider, model, messages).await
    }
}

async fn chat_ollama(
    client: &reqwest::Client,
    provider: &ProviderConfig,
    model: &str,
    messages: &[ChatMessage],
) -> Result<String, String> {
    let url = endpoint(&provider.base_url, "api/chat");
    let payload = json!({
        "model": model,
        "messages": messages,
        "stream": false,
    });
    let response = client
        .post(&url)
        .timeout(Duration::from_secs(300))
        .json(&payload)
        .send()
        .await
        .map_err(|error| format!("Ollama недоступна ({url}): {error}"))?;
    if !response.status().is_success() {
        return Err(read_error(response).await);
    }
    let value: Value = response
        .json()
        .await
        .map_err(|error| format!("Ollama вернула некорректный JSON: {error}"))?;
    value
        .pointer("/message/content")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "Ollama вернула ответ без message.content".to_string())
}

async fn chat_openai(
    client: &reqwest::Client,
    provider: &ProviderConfig,
    model: &str,
    messages: &[ChatMessage],
) -> Result<String, String> {
    if provider.base_url.trim().is_empty() {
        return Err(format!("у провайдера не задан base_url"));
    }
    let url = endpoint(&provider.base_url, "chat/completions");
    let payload = json!({
        "model": model,
        "messages": messages,
    });
    let mut request = client
        .post(&url)
        .timeout(Duration::from_secs(300))
        .json(&payload);
    if !provider.api_key.trim().is_empty() {
        request = request.bearer_auth(provider.api_key.trim());
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("провайдер недоступен ({url}): {error}"))?;
    if !response.status().is_success() {
        return Err(read_error(response).await);
    }
    let value: Value = response
        .json()
        .await
        .map_err(|error| format!("провайдер вернул некорректный JSON: {error}"))?;
    let content = value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| "провайдер вернул ответ без choices[0].message.content".to_string())?;
    Ok(content.to_string())
}

pub async fn list_models(
    client: &reqwest::Client,
    provider: &ProviderConfig,
) -> Result<Vec<String>, String> {
    if provider.kind.eq_ignore_ascii_case("ollama") {
        list_models_ollama(client, provider).await
    } else {
        list_models_openai(client, provider).await
    }
}

async fn list_models_ollama(
    client: &reqwest::Client,
    provider: &ProviderConfig,
) -> Result<Vec<String>, String> {
    let url = endpoint(&provider.base_url, "api/tags");
    let response = client
        .get(&url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|error| format!("Ollama недоступна ({url}): {error}"))?;
    if !response.status().is_success() {
        return Err(read_error(response).await);
    }
    let value: Value = response
        .json()
        .await
        .map_err(|error| format!("Ollama вернула некорректный JSON: {error}"))?;
    let models = value
        .get("models")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(models)
}

async fn list_models_openai(
    client: &reqwest::Client,
    provider: &ProviderConfig,
) -> Result<Vec<String>, String> {
    let url = endpoint(&provider.base_url, "models");
    let mut request = client.get(&url).timeout(Duration::from_secs(15));
    if !provider.api_key.trim().is_empty() {
        request = request.bearer_auth(provider.api_key.trim());
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("провайдер недоступен ({url}): {error}"))?;
    if !response.status().is_success() {
        return Err(read_error(response).await);
    }
    let value: Value = response
        .json()
        .await
        .map_err(|error| format!("провайдер вернул некорректный JSON: {error}"))?;
    let models = value
        .get("data")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(Value::as_str))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(models)
}
