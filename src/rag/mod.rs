use self::splitter::*;

use crate::client::*;
use crate::config::*;
use crate::i18n::{localized_confirm, localized_select, msg_must_be_int, msg_required, tr};
use crate::utils::*;

mod serde_vectors;
mod splitter;

use anyhow::{anyhow, bail, Context, Result};
use bm25::{Language, SearchEngine, SearchEngineBuilder};
use futures_util::stream::{self, StreamExt};
use hnsw_rs::prelude::*;
use indexmap::{IndexMap, IndexSet};
use inquire::{required, validator::Validation, Text};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap, env, fmt::Debug, fs, hash::Hash, path::Path, sync::Arc, time::Duration,
};
use tokio::time::sleep;

/// Abstraction for RAG retrieval strategies (vector, BM25, hybrid, external).
#[allow(dead_code)]
#[async_trait::async_trait]
pub trait Retriever: Send + Sync {
    async fn retrieve(
        &self,
        query: &str,
        top_k: usize,
        min_score: f32,
    ) -> Result<Vec<(DocumentId, f32)>>;
}

/// Abstraction for RAG index persistence (YAML or compact bincode).
pub trait RagStore: Send + Sync {
    fn load(&self, path: &Path) -> Result<RagData>;
    fn save(&self, path: &Path, data: &RagData) -> Result<()>;
}

struct FileRagStore;

impl RagStore for FileRagStore {
    fn load(&self, path: &Path) -> Result<RagData> {
        if path.extension().and_then(|v| v.to_str()) == Some("bin") {
            let bytes = fs::read(path)
                .with_context(|| format!("Failed to read rag binary at '{}'", path.display()))?;
            let (data, _) = bincode::serde::decode_from_slice(&bytes, bincode::config::standard())
                .with_context(|| format!("Failed to decode rag binary at '{}'", path.display()))?;
            return Ok(data);
        }
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to load rag at '{}'", path.display()))?;
        let data: RagData = serde_yaml::from_str(&content)
            .with_context(|| format!("Failed to parse rag at '{}'", path.display()))?;
        Ok(data)
    }

    fn save(&self, path: &Path, data: &RagData) -> Result<()> {
        if path.extension().and_then(|v| v.to_str()) == Some("bin") {
            let bytes = bincode::serde::encode_to_vec(data, bincode::config::standard())
                .with_context(|| format!("Failed to encode rag binary at '{}'", path.display()))?;
            return write_file_atomic(path, &bytes, false);
        }
        let content = serde_yaml::to_string(data)
            .with_context(|| format!("Failed to serialize rag at '{}'", path.display()))?;
        write_file_atomic(path, content.as_bytes(), false)
    }
}

struct RagIndex {
    hnsw: Hnsw<'static, f32, DistCosine>,
    hnsw_ids: Vec<DocumentId>,
    bm25: SearchEngine<DocumentId>,
}

impl RagIndex {
    fn build(data: &RagData) -> Self {
        let (hnsw, hnsw_ids) = data.build_hnsw();
        let bm25 = data.build_bm25();
        Self {
            hnsw,
            hnsw_ids,
            bm25,
        }
    }
}

pub struct Rag {
    config: GlobalConfig,
    name: String,
    path: String,
    embedding_model: Model,
    index: Arc<RagIndex>,
    data: RagData,
    last_sources: RwLock<Option<String>>,
}

impl Debug for Rag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rag")
            .field("name", &self.name)
            .field("path", &self.path)
            .field("embedding_model", &self.embedding_model)
            .field("data", &self.data)
            .finish()
    }
}

impl Clone for Rag {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            name: self.name.clone(),
            path: self.path.clone(),
            embedding_model: self.embedding_model.clone(),
            index: Arc::clone(&self.index),
            data: self.data.clone(),
            last_sources: RwLock::new(self.last_sources.read().clone()),
        }
    }
}

impl Rag {
    pub async fn init(
        config: &GlobalConfig,
        name: &str,
        save_path: &Path,
        doc_paths: &[String],
        abort_signal: AbortSignal,
    ) -> Result<Self> {
        Self::init_with_options(
            config,
            name,
            save_path,
            doc_paths,
            *IS_STDOUT_TERMINAL,
            abort_signal,
        )
        .await
    }

    pub async fn init_with_options(
        config: &GlobalConfig,
        name: &str,
        save_path: &Path,
        doc_paths: &[String],
        interactive: bool,
        abort_signal: AbortSignal,
    ) -> Result<Self> {
        if !interactive && doc_paths.is_empty() {
            bail!(
                "{}",
                tr(
                    "Failed to init RAG in non-interactive mode without documents. Pass `--file <PATH>`.",
                    "非交互模式下初始化 RAG 需要指定文档路径，请传入 `--file <路径>`。"
                )
            );
        }
        println!(
            "{}",
            tr("⚙ Initializing RAG...", "⚙ 正在初始化 RAG 知识库...")
        );
        let (embedding_model, reranker_model, chunk_size, chunk_overlap) =
            Self::create_config_with_options(config, interactive)?;
        let top_k = config.read().rag_top_k;
        let data = RagData::new(
            embedding_model.id(),
            chunk_size,
            chunk_overlap,
            reranker_model,
            top_k,
            embedding_model.max_batch_size(),
        );
        let mut rag = Self::create(config, name, save_path, data)?;
        let mut paths = doc_paths.to_vec();
        if paths.is_empty() {
            paths = add_documents()?;
        };
        let loaders = config.read().document_loaders.clone();
        let (spinner, spinner_rx) = Spinner::create("");
        abortable_run_with_spinner_rx(
            rag.sync_documents(&paths, true, loaders, Some(spinner)),
            spinner_rx,
            abort_signal,
        )
        .await?;
        if rag.save()? {
            println!(
                "✓ {} '{}'.",
                tr("Saved RAG to", "已保存 RAG 知识库到"),
                save_path.display()
            );
        }
        Ok(rag)
    }

