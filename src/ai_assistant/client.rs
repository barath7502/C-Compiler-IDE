//! Universal AI HTTP client (curl-backed), local port probe, live model discovery,
//! and zero-dependency JSON encoder/parser.

use super::{AiConfig, AiProvider, ChatMessage, ChatRole};
use eframe::egui;
use std::{
    fs,
    net::{SocketAddr, TcpStream},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// ───────────────────────────── Local Port Probe & Live Model Fetching ─────────────────────────────

fn probe_local_port(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

pub(super) fn clean_api_key(raw: &str) -> String {
    let owned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n'))
        .collect();
    let mut k = owned.trim().trim_matches('"').trim_matches('\'').trim();
    if let Some(rest) = k.strip_prefix("Bearer ").or_else(|| k.strip_prefix("bearer ")) {
        k = rest.trim();
    }
    k.to_string()
}

fn new_curl_cmd() -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Fetches all available models from the selected provider's API on a background thread.
/// Also verifies local server reachability for Ollama / LM Studio so the IDE never falsely reports local AI.
pub fn fetch_provider_models_bg<T: Send + 'static>(
    cfg: AiConfig,
    tx: Sender<T>,
    ctx: egui::Context,
    wrap: fn(Result<(Vec<String>, Option<bool>), String>) -> T,
) {
    std::thread::spawn(move || {
        let res = fetch_provider_models(&cfg);
        let _ = tx.send(wrap(res));
        ctx.request_repaint();
    });
}

fn fetch_provider_models(cfg: &AiConfig) -> Result<(Vec<String>, Option<bool>), String> {
    let provider = cfg
        .effective_provider()
        .ok_or_else(|| "Select an AI provider and enter an API key first.".to_string())?;
    let api_key_owned = clean_api_key(&cfg.api_key);
    let api_key = api_key_owned.as_str();

    if let Some(port) = provider.local_port() {
        if !probe_local_port(port) {
            return Ok((Vec::new(), Some(false)));
        }
    }

    // Providers without a standard public /models endpoint use curated lists
    if matches!(provider, AiProvider::Perplexity | AiProvider::GitHubModels) {
        let models = provider
            .preset_models()
            .iter()
            .map(|(id, _)| (*id).to_string())
            .collect();
        return Ok((models, None));
    }

    let url = if provider == AiProvider::Custom {
        let base = cfg.custom_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err("Enter a Custom API Base URL first.".into());
        }
        if let Some(prefix) = base.strip_suffix("/chat/completions") {
            format!("{prefix}/models")
        } else {
            format!("{base}/models")
        }
    } else {
        provider.models_endpoint().to_string()
    };

    if url.is_empty() {
        return Err("This provider does not expose a model listing endpoint.".into());
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    match provider {
        AiProvider::Gemini => {
            if api_key.is_empty() {
                return Err("Enter your Gemini API key first.".into());
            }
            headers.push(("x-goog-api-key".into(), api_key.into()));
        }
        AiProvider::Claude => {
            if api_key.is_empty() {
                return Err("Enter your Anthropic Claude API key first.".into());
            }
            headers.push(("x-api-key".into(), api_key.into()));
            headers.push(("anthropic-version".into(), "2023-06-01".into()));
        }
        AiProvider::Ollama | AiProvider::LmStudio => {}
        _ => {
            if !api_key.is_empty() {
                headers.push(("Authorization".into(), format!("Bearer {api_key}")));
            } else if provider != AiProvider::Custom && provider != AiProvider::OpenRouter {
                return Err(format!("Enter your {} API key first.", provider.label()));
            }
        }
    }

    let mut cmd = new_curl_cmd();
    cmd.args(["-sS", "--max-time", "15", "-X", "GET"]);
    for (k, v) in &headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    cmd.arg(&url);

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke curl: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if provider.is_local() {
            return Ok((Vec::new(), Some(false)));
        }
        return Err(if stderr.is_empty() {
            "Could not reach provider models endpoint.".into()
        } else {
            format!("Network error: {stderr}")
        });
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    let val = parse_json(&raw).ok_or_else(|| "Provider returned non-JSON response.".to_string())?;

    if let Some(err_obj) = val.get("error") {
        if let Some(msg) = err_obj.get("message").and_then(|v| v.as_str()) {
            return Err(format!("API Error: {msg}"));
        }
        if let Some(msg) = err_obj.as_str() {
            return Err(format!("API Error: {msg}"));
        }
    }
    if let Some(detail) = val.get("detail").and_then(|v| v.as_str()) {
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("API Error");
        if provider == AiProvider::Nvidia
            && (detail.contains("JWT") || title.eq_ignore_ascii_case("Unauthorized"))
        {
            return Err(
                "NVIDIA NIM rejected this API key (401 Unauthorized). Make sure you enter a valid NVIDIA NIM API key starting with 'nvapi-' from build.nvidia.com and click Save."
                    .to_string(),
            );
        }
        return Err(format!("{title}: {detail}"));
    }

    let mut models: Vec<String> = Vec::new();
    match provider {
        AiProvider::Gemini => {
            if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                        let clean = name.strip_prefix("models/").unwrap_or(name);
                        // Keep generative chat models (skip embedding/aqa/imagen-only if possible)
                        if !clean.contains("embedding") {
                            models.push(clean.to_string());
                        }
                    }
                }
            }
        }
        AiProvider::Ollama => {
            if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                        models.push(name.to_string());
                    }
                }
            }
            models.sort();
            models.dedup();
            return Ok((models, Some(true)));
        }
        _ => {
            if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                        models.push(id.to_string());
                    }
                }
            } else if let Some(arr) = val.as_array() {
                for item in arr {
                    if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                        models.push(id.to_string());
                    }
                }
            }
        }
    }

    models.sort();
    models.dedup();
    let local_flag = if provider.is_local() { Some(true) } else { None };
    Ok((models, local_flag))
}

