use super::*;

use crate::{
    config::{Config, GlobalConfig, Input},
    function::{eval_tool_calls, FunctionDeclaration, ToolCall, ToolResult},
    i18n::tr,
    render::render_stream,
    utils::*,
};

use anyhow::{bail, Context, Result};
use fancy_regex::Regex;
use indexmap::IndexMap;
use inquire::{
    list_option::ListOption, required, validator::Validation, MultiSelect, Select, Text,
};
use reqwest::{Client as ReqwestClient, RequestBuilder};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;
use tokio::sync::mpsc::unbounded_channel;

const MODELS_YAML: &str = include_str!("../../models.yaml");

pub static ALL_PROVIDER_MODELS: LazyLock<Vec<ProviderModels>> = LazyLock::new(|| {
    Config::load_models_override()
        .ok()
        .unwrap_or_else(|| serde_yaml::from_str(MODELS_YAML).unwrap())
});

static EMBEDDING_MODEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"((^|/)(bge-|e5-|uae-|gte-|text-)|embed|multilingual|minilm)").unwrap()
});

static ESCAPE_SLASH_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?<!\\)/").unwrap());

#[async_trait::async_trait]
pub trait Client: Sync + Send {
    fn global_config(&self) -> &GlobalConfig;

    fn extra_config(&self) -> Option<&ExtraConfig>;

    fn patch_config(&self) -> Option<&RequestPatch>;

    fn name(&self) -> &str;

    fn model(&self) -> &Model;

    fn model_mut(&mut self) -> &mut Model;

    fn build_client(&self) -> Result<ReqwestClient> {
        let mut builder = ReqwestClient::builder();
        let extra = self.extra_config();
        let timeout = extra.and_then(|v| v.connect_timeout).unwrap_or(10);
        if let Some(proxy) = extra.and_then(|v| v.proxy.as_deref()) {
            builder = set_proxy(builder, proxy)?;
        }
        if let Some(user_agent) = self.global_config().read().user_agent.as_ref() {
            builder = builder.user_agent(user_agent);
        }
        let client = builder
            .connect_timeout(Duration::from_secs(timeout))
            .build()
            .with_context(|| "Failed to build client")?;
        Ok(client)
    }

    async fn chat_completions(&self, input: Input) -> Result<ChatCompletionsOutput> {
        if self.global_config().read().dry_run {
            let content = input.echo_messages();
            return Ok(ChatCompletionsOutput::new(&content));
        }
        let client = self.build_client()?;
        let data = input.prepare_completion_data(self.model(), false)?;
        self.chat_completions_inner(&client, data)
            .await
            .with_context(|| "Failed to call chat-completions api")
    }

    async fn chat_completions_streaming(
        &self,
        input: &Input,
        handler: &mut SseHandler,
    ) -> Result<()> {
        let abort_signal = handler.abort();
        let input = input.clone();
        tokio::select! {
            ret = async {
                if self.global_config().read().dry_run {
                    let content = input.echo_messages();
                    handler.text(&content)?;
                    return Ok(());
                }
                let client = self.build_client()?;
                let data = input.prepare_completion_data(self.model(), true)?;
                self.chat_completions_streaming_inner(&client, handler, data).await
            } => {
                handler.done();
                ret.with_context(|| "Failed to call chat-completions api")
            }
            _ = wait_abort_signal(&abort_signal) => {
                handler.done();
                Ok(())
            },
        }
    }

    async fn embeddings(&self, data: &EmbeddingsData) -> Result<Vec<Vec<f32>>> {
        let client = self.build_client()?;
        self.embeddings_inner(&client, data)
            .await
            .context("Failed to call embeddings api")
    }

    async fn rerank(&self, data: &RerankData) -> Result<RerankOutput> {
        let client = self.build_client()?;
        self.rerank_inner(&client, data)
            .await
            .context("Failed to call rerank api")
    }

    async fn chat_completions_inner(
        &self,
        client: &ReqwestClient,
        data: ChatCompletionsData,
    ) -> Result<ChatCompletionsOutput>;