    pub fn load(config: &GlobalConfig, name: &str, path: &Path) -> Result<Self> {
        let store = FileRagStore;
        let data = store
            .load(path)
            .with_context(|| format!("Failed to load rag '{name}' at '{}'", path.display()))?;
        Self::create(config, name, path, data)
    }

    pub fn create(config: &GlobalConfig, name: &str, path: &Path, data: RagData) -> Result<Self> {
        let index = Arc::new(RagIndex::build(&data));
        let embedding_model =
            Model::retrieve_model(&config.read(), &data.embedding_model, ModelType::Embedding)?;
        let rag = Rag {
            config: config.clone(),
            name: name.to_string(),
            path: path.display().to_string(),
            data,
            embedding_model,
            index,
            last_sources: RwLock::new(None),
        };
        Ok(rag)
    }

    pub fn document_paths(&self) -> &[String] {
        &self.data.document_paths
    }

    pub async fn refresh_document_paths(
        &mut self,
        document_paths: &[String],
        refresh: bool,
        config: &GlobalConfig,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        let loaders = config.read().document_loaders.clone();
        let (spinner, spinner_rx) = Spinner::create("");
        abortable_run_with_spinner_rx(
            self.sync_documents(document_paths, refresh, loaders, Some(spinner)),
            spinner_rx,
            abort_signal,
        )
        .await?;
        if self.save()? {
            println!(
                "✓ {} '{}'.",
                tr("Saved RAG to", "已保存 RAG 知识库到"),
                self.path
            );
        }
        Ok(())
    }

    pub fn create_config_with_options(
        config: &GlobalConfig,
        interactive: bool,
    ) -> Result<(Model, Option<String>, usize, usize)> {
        let (embedding_model_id, reranker_model_id, chunk_size, chunk_overlap) = {
            let config = config.read();
            (
                config.rag_embedding_model.clone(),
                config.rag_reranker_model.clone(),
                config.rag_chunk_size,
                config.rag_chunk_overlap,
            )
        };
        let embedding_model_id = match embedding_model_id {
            Some(value) => {
                println!("{}: {value}", tr("Select embedding model", "使用嵌入模型"));
                value
            }
            None => {
                let models = list_models(&config.read(), ModelType::Embedding);
                if models.is_empty() {
                    bail!(
                        "{}",
                        tr(
                            "No available embedding model. Run `aichat-lg --update-models` or declare a model with `type: embedding` in config.yaml.",
                            "没有可用的嵌入 (Embedding) 模型。请运行 `aichat-lg --update-models` 或在 config.yaml 中为模型声明 `type: embedding`。"
                        )
                    );
                }
                if !interactive {
                    models[0].id()
                } else {
                    select_embedding_model(&models)?
                }
            }
        };
        let embedding_model =
            Model::retrieve_model(&config.read(), &embedding_model_id, ModelType::Embedding)
                .with_context(|| {
                    tr(
                        "Embedding model must be declared with `type: embedding` in config.yaml or models.yaml. Run `aichat-lg --update-models` to sync.",
                        "嵌入模型必须在 config.yaml 或 models.yaml 中声明 `type: embedding`，可运行 `aichat-lg --update-models` 同步模型。"
                    )
                })?;

        let reranker_model = match reranker_model_id {
            Some(value) => {
                println!("{}: {value}", tr("Use reranker model", "使用重排模型"));
                Some(value)
            }
            None if interactive => {
                let rerankers = list_models(&config.read(), ModelType::Reranker);
                if rerankers.is_empty() {
                    println!(
                        "{}",
                        dimmed_text(tr(
                            "Tip: No reranker model declared; using Vector + BM25 RRF hybrid fusion (add a `type: reranker` model or set `rag_reranker_model` anytime).",
                            "提示：当前未配置重排 (Reranker) 模型，将使用「向量 + BM25 RRF 混合检索」（后续可通过 `--update-model` 声明 reranker 或 `.set rag_reranker_model` 启用）。"
                        ))
                    );
                    None
                } else {
                    select_reranker_model(&rerankers)?
                }
            }
            None => None,
        };

        let chunk_size = match chunk_size {
            Some(value) => {
                println!("{}: {value}", tr("Set chunk size", "分块大小"));
                value
            }
            None => {
                if interactive {
                    set_chunk_size(&embedding_model)?
                } else {
                    embedding_model.default_chunk_size()
                }
            }
        };
        let chunk_overlap = match chunk_overlap {
            Some(value) => {
                println!("{}: {value}", tr("Set chunk overlap", "分块重叠"));
                value
            }
            None => {
                let value = chunk_size / 20;
                if interactive {
                    set_chunk_overlap(value)?
                } else {
                    value
                }
            }
        };

        Ok((embedding_model, reranker_model, chunk_size, chunk_overlap))
    }

    pub fn summary_line(&self) -> String {
        let file_count = self.data.files.len();
        let chunk_count: usize = self.data.files.values().map(|f| f.documents.len()).sum();
        let rerank_info = match &self.data.reranker_model {
            Some(m) => format!("{}={m}", tr("reranker", "重排模型")),
            None => tr("hybrid=Vector+BM25(RRF)", "检索=向量+BM25(RRF融合)").to_string(),
        };
        format!(
            "{} '{}' ({} {}, {} {}, {}={}, {rerank_info}, top_k={})",
            tr("RAG active:", "已进入 RAG 知识库："),
            self.name,
            file_count,
            tr("file(s)", "个文档"),
            chunk_count,
            tr("chunk(s)", "个分块"),
            tr("embed", "嵌入"),
            self.embedding_model.id(),
            self.data.top_k,
        )
    }

    pub fn get_config(&self) -> (Option<String>, usize) {
        (self.data.reranker_model.clone(), self.data.top_k)
    }

    pub fn get_last_sources(&self) -> Option<String> {
        self.last_sources.read().clone()
    }