/// Tests the currently configured AI provider credentials or local server reachability.
pub fn test_ai_connection_bg<T: Send + 'static>(
    cfg: AiConfig,
    tx: Sender<T>,
    ctx: egui::Context,
    wrap: fn(Result<String, String>) -> T,
) {
    std::thread::spawn(move || {
        let res = match fetch_provider_models(&cfg) {
            Ok((_, Some(false))) => {
                let p = cfg.effective_provider().unwrap_or(AiProvider::Ollama);
                Err(format!(
                    "No {} server found on localhost:{}.",
                    p.short_label(),
                    p.local_port().unwrap_or(11434)
                ))
            }
            Ok((models, _)) => {
                let p = cfg.effective_provider().unwrap_or(AiProvider::Gemini);
                Ok(format!(
                    "Connected to {} ({} models available).",
                    p.label(),
                    models.len()
                ))
            }
            Err(e) => Err(e),
        };
        let _ = tx.send(wrap(res));
        ctx.request_repaint();
    });
}

// ───────────────────────────── Universal AI HTTP Client ─────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn send_ai_request_bg<T: Send + 'static>(
    cfg: AiConfig,
    history: Vec<ChatMessage>,
    active_file_name: Option<String>,
    active_code: Option<String>,
    recent_error: Option<String>,
    cancel: Arc<AtomicBool>,
    tx: Sender<T>,
    ctx: egui::Context,
    wrap: fn(Result<String, String>) -> T,
) {
    std::thread::spawn(move || {
        let res = perform_ai_request(
            &cfg,
            &history,
            active_file_name.as_deref(),
            active_code.as_deref(),
            recent_error.as_deref(),
            &cancel,
        );
        if !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(wrap(res));
            ctx.request_repaint();
        }
    });
}

fn build_system_prompt(
    file_name: Option<&str>,
    code: Option<&str>,
    recent_error: Option<&str>,
) -> String {
    let mut sys = String::from(
        "You are an expert C programming assistant embedded inside a desktop C Compiler IDE.\n\
         Rules:\n\
         1. Be concise, direct, and relevant — skip filler phrases, greetings, and unnecessary repetition.\n\
         2. When writing, modifying, or fixing C code, ALWAYS include the COMPLETE, ready-to-compile C file in a single ```c ... ``` fenced block with clean 4-space K&R indentation, clear spacing, and proper #include headers.\n\
         3. When explaining code, use clean numbered step-by-step explanations; when line-by-line explanation is requested, explain each key line or block clearly in order.\n\
         4. When fixing compiler or runtime errors, structure your answer briefly with:\n\
            - **Cause** (exact line & reason)\n\
            - **Fix** (concise steps)\n\
            - Complete fixed code in ```c ... ```.\n",
    );

    if let Some(fname) = file_name {
        sys.push_str(&format!("\nCurrent active file: `{fname}`\n"));
    }
    if let Some(src) = code {
        if !src.trim().is_empty() {
            let truncated = if src.len() > 24_000 {
                &src[..24_000]
            } else {
                src
            };
            sys.push_str("\nCurrent file contents:\n```c\n");
            sys.push_str(truncated);
            sys.push_str("\n```\n");
        }
    }
    if let Some(err) = recent_error {
        if !err.trim().is_empty() {
            let truncated = if err.len() > 6_000 {
                &err[..6_000]
            } else {
                err
            };
            sys.push_str("\nLatest compiler / runtime error output:\n```\n");
            sys.push_str(truncated);
            sys.push_str("\n```\n");
        }
    }
    sys
}