    async fn chat_completions_streaming_inner(
        &self,
        client: &ReqwestClient,
        handler: &mut SseHandler,
        data: ChatCompletionsData,
    ) -> Result<()>;

    async fn embeddings_inner(
        &self,
        _client: &ReqwestClient,
        _data: &EmbeddingsData,
    ) -> Result<EmbeddingsOutput> {
        bail!("The client doesn't support embeddings api")
    }

    async fn rerank_inner(
        &self,
        _client: &ReqwestClient,
        _data: &RerankData,
    ) -> Result<RerankOutput> {
        bail!("The client doesn't support rerank api")
    }

    fn request_builder(
        &self,
        client: &reqwest::Client,
        mut request_data: RequestData,
    ) -> RequestBuilder {
        self.patch_request_data(&mut request_data);
        request_data.into_builder(client)
    }

    fn patch_request_data(&self, request_data: &mut RequestData) {
        let model_type = self.model().model_type();
        if let Some(patch) = self.model().patch() {
            request_data.apply_patch(patch.clone());
        }

        let patch_map = std::env::var(get_env_name(&format!(
            "patch_{}_{}",
            self.model().client_name(),
            model_type.api_name(),
        )))
        .ok()
        .and_then(|v| serde_json::from_str(&v).ok())
        .or_else(|| {
            self.patch_config()
                .and_then(|v| model_type.extract_patch(v))
                .cloned()
        });
        let patch_map = match patch_map {
            Some(v) => v,
            _ => return,
        };
        for (key, patch) in patch_map {
            let key = ESCAPE_SLASH_RE.replace_all(&key, r"\/");
            if let Ok(regex) = Regex::new(&format!("^({key})$")) {
                if let Ok(true) = regex.is_match(self.model().name()) {
                    request_data.apply_patch(patch);
                    return;
                }
            }
        }
    }
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self::OpenAIConfig(OpenAIConfig::default())
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ExtraConfig {
    pub proxy: Option<String>,
    pub connect_timeout: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RequestPatch {
    pub chat_completions: Option<ApiPatch>,
    pub embeddings: Option<ApiPatch>,
    pub rerank: Option<ApiPatch>,
}

pub type ApiPatch = IndexMap<String, Value>;

pub struct RequestData {
    pub url: String,
    pub headers: IndexMap<String, String>,
    pub body: Value,
}

impl RequestData {
    pub fn new<T>(url: T, body: Value) -> Self
    where
        T: std::fmt::Display,
    {
        Self {
            url: url.to_string(),
            headers: Default::default(),
            body,
        }
    }

    pub fn bearer_auth<T>(&mut self, auth: T)
    where
        T: std::fmt::Display,
    {
        self.headers
            .insert("authorization".into(), format!("Bearer {auth}"));
    }

    pub fn header<K, V>(&mut self, key: K, value: V)
    where
        K: std::fmt::Display,
        V: std::fmt::Display,
    {
        self.headers.insert(key.to_string(), value.to_string());
    }

    pub fn into_builder(self, client: &ReqwestClient) -> RequestBuilder {
        let RequestData { url, headers, body } = self;
        debug!("Request {url} {body}");

        let mut builder = client.post(url);
        for (key, value) in headers {
            builder = builder.header(key, value);
        }
        builder = builder.json(&body);
        builder
    }

    pub fn apply_patch(&mut self, patch: Value) {
        if let Some(patch_url) = patch["url"].as_str() {
            self.url = patch_url.into();
        }
        if let Some(patch_body) = patch.get("body") {
            json_patch::merge(&mut self.body, patch_body)
        }
        if let Some(patch_headers) = patch["headers"].as_object() {
            for (key, value) in patch_headers {
                if let Some(value) = value.as_str() {
                    self.header(key, value)
                } else if value.is_null() {
                    self.headers.swap_remove(key);
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct ChatCompletionsData {
    pub messages: Vec<Message>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub functions: Option<Vec<FunctionDeclaration>>,
    pub stream: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ChatCompletionsOutput {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub id: Option<String>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

impl ChatCompletionsOutput {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            ..Default::default()
        }
    }
}

#[derive(Debug)]
pub struct EmbeddingsData {
    pub texts: Vec<String>,
    pub query: bool,
}

impl EmbeddingsData {
    pub fn new(texts: Vec<String>, query: bool) -> Self {
        Self { texts, query }
    }
}

pub type EmbeddingsOutput = Vec<Vec<f32>>;

#[derive(Debug)]
pub struct RerankData {
    pub query: String,
    pub documents: Vec<String>,
    pub top_n: usize,
}

impl RerankData {
    pub fn new(query: String, documents: Vec<String>, top_n: usize) -> Self {
        Self {
            query,
            documents,
            top_n,
        }
    }
}

pub type RerankOutput = Vec<RerankResult>;

#[derive(Debug, Deserialize)]
pub struct RerankResult {
    pub index: usize,
    pub relevance_score: f64,
}

pub type PromptAction<'a> = (&'a str, &'a str, Option<&'a str>);

pub async fn create_config(
    prompts: &[PromptAction<'static>],
    client: &str,
) -> Result<(String, Value)> {
    let mut config = json!({
        "type": client,
    });
    for (key, desc, help_message) in prompts {
        let env_name = format!("{client}_{key}").to_ascii_uppercase();
        let required = std::env::var(&env_name).is_err();
        let value = prompt_input_string(desc, required, *help_message)?;
        if !value.is_empty() {
            config[key] = value.into();
        }
    }
    let model = set_client_models_config(&mut config, client).await?;
    let clients = json!(vec![config]);
    Ok((model, clients))
}

pub async fn create_openai_compatible_client_config(
    client: &str,
) -> Result<Option<(String, Value)>> {
    let api_base = super::OPENAI_COMPATIBLE_PROVIDERS
        .into_iter()
        .find(|(name, _)| client == *name)
        .map(|(_, api_base)| api_base)
        .unwrap_or("http(s)://{API_ADDR}/v1");

    let name = if client == OpenAICompatibleClient::NAME {
        let value = prompt_input_string(tr("Provider Name", "服务商名称"), true, None)?;
        value.replace(' ', "-")
    } else {
        client.to_string()
    };

    let mut config = json!({
        "type": OpenAICompatibleClient::NAME,
        "name": &name,
    });

    let api_base = if api_base.contains('{') {
        prompt_input_string(
            tr("API Base", "API 地址"),
            true,
            Some(&format!("e.g. {api_base}")),
        )?
    } else {
        api_base.to_string()
    };
    config["api_base"] = api_base.into();

    let api_key = prompt_input_string(tr("API Key", "API 密钥"), false, None)?;
    if !api_key.is_empty() {
        config["api_key"] = api_key.into();
    }

    let model = set_client_models_config(&mut config, &name).await?;
    let clients = json!(vec![config]);
    Ok(Some((model, clients)))
}

pub async fn call_chat_completions(
    input: &Input,
    print: bool,
    extract_code: bool,
    client: &dyn Client,
    abort_signal: AbortSignal,
) -> Result<(String, Vec<ToolResult>)> {
    let ret = abortable_run_with_spinner(
        client.chat_completions(input.clone()),
        tr("Generating", "正在生成"),
        abort_signal,
    )
    .await;

    match ret {
        Ok(ret) => {
            let ChatCompletionsOutput {
                mut text,
                tool_calls,
                ..
            } = ret;
            if !text.is_empty() {
                if extract_code {
                    text = extract_code_block(&strip_think_tag(&text)).to_string();
                }
                if print {
                    client.global_config().read().print_markdown(&text)?;
                }
            }
            Ok((text, eval_tool_calls(client.global_config(), tool_calls)?))
        }
        Err(err) => Err(err),
    }
}

pub async fn call_chat_completions_streaming(
    input: &Input,
    client: &dyn Client,
    abort_signal: AbortSignal,
) -> Result<(String, Vec<ToolResult>)> {
    let (tx, rx) = unbounded_channel();
    let mut handler = SseHandler::new(tx, abort_signal.clone());

    let (send_ret, render_ret) = tokio::join!(
        client.chat_completions_streaming(input, &mut handler),
        render_stream(rx, client.global_config(), abort_signal.clone()),
    );

    if handler.abort().aborted() {
        bail!("Aborted.");
    }

    render_ret?;

    let (text, tool_calls) = handler.take();
    match send_ret {
        Ok(_) => {
            if !text.is_empty() && !text.ends_with('\n') {
                println!();
            }
            Ok((text, eval_tool_calls(client.global_config(), tool_calls)?))
        }
        Err(err) => {
            if !text.is_empty() {
                println!();
            }
            Err(err)
        }
    }
}

pub fn noop_prepare_embeddings<T>(_client: &T, _data: &EmbeddingsData) -> Result<RequestData> {
    bail!("The client doesn't support embeddings api")
}

pub async fn noop_embeddings(_builder: RequestBuilder, _model: &Model) -> Result<EmbeddingsOutput> {
    bail!("The client doesn't support embeddings api")
}

pub fn noop_prepare_rerank<T>(_client: &T, _data: &RerankData) -> Result<RequestData> {
    bail!("The client doesn't support rerank api")
}

pub async fn noop_rerank(_builder: RequestBuilder, _model: &Model) -> Result<RerankOutput> {
    bail!("The client doesn't support rerank api")
}

pub fn catch_error(data: &Value, status: u16) -> Result<()> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    debug!("Invalid response, status: {status}, data: {data}");
    if let Some(error) = data["error"].as_object() {
        if let (Some(typ), Some(message)) = (
            json_str_from_map(error, "type"),
            json_str_from_map(error, "message"),
        ) {
            bail!("{message} (type: {typ})");
        } else if let (Some(typ), Some(message)) = (
            json_str_from_map(error, "code"),
            json_str_from_map(error, "message"),
        ) {
            bail!("{message} (code: {typ})");
        }
    } else if let Some(error) = data["errors"][0].as_object() {
        if let (Some(code), Some(message)) = (
            error.get("code").and_then(|v| v.as_u64()),
            json_str_from_map(error, "message"),
        ) {
            bail!("{message} (status: {code})")
        }
    } else if let Some(error) = data[0]["error"].as_object() {
        if let (Some(status), Some(message)) = (
            json_str_from_map(error, "status"),
            json_str_from_map(error, "message"),
        ) {
            bail!("{message} (status: {status})")
        }
    } else if let (Some(detail), Some(status)) = (data["detail"].as_str(), data["status"].as_i64())
    {
        bail!("{detail} (status: {status})");
    } else if let Some(error) = data["error"].as_str() {
        bail!("{error}");
    } else if let Some(message) = data["message"].as_str() {
        bail!("{message}");
    }
    bail!("Invalid response data: {data} (status: {status})");
}

pub fn json_str_from_map<'a>(
    map: &'a serde_json::Map<String, Value>,
    field_name: &str,
) -> Option<&'a str> {
    map.get(field_name).and_then(|v| v.as_str())
}

pub fn infer_model_data(name: &str) -> ModelData {
    let lower = name.to_lowercase();
    let mut data = ModelData::new(name);
    if lower.contains("rank") {
        data.model_type = "reranker".into();
    } else if let Ok(true) = EMBEDDING_MODEL_RE.is_match(&lower) {
        data.model_type = "embedding".into();
        data.default_chunk_size = Some(1000);
        data.max_batch_size = Some(100);
    } else if lower.contains("vision") {
        data.supports_vision = true;
    }
    data
}

pub fn client_config_info(client_config: &ClientConfig) -> Option<(String, bool, Vec<String>)> {
    let is_builtin_provider = |name: &str| {
        ALL_PROVIDER_MODELS
            .iter()
            .any(|v| v.provider == name || name.starts_with(&v.provider))
    };

    match client_config {
        ClientConfig::OpenAICompatibleConfig(c) => {
            let name = OpenAICompatibleClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            let is_default_target = !c.models.is_empty() || !is_builtin_provider(&name);
            Some((name, is_default_target, existing))
        }
        ClientConfig::OpenAIConfig(c) => {
            let name = OpenAIClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            let is_default_target = !c.models.is_empty() || c.api_base.is_some();
            Some((name, is_default_target, existing))
        }
        ClientConfig::GeminiConfig(c) => {
            let name = GeminiClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            let is_default_target = !c.models.is_empty() || c.api_base.is_some();
            Some((name, is_default_target, existing))
        }
        ClientConfig::ClaudeConfig(c) => {
            let name = ClaudeClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            let is_default_target = !c.models.is_empty() || c.api_base.is_some();
            Some((name, is_default_target, existing))
        }
        ClientConfig::CohereConfig(c) => {
            let name = CohereClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            let is_default_target = !c.models.is_empty() || c.api_base.is_some();
            Some((name, is_default_target, existing))
        }
        ClientConfig::AzureOpenAIConfig(c) => {
            let name = AzureOpenAIClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            Some((name, false, existing))
        }
        ClientConfig::VertexAIConfig(c) => {
            let name = VertexAIClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            Some((name, false, existing))
        }
        ClientConfig::BedrockConfig(c) => {
            let name = BedrockClient::name(c).to_string();
            let existing: Vec<String> = c.models.iter().map(|m| m.name.clone()).collect();
            Some((name, false, existing))
        }
        ClientConfig::Unknown => None,
    }
}

fn resolve_client_env(client_name: &str, field: &str) -> Option<String> {
    let env_name = format!("{client_name}_{field}").to_ascii_uppercase();
    std::env::var(&env_name)
        .ok()
        .or_else(|| {
            let normalized = format!(
                "{}_{}",
                normalize_env_name(client_name),
                field.to_ascii_uppercase()
            );
            std::env::var(&normalized).ok()
        })
        .filter(|v| !v.is_empty())
}

pub async fn fetch_models_for_client(
    config: &Config,
    client_config: &ClientConfig,
) -> Result<Vec<String>> {
    match client_config {
        ClientConfig::OpenAICompatibleConfig(c) => {
            let name = OpenAICompatibleClient::name(c);
            let api_base = resolve_client_env(name, "api_base")
                .or_else(|| c.api_base.clone())
                .or_else(|| {
                    OPENAI_COMPATIBLE_PROVIDERS
                        .into_iter()
                        .find_map(|(p, base)| {
                            if p == name {
                                Some(base.to_string())
                            } else {
                                None
                            }
                        })
                })
                .ok_or_else(|| anyhow::anyhow!("Missing 'api_base' for client '{name}'"))?;
            let api_key = resolve_client_env(name, "api_key").or_else(|| c.api_key.clone());
            let http_client = build_http_client(
                c.extra.as_ref().and_then(|v| v.proxy.as_deref()),
                c.extra.as_ref().and_then(|v| v.connect_timeout),
                config.user_agent.as_deref(),
            )?;
            fetch_models_with_client(&http_client, &api_base, api_key.as_deref(), None).await
        }
        ClientConfig::OpenAIConfig(c) => {
            let name = OpenAIClient::name(c);
            let api_base = resolve_client_env(name, "api_base")
                .or_else(|| c.api_base.clone())
                .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
            let api_key = resolve_client_env(name, "api_key").or_else(|| c.api_key.clone());
            let http_client = build_http_client(
                c.extra.as_ref().and_then(|v| v.proxy.as_deref()),
                c.extra.as_ref().and_then(|v| v.connect_timeout),
                config.user_agent.as_deref(),
            )?;
            let mut extra_headers = Vec::new();
            if let Some(org_id) = c.organization_id.as_deref() {
                extra_headers.push(("OpenAI-Organization", org_id));
            }
            fetch_models_with_client(
                &http_client,
                &api_base,
                api_key.as_deref(),
                if extra_headers.is_empty() {
                    None
                } else {
                    Some(&extra_headers)
                },
            )
            .await
        }
        ClientConfig::GeminiConfig(c) => {
            let name = GeminiClient::name(c);
            let api_base = resolve_client_env(name, "api_base")
                .or_else(|| c.api_base.clone())
                .unwrap_or_else(|| "https://generativelanguage.googleapis.com/v1beta".to_string());
            let api_key = resolve_client_env(name, "api_key")
                .or_else(|| c.api_key.clone())
                .ok_or_else(|| anyhow::anyhow!("Missing 'api_key' for client '{name}'"))?;
            let http_client = build_http_client(
                c.extra.as_ref().and_then(|v| v.proxy.as_deref()),
                c.extra.as_ref().and_then(|v| v.connect_timeout),
                config.user_agent.as_deref(),
            )?;
            let url = format!("{}/models", api_base.trim_end_matches('/'));
            let res = http_client
                .get(&url)
                .header("x-goog-api-key", api_key)
                .send()
                .await?;
            let status = res.status();
            if !status.is_success() {
                let err_text = res.text().await.unwrap_or_default();
                bail!("HTTP {status} from '{url}': {err_text}");
            }
            let res_body: Value = res.json().await?;
            let mut result: Vec<String> = res_body
                .get("models")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            v.get("name")
                                .and_then(|v| v.as_str())
                                .map(|s| s.strip_prefix("models/").unwrap_or(s).to_string())
                        })
                        .collect()
                })
                .unwrap_or_default();
            result.sort_unstable();
            result.dedup();
            if result.is_empty() {
                bail!("No valid models returned from '{url}'");
            }
            Ok(result)
        }
        ClientConfig::ClaudeConfig(c) => {
            let name = ClaudeClient::name(c);
            let api_base = resolve_client_env(name, "api_base")
                .or_else(|| c.api_base.clone())
                .unwrap_or_else(|| "https://api.anthropic.com/v1".to_string());
            let api_key = resolve_client_env(name, "api_key")
                .or_else(|| c.api_key.clone())
                .ok_or_else(|| anyhow::anyhow!("Missing 'api_key' for client '{name}'"))?;
            let http_client = build_http_client(
                c.extra.as_ref().and_then(|v| v.proxy.as_deref()),
                c.extra.as_ref().and_then(|v| v.connect_timeout),
                config.user_agent.as_deref(),
            )?;
            let url = format!("{}/models", api_base.trim_end_matches('/'));
            let res = http_client
                .get(&url)
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await?;
            let status = res.status();
            if !status.is_success() {
                let err_text = res.text().await.unwrap_or_default();
                bail!("HTTP {status} from '{url}': {err_text}");
            }
            let res_body: Value = res.json().await?;
            let mut result: Vec<String> = res_body
                .get("data")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            result.sort_unstable();
            result.dedup();
            if result.is_empty() {
                bail!("No valid models returned from '{url}'");
            }
            Ok(result)
        }
        ClientConfig::CohereConfig(c) => {
            let name = CohereClient::name(c);
            let api_base = resolve_client_env(name, "api_base")
                .or_else(|| c.api_base.clone())
                .unwrap_or_else(|| "https://api.cohere.ai/v2".to_string());
            let api_key = resolve_client_env(name, "api_key").or_else(|| c.api_key.clone());
            let http_client = build_http_client(
                c.extra.as_ref().and_then(|v| v.proxy.as_deref()),
                c.extra.as_ref().and_then(|v| v.connect_timeout),
                config.user_agent.as_deref(),
            )?;
            fetch_models_with_client(&http_client, &api_base, api_key.as_deref(), None).await
        }
        ClientConfig::AzureOpenAIConfig(c) => {
            bail!(
                "{} '{}'",
                tr(
                    "Automatic model discovery is not supported for azure-openai client",
                    "azure-openai 客户端不支持自动拉取模型列表："
                ),
                AzureOpenAIClient::name(c)
            )
        }
        ClientConfig::VertexAIConfig(c) => {
            bail!(
                "{} '{}'",
                tr(
                    "Automatic model discovery is not supported for vertexai client",
                    "vertexai 客户端不支持自动拉取模型列表："
                ),
                VertexAIClient::name(c)
            )
        }
        ClientConfig::BedrockConfig(c) => {
            bail!(
                "{} '{}'",
                tr(
                    "Automatic model discovery is not supported for bedrock client",
                    "bedrock 客户端不支持自动拉取模型列表："
                ),
                BedrockClient::name(c)
            )
        }
        ClientConfig::Unknown => {
            bail!("{}", tr("Unknown client configuration", "未知的客户端配置"))
        }
    }
}