    pub fn set_last_sources(&self, ids: &[DocumentId]) {
        let mut sources: IndexMap<String, Vec<String>> = IndexMap::new();
        for id in ids {
            let (file_index, _) = id.split();
            if let Some(file) = self.data.files.get(&file_index) {
                sources
                    .entry(file.path.clone())
                    .or_default()
                    .push(format!("{id:?}"));
            }
        }
        let sources = if sources.is_empty() {
            None
        } else {
            Some(
                sources
                    .into_iter()
                    .map(|(path, ids)| format!("{path} ({})", ids.join(",")))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        };
        *self.last_sources.write() = sources;
    }

    pub fn set_reranker_model(
        &mut self,
        reranker_model: Option<String>,
        persist: bool,
    ) -> Result<()> {
        self.data.reranker_model = reranker_model;
        if persist {
            self.save()?;
        }
        Ok(())
    }

    pub fn set_top_k(&mut self, top_k: usize, persist: bool) -> Result<()> {
        self.data.top_k = top_k;
        if persist {
            self.save()?;
        }
        Ok(())
    }

    pub fn save(&self) -> Result<bool> {
        if self.is_temp() {
            return Ok(false);
        }
        let path = Path::new(&self.path);
        let store = FileRagStore;
        store.save(path, &self.data).with_context(|| {
            format!("Failed to save rag '{}' to '{}'", self.name, path.display())
        })?;
        Ok(true)
    }

    pub fn export(&self) -> Result<String> {
        let files: Vec<_> = self
            .data
            .files
            .iter()
            .map(|(_, v)| {
                json!({
                    "path": v.path,
                    "num_chunks": v.documents.len(),
                })
            })
            .collect();
        let data = json!({
            "path": self.path,
            "embedding_model": self.embedding_model.id(),
            "chunk_size": self.data.chunk_size,
            "chunk_overlap": self.data.chunk_overlap,
            "reranker_model": self.data.reranker_model,
            "top_k": self.data.top_k,
            "batch_size": self.data.batch_size,
            "document_paths": self.data.document_paths,
            "files": files,
        });
        let output = serde_yaml::to_string(&data)
            .with_context(|| format!("Unable to show info about rag '{}'", self.name))?;
        Ok(output)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_temp(&self) -> bool {
        self.name == TEMP_RAG_NAME
    }

    pub async fn search(
        &self,
        text: &str,
        top_k: usize,
        rerank_model: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<(String, Vec<DocumentId>)> {
        let min_score = self.config.read().rag_min_score;
        let ret = abortable_run_with_spinner(
            self.hybrid_search(text, top_k, min_score, rerank_model),
            tr("Searching", "正在检索"),
            abort_signal,
        )
        .await;
        let (ids, documents): (Vec<_>, Vec<_>) = ret?.into_iter().unzip();
        let embeddings = documents.join("\n\n");
        Ok((embeddings, ids))
    }

    pub async fn sync_documents(
        &mut self,
        paths: &[String],
        refresh: bool,
        loaders: HashMap<String, String>,
        spinner: Option<Spinner>,
    ) -> Result<()> {
        if let Some(spinner) = &spinner {
            let _ = spinner.set_message(String::new());
        }
        let (document_paths, mut recursive_urls, mut urls, mut protocol_paths, mut local_paths) =
            resolve_paths(&loaders, paths).await?;
        let mut to_deleted: IndexMap<String, Vec<FileId>> = Default::default();
        if refresh {
            for (file_id, file) in &self.data.files {
                to_deleted
                    .entry(file.hash.clone())
                    .or_default()
                    .push(*file_id);
            }
        } else {
            let recursive_urls_cloned = recursive_urls.clone();
            let match_recursive_url = |v: &str| {
                recursive_urls_cloned
                    .iter()
                    .any(|start_url| v.starts_with(start_url))
            };
            recursive_urls = recursive_urls
                .into_iter()
                .filter(|v| !self.data.document_paths.contains(&format!("{v}**")))
                .collect();
            let protocol_paths_cloned = protocol_paths.clone();
            let match_protocol_path =
                |v: &str| protocol_paths_cloned.iter().any(|root| v.starts_with(root));
            protocol_paths = protocol_paths
                .into_iter()
                .filter(|v| !self.data.document_paths.contains(v))
                .collect();
            for (file_id, file) in &self.data.files {
                if is_url(&file.path) {
                    if !urls.swap_remove(&file.path) && !match_recursive_url(&file.path) {
                        to_deleted
                            .entry(file.hash.clone())
                            .or_default()
                            .push(*file_id);
                    }
                } else if is_loader_protocol(&loaders, &file.path) {
                    if !match_protocol_path(&file.path) {
                        to_deleted
                            .entry(file.hash.clone())
                            .or_default()
                            .push(*file_id);
                    }
                } else if !local_paths.swap_remove(&file.path) {
                    to_deleted
                        .entry(file.hash.clone())
                        .or_default()
                        .push(*file_id);
                }
            }
        }

        let mut loaded_documents = vec![];
        let mut has_error = false;
        let mut index = 0;
        let total = recursive_urls.len() + urls.len() + protocol_paths.len() + local_paths.len();
        let handle_error = |error: anyhow::Error, has_error: &mut bool| {
            eprintln!("{}", warning_text(&format!("⚠️ {error}")));
            *has_error = true;
        };
        for start_url in recursive_urls {
            index += 1;
            eprintln!("Load {start_url}** [{index}/{total}]");
            match load_recursive_url(&loaders, &start_url).await {
                Ok(v) => loaded_documents.extend(v),
                Err(err) => handle_error(err, &mut has_error),
            }
        }
        for url in urls {
            index += 1;
            eprintln!("Load {url} [{index}/{total}]");
            match load_url(&loaders, &url).await {
                Ok(v) => loaded_documents.push(v),
                Err(err) => handle_error(err, &mut has_error),
            }
        }
        for protocol_path in protocol_paths {
            index += 1;
            eprintln!("Load {protocol_path} [{index}/{total}]");
            match load_protocol_path(&loaders, &protocol_path) {
                Ok(v) => loaded_documents.extend(v),
                Err(err) => handle_error(err, &mut has_error),
            }
        }
        for local_path in local_paths {
            index += 1;
            eprintln!("Load {local_path} [{index}/{total}]");
            match load_file(&loaders, &local_path).await {
                Ok(v) => loaded_documents.push(v),
                Err(err) => handle_error(err, &mut has_error),
            }
        }

        if has_error {
            let mut aborted = true;
            if *IS_STDOUT_TERMINAL && total > 0 {
                let ans = localized_confirm(
                    tr(
                        "Some documents failed to load. Continue?",
                        "部分文档加载失败，是否继续构建索引？",
                    ),
                    false,
                )
                .prompt()?;
                aborted = !ans;
            }
            if aborted {
                bail!("{}", tr("Aborted", "已中止"));
            }
        }

        let mut rag_files = vec![];
        for LoadedDocument {
            path,
            contents,
            mut metadata,
        } in loaded_documents
        {
            let hash = sha256(&contents);
            if let Some(file_ids) = to_deleted.get_mut(&hash) {
                if let Some((i, _)) = file_ids
                    .iter()
                    .enumerate()
                    .find(|(_, v)| self.data.files[*v].path == path)
                {
                    if file_ids.len() == 1 {
                        to_deleted.swap_remove(&hash);
                    } else {
                        file_ids.remove(i);
                    }
                    continue;
                }
            }
            let extension = metadata
                .swap_remove(EXTENSION_METADATA)
                .unwrap_or_else(|| DEFAULT_EXTENSION.into());
            let separator = get_separators(&extension);
            let splitter = RecursiveCharacterTextSplitter::new(
                self.data.chunk_size,
                self.data.chunk_overlap,
                &separator,
            );

            let split_options = SplitterChunkHeaderOptions::default();
            let document = RagDocument::new(contents);
            let split_documents = splitter.split_documents(&[document], &split_options);
            rag_files.push(RagFile {
                hash: hash.clone(),
                path,
                documents: split_documents,
            });
        }

        let mut next_file_id = self.data.next_file_id;
        let mut files = vec![];
        let mut document_ids = vec![];
        let mut embeddings = vec![];

        if !rag_files.is_empty() {
            let mut texts = vec![];
            for file in rag_files.into_iter() {
                for (document_index, document) in file.documents.iter().enumerate() {
                    document_ids.push(DocumentId::new(next_file_id, document_index));
                    texts.push(document.page_content.clone())
                }
                files.push((next_file_id, file));
                next_file_id += 1;
            }

            let embeddings_data = EmbeddingsData::new(texts, false);
            embeddings = self
                .create_embeddings(embeddings_data, spinner.clone())
                .await?;
        }

        let to_delete_file_ids: Vec<_> = to_deleted.values().flatten().copied().collect();
        self.data.del(to_delete_file_ids);
        self.data.add(next_file_id, files, document_ids, embeddings);
        self.data.document_paths = document_paths.into_iter().collect();

        if self.data.files.is_empty() {
            bail!(
                "{}",
                tr(
                    "No RAG files were loaded. Check that the paths exist and are readable.",
                    "未加载到任何有效文档，请检查所填路径是否存在且可读。"
                )
            );
        }

        progress(&spinner, tr("Building store", "正在构建索引").into());
        self.index = Arc::new(RagIndex::build(&self.data));

        Ok(())
    }

    async fn hybrid_search(
        &self,
        query: &str,
        top_k: usize,
        min_score: f32,
        rerank_model: Option<&str>,
    ) -> Result<Vec<(DocumentId, String)>> {
        let (vector_search_results, keyword_search_results) = tokio::join!(
            self.vector_search(query, top_k, min_score),
            self.keyword_search(query, top_k, min_score),
        );

        let vector_search_results = vector_search_results?;
        debug!("vector_search_results: {vector_search_results:?}",);
        let vector_search_ids: Vec<DocumentId> =
            vector_search_results.into_iter().map(|(v, _)| v).collect();

        let keyword_search_results = keyword_search_results?;
        debug!("keyword_search_results: {keyword_search_results:?}",);
        let keyword_search_ids: Vec<DocumentId> =
            keyword_search_results.into_iter().map(|(v, _)| v).collect();

        let ids = match rerank_model {
            Some(model_id) => {
                let rrf_fallback = || {
                    reciprocal_rank_fusion(
                        vec![vector_search_ids.clone(), keyword_search_ids.clone()],
                        vec![1.125, 1.0],
                        top_k,
                    )
                };
                let model =
                    Model::retrieve_model(&self.config.read(), model_id, ModelType::Reranker)?;
                let client = init_client(&self.config, Some(model))?;
                let ids: IndexSet<DocumentId> =
                    [vector_search_ids.clone(), keyword_search_ids.clone()]
                        .concat()
                        .into_iter()
                        .collect();
                let mut documents = vec![];
                let mut documents_ids = vec![];
                for id in ids {
                    if let Some(document) = self.data.get(id) {
                        documents_ids.push(id);
                        documents.push(document.page_content.to_string());
                    }
                }
                if documents.is_empty() {
                    vec![]
                } else {
                    let data = RerankData::new(query.to_string(), documents, top_k);
                    match client.rerank(&data).await {
                        Ok(list) => {
                            let ids: Vec<_> = list
                                .into_iter()
                                .take(top_k)
                                .filter_map(|item| documents_ids.get(item.index).cloned())
                                .collect();
                            debug!("rerank_ids: {ids:?}");
                            ids
                        }
                        Err(err) => {
                            warn!("Reranker '{model_id}' failed ({err:#}); falling back to RRF hybrid fusion");
                            eprintln!(
                                "{}",
                                warning_text(&format!(
                                    "⚠ {} '{model_id}': {err:#}\n  {}",
                                    tr(
                                        "Reranker call failed (falling back to Vector+BM25 RRF fusion) for",
                                        "重排模型调用失败，已自动回退为「向量+BM25 RRF 混合融合」："
                                    ),
                                    tr(
                                        "Hint: Some local backends (e.g. LM Studio) do not support POST /v1/rerank. Run `.set --save rag_reranker_model null` to disable it.",
                                        "提示：部分本地后端（如 LM Studio）暂不支持 POST /v1/rerank 接口。可运行 `.set --save rag_reranker_model null` 关闭重排，或改用支持 /v1/rerank 的后端（如 llama-server --reranking / vLLM / SiliconFlow / Cohere / Jina）。"
                                    )
                                ))
                            );
                            rrf_fallback()
                        }
                    }
                }
            }
            None => {
                let ids = reciprocal_rank_fusion(
                    vec![vector_search_ids, keyword_search_ids],
                    vec![1.125, 1.0],
                    top_k,
                );
                debug!("rrf_ids: {ids:?}");
                ids
            }
        };
        let output = ids
            .into_iter()
            .filter_map(|id| {
                let document = self.data.get(id)?;
                Some((id, document.page_content.clone()))
            })
            .collect();
        Ok(output)
    }

    async fn vector_search(
        &self,
        query: &str,
        top_k: usize,
        min_score: f32,
    ) -> Result<Vec<(DocumentId, f32)>> {
        let splitter = RecursiveCharacterTextSplitter::new(
            self.data.chunk_size,
            self.data.chunk_overlap,
            &DEFAULT_SEPARATES,
        );
        let texts = splitter.split_text(query);
        let embeddings_data = EmbeddingsData::new(texts, true);
        let embeddings = self.create_embeddings(embeddings_data, None).await?;
        let raw_hits: Vec<(DocumentId, f32)> = self
            .index
            .hnsw
            .parallel_search(&embeddings, top_k, 30)
            .into_iter()
            .flat_map(|list| {
                list.into_iter().filter_map(|v| {
                    let score = 1.0 - v.distance;
                    if score > min_score {
                        let doc_id = *self.index.hnsw_ids.get(v.d_id)?;
                        Some((doc_id, score))
                    } else {
                        None
                    }
                })
            })
            .collect();
        Ok(dedup_and_truncate_hits(raw_hits, top_k))
    }

    async fn keyword_search(
        &self,
        query: &str,
        top_k: usize,
        min_score: f32,
    ) -> Result<Vec<(DocumentId, f32)>> {
        let tokenized_query = tokenize_for_bm25(query);
        let results = self.index.bm25.search(&tokenized_query, top_k);
        let output: Vec<(DocumentId, f32)> = results
            .into_iter()
            .filter_map(|v| {
                let score = v.score;
                if score > min_score {
                    Some((v.document.id, score))
                } else {
                    None
                }
            })
            .collect();
        Ok(output)
    }

    async fn create_embeddings(
        &self,
        data: EmbeddingsData,
        spinner: Option<Spinner>,
    ) -> Result<EmbeddingsOutput> {
        let embedding_client = Arc::new(init_client(
            &self.config,
            Some(self.embedding_model.clone()),
        )?);
        let EmbeddingsData { texts, query } = data;
        let batch_size = self
            .data
            .batch_size
            .or_else(|| self.embedding_model.max_batch_size());
        let batch_size = match self.embedding_model.max_input_tokens() {
            Some(max_input_tokens) => {
                let x = max_input_tokens / self.data.chunk_size.max(1);
                match batch_size {
                    Some(y) => x.min(y),
                    None => x,
                }
            }
            None => batch_size.unwrap_or(1),
        };
        let chunks: Vec<Vec<String>> = texts
            .chunks(batch_size.max(1))
            .map(|c| c.to_vec())
            .collect();
        let batch_chunks_len = chunks.len();
        let retry_limit = env::var(get_env_name("embeddings_retry_limit"))
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(2)
            .max(1);
        let concurrency = env::var(get_env_name("embeddings_concurrency"))
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(4)
            .clamp(1, 16);

        let completed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let batch_results: Vec<Result<EmbeddingsOutput>> =
            stream::iter(chunks.into_iter().map(|chunk_texts| {
                let client = Arc::clone(&embedding_client);
                let spinner = spinner.clone();
                let completed = Arc::clone(&completed);
                async move {
                    let chunk_data = EmbeddingsData {
                        texts: chunk_texts,
                        query,
                    };
                    let mut retry = 0;
                    let chunk_output = loop {
                        retry += 1;
                        match client.embeddings(&chunk_data).await {
                            Ok(v) => break v,
                            Err(e) if retry < retry_limit => {
                                debug!("retry {retry} failed: {e}");
                                sleep(Duration::from_secs(2u64.pow(retry - 1))).await;
                                continue;
                            }
                            Err(e) => {
                                return Err(e).with_context(|| {
                                    format!(
                                        "Failed to create embedding after {retry_limit} attempts"
                                    )
                                })
                            }
                        }
                    };
                    let done = completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    progress(
                        &spinner,
                        format!(
                            "{} [{done}/{batch_chunks_len}]",
                            tr("Creating embeddings", "正在生成向量")
                        ),
                    );
                    Ok(chunk_output)
                }
            }))
            .buffered(concurrency)
            .collect()
            .await;

        let mut output = vec![];
        for res in batch_results {
            output.extend(res?);
        }
        Ok(output)
    }
}

#[async_trait::async_trait]
impl Retriever for Rag {
    async fn retrieve(
        &self,
        query: &str,
        top_k: usize,
        min_score: f32,
    ) -> Result<Vec<(DocumentId, f32)>> {
        let (vec_hits, kw_hits) = tokio::join!(
            self.vector_search(query, top_k, min_score),
            self.keyword_search(query, top_k, min_score),
        );
        let vec_ids: Vec<DocumentId> = vec_hits?.into_iter().map(|(id, _)| id).collect();
        let kw_ids: Vec<DocumentId> = kw_hits?.into_iter().map(|(id, _)| id).collect();
        let fused = reciprocal_rank_fusion(vec![vec_ids, kw_ids], vec![1.125, 1.0], top_k);
        Ok(fused
            .into_iter()
            .enumerate()
            .map(|(i, id)| (id, 1.0 / (i as f32 + 1.0)))
            .collect())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RagData {
    pub embedding_model: String,
    pub chunk_size: usize,
    pub chunk_overlap: usize,
    pub reranker_model: Option<String>,
    pub top_k: usize,
    pub batch_size: Option<usize>,
    pub next_file_id: FileId,
    pub document_paths: Vec<String>,
    pub files: IndexMap<FileId, RagFile>,
    #[serde(with = "serde_vectors")]
    pub vectors: IndexMap<DocumentId, Vec<f32>>,
}

impl Debug for RagData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RagData")
            .field("embedding_model", &self.embedding_model)
            .field("chunk_size", &self.chunk_size)
            .field("chunk_overlap", &self.chunk_overlap)
            .field("reranker_model", &self.reranker_model)
            .field("top_k", &self.top_k)
            .field("batch_size", &self.batch_size)
            .field("next_file_id", &self.next_file_id)
            .field("document_paths", &self.document_paths)
            .field("files", &self.files)
            .finish()
    }
}

impl RagData {
    pub fn new(
        embedding_model: String,
        chunk_size: usize,
        chunk_overlap: usize,
        reranker_model: Option<String>,
        top_k: usize,
        batch_size: Option<usize>,
    ) -> Self {
        Self {
            embedding_model,
            chunk_size,
            chunk_overlap,
            reranker_model,
            top_k,
            batch_size,
            next_file_id: 0,
            document_paths: Default::default(),
            files: Default::default(),
            vectors: Default::default(),
        }
    }

    pub fn get(&self, id: DocumentId) -> Option<&RagDocument> {
        let (file_index, document_index) = id.split();
        let file = self.files.get(&file_index)?;
        let document = file.documents.get(document_index)?;
        Some(document)
    }

    pub fn del(&mut self, file_ids: Vec<FileId>) {
        for file_id in file_ids {
            if let Some(file) = self.files.swap_remove(&file_id) {
                for (document_index, _) in file.documents.iter().enumerate() {
                    let document_id = DocumentId::new(file_id, document_index);
                    self.vectors.swap_remove(&document_id);
                }
            }
        }
    }

    pub fn add(
        &mut self,
        next_file_id: FileId,
        files: Vec<(FileId, RagFile)>,
        document_ids: Vec<DocumentId>,
        embeddings: EmbeddingsOutput,
    ) {
        self.next_file_id = next_file_id;
        self.files.extend(files);
        self.vectors
            .extend(document_ids.into_iter().zip(embeddings));
    }

    pub fn build_hnsw(&self) -> (Hnsw<'static, f32, DistCosine>, Vec<DocumentId>) {
        let hnsw = Hnsw::new(32, self.vectors.len().max(1), 16, 200, DistCosine {});
        let mut ids = Vec::with_capacity(self.vectors.len());
        let list: Vec<_> = self
            .vectors
            .iter()
            .enumerate()
            .map(|(idx, (k, v))| {
                ids.push(*k);
                (v, idx)
            })
            .collect();
        hnsw.parallel_insert(&list);
        (hnsw, ids)
    }

    pub fn build_bm25(&self) -> SearchEngine<DocumentId> {
        let mut documents = vec![];
        for (file_index, file) in self.files.iter() {
            for (document_index, document) in file.documents.iter().enumerate() {
                let id = DocumentId::new(*file_index, document_index);
                let tokenized = tokenize_for_bm25(&document.page_content);
                documents.push(bm25::Document::new(id, tokenized))
            }
        }
        SearchEngineBuilder::<DocumentId>::with_documents(Language::English, documents)
            .k1(1.5)
            .b(0.75)
            .build()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagFile {
    hash: String,
    path: String,
    documents: Vec<RagDocument>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagDocument {
    pub page_content: String,
    pub metadata: DocumentMetadata,
}

impl RagDocument {
    pub fn new<S: Into<String>>(page_content: S) -> Self {
        RagDocument {
            page_content: page_content.into(),
            metadata: IndexMap::new(),
        }
    }
}

impl Default for RagDocument {
    fn default() -> Self {
        RagDocument {
            page_content: "".to_string(),
            metadata: IndexMap::new(),
        }
    }
}

pub type FileId = usize;

#[derive(Clone, Copy, Hash, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct DocumentId(u64);

impl Debug for DocumentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (file_index, document_index) = self.split();
        f.write_fmt(format_args!("{file_index}-{document_index}"))
    }
}

impl DocumentId {
    pub fn new(file_index: usize, document_index: usize) -> Self {
        let high = (file_index as u64) & 0xFFFF_FFFF;
        let low = (document_index as u64) & 0xFFFF_FFFF;
        Self((high << 32) | low)
    }

    pub fn split(self) -> (usize, usize) {
        let high = (self.0 >> 32) as usize;
        let low = (self.0 & 0xFFFF_FFFF) as usize;
        (high, low)
    }
}

/// Deduplicate vector hits across multi-chunk queries by keeping the max score
/// per `DocumentId`, sorting descending by score, and truncating to `top_k`.
pub(crate) fn dedup_and_truncate_hits(
    hits: Vec<(DocumentId, f32)>,
    top_k: usize,
) -> Vec<(DocumentId, f32)> {
    let mut best: HashMap<DocumentId, f32> = HashMap::new();
    for (id, score) in hits {
        best.entry(id)
            .and_modify(|cur| {
                if score > *cur {
                    *cur = score;
                }
            })
            .or_insert(score);
    }
    let mut sorted: Vec<(DocumentId, f32)> = best.into_iter().collect();
    sorted.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    sorted.truncate(top_k);
    sorted
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x3040..=0x309F
            | 0x30A0..=0x30FF
            | 0xAC00..=0xD7AF
    )
}

/// CJK-aware text preprocessor for BM25: preserves Latin/ASCII words verbatim
/// while expanding CJK runs into space-separated unigrams and bigrams so
/// Chinese/Japanese/Korean keyword queries match reliably.
pub(crate) fn tokenize_for_bm25(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let mut cjk_run: Vec<char> = Vec::new();

    let flush_cjk = |run: &mut Vec<char>, out: &mut String| {
        if run.is_empty() {
            return;
        }
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        for &ch in run.iter() {
            out.push(ch);
            out.push(' ');
        }
        for pair in run.windows(2) {
            out.push(pair[0]);
            out.push(pair[1]);
            out.push(' ');
        }
        run.clear();
    };

    for ch in text.chars() {
        if is_cjk(ch) {
            cjk_run.push(ch);
        } else {
            flush_cjk(&mut cjk_run, &mut out);
            out.push(ch);
        }
    }
    flush_cjk(&mut cjk_run, &mut out);
    out
}

fn select_embedding_model(models: &[Model]) -> Result<String> {
    let models: Vec<_> = models
        .iter()
        .map(|v| SelectOption::new(v.id(), v.description()))
        .collect();
    let result = localized_select(
        tr("Select embedding model:", "选择嵌入 (Embedding) 模型："),
        models,
    )
    .prompt()?;
    Ok(result.value)
}

fn select_reranker_model(models: &[Model]) -> Result<Option<String>> {
    let mut options = vec![SelectOption::new(
        String::new(),
        tr(
            "None — use Vector + BM25 RRF hybrid fusion",
            "不使用（采用 向量 + BM25 RRF 混合融合，推荐默认）",
        )
        .to_string(),
    )];
    options.extend(
        models
            .iter()
            .map(|v| SelectOption::new(v.id(), v.description())),
    );
    let result = localized_select(
        tr(
            "Select reranker model (optional; requires backend /v1/rerank support):",
            "选择重排 (Reranker) 模型（可选，需后端支持 /v1/rerank；LM Studio 暂不支持，建议选第一项）：",
        ),
        options,
    )
    .prompt()?;
    if result.value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(result.value))
    }
}

#[derive(Debug)]
struct SelectOption {
    pub value: String,
    pub description: String,
}

impl SelectOption {
    pub fn new(value: String, description: String) -> Self {
        Self { value, description }
    }
}

impl std::fmt::Display for SelectOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.value.is_empty() {
            write!(f, "{}", self.description)
        } else if self.description.is_empty() {
            write!(f, "{}", self.value)
        } else {
            write!(f, "{} ({})", self.value, self.description)
        }
    }
}