fn perform_ai_request(
    cfg: &AiConfig,
    history: &[ChatMessage],
    file_name: Option<&str>,
    code: Option<&str>,
    recent_error: Option<&str>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let provider = cfg.effective_provider().ok_or_else(|| {
        "No AI provider configured. Open AI Settings (top bar) and enter an API key.".to_string()
    })?;
    let model = cfg.effective_model();
    let api_key_owned = clean_api_key(&cfg.api_key);
    let api_key = api_key_owned.as_str();
    let system_prompt = build_system_prompt(file_name, code, recent_error);

    if let Some(port) = provider.local_port() {
        if !probe_local_port(port) {
            return Err(format!(
                "{} is not running on localhost:{port}. Start the local server or switch to a cloud provider in AI Settings.",
                provider.short_label()
            ));
        }
    }

    // Keep the last 12 conversational turns to stay within context limits
    let turns: Vec<&ChatMessage> = history
        .iter()
        .filter(|m| matches!(m.role, ChatRole::User | ChatRole::Assistant) && !m.is_error)
        .rev()
        .take(12)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    if turns.is_empty() {
        return Err("No message to send.".into());
    }

    let (url, headers, body_json) = match provider {
        AiProvider::Gemini => {
            if api_key.is_empty() {
                return Err("Please enter your Gemini API key in AI Settings.".into());
            }
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            );
            let mut contents_json = String::from("[");
            for (idx, m) in turns.iter().enumerate() {
                if idx > 0 {
                    contents_json.push(',');
                }
                let role = if m.role == ChatRole::User {
                    "user"
                } else {
                    "model"
                };
                contents_json.push_str(&format!(
                    "{{\"role\":\"{role}\",\"parts\":[{{\"text\":{}}}]}}",
                    json_escape(&m.text)
                ));
            }
            contents_json.push(']');

            let body = format!(
                "{{\"system_instruction\":{{\"parts\":[{{\"text\":{}}}]}},\"contents\":{contents_json},\"generationConfig\":{{\"temperature\":0.2}}}}",
                json_escape(&system_prompt)
            );
            let headers = vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                ("x-goog-api-key".to_string(), api_key.to_string()),
            ];
            (url, headers, body)
        }

        AiProvider::Claude => {
            if api_key.is_empty() {
                return Err(
                    "Please enter your Anthropic Claude API key in AI Settings.".into(),
                );
            }
            let url = "https://api.anthropic.com/v1/messages".to_string();
            let mut msgs_json = String::from("[");
            for (idx, m) in turns.iter().enumerate() {
                if idx > 0 {
                    msgs_json.push(',');
                }
                let role = if m.role == ChatRole::User {
                    "user"
                } else {
                    "assistant"
                };
                msgs_json.push_str(&format!(
                    "{{\"role\":\"{role}\",\"content\":{}}}",
                    json_escape(&m.text)
                ));
            }
            msgs_json.push(']');

            let body = format!(
                "{{\"model\":{},\"max_tokens\":4096,\"system\":{},\"messages\":{msgs_json}}}",
                json_escape(&model),
                json_escape(&system_prompt)
            );
            let headers = vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                ("x-api-key".to_string(), api_key.to_string()),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
            ];
            (url, headers, body)
        }

        // OpenAI, NVIDIA NIM, Groq, DeepSeek, OpenRouter, xAI, Mistral, Together, Perplexity, GitHub Models, Cerebras, Fireworks, SambaNova, Cohere, Qwen, HuggingFace, SiliconFlow, Hyperbolic, Ollama, LM Studio, Custom
        _ => {
            let url = if provider == AiProvider::Custom {
                let base = cfg.custom_url.trim().trim_end_matches('/');
                if base.is_empty() {
                    String::new()
                } else if base.ends_with("/chat/completions") {
                    base.to_string()
                } else {
                    format!("{base}/chat/completions")
                }
            } else {
                provider.default_endpoint().to_string()
            };
            if url.is_empty() {
                return Err("Please enter a Custom API Base URL in AI Settings.".into());
            }
            if !provider.is_local() && provider != AiProvider::Custom && api_key.is_empty() {
                return Err(format!(
                    "Please enter your {} API key in AI Settings.",
                    provider.label()
                ));
            }

            let mut msgs_json = format!(
                "[{{\"role\":\"system\",\"content\":{}}}",
                json_escape(&system_prompt)
            );
            for m in &turns {
                let role = if m.role == ChatRole::User {
                    "user"
                } else {
                    "assistant"
                };
                msgs_json.push_str(&format!(
                    ",{{\"role\":\"{role}\",\"content\":{}}}",
                    json_escape(&m.text)
                ));
            }
            msgs_json.push(']');

            let body = format!(
                "{{\"model\":{},\"messages\":{msgs_json},\"temperature\":0.2,\"stream\":false}}",
                json_escape(&model)
            );

            let mut headers = vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                ("Accept".to_string(), "application/json".to_string()),
            ];
            if !api_key.is_empty() {
                headers.push(("Authorization".to_string(), format!("Bearer {api_key}")));
            }
            if provider == AiProvider::OpenRouter {
                headers.push(("X-Title".to_string(), "C Compiler IDE".to_string()));
            }
            (url, headers, body)
        }
    };

    if cancel.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let payload_path = std::env::temp_dir().join(format!("c_compiler_ai_req_{ts}.json"));
    let resp_path = std::env::temp_dir().join(format!("c_compiler_ai_resp_{ts}.json"));
    let err_path = std::env::temp_dir().join(format!("c_compiler_ai_err_{ts}.txt"));
    fs::write(&payload_path, body_json.as_bytes())
        .map_err(|e| format!("Failed to prepare AI request payload: {e}"))?;

    let mut cmd = new_curl_cmd();
    cmd.args(["-sS", "--max-time", "90", "-X", "POST", "-o"]);
    cmd.arg(&resp_path);
    for (k, v) in &headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    cmd.arg("--data-binary")
        .arg(format!("@{}", payload_path.display()))
        .arg("--stderr")
        .arg(&err_path)
        .arg(&url)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(&payload_path);
            let _ = fs::remove_file(&resp_path);
            let _ = fs::remove_file(&err_path);
            return Err(format!("Failed to invoke curl: {e}"));
        }
    };

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&payload_path);
            let _ = fs::remove_file(&resp_path);
            let _ = fs::remove_file(&err_path);
            return Err("Stopped.".into());
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => std::thread::sleep(Duration::from_millis(35)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&payload_path);
                let _ = fs::remove_file(&resp_path);
                let _ = fs::remove_file(&err_path);
                return Err(format!("Failed while waiting for curl: {e}"));
            }
        }
    };

    let raw = fs::read_to_string(&resp_path).unwrap_or_default();
    let stderr = fs::read_to_string(&err_path).unwrap_or_default();
    let _ = fs::remove_file(&payload_path);
    let _ = fs::remove_file(&resp_path);
    let _ = fs::remove_file(&err_path);

    if cancel.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    if !status.success() {
        let stderr = stderr.trim();
        return Err(if stderr.is_empty() {
            "Network request failed. Check your internet connection or API endpoint.".into()
        } else {
            format!("Network error: {stderr}")
        });
    }

    parse_ai_response(provider, &raw)
}

