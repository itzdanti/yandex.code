/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_SYSTEM_PROMPT: &str =
    "Ты - Yandex.Code, ИИ-ассистент для написания кода. Отвечай по делу, кратко и без лишних вступлений.";
pub const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5-coder:7b";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// "openai" (OpenAI-compatible API) or "ollama" (native Ollama API).
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_active")]
    pub active: String,
    #[serde(default = "default_providers")]
    pub providers: BTreeMap<String, ProviderConfig>,
    #[serde(default = "default_system_prompt")]
    pub system_prompt: String,
}

fn default_kind() -> String {
    "openai".to_string()
}

fn default_active() -> String {
    "ollama".to_string()
}

fn default_system_prompt() -> String {
    DEFAULT_SYSTEM_PROMPT.to_string()
}

fn provider(kind: &str, base_url: &str, model: &str) -> ProviderConfig {
    ProviderConfig {
        kind: kind.to_string(),
        base_url: base_url.to_string(),
        model: model.to_string(),
        api_key: String::new(),
    }
}

fn default_providers() -> BTreeMap<String, ProviderConfig> {
    let mut providers = BTreeMap::new();
    providers.insert(
        "ollama".to_string(),
        provider("ollama", "http://127.0.0.1:11434", DEFAULT_OLLAMA_MODEL),
    );
    providers.insert(
        "deepseek".to_string(),
        provider("openai", "https://api.deepseek.com/v1", "deepseek-chat"),
    );
    providers.insert(
        "openai".to_string(),
        provider("openai", "https://api.openai.com/v1", "gpt-4o-mini"),
    );
    providers
}

pub fn default_config() -> Config {
    Config {
        active: default_active(),
        providers: default_providers(),
        system_prompt: default_system_prompt(),
    }
}

pub fn resolve_config_path() -> PathBuf {
    if let Some(custom) = std::env::var_os("YANDEX_CODE_CONFIG") {
        return PathBuf::from(custom);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Yandex.Code").join("config.json");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("yandex-code-config.json")
}

/// Loads config from disk. Creates a default config file when missing.
pub fn load_config(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        let config = default_config();
        write_default(path, &config)?;
        return Ok(config);
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|error| format!("не удалось прочитать {}: {error}", path.display()))?;
    let config: Config = serde_json::from_str(&raw)
        .map_err(|error| format!("ошибка JSON в {}: {error}", path.display()))?;
    Ok(config)
}

pub fn save_config(path: &Path, config: &Config) -> Result<(), String> {
    write_default(path, config)
}

fn write_default(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("не удалось создать {}: {error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    std::fs::write(path, format!("{text}\n"))
        .map_err(|error| format!("не удалось записать {}: {error}", path.display()))
}