fn set_chunk_size(model: &Model) -> Result<usize> {
    let default_value = model.default_chunk_size().to_string();
    let help_message = model.max_tokens_per_chunk().map(|v| {
        format!(
            "{} {v}",
            tr(
                "The model's max tokens per chunk is",
                "该模型单块最大 Token 上限为"
            )
        )
    });

    let mut text = Text::new(tr("Set chunk size:", "设置分块大小（字符数）："))
        .with_default(&default_value)
        .with_validator(move |text: &str| {
            let out = match text.parse::<usize>() {
                Ok(_) => Validation::Valid,
                Err(_) => Validation::Invalid(msg_must_be_int().into()),
            };
            Ok(out)
        });
    if let Some(help_message) = &help_message {
        text = text.with_help_message(help_message);
    }
    let value = text.prompt()?;
    value
        .parse()
        .map_err(|_| anyhow!("{}", tr("Invalid chunk_size", "无效的分块大小")))
}

fn set_chunk_overlap(default_value: usize) -> Result<usize> {
    let value = Text::new(tr("Set chunk overlap:", "设置分块重叠大小（字符数）："))
        .with_default(&default_value.to_string())
        .with_validator(move |text: &str| {
            let out = match text.parse::<usize>() {
                Ok(_) => Validation::Valid,
                Err(_) => Validation::Invalid(msg_must_be_int().into()),
            };
            Ok(out)
        })
        .prompt()?;
    value
        .parse()
        .map_err(|_| anyhow!("{}", tr("Invalid chunk_overlap", "无效的分块重叠大小")))
}