fn parse_ai_response(provider: AiProvider, raw: &str) -> Result<String, String> {
    let val = parse_json(raw).ok_or_else(|| {
        let preview: String = raw.chars().take(240).collect();
        format!("Unexpected non-JSON response from API:\n{preview}")
    })?;

    if let Some(err_obj) = val.get("error") {
        if let Some(msg) = err_obj.get("message").and_then(|v| v.as_str()) {
            return Err(format!("API Error: {msg}"));
        }
        if let Some(msg) = err_obj.as_str() {
            return Err(format!("API Error: {msg}"));
        }
    }
    if let Some(detail) = val.get("detail").and_then(|v| v.as_str()) {
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("API Error");
        if provider == AiProvider::Nvidia
            && (detail.contains("JWT") || title.eq_ignore_ascii_case("Unauthorized"))
        {
            return Err(
                "NVIDIA NIM rejected this API key (401 Unauthorized). Make sure you enter a valid NVIDIA NIM API key starting with 'nvapi-' from build.nvidia.com and click Save."
                    .to_string(),
            );
        }
        return Err(format!("{title}: {detail}"));
    }

    let extracted = match provider {
        AiProvider::Gemini => val
            .get("candidates")
            .and_then(|c| c.get_idx(0))
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(|parts| parts.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|s| !s.is_empty()),

        AiProvider::Claude => val
            .get("content")
            .and_then(|c| c.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|s| !s.is_empty()),

        _ => val
            .get("choices")
            .and_then(|c| c.get_idx(0))
            .and_then(|c| {
                c.get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|s| s.as_str())
                    .or_else(|| c.get("text").and_then(|s| s.as_str()))
            })
            .map(|s| s.to_string()),
    };

    extracted.ok_or_else(|| {
        let preview: String = raw.chars().take(280).collect();
        format!("Could not extract AI reply from response:\n{preview}")
    })
}