async fn set_client_models_config(client_config: &mut Value, client: &str) -> Result<String> {
    if let Some(provider) = ALL_PROVIDER_MODELS.iter().find(|v| v.provider == client) {
        let models: Vec<String> = provider
            .models
            .iter()
            .filter(|v| v.model_type == "chat")
            .map(|v| v.name.clone())
            .collect();
        let model_name = select_model(models)?;
        return Ok(format!("{client}:{model_name}"));
    }
    let mut model_names = vec![];
    if let (Some(true), Some(api_base), api_key) = (
        client_config["type"]
            .as_str()
            .map(|v| v == OpenAICompatibleClient::NAME),
        client_config["api_base"].as_str(),
        client_config["api_key"]
            .as_str()
            .map(|v| v.to_string())
            .or_else(|| {
                let env_name = format!("{client}_api_key").to_ascii_uppercase();
                std::env::var(&env_name).ok()
            }),
    ) {
        match abortable_run_with_spinner(
            fetch_models(api_base, api_key.as_deref()),
            tr("Fetching models", "正在获取模型列表"),
            create_abort_signal(),
        )
        .await
        {
            Ok(fetched_models) => {
                model_names = MultiSelect::new(
                    tr("LLMs to include (required):", "选择要包含的模型（必选）："),
                    fetched_models,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr("At least one item must be selected", "至少需要选择一项").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
            }
            Err(err) => {
                eprintln!("✗ {}: {err}", tr("Fetch models failed", "获取模型列表失败"));
            }
        }
    }
    if model_names.is_empty() {
        model_names = prompt_input_string(
            tr("LLMs to add", "要添加的模型"),
            true,
            Some(tr(
                "Separated by commas, e.g. llama3.3,qwen2.5",
                "多个模型用逗号分隔，例如 llama3.3,qwen2.5",
            )),
        )?
        .split(',')
        .filter_map(|v| {
            let v = v.trim();
            if v.is_empty() {
                None
            } else {
                Some(v.to_string())
            }
        })
        .collect::<Vec<_>>();
    }
    if model_names.is_empty() {
        bail!("{}", tr("No models", "没有模型"));
    }
    let models: Vec<Value> = model_names
        .iter()
        .map(|v| {
            let mut val =
                serde_json::to_value(infer_model_data(v)).unwrap_or_else(|_| json!({ "name": v }));
            if val.get("type").and_then(|t| t.as_str()) == Some("chat") {
                if let Some(obj) = val.as_object_mut() {
                    obj.remove("type");
                }
            }
            val
        })
        .collect();
    client_config["models"] = models.into();
    let model_name = select_model(model_names)?;
    Ok(format!("{client}:{model_name}"))
}

fn select_model(model_names: Vec<String>) -> Result<String> {
    if model_names.is_empty() {
        bail!("{}", tr("No models", "没有模型"));
    }
    let model = if model_names.len() == 1 {
        model_names[0].clone()
    } else {
        Select::new(
            tr("Default Model (required):", "默认模型（必选）："),
            model_names,
        )
        .prompt()?
    };
    Ok(model)
}

fn prompt_input_string(
    desc: &str,
    required: bool,
    help_message: Option<&str>,
) -> anyhow::Result<String> {
    let desc = if required {
        format!("{desc} {}:", tr("(required)", "（必填）"))
    } else {
        format!("{desc} {}:", tr("(optional)", "（可选）"))
    };
    let mut text = Text::new(&desc);
    if required {
        text = text.with_validator(required!(tr("This field is required", "此项为必填")))
    }
    if let Some(help_message) = help_message {
        text = text.with_help_message(help_message);
    }
    let text = text.prompt()?;
    Ok(text)
}