fn parse_document_paths_input(raw: &str) -> Vec<String> {
    raw.split([';', '\n', '\r'])
        .filter_map(|v| {
            let cleaned = v.trim().trim_matches('"').trim_matches('\'').trim();
            if cleaned.is_empty() || cleaned.starts_with('#') {
                None
            } else {
                Some(cleaned.to_string())
            }
        })
        .collect()
}

fn add_documents() -> Result<Vec<String>> {
    use std::io::{self, Write};
    let text = Text::new(tr(
        "Add documents (separated by ';', or type `:::` for multi-line paste):",
        "添加文档路径（多个用 `;` 分隔，或输入 `:::` 回车进入多行粘贴，支持带引号拖入）：",
    ))
    .with_validator(required!(msg_required()))
    .with_help_message(tr(
        "e.g. README.md;docs/;\"D:\\My Docs\\spec.pdf\";https://example.com (quotes stripped automatically)",
        "示例：README.md;docs/;\"D:\\文档\\说明.pdf\";https://example.com（自动去除首尾引号）",
    ))
    .prompt()?;
    let trimmed = text.trim();
    let raw_block = if let Some(after_start) = trimmed.strip_prefix(":::") {
        if let Some(inline_body) = after_start.trim().strip_suffix(":::") {
            inline_body.to_string()
        } else {
            println!(
                "{}",
                dimmed_text(tr(
                    "Multi-line mode: paste one path/URL per line, end with `:::` + Enter.",
                    "已进入多行粘贴模式：每行一个路径或 URL，最后新起一行输入 `:::` 回车结束。"
                ))
            );
            let mut lines = Vec::new();
            if !after_start.trim().is_empty() {
                lines.push(after_start.trim().to_string());
            }
            let stdin = io::stdin();
            let mut stdout = io::stdout();
            loop {
                print!("... ");
                let _ = stdout.flush();
                let mut buf = String::new();
                if stdin.read_line(&mut buf)? == 0 {
                    break;
                }
                let t = buf.trim();
                if t == ":::" {
                    break;
                }
                if let Some(before) = t.strip_suffix(":::") {
                    if !before.trim().is_empty() {
                        lines.push(before.trim().to_string());
                    }
                    break;
                }
                lines.push(t.to_string());
            }
            lines.join("\n")
        }
    } else {
        trimmed.to_string()
    };
    let paths = parse_document_paths_input(&raw_block);
    if paths.is_empty() {
        bail!(
            "{}",
            tr(
                "No valid document paths provided.",
                "未提供有效的文档路径。"
            )
        );
    }
    Ok(paths)
}