// ───────────────────────────── Pure-Rust JSON Encoder & Parser ─────────────────────────────

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum JsonVal {
    Null,
    Bool(bool),
    Num,
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn get_idx(&self, idx: usize) -> Option<&JsonVal> {
        match self {
            JsonVal::Arr(items) => items.get(idx),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

fn parse_json(src: &str) -> Option<JsonVal> {
    let mut p = JsonParser {
        bytes: src.as_bytes(),
        pos: 0,
    };
    p.skip_ws();
    p.parse_value()
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonVal> {
        self.skip_ws();
        match self.peek()? {
            b'"' => self.parse_string().map(JsonVal::Str),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.consume_lit(b"true").map(|_| JsonVal::Bool(true)),
            b'f' => self.consume_lit(b"false").map(|_| JsonVal::Bool(false)),
            b'n' => self.consume_lit(b"null").map(|_| JsonVal::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => None,
        }
    }

    fn consume_lit(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Some(())
        } else {
            None
        }
    }

    fn parse_number(&mut self) -> Option<JsonVal> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos > start {
            Some(JsonVal::Num)
        } else {
            None
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes.get(self.pos) == Some(&b'\\')
                            && self.bytes.get(self.pos + 1) == Some(&b'u')
                        {
                            self.pos += 2;
                            if let Some(low) = self.parse_hex4() {
                                let cp = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                }
                            }
                        } else if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else {
                let s = std::str::from_utf8(&self.bytes[self.pos..]).ok()?;
                let ch = s.chars().next()?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        None
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        if self.pos + 4 > self.bytes.len() {
            return None;
        }
        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).ok()?;
        self.pos += 4;
        u16::from_str_radix(hex, 16).ok()
    }

    fn parse_array(&mut self) -> Option<JsonVal> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_object(&mut self) -> Option<JsonVal> {
        self.pos += 1;
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Obj(entries));
                }
                _ => return None,
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_api_key_strips_bearer_and_whitespace() {
        assert_eq!(clean_api_key("  Bearer sk-abc123  "), "sk-abc123");
        assert_eq!(clean_api_key("\"AIzaTestKey\""), "AIzaTestKey");
        assert_eq!(clean_api_key("gsk_line1\nline2"), "gsk_line1line2");
    }

    #[test]
    fn json_string_roundtrip() {
        let raw = "Hello \"world\"\nLine 2\t\u{0041}";
        let encoded = json_escape(raw);
        let parsed = parse_json(&encoded).expect("valid JSON string");
        assert_eq!(parsed.as_str(), Some(raw));
    }

    #[test]
    fn json_object_lookup() {
        let v = parse_json(r#"{"choices":[{"message":{"content":"ok"}}]}"#)
            .expect("valid JSON");
        let content = v
            .get("choices")
            .and_then(|c| c.get_idx(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str());
        assert_eq!(content, Some("ok"));
    }
}