async fn resolve_paths<T: AsRef<str>>(
    loaders: &HashMap<String, String>,
    paths: &[T],
) -> Result<(
    IndexSet<String>,
    IndexSet<String>,
    IndexSet<String>,
    IndexSet<String>,
    IndexSet<String>,
)> {
    let mut document_paths = IndexSet::new();
    let mut recursive_urls = IndexSet::new();
    let mut urls = IndexSet::new();
    let mut protocol_paths = IndexSet::new();
    let mut absolute_paths = vec![];
    for path in paths {
        let path = path.as_ref().trim();
        if is_url(path) {
            if let Some(start_url) = path.strip_suffix("**") {
                recursive_urls.insert(start_url.to_string());
            } else {
                urls.insert(path.to_string());
            }
            document_paths.insert(path.to_string());
        } else if is_loader_protocol(loaders, path) {
            protocol_paths.insert(path.to_string());
            document_paths.insert(path.to_string());
        } else {
            let resolved_path = resolve_home_dir(path);
            let absolute_path = to_absolute_path(&resolved_path)
                .with_context(|| format!("Invalid path '{path}'"))?;
            absolute_paths.push(resolved_path);
            document_paths.insert(absolute_path);
        }
    }
    let local_paths = expand_glob_paths(&absolute_paths, false).await?;
    Ok((
        document_paths,
        recursive_urls,
        urls,
        protocol_paths,
        local_paths,
    ))
}

fn progress(spinner: &Option<Spinner>, message: String) {
    if let Some(spinner) = spinner {
        let _ = spinner.set_message(message);
    }
}

fn reciprocal_rank_fusion(
    list_of_document_ids: Vec<Vec<DocumentId>>,
    list_of_weights: Vec<f32>,
    top_k: usize,
) -> Vec<DocumentId> {
    let rrf_k = top_k * 2;
    let mut map: IndexMap<DocumentId, f32> = IndexMap::new();
    for (document_ids, weight) in list_of_document_ids.into_iter().zip(list_of_weights) {
        for (index, &item) in document_ids.iter().enumerate() {
            *map.entry(item).or_default() += (1.0 / ((rrf_k + index + 1) as f32)) * weight;
        }
    }
    let mut sorted_items: Vec<(DocumentId, f32)> = map.into_iter().collect();
    sorted_items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    sorted_items
        .into_iter()
        .take(top_k)
        .map(|(v, _)| v)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_document_id_64bit_roundtrip() {
        let id = DocumentId::new(100_000, 70_000);
        assert_eq!(id.split(), (100_000, 70_000));
    }

    #[test]
    fn test_dedup_and_truncate_hits() {
        let id1 = DocumentId::new(0, 1);
        let id2 = DocumentId::new(0, 2);
        let id3 = DocumentId::new(0, 3);
        let hits = vec![(id1, 0.4), (id2, 0.9), (id1, 0.8), (id3, 0.5)];
        let out = dedup_and_truncate_hits(hits, 2);
        assert_eq!(out, vec![(id2, 0.9), (id1, 0.8)]);
    }

    #[test]
    fn test_cjk_bm25_tokenization_and_search() {
        let mut data = RagData::new("embed".into(), 500, 50, None, 3, None);
        let id0 = DocumentId::new(0, 0);
        let id1 = DocumentId::new(1, 0);
        data.files.insert(
            0,
            RagFile {
                hash: "h0".into(),
                path: "zh.md".into(),
                documents: vec![RagDocument::new("人工智能大语言模型检索增强生成")],
            },
        );
        data.files.insert(
            1,
            RagFile {
                hash: "h1".into(),
                path: "en.md".into(),
                documents: vec![RagDocument::new("Rust systems programming language")],
            },
        );
        let bm25 = data.build_bm25();
        let q = tokenize_for_bm25("检索增强");
        let hits = bm25.search(&q, 5);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].document.id, id0);

        let q_en = tokenize_for_bm25("Rust programming");
        let hits_en = bm25.search(&q_en, 5);
        assert!(!hits_en.is_empty());
        assert_eq!(hits_en[0].document.id, id1);
    }

    #[test]
    fn test_rag_store_yaml_and_bincode_roundtrip() {
        let mut data = RagData::new("openai:embed".into(), 512, 32, None, 5, Some(16));
        let id = DocumentId::new(2, 5);
        data.vectors.insert(id, vec![0.25, -0.5, 1.0, 3.5]);
        let store = FileRagStore;

        let yaml_guard = TempFileGuard::new(temp_file("-rag-test-", ".yaml"));
        store.save(yaml_guard.path(), &data).unwrap();
        let loaded_yaml = store.load(yaml_guard.path()).unwrap();
        assert_eq!(
            loaded_yaml.vectors.get(&id),
            Some(&vec![0.25, -0.5, 1.0, 3.5])
        );

        let bin_guard = TempFileGuard::new(temp_file("-rag-test-", ".bin"));
        store.save(bin_guard.path(), &data).unwrap();
        let loaded_bin = store.load(bin_guard.path()).unwrap();
        assert_eq!(
            loaded_bin.vectors.get(&id),
            Some(&vec![0.25, -0.5, 1.0, 3.5])
        );
    }
}
