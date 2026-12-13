//! Universal AI Assistant for C Compiler IDE
//!
//! Supports all major cloud, aggregator, local, and custom AI providers with zero extra crate dependencies:
//! - Auto-Detect (infers provider strictly from API key prefix — never falsely claims Local AI)
//! - Google Gemini (`AIza...`)
//! - OpenAI / ChatGPT (`sk-...`)
//! - Anthropic Claude (`sk-ant-...`)
//! - NVIDIA NIM (`nvapi-...`)
//! - Groq (`gsk_...`)
//! - DeepSeek
//! - OpenRouter (`sk-or-...`)
//! - xAI / Grok (`xai-...`)
//! - Mistral AI
//! - Together AI
//! - Perplexity (`pplx-...`)
//! - GitHub Models (`ghp_...` / `github_pat_...`)
//! - Ollama (Local — verified via localhost:11434)
//! - LM Studio (Local — verified via localhost:1234)
//! - Custom OpenAI-Compatible Endpoint
//!
//! Features:
//! - Curated model catalog for every provider + live "Fetch Models" API discovery
//! - Searchable model picker in both Settings and AI Chat
//! - Rich Markdown chatbox with headings, bold/italic, inline code pills,
//!   bullet/numbered lists, blockquotes, and syntax-colored fenced code blocks
//!   with one-click Copy & Apply to File buttons
//! - Auto-fills & formats active C file directly from AI responses (with Undo)
//! - Automatically explains compiler/runtime errors and rectifies code on failure

use eframe::egui::{
    self, text::LayoutJob, vec2, Color32, FontId, Key, Margin, RichText, Stroke, TextFormat,
};

use std::{
    fs,
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// ───────────────────────────── Provider & Settings ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BorderEffectMode {
    Standard,
    Blinking,
    Circling,
}

impl BorderEffectMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Blinking => "blinking",
            Self::Circling => "circling",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "blinking" => Self::Blinking,
            "circling" => Self::Circling,
            _ => Self::Standard,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BorderTrigger {
    AlwaysOn,
    Running,
}

impl BorderTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AlwaysOn => "always",
            Self::Running => "running",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "running" => Self::Running,
            _ => Self::AlwaysOn,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BorderConfig {
    pub mode: BorderEffectMode,
    pub trigger: BorderTrigger,
    pub color1: [u8; 3],
    pub color2: Option<[u8; 3]>,
    pub color3: Option<[u8; 3]>,
    pub apply_output: bool,
    pub apply_chatbox: bool,
}

impl BorderConfig {
    pub fn is_active_for(&self, is_running: bool) -> bool {
        match self.trigger {
            BorderTrigger::AlwaysOn => true,
            BorderTrigger::Running => is_running,
        }
    }
}

impl Default for BorderConfig {
    fn default() -> Self {
        Self {
            mode: BorderEffectMode::Standard,
            trigger: BorderTrigger::AlwaysOn,
            color1: [56, 130, 246],
            color2: None,
            color3: None,
            apply_output: true,
            apply_chatbox: true,
        }
    }
}

fn lerp_color32(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) * (1.0 - t) + (y as f32) * t).clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

fn sample_palette(colors: &[Color32], phase: f32) -> Color32 {
    if colors.is_empty() {
        return Color32::from_rgb(56, 130, 246);
    }
    if colors.len() == 1 {
        return colors[0];
    }
    let n = colors.len();
    let scaled = phase.rem_euclid(1.0) * (n as f32);
    let idx = (scaled.floor() as usize) % n;
    let next = (idx + 1) % n;
    let frac = scaled - scaled.floor();
    lerp_color32(colors[idx], colors[next], frac)
}

fn rect_perimeter_point(rect: egui::Rect, u: f32) -> egui::Pos2 {
    let u = u.rem_euclid(1.0);
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let perim = 2.0 * (w + h);
    let d = u * perim;
    if d <= w {
        egui::Pos2::new(rect.left() + d, rect.top())
    } else if d <= w + h {
        egui::Pos2::new(rect.right(), rect.top() + (d - w))
    } else if d <= 2.0 * w + h {
        egui::Pos2::new(rect.right() - (d - w - h), rect.bottom())
    } else {
        egui::Pos2::new(rect.left(), rect.bottom() - (d - 2.0 * w - h))
    }
}

pub fn paint_animated_border(
    ui: &egui::Ui,
    rect: egui::Rect,
    rounding: f32,
    cfg: &BorderConfig,
) {
    let mut colors = vec![Color32::from_rgb(cfg.color1[0], cfg.color1[1], cfg.color1[2])];
    if let Some([r, g, b]) = cfg.color2 {
        colors.push(Color32::from_rgb(r, g, b));
    }
    if let Some([r, g, b]) = cfg.color3 {
        colors.push(Color32::from_rgb(r, g, b));
    }
    let p = ui.painter();
    let t = ui.ctx().input(|i| i.time) as f32;

    match cfg.mode {
        BorderEffectMode::Standard => {
            p.rect_stroke(rect, rounding, Stroke::new(1.8_f32, colors[0]));
        }
        BorderEffectMode::Blinking => {
            ui.ctx().request_repaint();
            let col = if colors.len() == 1 {
                let wave = 0.5 + 0.5 * (t * 4.6).sin();
                let a = (55.0 + 200.0 * wave).clamp(0.0, 255.0) as u8;
                Color32::from_rgba_unmultiplied(colors[0].r(), colors[0].g(), colors[0].b(), a)
            } else {
                let base = sample_palette(&colors, t * 0.45);
                let pulse = 0.65 + 0.35 * (t * 5.0).sin();
                let a = (110.0 + 145.0 * pulse).clamp(0.0, 255.0) as u8;
                Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a)
            };
            p.rect_stroke(rect, rounding, Stroke::new(2.2_f32, col));
        }
        BorderEffectMode::Circling => {
            ui.ctx().request_repaint();
            let base = Color32::from_rgba_unmultiplied(colors[0].r(), colors[0].g(), colors[0].b(), 58);
            p.rect_stroke(rect, rounding, Stroke::new(1.2_f32, base));

            let steps: usize = 64;
            let head = (t * 0.42).fract();
            for i in 0..steps {
                let u0 = i as f32 / steps as f32;
                let u1 = (i + 1) as f32 / steps as f32;
                let dist = (head - u0).rem_euclid(1.0);
                let tail = 0.62_f32;
                let intensity = if dist < tail {
                    (1.0 - dist / tail).powf(1.35)
                } else {
                    0.08
                };
                let c = sample_palette(&colors, (u0 + t * 0.25).fract());
                let a = (255.0 * intensity).clamp(18.0, 255.0) as u8;
                let seg_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
                let p0 = rect_perimeter_point(rect, u0);
                let p1 = rect_perimeter_point(rect, u1);
                p.line_segment([p0, p1], Stroke::new(2.4_f32, seg_col));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiProvider {
    AutoDetect,
    Gemini,
    OpenAi,
    Claude,
    Nvidia,
    Groq,
    DeepSeek,
    OpenRouter,
    Xai,
    Mistral,
    Together,
    Perplexity,
    GitHubModels,
    Cerebras,
    Fireworks,
    SambaNova,
    Cohere,
    Qwen,
    HuggingFace,
    SiliconFlow,
    Hyperbolic,
    Ollama,
    LmStudio,
    Custom,
}

impl AiProvider {
    pub const ALL: [AiProvider; 24] = [
        Self::AutoDetect,
        Self::Gemini,
        Self::OpenAi,
        Self::Claude,
        Self::Nvidia,
        Self::Groq,
        Self::DeepSeek,
        Self::OpenRouter,
        Self::Xai,
        Self::Mistral,
        Self::Together,
        Self::Perplexity,
        Self::GitHubModels,
        Self::Cerebras,
        Self::Fireworks,
        Self::SambaNova,
        Self::Cohere,
        Self::Qwen,
        Self::HuggingFace,
        Self::SiliconFlow,
        Self::Hyperbolic,
        Self::Ollama,
        Self::LmStudio,
        Self::Custom,
    ];

    pub const QUICK_PICKS: [AiProvider; 10] = [
        Self::Gemini,
        Self::OpenAi,
        Self::Claude,
        Self::Groq,
        Self::DeepSeek,
        Self::Nvidia,
        Self::OpenRouter,
        Self::Cerebras,
        Self::Fireworks,
        Self::Mistral,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AutoDetect => "Auto-Detect from API Key",
            Self::Gemini => "Google Gemini",
            Self::OpenAi => "OpenAI (ChatGPT)",
            Self::Claude => "Anthropic Claude",
            Self::Nvidia => "NVIDIA NIM",
            Self::Groq => "Groq (Ultra-Fast)",
            Self::DeepSeek => "DeepSeek",
            Self::OpenRouter => "OpenRouter (All Models)",
            Self::Xai => "xAI (Grok)",
            Self::Mistral => "Mistral AI",
            Self::Together => "Together AI",
            Self::Perplexity => "Perplexity",
            Self::GitHubModels => "GitHub Models",
            Self::Cerebras => "Cerebras (Ultra-Fast)",
            Self::Fireworks => "Fireworks AI",
            Self::SambaNova => "SambaNova Cloud",
            Self::Cohere => "Cohere",
            Self::Qwen => "Alibaba Qwen (DashScope)",
            Self::HuggingFace => "Hugging Face Inference",
            Self::SiliconFlow => "SiliconFlow",
            Self::Hyperbolic => "Hyperbolic",
            Self::Ollama => "Ollama (Local • localhost:11434)",
            Self::LmStudio => "LM Studio (Local • localhost:1234)",
            Self::Custom => "Custom OpenAI-Compatible",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::AutoDetect => "Auto",
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::Claude => "Claude",
            Self::Nvidia => "NVIDIA",
            Self::Groq => "Groq",
            Self::DeepSeek => "DeepSeek",
            Self::OpenRouter => "OpenRouter",
            Self::Xai => "xAI",
            Self::Mistral => "Mistral",
            Self::Together => "Together",
            Self::Perplexity => "Perplexity",
            Self::GitHubModels => "GitHub AI",
            Self::Cerebras => "Cerebras",
            Self::Fireworks => "Fireworks",
            Self::SambaNova => "SambaNova",
            Self::Cohere => "Cohere",
            Self::Qwen => "Qwen",
            Self::HuggingFace => "HuggingFace",
            Self::SiliconFlow => "SiliconFlow",
            Self::Hyperbolic => "Hyperbolic",
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::Custom => "Custom",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutoDetect => "auto",
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Claude => "claude",
            Self::Nvidia => "nvidia",
            Self::Groq => "groq",
            Self::DeepSeek => "deepseek",
            Self::OpenRouter => "openrouter",
            Self::Xai => "xai",
            Self::Mistral => "mistral",
            Self::Together => "together",
            Self::Perplexity => "perplexity",
            Self::GitHubModels => "github_models",
            Self::Cerebras => "cerebras",
            Self::Fireworks => "fireworks",
            Self::SambaNova => "sambanova",
            Self::Cohere => "cohere",
            Self::Qwen => "qwen",
            Self::HuggingFace => "huggingface",
            Self::SiliconFlow => "siliconflow",
            Self::Hyperbolic => "hyperbolic",
            Self::Ollama => "ollama",
            Self::LmStudio => "lmstudio",
            Self::Custom => "custom",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "gemini" => Self::Gemini,
            "openai" => Self::OpenAi,
            "claude" => Self::Claude,
            "nvidia" => Self::Nvidia,
            "groq" => Self::Groq,
            "deepseek" => Self::DeepSeek,
            "openrouter" => Self::OpenRouter,
            "xai" => Self::Xai,
            "mistral" => Self::Mistral,
            "together" => Self::Together,
            "perplexity" => Self::Perplexity,
            "github_models" => Self::GitHubModels,
            "cerebras" => Self::Cerebras,
            "fireworks" => Self::Fireworks,
            "sambanova" => Self::SambaNova,
            "cohere" => Self::Cohere,
            "qwen" => Self::Qwen,
            "huggingface" => Self::HuggingFace,
            "siliconflow" => Self::SiliconFlow,
            "hyperbolic" => Self::Hyperbolic,
            "ollama" => Self::Ollama,
            "lmstudio" => Self::LmStudio,
            "custom" => Self::Custom,
            _ => Self::AutoDetect,
        }
    }

    pub fn is_local(self) -> bool {
        matches!(self, Self::Ollama | Self::LmStudio)
    }

    pub fn local_port(self) -> Option<u16> {
        match self {
            Self::Ollama => Some(11434),
            Self::LmStudio => Some(1234),
            _ => None,
        }
    }

    pub fn key_hint(self) -> &'static str {
        match self {
            Self::AutoDetect => "Paste any API key (AIza..., sk-..., sk-ant-..., gsk_..., nvapi-...)",
            Self::Gemini => "Google AI Studio key (starts with AIza...)",
            Self::OpenAi => "OpenAI API key (starts with sk-...)",
            Self::Claude => "Anthropic API key (starts with sk-ant-...)",
            Self::Nvidia => "NVIDIA NIM API key (starts with nvapi-...)",
            Self::Groq => "Groq API key (starts with gsk_...)",
            Self::DeepSeek => "DeepSeek API key (starts with sk-...)",
            Self::OpenRouter => "OpenRouter API key (starts with sk-or-...)",
            Self::Xai => "xAI API key (starts with xai-...)",
            Self::Mistral => "Mistral AI API key",
            Self::Together => "Together AI API key",
            Self::Perplexity => "Perplexity API key (starts with pplx-...)",
            Self::GitHubModels => "GitHub Personal Access Token (ghp_... or github_pat_...)",
            Self::Cerebras => "Cerebras API key (starts with csk-...)",
            Self::Fireworks => "Fireworks AI API key (starts with fw_...)",
            Self::SambaNova => "SambaNova Cloud API key",
            Self::Cohere => "Cohere API key",
            Self::Qwen => "Alibaba DashScope API key (starts with sk-...)",
            Self::HuggingFace => "Hugging Face Access Token (starts with hf_...)",
            Self::SiliconFlow => "SiliconFlow API key (starts with sk-...)",
            Self::Hyperbolic => "Hyperbolic API key",
            Self::Ollama => "Optional (not required for local Ollama)",
            Self::LmStudio => "Optional (not required for local LM Studio)",
            Self::Custom => "Bearer token / API key (optional if local)",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::AutoDetect | Self::Gemini => "gemini-2.5-flash",
            Self::OpenAi => "gpt-4.1-mini",
            Self::Claude => "claude-sonnet-4-20250514",
            Self::Nvidia => "meta/llama-3.3-70b-instruct",
            Self::Groq => "llama-3.3-70b-versatile",
            Self::DeepSeek => "deepseek-chat",
            Self::OpenRouter => "google/gemini-2.5-flash",
            Self::Xai => "grok-3-mini",
            Self::Mistral => "codestral-latest",
            Self::Together => "Qwen/Qwen2.5-Coder-32B-Instruct",
            Self::Perplexity => "sonar-pro",
            Self::GitHubModels => "gpt-4o-mini",
            Self::Cerebras => "llama-3.3-70b",
            Self::Fireworks => "accounts/fireworks/models/qwen2p5-coder-32b-instruct",
            Self::SambaNova => "Meta-Llama-3.3-70B-Instruct",
            Self::Cohere => "command-a-03-2025",
            Self::Qwen => "qwen2.5-coder-32b-instruct",
            Self::HuggingFace => "Qwen/Qwen2.5-Coder-32B-Instruct",
            Self::SiliconFlow => "deepseek-ai/DeepSeek-V3",
            Self::Hyperbolic => "Qwen/Qwen2.5-Coder-32B-Instruct",
            Self::Ollama => "qwen2.5-coder:7b",
            Self::LmStudio => "local-model",
            Self::Custom => "gpt-4o-mini",
        }
    }

    /// Comprehensive curated model catalog for all 24 providers.
    pub fn preset_models(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::AutoDetect | Self::Gemini => &[
                ("gemini-2.5-flash", "Fast & smart (Recommended)"),
                ("gemini-2.5-pro", "Best reasoning & complex C code"),
                ("gemini-2.5-flash-lite", "Ultra-fast & lightweight"),
                ("gemini-2.0-flash", "Previous-gen fast model"),
                ("gemini-2.0-flash-lite", "Lightweight 2.0"),
                ("gemini-1.5-pro", "Stable long-context Pro"),
                ("gemini-1.5-flash", "Stable fast 1.5"),
                ("gemini-1.5-flash-8b", "Ultra-compact 8B"),
            ],
            Self::OpenAi => &[
                ("gpt-4.1", "Flagship coding & reasoning"),
                ("gpt-4.1-mini", "Fast, accurate & affordable"),
                ("gpt-4.1-nano", "Fastest lightweight GPT-4.1"),
                ("gpt-4o", "Omni flagship"),
                ("gpt-4o-mini", "Fast & low-cost"),
                ("o4-mini", "Fast reasoning model"),
                ("o3", "Deep reasoning model"),
                ("o3-mini", "Compact reasoning"),
                ("o1", "Classic reasoning flagship"),
            ],
            Self::Claude => &[
                ("claude-sonnet-4-20250514", "Best balance for coding"),
                ("claude-opus-4-20250514", "Most capable reasoning"),
                ("claude-3-7-sonnet-20250219", "Hybrid reasoning Sonnet"),
                ("claude-3-5-sonnet-20241022", "Classic coding favorite"),
                ("claude-3-5-haiku-20241022", "Fast & compact Haiku"),
                ("claude-3-opus-20240229", "Claude 3 Opus"),
            ],
            Self::Nvidia => &[
                ("meta/llama-3.3-70b-instruct", "Strong general & C coding"),
                ("qwen/qwen2.5-coder-32b-instruct", "Dedicated coding specialist"),
                ("deepseek-ai/deepseek-r1", "Deep reasoning model"),
                ("deepseek-ai/deepseek-v3", "DeepSeek V3"),
                ("nvidia/llama-3.1-nemotron-70b-instruct", "NVIDIA Nemotron 70B"),
                ("nvidia/llama-3.3-nemotron-super-49b-v1", "Nemotron Super 49B"),
                ("mistralai/codestral-22b-instruct-v0.1", "Codestral 22B"),
                ("google/gemma-2-27b-it", "Gemma 2 27B"),
                ("meta/llama-3.1-405b-instruct", "Llama 3.1 405B"),
            ],
            Self::Groq => &[
                ("llama-3.3-70b-versatile", "Fast 70B versatile"),
                ("qwen-qwq-32b", "Fast reasoning QwQ 32B"),
                ("deepseek-r1-distill-llama-70b", "DeepSeek R1 Distill 70B"),
                ("meta-llama/llama-4-scout-17b-16e-instruct", "Llama 4 Scout 17B"),
                ("meta-llama/llama-4-maverick-17b-128e-instruct", "Llama 4 Maverick"),
                ("llama-3.1-8b-instant", "Instant lightweight 8B"),
                ("gemma2-9b-it", "Gemma 2 9B"),
                ("mixtral-8x7b-32768", "Mixtral 8x7B 32k"),
            ],
            Self::DeepSeek => &[
                ("deepseek-chat", "DeepSeek-V3 (Fast & strong)"),
                ("deepseek-reasoner", "DeepSeek-R1 (Step-by-step reasoning)"),
            ],
            Self::OpenRouter => &[
                ("google/gemini-2.5-flash", "Gemini 2.5 Flash"),
                ("google/gemini-2.5-pro", "Gemini 2.5 Pro"),
                ("anthropic/claude-sonnet-4", "Claude Sonnet 4"),
                ("anthropic/claude-3.7-sonnet", "Claude 3.7 Sonnet"),
                ("openai/gpt-4.1", "OpenAI GPT-4.1"),
                ("openai/gpt-4.1-mini", "OpenAI GPT-4.1 Mini"),
                ("openai/gpt-4o", "OpenAI GPT-4o"),
                ("deepseek/deepseek-chat-v3-0324:free", "DeepSeek V3 (Free tier)"),
                ("deepseek/deepseek-r1:free", "DeepSeek R1 (Free tier)"),
                ("qwen/qwen-2.5-coder-32b-instruct:free", "Qwen 2.5 Coder 32B (Free)"),
                ("meta-llama/llama-3.3-70b-instruct:free", "Llama 3.3 70B (Free)"),
                ("mistralai/devstral-small:free", "Devstral Small (Free)"),
            ],
            Self::Xai => &[
                ("grok-3", "Flagship Grok 3"),
                ("grok-3-mini", "Fast reasoning Grok 3 Mini"),
                ("grok-3-fast", "High-speed Grok 3"),
                ("grok-3-mini-fast", "Ultra-fast Grok 3 Mini"),
                ("grok-2-latest", "Grok 2"),
            ],
            Self::Mistral => &[
                ("codestral-latest", "Dedicated coding model"),
                ("devstral-small-2505", "Software engineering specialist"),
                ("mistral-large-latest", "Flagship Mistral Large"),
                ("mistral-medium-latest", "Balanced Mistral Medium"),
                ("mistral-small-latest", "Fast & compact"),
                ("ministral-8b-latest", "Lightweight 8B"),
            ],
            Self::Together => &[
                ("Qwen/Qwen2.5-Coder-32B-Instruct", "Qwen 2.5 Coder 32B"),
                ("meta-llama/Llama-3.3-70B-Instruct-Turbo", "Llama 3.3 70B Turbo"),
                ("meta-llama/Llama-4-Maverick-17B-128E-Instruct-FP8", "Llama 4 Maverick"),
                ("deepseek-ai/DeepSeek-R1", "DeepSeek R1"),
                ("deepseek-ai/DeepSeek-V3", "DeepSeek V3"),
                ("Qwen/QwQ-32B", "Qwen QwQ 32B Reasoning"),
            ],
            Self::Perplexity => &[
                ("sonar-pro", "Advanced search-grounded"),
                ("sonar", "Fast search-grounded"),
                ("sonar-reasoning-pro", "Deep reasoning + search"),
                ("sonar-reasoning", "Reasoning + search"),
                ("r1-1776", "Offline DeepSeek R1"),
            ],
            Self::GitHubModels => &[
                ("gpt-4o-mini", "OpenAI GPT-4o Mini"),
                ("gpt-4o", "OpenAI GPT-4o"),
                ("gpt-4.1", "OpenAI GPT-4.1"),
                ("gpt-4.1-mini", "OpenAI GPT-4.1 Mini"),
                ("Meta-Llama-3.3-70B-Instruct", "Llama 3.3 70B"),
                ("DeepSeek-R1", "DeepSeek R1"),
                ("DeepSeek-V3-0324", "DeepSeek V3"),
                ("Codestral-2501", "Mistral Codestral"),
            ],
            Self::Cerebras => &[
                ("llama-3.3-70b", "Ultra-fast Llama 3.3 70B"),
                ("qwen-3-32b", "Qwen 3 32B"),
                ("llama-4-scout-17b-16e-instruct", "Llama 4 Scout 17B"),
                ("llama3.1-8b", "Instant Llama 3.1 8B"),
            ],
            Self::Fireworks => &[
                ("accounts/fireworks/models/qwen2p5-coder-32b-instruct", "Qwen 2.5 Coder 32B"),
                ("accounts/fireworks/models/deepseek-r1", "DeepSeek R1"),
                ("accounts/fireworks/models/deepseek-v3", "DeepSeek V3"),
                ("accounts/fireworks/models/llama-v3p3-70b-instruct", "Llama 3.3 70B"),
                ("accounts/fireworks/models/qwen3-235b-a22b", "Qwen 3 235B MoE"),
            ],
            Self::SambaNova => &[
                ("Meta-Llama-3.3-70B-Instruct", "Llama 3.3 70B"),
                ("DeepSeek-R1", "DeepSeek R1"),
                ("DeepSeek-V3-0324", "DeepSeek V3"),
                ("Qwen2.5-Coder-32B-Instruct", "Qwen 2.5 Coder 32B"),
                ("Meta-Llama-3.1-405B-Instruct", "Llama 3.1 405B"),
                ("QwQ-32B", "QwQ 32B Reasoning"),
            ],
            Self::Cohere => &[
                ("command-a-03-2025", "Flagship Command A"),
                ("command-r-plus-08-2024", "Command R+"),
                ("command-r-08-2024", "Command R"),
                ("command-r7b-12-2024", "Fast Command R7B"),
            ],
            Self::Qwen => &[
                ("qwen2.5-coder-32b-instruct", "Qwen 2.5 Coder 32B"),
                ("qwen-max", "Flagship Qwen Max"),
                ("qwen-plus", "Balanced Qwen Plus"),
                ("qwen-turbo", "Fast Qwen Turbo"),
                ("qwq-32b", "QwQ 32B Reasoning"),
            ],
            Self::HuggingFace => &[
                ("Qwen/Qwen2.5-Coder-32B-Instruct", "Qwen 2.5 Coder 32B"),
                ("deepseek-ai/DeepSeek-R1", "DeepSeek R1"),
                ("deepseek-ai/DeepSeek-V3-0324", "DeepSeek V3"),
                ("meta-llama/Llama-3.3-70B-Instruct", "Llama 3.3 70B"),
                ("mistralai/Mistral-Small-24B-Instruct-2501", "Mistral Small 24B"),
            ],
            Self::SiliconFlow => &[
                ("deepseek-ai/DeepSeek-V3", "DeepSeek V3"),
                ("deepseek-ai/DeepSeek-R1", "DeepSeek R1"),
                ("Qwen/Qwen2.5-Coder-32B-Instruct", "Qwen 2.5 Coder 32B"),
                ("Qwen/Qwen3-32B", "Qwen 3 32B"),
            ],
            Self::Hyperbolic => &[
                ("Qwen/Qwen2.5-Coder-32B-Instruct", "Qwen 2.5 Coder 32B"),
                ("deepseek-ai/DeepSeek-R1", "DeepSeek R1"),
                ("deepseek-ai/DeepSeek-V3", "DeepSeek V3"),
                ("meta-llama/Llama-3.3-70B-Instruct", "Llama 3.3 70B"),
            ],
            Self::Ollama => &[
                ("qwen2.5-coder:7b", "Best local 7B coder"),
                ("qwen2.5-coder:14b", "Strong local 14B coder"),
                ("qwen2.5-coder:32b", "Pro local 32B coder"),
                ("deepseek-coder-v2:latest", "DeepSeek Coder V2"),
                ("deepseek-r1:8b", "Local DeepSeek R1 8B"),
                ("llama3.2:latest", "Meta Llama 3.2"),
                ("codellama:7b", "CodeLlama 7B"),
                ("gemma3:latest", "Google Gemma 3"),
            ],
            Self::LmStudio => &[
                ("local-model", "Currently loaded LM Studio model"),
            ],
            Self::Custom => &[
                ("gpt-4o-mini", "Default OpenAI-compatible model"),
            ],
        }
    }

    pub fn default_endpoint(self) -> &'static str {
        match self {
            Self::Nvidia => "https://integrate.api.nvidia.com/v1/chat/completions",
            Self::OpenAi => "https://api.openai.com/v1/chat/completions",
            Self::Groq => "https://api.groq.com/openai/v1/chat/completions",
            Self::DeepSeek => "https://api.deepseek.com/chat/completions",
            Self::OpenRouter => "https://openrouter.ai/api/v1/chat/completions",
            Self::Xai => "https://api.x.ai/v1/chat/completions",
            Self::Mistral => "https://api.mistral.ai/v1/chat/completions",
            Self::Together => "https://api.together.xyz/v1/chat/completions",
            Self::Perplexity => "https://api.perplexity.ai/chat/completions",
            Self::GitHubModels => "https://models.inference.ai.azure.com/chat/completions",
            Self::Cerebras => "https://api.cerebras.ai/v1/chat/completions",
            Self::Fireworks => "https://api.fireworks.ai/inference/v1/chat/completions",
            Self::SambaNova => "https://api.sambanova.ai/v1/chat/completions",
            Self::Cohere => "https://api.cohere.ai/compatibility/v1/chat/completions",
            Self::Qwen => "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/chat/completions",
            Self::HuggingFace => "https://router.huggingface.co/v1/chat/completions",
            Self::SiliconFlow => "https://api.siliconflow.com/v1/chat/completions",
            Self::Hyperbolic => "https://api.hyperbolic.xyz/v1/chat/completions",
            Self::Ollama => "http://localhost:11434/v1/chat/completions",
            Self::LmStudio => "http://localhost:1234/v1/chat/completions",
            _ => "",
        }
    }

    pub fn models_endpoint(self) -> &'static str {
        match self {
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/models",
            Self::Claude => "https://api.anthropic.com/v1/models",
            Self::OpenAi => "https://api.openai.com/v1/models",
            Self::Nvidia => "https://integrate.api.nvidia.com/v1/models",
            Self::Groq => "https://api.groq.com/openai/v1/models",
            Self::DeepSeek => "https://api.deepseek.com/models",
            Self::OpenRouter => "https://openrouter.ai/api/v1/models",
            Self::Xai => "https://api.x.ai/v1/models",
            Self::Mistral => "https://api.mistral.ai/v1/models",
            Self::Together => "https://api.together.xyz/v1/models",
            Self::Cerebras => "https://api.cerebras.ai/v1/models",
            Self::Fireworks => "https://api.fireworks.ai/inference/v1/models",
            Self::SambaNova => "https://api.sambanova.ai/v1/models",
            Self::Cohere => "https://api.cohere.ai/compatibility/v1/models",
            Self::Qwen => "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/models",
            Self::HuggingFace => "https://router.huggingface.co/v1/models",
            Self::SiliconFlow => "https://api.siliconflow.com/v1/models",
            Self::Hyperbolic => "https://api.hyperbolic.xyz/v1/models",
            Self::Ollama => "http://localhost:11434/api/tags",
            Self::LmStudio => "http://localhost:1234/v1/models",
            _ => "",
        }
    }

    /// Infers the actual provider when `AutoDetect` is selected.
    /// Returns `None` if no API key and no custom URL is configured — NEVER silently defaults to Ollama.
    pub fn resolve(self, api_key: &str, custom_url: &str) -> Option<Self> {
        if self != Self::AutoDetect {
            return Some(self);
        }
        let k = api_key.trim();
        if k.is_empty() {
            if !custom_url.trim().is_empty() {
                return Some(Self::Custom);
            }
            return None;
        }
        if k.starts_with("AIza") {
            Some(Self::Gemini)
        } else if k.starts_with("sk-ant-") {
            Some(Self::Claude)
        } else if k.starts_with("nvapi-") {
            Some(Self::Nvidia)
        } else if k.starts_with("gsk_") {
            Some(Self::Groq)
        } else if k.starts_with("sk-or-") {
            Some(Self::OpenRouter)
        } else if k.starts_with("xai-") {
            Some(Self::Xai)
        } else if k.starts_with("pplx-") {
            Some(Self::Perplexity)
        } else if k.starts_with("ghp_") || k.starts_with("github_pat_") {
            Some(Self::GitHubModels)
        } else if k.starts_with("csk-") {
            Some(Self::Cerebras)
        } else if k.starts_with("fw_") {
            Some(Self::Fireworks)
        } else if k.starts_with("hf_") {
            Some(Self::HuggingFace)
        } else if !custom_url.trim().is_empty() {
            Some(Self::Custom)
        } else {
            Some(Self::OpenAi)
        }
    }
}

#[derive(Clone)]
pub struct AiConfig {
    pub provider: AiProvider,
    pub api_key: String,
    pub saved_keys: std::collections::BTreeMap<String, String>,
    pub model: String,
    pub custom_url: String,
    pub auto_fill: bool,
    pub auto_explain_errors: bool,
    pub auto_fix_errors: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProvider::AutoDetect,
            api_key: String::new(),
            saved_keys: std::collections::BTreeMap::new(),
            model: String::new(),
            custom_url: String::new(),
            auto_fill: false,
            auto_explain_errors: false,
            auto_fix_errors: false,
        }
    }
}

impl AiConfig {
    pub fn effective_provider(&self) -> Option<AiProvider> {
        self.provider.resolve(&self.api_key, &self.custom_url)
    }

    pub fn effective_model(&self) -> String {
        let m = self.model.trim();
        if m.is_empty() {
            self.effective_provider()
                .map(|p| p.default_model())
                .unwrap_or("gemini-2.5-flash")
                .to_string()
        } else {
            m.to_string()
        }
    }

    pub fn key_slot(&self) -> String {
        self.effective_provider()
            .unwrap_or(self.provider)
            .as_str()
            .to_string()
    }

    pub fn is_current_key_saved(&self) -> bool {
        if self.provider.is_local() {
            return true;
        }
        let k = self.api_key.trim();
        if k.is_empty() {
            return false;
        }
        let slot = self.key_slot();
        self.saved_keys
            .get(&slot)
            .map(|v| v.trim() == k)
            .unwrap_or(false)
            || self
                .saved_keys
                .get(self.provider.as_str())
                .map(|v| v.trim() == k)
                .unwrap_or(false)
    }

    pub fn load_key_for_provider(&mut self, prov: AiProvider) {
        self.api_key = self
            .saved_keys
            .get(prov.as_str())
            .cloned()
            .unwrap_or_default();
    }

    pub fn save_current_key(&mut self) {
        let k = self.api_key.trim().to_string();
        self.api_key = k.clone();
        if !k.is_empty() {
            let slot = self.key_slot();
            self.saved_keys.insert(slot, k.clone());
            if self.provider != AiProvider::AutoDetect {
                self.saved_keys
                    .insert(self.provider.as_str().to_string(), k);
            }
        }
    }

    /// True if credentials/endpoint are filled in (for local servers, `AiState::is_ready` also verifies server reachability).
    pub fn has_credentials(&self) -> bool {
        match self.effective_provider() {
            None => false,
            Some(AiProvider::Ollama) | Some(AiProvider::LmStudio) => true,
            Some(AiProvider::Custom) => !self.custom_url.trim().is_empty(),
            Some(_) => !self.api_key.trim().is_empty(),
        }
    }
}

// ───────────────────────────── Chat State & Actions ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(Clone)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub text: String,
    pub is_error: bool,
}

pub enum AiResponseKind {
    Normal,
    AutoFixError,
    ExplainError,
}

pub struct AiState {
    pub panel_open: bool,
    pub config: AiConfig,
    pub show_key: bool,
    pub input: String,
    pub messages: Vec<ChatMessage>,
    pub busy: bool,
    pub cancel_flag: Arc<AtomicBool>,
    pub pending_kind: Option<AiResponseKind>,
    pub last_backup_code: Option<(PathBuf, String)>,
    pub fetched_models: Vec<String>,
    pub fetching_models: bool,
    pub models_status: String,
    pub model_filter: String,
    pub local_server_online: Option<bool>,
    pub testing_connection: bool,
    pub test_result: Option<(bool, String)>,
}

impl Default for AiState {
    fn default() -> Self {
        Self {
            panel_open: false,
            config: AiConfig::default(),
            show_key: false,
            input: String::new(),
            messages: vec![ChatMessage {
                role: ChatRole::System,
                text: "AI Assistant is ready to help you write, debug, optimize, and explain C programs.\n\nChoose any provider (Gemini, OpenAI, Claude, NVIDIA NIM, Groq, DeepSeek, OpenRouter, xAI, Mistral, Together, Perplexity, GitHub Models, or Local) in **Settings -> AI Assistant**."
                    .into(),
                is_error: false,
            }],
            busy: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            pending_kind: None,
            last_backup_code: None,
            fetched_models: Vec::new(),
            fetching_models: false,
            models_status: String::new(),
            model_filter: String::new(),
            local_server_online: None,
            testing_connection: false,
            test_result: None,
        }
    }
}

impl AiState {
    /// Returns true ONLY when the selected provider is genuinely ready to accept requests.
    /// Never falsely reports a local server as ready when no localhost server is running.
    pub fn is_ready(&self) -> bool {
        match self.config.effective_provider() {
            None => false,
            Some(p) if p.is_local() => self.local_server_online == Some(true),
            Some(AiProvider::Custom) => !self.config.custom_url.trim().is_empty(),
            Some(_) => !self.config.api_key.trim().is_empty(),
        }
    }

    pub fn status_summary(&self) -> (String, StatusTone) {
        match self.config.effective_provider() {
            None => (
                "Not configured — select a provider & paste an API key".to_string(),
                StatusTone::Warn,
            ),
            Some(p) if p.is_local() => match self.local_server_online {
                Some(true) => (
                    format!("Connected ({} • {})", p.short_label(), self.config.effective_model()),
                    StatusTone::Ok,
                ),
                Some(false) => (
                    format!(
                        "{} not detected on localhost:{} — start the server or choose a cloud provider",
                        p.short_label(),
                        p.local_port().unwrap_or(11434)
                    ),
                    StatusTone::Err,
                ),
                None => (
                    format!(
                        "{} selected — click 'Fetch Models' or 'Test Connection' to check localhost:{}",
                        p.short_label(),
                        p.local_port().unwrap_or(11434)
                    ),
                    StatusTone::Warn,
                ),
            },
            Some(AiProvider::Custom) => {
                if self.config.custom_url.trim().is_empty() {
                    ("Enter your Custom OpenAI-compatible Base URL".to_string(), StatusTone::Warn)
                } else {
                    (
                        format!("Ready (Custom • {})", self.config.effective_model()),
                        StatusTone::Ok,
                    )
                }
            }
            Some(p) => {
                if self.config.api_key.trim().is_empty() {
                    (format!("Enter your {} API key below", p.label()), StatusTone::Warn)
                } else {
                    (
                        format!("Ready ({} • {})", p.short_label(), self.config.effective_model()),
                        StatusTone::Ok,
                    )
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Ok,
    Warn,
    Err,
}

pub enum AiUiAction {
    SendPrompt(String, AiResponseKind),
    StopGeneration,
    ApplyCodeToActiveFile(String),
    UndoLastAutoFill,
    OpenSettings,
    ClearChat,
    FetchModels,
    ModelChanged,
}

#[derive(Default)]
pub struct AiSettingsOut {
    pub changed: bool,
    pub fetch_models: bool,
    pub test_connection: bool,
}

// ───────────────────────────── Settings UI Section ─────────────────────────────

/// Draws the redesigned AI Assistant configuration tab inside the Settings window.
pub fn draw_ai_settings_ui(ui: &mut egui::Ui, ai: &mut AiState, is_dark: bool) -> AiSettingsOut {
    let mut out = AiSettingsOut::default();

    let (card_bg, card_border, muted_col, accent_blue) = if is_dark {
        (
            Color32::from_rgb(28, 32, 42),
            Color32::from_rgb(48, 55, 70),
            Color32::from_rgb(148, 158, 174),
            Color32::from_rgb(56, 130, 246),
        )
    } else {
        (
            Color32::from_rgb(248, 250, 253),
            Color32::from_rgb(214, 220, 232),
            Color32::from_rgb(100, 110, 126),
            Color32::from_rgb(37, 99, 235),
        )
    };

    // ── Status Banner ──
    let (status_txt, tone) = ai.status_summary();
    let (pill_bg, pill_stroke, pill_fg) = match tone {
        StatusTone::Ok => {
            if is_dark {
                (
                    Color32::from_rgb(22, 52, 36),
                    Color32::from_rgb(46, 130, 78),
                    Color32::from_rgb(130, 232, 160),
                )
            } else {
                (
                    Color32::from_rgb(232, 250, 238),
                    Color32::from_rgb(72, 170, 102),
                    Color32::from_rgb(20, 118, 52),
                )
            }
        }
        StatusTone::Warn => {
            if is_dark {
                (
                    Color32::from_rgb(54, 42, 20),
                    Color32::from_rgb(175, 128, 42),
                    Color32::from_rgb(245, 202, 112),
                )
            } else {
                (
                    Color32::from_rgb(255, 247, 224),
                    Color32::from_rgb(215, 162, 45),
                    Color32::from_rgb(145, 92, 8),
                )
            }
        }
        StatusTone::Err => {
            if is_dark {
                (
                    Color32::from_rgb(62, 26, 30),
                    Color32::from_rgb(185, 68, 72),
                    Color32::from_rgb(250, 135, 135),
                )
            } else {
                (
                    Color32::from_rgb(255, 236, 236),
                    Color32::from_rgb(210, 82, 82),
                    Color32::from_rgb(175, 32, 32),
                )
            }
        }
    };

    egui::Frame::none()
        .fill(pill_bg)
        .stroke(Stroke::new(1.0_f32, pill_stroke))
        .rounding(8.0)
        .inner_margin(Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(status_txt).small().strong().color(pill_fg));
        });

    ui.add_space(10.0);

    // ── Card 1: Provider & Credentials ──
    egui::Frame::none()
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, card_border))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Provider & Authentication").size(14.5).strong());
            ui.add_space(6.0);

            // Quick provider pills
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for p in AiProvider::QUICK_PICKS {
                    let sel = ai.config.provider == p
                        || (ai.config.provider == AiProvider::AutoDetect
                            && ai.config.effective_provider() == Some(p));
                    let has_saved = ai.config.saved_keys.contains_key(p.as_str());
                    let lbl = if has_saved {
                        format!("{} *", p.short_label())
                    } else {
                        p.short_label().to_string()
                    };
                    if ui
                        .selectable_label(sel, RichText::new(lbl).small())
                        .clicked()
                    {
                        ai.config.provider = p;
                        ai.config.load_key_for_provider(p);
                        ai.config.model = p.default_model().to_string();
                        ai.fetched_models.clear();
                        ai.models_status.clear();
                        ai.test_result = None;
                        ai.local_server_online = None;
                        out.changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("All Providers:").strong());
                let prev = ai.config.provider;
                egui::ComboBox::from_id_salt("ai_provider_combo")
                    .selected_text(ai.config.provider.label())
                    .width(290.0)
                    .show_ui(ui, |ui| {
                        for p in AiProvider::ALL {
                            ui.selectable_value(&mut ai.config.provider, p, p.label());
                        }
                    });
                if ai.config.provider != prev {
                    let next_p = ai.config.provider;
                    if next_p != AiProvider::AutoDetect {
                        ai.config.load_key_for_provider(next_p);
                        ai.config.model = next_p.default_model().to_string();
                    }
                    ai.fetched_models.clear();
                    ai.models_status.clear();
                    ai.test_result = None;
                    ai.local_server_online = None;
                    out.changed = true;
                    if next_p.is_local() {
                        out.fetch_models = true;
                    }
                }
            });

            let resolved = ai.config.effective_provider();
            let active_prov = resolved.unwrap_or(ai.config.provider);

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("API Key:").strong());
                ui.add_space(4.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut ai.config.api_key)
                        .password(!ai.show_key)
                        .hint_text(active_prov.key_hint())
                        .desired_width((ui.available_width() - 122.0).max(130.0)),
                );
                if r.changed() {
                    ai.test_result = None;
                }
                if ui
                    .small_button(if ai.show_key { "Hide" } else { "Show" })
                    .clicked()
                {
                    ai.show_key = !ai.show_key;
                }
                let can_save_key = !ai.config.api_key.trim().is_empty() || ai.config.provider.is_local();
                if ui
                    .add_enabled(
                        can_save_key,
                        egui::Button::new(
                            RichText::new("Save")
                                .small()
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(34, 139, 64))
                        .rounding(5.0),
                    )
                    .on_hover_text("Save selected provider and API key to built-in app file")
                    .clicked()
                {
                    ai.config.save_current_key();
                    out.changed = true;
                }
            });
            if ai.config.is_current_key_saved()
            {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(format!("Saved ({}) — stored in ai_credentials.dat", active_prov.short_label()))
                        .small()
                        .strong()
                        .color(if is_dark {
                            Color32::from_rgb(130, 232, 160)
                        } else {
                            Color32::from_rgb(20, 130, 55)
                        }),
                );
            } else if !ai.config.api_key.trim().is_empty() {
                ui.add_space(3.0);
                ui.label(
                    RichText::new("Unsaved — click Save to store provider and API key")
                        .small()
                        .color(if is_dark {
                            Color32::from_rgb(245, 200, 105)
                        } else {
                            Color32::from_rgb(175, 110, 12)
                        }),
                );
            }
            let cleaned_k = clean_api_key(&ai.config.api_key);
            if !cleaned_k.is_empty() {
                let expected_prefix = match active_prov {
                    AiProvider::Nvidia => Some(("nvapi-", "build.nvidia.com")),
                    AiProvider::Gemini => Some(("AIza", "aistudio.google.com")),
                    AiProvider::Groq => Some(("gsk_", "console.groq.com")),
                    AiProvider::Claude => Some(("sk-ant-", "console.anthropic.com")),
                    AiProvider::OpenRouter => Some(("sk-or-", "openrouter.ai")),
                    _ => None,
                };
                if let Some((pfx, site)) = expected_prefix {
                    if !cleaned_k.starts_with(pfx) {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!(
                                "Warning: {} keys normally start with '{pfx}' (get one from {site}).",
                                active_prov.short_label()
                            ))
                            .small()
                            .color(Color32::from_rgb(245, 130, 115)),
                        );
                    }
                }
            }

            if matches!(
                ai.config.provider,
                AiProvider::Custom | AiProvider::Ollama | AiProvider::LmStudio
            ) {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Base URL:").strong());
                    let hint = match ai.config.provider {
                        AiProvider::Ollama => "http://localhost:11434/v1/chat/completions",
                        AiProvider::LmStudio => "http://localhost:1234/v1/chat/completions",
                        _ => "https://your-api-host/v1/chat/completions",
                    };
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut ai.config.custom_url)
                                .hint_text(hint)
                                .desired_width(ui.available_width().max(180.0)),
                        )
                        .changed()
                    {
                        ai.test_result = None;
                        out.changed = true;
                    }
                });
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let can_fetch = ai.config.has_credentials() && !ai.fetching_models;
                if ui
                    .add_enabled(
                        can_fetch,
                        egui::Button::new(
                            RichText::new(if ai.fetching_models {
                                "Fetching Models..."
                            } else {
                                "Refresh Models from Provider"
                            })
                            .small()
                            .color(Color32::WHITE),
                        )
                        .fill(accent_blue)
                        .rounding(5.0),
                    )
                    .on_hover_text("Query the provider's live API for every model available on your account")
                    .clicked()
                {
                    out.fetch_models = true;
                }

                let can_test = ai.config.has_credentials() && !ai.testing_connection;
                if ui
                    .add_enabled(
                        can_test,
                        egui::Button::new(
                            RichText::new(if ai.testing_connection {
                                "Testing..."
                            } else {
                                "Test Connection"
                            })
                            .small(),
                        )
                        .rounding(5.0),
                    )
                    .clicked()
                {
                    out.test_connection = true;
                }
            });

            if let Some((ok, msg)) = &ai.test_result {
                ui.add_space(4.0);
                let col = if *ok {
                    if is_dark {
                        Color32::from_rgb(130, 232, 160)
                    } else {
                        Color32::from_rgb(20, 125, 55)
                    }
                } else if is_dark {
                    Color32::from_rgb(248, 130, 130)
                } else {
                    Color32::from_rgb(185, 35, 35)
                };
                ui.label(RichText::new(msg).small().color(col));
            }
        });

    ui.add_space(10.0);

    // ── Card 2: Model Selection (Curated + Live Fetched Models) ──
    egui::Frame::none()
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, card_border))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let active_prov = ai.config.effective_provider().unwrap_or(ai.config.provider);
            let presets = active_prov.preset_models();
            let total_available = if ai.fetched_models.is_empty() {
                presets.len()
            } else {
                ai.fetched_models.len()
            };

            ui.horizontal(|ui| {
                ui.label(RichText::new("Model Selection").size(14.5).strong());
                ui.label(
                    RichText::new(format!("({} models)", total_available))
                        .small()
                        .color(muted_col),
                );
            });
            ui.add_space(4.0);

            // Model dropdown selector
            let cur_model = ai.config.effective_model();
            ui.horizontal(|ui| {
                ui.label("Select Model:");
                egui::ComboBox::from_id_salt("ai_model_picker_combo")
                    .selected_text(&cur_model)
                    .width((ui.available_width() - 12.0).max(210.0))
                    .show_ui(ui, |ui| {
                        // Quick search filter inside dropdown
                        ui.add(
                            egui::TextEdit::singleline(&mut ai.model_filter)
                                .hint_text("Filter models...")
                                .desired_width(240.0),
                        );
                        ui.separator();
                        let q = ai.model_filter.trim().to_lowercase();

                        if !ai.fetched_models.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "Live from {} ({})",
                                    active_prov.short_label(),
                                    ai.fetched_models.len()
                                ))
                                .small()
                                .strong()
                                .color(accent_blue),
                            );
                            for m in &ai.fetched_models {
                                if !q.is_empty() && !m.to_lowercase().contains(&q) {
                                    continue;
                                }
                                let sel = cur_model == *m;
                                if ui.selectable_label(sel, m).clicked() {
                                    ai.config.model = m.clone();
                                    out.changed = true;
                                }
                            }
                            ui.separator();
                        }

                        ui.label(
                            RichText::new(format!("Recommended for {}", active_prov.short_label()))
                                .small()
                                .strong()
                                .color(muted_col),
                        );
                        for (id, desc) in presets {
                            if !q.is_empty()
                                && !id.to_lowercase().contains(&q)
                                && !desc.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            let sel = cur_model == *id;
                            let lbl = format!("{id}  —  {desc}");
                            if ui.selectable_label(sel, lbl).clicked() {
                                ai.config.model = (*id).to_string();
                                out.changed = true;
                            }
                        }
                    });
            });

            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label("Custom ID:  ");
                let hint = format!("Default: {}", active_prov.default_model());
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut ai.config.model)
                            .hint_text(hint)
                            .desired_width(ui.available_width().max(180.0)),
                    )
                    .changed()
                {
                    out.changed = true;
                }
            });

            if !ai.models_status.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&ai.models_status).small().color(muted_col));
            }
        });

    ui.add_space(10.0);

    // ── Card 3: Coding Automation ──
    egui::Frame::none()
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, card_border))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Coding Automation").size(14.5).strong());
            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut ai.config.auto_fill,
                    "Auto-fill & format active C file from AI code replies",
                )
                .changed()
            {
                out.changed = true;
            }
            if ui
                .checkbox(
                    &mut ai.config.auto_explain_errors,
                    "Auto-explain compiler & runtime errors in AI chat",
                )
                .changed()
            {
                out.changed = true;
            }
            if ui
                .checkbox(
                    &mut ai.config.auto_fix_errors,
                    "Auto-rectify active C file when compiler/runtime errors occur",
                )
                .changed()
            {
                out.changed = true;
            }
        });

    out
}

// ───────────────────────────── Styled AI Chatbox UI ─────────────────────────────

pub fn draw_ai_chat_panel(
    ui: &mut egui::Ui,
    ai: &mut AiState,
    has_active_file: bool,
    active_file_name: Option<&str>,
    has_recent_error: bool,
    is_dark: bool,
    code_font: &FontId,
    border_cfg: &BorderConfig,
) -> Option<AiUiAction> {
    let mut action: Option<AiUiAction> = None;
    // Capture a stable inner width once so child frames/inputs NEVER push SidePanel wider on mouse move
    let stable_w = (ui.available_width() - 4.0).max(180.0);

    let (
        header_sub,
        user_bg,
        user_border,
        user_fg,
        asst_bg,
        asst_border,
        sys_bg,
        err_bg,
        code_bg,
        code_border,
        muted_col,
        accent_blue,
        chat_idle_border,
        composer_bg,
        composer_border,
    ) = if is_dark {
        (
            Color32::from_rgb(130, 206, 255),
            Color32::from_rgb(0, 92, 75),
            Color32::from_rgb(18, 126, 104),
            Color32::from_rgb(236, 247, 244),
            Color32::from_rgb(24, 28, 37),
            Color32::from_rgb(48, 56, 72),
            Color32::from_rgb(22, 26, 34),
            Color32::from_rgb(60, 24, 29),
            Color32::from_rgb(15, 18, 24),
            Color32::from_rgb(56, 64, 80),
            Color32::from_rgb(148, 158, 174),
            Color32::from_rgb(56, 130, 246),
            Color32::from_rgb(42, 47, 58),
            Color32::from_rgb(17, 20, 27),
            Color32::from_rgb(56, 65, 82),
        )
    } else {
        (
            Color32::from_rgb(24, 92, 188),
            Color32::from_rgb(217, 253, 211),
            Color32::from_rgb(168, 224, 160),
            Color32::from_rgb(18, 36, 22),
            Color32::from_rgb(249, 251, 254),
            Color32::from_rgb(214, 222, 234),
            Color32::from_rgb(241, 244, 249),
            Color32::from_rgb(255, 234, 234),
            Color32::from_rgb(244, 247, 252),
            Color32::from_rgb(200, 208, 222),
            Color32::from_rgb(100, 110, 126),
            Color32::from_rgb(37, 99, 235),
            Color32::from_rgb(210, 216, 226),
            Color32::WHITE,
            Color32::from_rgb(196, 204, 218),
        )
    };

    // ── Header ──
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("AI ASSISTANT").small().strong());
        let is_ready = ai.is_ready();
        let badge = match ai.config.effective_provider() {
            Some(p) if is_ready => p.short_label().to_uppercase(),
            Some(p) if p.is_local() => "LOCAL OFFLINE".to_string(),
            _ => "SETUP".to_string(),
        };
        let badge_col = if is_ready {
            header_sub
        } else {
            Color32::from_rgb(235, 178, 68)
        };
        ui.label(RichText::new(format!("[{badge}]")).small().strong().color(badge_col));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("X")
                .on_hover_text("Close AI Chat")
                .clicked()
            {
                ai.panel_open = false;
            }
            if ui
                .small_button("Setup")
                .on_hover_text("Configure AI Provider, API Key & Models")
                .clicked()
            {
                action = Some(AiUiAction::OpenSettings);
            }
            if ui
                .small_button("Clear")
                .on_hover_text("Clear conversation")
                .clicked()
            {
                action = Some(AiUiAction::ClearChat);
            }
        });
    });

    // Quick inline model switcher row
    if let Some(prov) = ai.config.effective_provider() {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Model:").small().color(muted_col));
            let cur_model = ai.config.effective_model();
            let presets = prov.preset_models();
            egui::ComboBox::from_id_salt("ai_chat_inline_model")
                .selected_text(RichText::new(&cur_model).small())
                .width((stable_w - 92.0).clamp(100.0, 240.0))
                .show_ui(ui, |ui| {
                    if !ai.fetched_models.is_empty() {
                        for m in &ai.fetched_models {
                            if ui.selectable_label(cur_model == *m, m).clicked() {
                                ai.config.model = m.clone();
                                action = Some(AiUiAction::ModelChanged);
                            }
                        }
                        ui.separator();
                    }
                    for (id, desc) in presets {
                        let lbl = format!("{id}  ({desc})");
                        if ui.selectable_label(cur_model == *id, lbl).clicked() {
                            ai.config.model = (*id).to_string();
                            action = Some(AiUiAction::ModelChanged);
                        }
                    }
                });
            if ui
                .add_enabled(!ai.fetching_models, egui::Button::new("Refresh").small())
                .on_hover_text("Fetch all live models from provider")
                .clicked()
            {
                action = Some(AiUiAction::FetchModels);
            }
        });
    }

    // Context bar (active file + Auto-fill toggle + Undo)
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        if let Some(fname) = active_file_name {
            ui.label(RichText::new(format!("File: {fname}")).small().color(muted_col));
        } else {
            ui.label(RichText::new("No file open").small().color(muted_col));
        }
        if ui
            .checkbox(&mut ai.config.auto_fill, RichText::new("Auto-fill").small())
            .changed()
        {
            action = Some(AiUiAction::ModelChanged);
        }
        if ai.last_backup_code.is_some() {
            if ui
                .small_button("Undo AI Edit")
                .on_hover_text("Restore file to before last AI edit")
                .clicked()
            {
                action = Some(AiUiAction::UndoLastAutoFill);
            }
        }
    });
    ui.separator();

    // Setup / offline callout
    let is_ready = ai.is_ready();
    if !is_ready {
        let (title, body) = match ai.config.effective_provider() {
            Some(p) if p.is_local() => (
                format!("{} is not running locally", p.short_label()),
                format!(
                    "No local AI server responded on localhost:{}. Start {} or switch to a cloud provider (Gemini, OpenAI, Claude, Groq, DeepSeek, NVIDIA, OpenRouter).",
                    p.local_port().unwrap_or(11434),
                    p.short_label()
                ),
            ),
            _ => (
                "Configure an AI Provider to get started".to_string(),
                "Choose from 15+ providers (Gemini, OpenAI, Claude, NVIDIA NIM, Groq, DeepSeek, OpenRouter, xAI, Mistral, and more) in Settings."
                    .to_string(),
            ),
        };
        egui::Frame::none()
            .fill(if is_dark {
                Color32::from_rgb(48, 38, 22)
            } else {
                Color32::from_rgb(255, 247, 224)
            })
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(208, 152, 48)))
            .rounding(8.0)
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.label(RichText::new(title).small().strong());
                ui.add_space(2.0);
                ui.label(RichText::new(body).small());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Open AI Settings")
                                    .small()
                                    .color(Color32::WHITE),
                            )
                            .fill(accent_blue)
                            .rounding(5.0),
                        )
                        .clicked()
                    {
                        action = Some(AiUiAction::OpenSettings);
                    }
                    if ai.config.effective_provider().map(|p| p.is_local()).unwrap_or(false) {
                        if ui
                            .add_enabled(
                                !ai.fetching_models,
                                egui::Button::new(RichText::new("Retry Local Check").small())
                                    .rounding(5.0),
                            )
                            .clicked()
                        {
                            action = Some(AiUiAction::FetchModels);
                        }
                    }
                });
            });
        ui.add_space(4.0);
    }

    // Reserve compact bottom space so 3-line composer sits cleanly at the bottom
    let bottom_h = 112.0;
    let scroll_h = (ui.available_height() - bottom_h).max(120.0);
    let show_custom_chat_border =
        border_cfg.apply_chatbox && border_cfg.is_active_for(ai.busy);
    let chat_inner_w = (stable_w - 22.0).max(150.0);

    // ── Messages ScrollArea (with optional custom/animated chatbox border) ──
    let chat_box_resp = egui::Frame::none()
        .stroke(if show_custom_chat_border {
            Stroke::NONE
        } else {
            Stroke::new(1.0_f32, chat_idle_border)
        })
        .rounding(8.0)
        .inner_margin(Margin::same(5.0))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ai_chat_messages_scroll")
                .max_height((scroll_h - 12.0).max(100.0))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 9.0;

                    for (msg_idx, msg) in ai.messages.iter().enumerate() {
                        match msg.role {
                            ChatRole::User => {
                                // WhatsApp / modern AI right-indented bubble (no "You" header)
                                let max_chars = msg
                                    .text
                                    .lines()
                                    .map(|l| l.chars().count())
                                    .max()
                                    .unwrap_or(1);
                                let max_user_w = (chat_inner_w * 0.80).max(110.0);
                                let bubble_w =
                                    (max_chars as f32 * 7.6 + 28.0).clamp(58.0, max_user_w);
                                let left_indent = (chat_inner_w - bubble_w).max(28.0);

                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.add_space(left_indent);
                                    egui::Frame::none()
                                        .fill(user_bg)
                                        .stroke(Stroke::new(1.0_f32, user_border))
                                        .rounding(egui::Rounding {
                                            nw: 14.0,
                                            ne: 4.0,
                                            sw: 14.0,
                                            se: 14.0,
                                        })
                                        .inner_margin(Margin::symmetric(12.0, 8.0))
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width((bubble_w - 24.0).max(34.0));
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&msg.text)
                                                            .size(13.0)
                                                            .color(user_fg),
                                                    )
                                                    .wrap()
                                                    .selectable(true),
                                                );
                                            });
                                        });
                                });
                            }
                            ChatRole::Assistant => {
                                let (bg, border, dot_col, title, title_col) = if msg.is_error {
                                    (
                                        err_bg,
                                        Color32::from_rgb(200, 75, 75),
                                        Color32::from_rgb(240, 96, 96),
                                        "AI Error",
                                        Color32::from_rgb(245, 115, 115),
                                    )
                                } else {
                                    (
                                        asst_bg,
                                        asst_border,
                                        accent_blue,
                                        "AI",
                                        if is_dark {
                                            Color32::from_rgb(165, 185, 210)
                                        } else {
                                            Color32::from_rgb(70, 86, 110)
                                        },
                                    )
                                };
                                let asst_w = (chat_inner_w * 0.94).max(130.0);

                                egui::Frame::none()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .rounding(egui::Rounding {
                                        nw: 4.0,
                                        ne: 14.0,
                                        sw: 14.0,
                                        se: 14.0,
                                    })
                                    .inner_margin(Margin::symmetric(11.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_width((asst_w - 22.0).max(108.0));
                                        ui.horizontal(|ui| {
                                            let (dot_rect, _) = ui.allocate_exact_size(
                                                vec2(7.0, 7.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dot_rect.center(),
                                                3.2,
                                                dot_col,
                                            );
                                            ui.label(
                                                RichText::new(title)
                                                    .size(11.0)
                                                    .strong()
                                                    .color(title_col),
                                            );
                                            if !msg.is_error {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui
                                                            .small_button("Copy")
                                                            .on_hover_text("Copy entire reply")
                                                            .clicked()
                                                        {
                                                            ui.ctx().copy_text(msg.text.clone());
                                                        }
                                                    },
                                                );
                                            }
                                        });
                                        ui.add_space(4.0);

                                        if let Some(code_act) = render_rich_markdown(
                                            ui,
                                            &msg.text,
                                            msg_idx,
                                            is_dark,
                                            code_bg,
                                            code_border,
                                            code_font,
                                            has_active_file,
                                        ) {
                                            action = Some(code_act);
                                        }
                                    });
                            }
                            ChatRole::System => {
                                egui::Frame::none()
                                    .fill(sys_bg)
                                    .stroke(Stroke::new(1.0_f32, asst_border))
                                    .rounding(10.0)
                                    .inner_margin(Margin::symmetric(11.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_width((chat_inner_w - 24.0).max(110.0));
                                        if let Some(code_act) = render_rich_markdown(
                                            ui,
                                            &msg.text,
                                            msg_idx,
                                            is_dark,
                                            code_bg,
                                            code_border,
                                            code_font,
                                            has_active_file,
                                        ) {
                                            action = Some(code_act);
                                        }
                                    });
                            }
                        }
                    }

                    if ai.busy {
                        egui::Frame::none()
                            .fill(asst_bg)
                            .stroke(Stroke::new(1.0_f32, asst_border))
                            .rounding(egui::Rounding {
                                nw: 4.0,
                                ne: 14.0,
                                sw: 14.0,
                                se: 14.0,
                            })
                            .inner_margin(Margin::symmetric(11.0, 8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Answering...")
                                            .small()
                                            .color(header_sub),
                                    );
                                });
                            });
                    }
                });
        });
    if show_custom_chat_border {
        paint_animated_border(ui, chat_box_resp.response.rect, 8.0, border_cfg);
    }

    // Slight breathing room above and below the quick action chips
    ui.add_space(6.0);

    // ── Quick Action Chips ──
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
        ui.add_enabled_ui(!ai.busy && is_ready, |ui| {
            if has_recent_error {
                if ui
                    .small_button("Fix Error")
                    .on_hover_text("Explain the error and provide corrected C code")
                    .clicked()
                {
                    action = Some(AiUiAction::SendPrompt(
                        "Explain why the error in the output occurred, how to resolve it, and provide the complete corrected C code.".into(),
                        AiResponseKind::AutoFixError,
                    ));
                }
                if ui
                    .small_button("Explain Error")
                    .on_hover_text("Explain why the error happened without overwriting the file")
                    .clicked()
                {
                    action = Some(AiUiAction::SendPrompt(
                        "Explain clearly why this error occurred in my C program and how I can fix it step by step.".into(),
                        AiResponseKind::ExplainError,
                    ));
                }
            }
            if has_active_file {
                if ui
                    .small_button("Check Bugs")
                    .on_hover_text("Audit the active C file for bugs, warnings, and edge cases")
                    .clicked()
                {
                    action = Some(AiUiAction::SendPrompt(
                        "Check my current C file for any syntax errors, logic bugs, memory leaks, or undefined behavior. Explain any issues found and provide the corrected complete C code.".into(),
                        AiResponseKind::Normal,
                    ));
                }
                if ui
                    .small_button("Optimize")
                    .on_hover_text("Improve readability and performance of the active C file")
                    .clicked()
                {
                    action = Some(AiUiAction::SendPrompt(
                        "Optimize and clean up my current C file while keeping the exact same behavior. Provide the complete improved C code.".into(),
                        AiResponseKind::Normal,
                    ));
                }
            }
        });
    });

    ui.add_space(6.0);

    // ── 3-Line Multi-line Chat Composer with Send Button Center-Right Inside ──
    let mut send_now = false;
    let send_btn_w = 56.0_f32;
    let input_h = 58.0_f32;
    let box_inner_w = (stable_w - 22.0).max(140.0);
    let text_w = (box_inner_w - send_btn_w - 8.0).max(80.0);

    let input_id = ui.make_persistent_id("ai_chat_input_box");
    let input_focused = ui.ctx().memory(|m| m.has_focus(input_id));

    egui::Frame::none()
        .fill(composer_bg)
        .stroke(Stroke::new(
            if input_focused { 1.4_f32 } else { 1.0_f32 },
            if input_focused {
                accent_blue
            } else {
                composer_border
            },
        ))
        .rounding(10.0)
        .inner_margin(Margin {
            left: 10.0,
            right: 8.0,
            top: 6.0,
            bottom: 6.0,
        })
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(box_inner_w, input_h),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let input_resp = ui
                        .allocate_ui(vec2(text_w, input_h), |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("ai_chat_input_scroll")
                                .max_height(input_h)
                                .min_scrolled_height(input_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.add_enabled(
                                        !ai.busy,
                                        egui::TextEdit::multiline(&mut ai.input)
                                            .id(input_id)
                                            .frame(false)
                                            .hint_text(
                                                "Ask AI to write, explain and to fix C code",
                                            )
                                            .desired_rows(3)
                                            .desired_width((text_w - 6.0).max(60.0)),
                                    )
                                })
                                .inner
                        })
                        .inner;

                    if input_resp.has_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift)
                    {
                        if ai.input.ends_with('\n') {
                            ai.input.pop();
                        }
                        send_now = true;
                    }

                    if ai.busy {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Stop")
                                        .size(12.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(205, 58, 58))
                                .rounding(7.0)
                                .min_size(vec2(send_btn_w, 30.0)),
                            )
                            .on_hover_text("Stop generating AI answer")
                            .clicked()
                        {
                            action = Some(AiUiAction::StopGeneration);
                        }
                    } else {
                        let can_send = !ai.input.trim().is_empty() && is_ready;
                        let send_fill = if can_send {
                            Color32::from_rgb(35, 134, 54)
                        } else if is_dark {
                            Color32::from_rgb(36, 44, 56)
                        } else {
                            Color32::from_rgb(208, 215, 226)
                        };
                        let send_fg = if can_send {
                            Color32::WHITE
                        } else if is_dark {
                            Color32::from_rgb(118, 128, 144)
                        } else {
                            Color32::from_rgb(115, 125, 138)
                        };
                        if ui
                            .add_enabled(
                                can_send,
                                egui::Button::new(
                                    RichText::new("Send")
                                        .size(12.5)
                                        .strong()
                                        .color(send_fg),
                                )
                                .fill(send_fill)
                                .rounding(7.0)
                                .min_size(vec2(send_btn_w, 30.0)),
                            )
                            .clicked()
                        {
                            send_now = true;
                        }
                    }
                },
            );
        });

    if send_now && !ai.busy && !ai.input.trim().is_empty() {
        if !is_ready {
            action = Some(AiUiAction::OpenSettings);
        } else {
            let prompt = std::mem::take(&mut ai.input).trim().to_string();
            action = Some(AiUiAction::SendPrompt(prompt, AiResponseKind::Normal));
        }
    }

    action
}

// ───────────────────────────── Rich Markdown Renderer ─────────────────────────────

#[allow(clippy::too_many_arguments)]
fn render_rich_markdown(
    ui: &mut egui::Ui,
    text: &str,
    msg_idx: usize,
    is_dark: bool,
    code_bg: Color32,
    code_border: Color32,
    code_font: &FontId,
    has_active_file: bool,
) -> Option<AiUiAction> {
    let mut action: Option<AiUiAction> = None;
    let body_col = if is_dark {
        Color32::from_rgb(228, 233, 240)
    } else {
        Color32::from_rgb(28, 32, 38)
    };
    let head_col = if is_dark {
        Color32::from_rgb(130, 200, 255)
    } else {
        Color32::from_rgb(15, 85, 175)
    };
    let quote_col = if is_dark {
        Color32::from_rgb(175, 185, 200)
    } else {
        Color32::from_rgb(80, 90, 105)
    };

    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut block_num = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        // Fenced code block ```lang ... ```
        if let Some(lang_raw) = trimmed.strip_prefix("```") {
            let lang = lang_raw.trim();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let code_str = code_lines.join("\n");
            let cur_block = block_num;
            block_num += 1;

            egui::Frame::none()
                .fill(code_bg)
                .stroke(Stroke::new(1.0_f32, code_border))
                .rounding(6.0)
                .inner_margin(Margin::symmetric(8.0, 6.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let lang_lbl = if lang.is_empty() { "code" } else { lang };
                        ui.label(
                            RichText::new(lang_lbl.to_uppercase())
                                .small()
                                .strong()
                                .color(head_col),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("Copy")
                                .on_hover_text("Copy code to clipboard")
                                .clicked()
                            {
                                ui.ctx().copy_text(code_str.clone());
                            }
                            if has_active_file {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Apply to File")
                                                .small()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(37, 99, 235))
                                        .rounding(4.0),
                                    )
                                    .on_hover_text("Fill the active C file with this code and auto-format")
                                    .clicked()
                                {
                                    action = Some(AiUiAction::ApplyCodeToActiveFile(code_str.clone()));
                                }
                            }
                        });
                    });
                    ui.separator();
                    let small_mono =
                        FontId::new((code_font.size - 1.5).max(11.5), code_font.family.clone());
                    let job = highlight_c_snippet(&code_str, &small_mono, is_dark);
                    egui::ScrollArea::horizontal()
                        .id_salt(("ai_code_blk", msg_idx, cur_block))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(job).selectable(true));
                        });
                });
            ui.add_space(4.0);
            continue;
        }

        if trimmed.is_empty() {
            ui.add_space(3.0);
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("### ") {
            ui.label(RichText::new(rest).size(14.5).strong().color(head_col));
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            ui.label(RichText::new(rest).size(15.5).strong().color(head_col));
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            ui.label(RichText::new(rest).size(16.5).strong().color(head_col));
            i += 1;
            continue;
        }

        if trimmed == "---" || trimmed == "***" {
            ui.separator();
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("> ") {
            egui::Frame::none()
                .fill(if is_dark {
                    Color32::from_rgb(36, 42, 54)
                } else {
                    Color32::from_rgb(236, 241, 248)
                })
                .inner_margin(Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    let job = layout_inline_markdown(rest, quote_col, is_dark);
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                });
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            ui.horizontal_top(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("•").strong().color(head_col));
                let job = layout_inline_markdown(rest, body_col, is_dark);
                ui.add(egui::Label::new(job).wrap().selectable(true));
            });
            i += 1;
            continue;
        }

        let job = layout_inline_markdown(trimmed, body_col, is_dark);
        ui.add(egui::Label::new(job).wrap().selectable(true));
        i += 1;
    }

    action
}

/// Renders inline Markdown (`**bold**`, `*italic*`, `` `code` ``) and preserves all Unicode/C symbols.
fn layout_inline_markdown(line: &str, base_col: Color32, is_dark: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;

    let body_font = FontId::proportional(13.8);
    let mono_font = FontId::monospace(13.0);
    let bold_col = if is_dark { Color32::WHITE } else { Color32::BLACK };
    let code_col = if is_dark {
        Color32::from_rgb(255, 198, 125)
    } else {
        Color32::from_rgb(175, 45, 45)
    };
    let code_bg = if is_dark {
        Color32::from_rgb(44, 49, 60)
    } else {
        Color32::from_rgb(232, 236, 242)
    };

    let mut buf = String::new();
    let flush_buf = |job: &mut LayoutJob, buf: &mut String| {
        if !buf.is_empty() {
            job.append(
                buf,
                0.0,
                TextFormat {
                    font_id: body_font.clone(),
                    color: base_col,
                    ..Default::default()
                },
            );
            buf.clear();
        }
    };

    while i < n {
        if chars[i] == '`' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '`') {
                flush_buf(&mut job, &mut buf);
                let code: String = chars[i + 1..end].iter().collect();
                job.append(
                    &format!(" {code} "),
                    0.0,
                    TextFormat {
                        font_id: mono_font.clone(),
                        color: code_col,
                        background: code_bg,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..n.saturating_sub(1))
                .find(|&j| chars[j] == '*' && chars[j + 1] == '*')
            {
                flush_buf(&mut job, &mut buf);
                let bold_txt: String = chars[i + 2..end].iter().collect();
                job.append(
                    &bold_txt,
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(14.0),
                        color: bold_col,
                        ..Default::default()
                    },
                );
                i = end + 2;
                continue;
            }
        }
        if chars[i] == '*' && (i + 1 < n && chars[i + 1] != ' ') {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '*') {
                flush_buf(&mut job, &mut buf);
                let it_txt: String = chars[i + 1..end].iter().collect();
                job.append(
                    &it_txt,
                    0.0,
                    TextFormat {
                        font_id: body_font.clone(),
                        color: base_col,
                        italics: true,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush_buf(&mut job, &mut buf);
    job
}

/// Lightweight C syntax highlighter for code cards inside the AI chatbox.
fn highlight_c_snippet(code: &str, font: &FontId, is_dark: bool) -> LayoutJob {
    const KWS: &[&str] = &[
        "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern",
        "for", "goto", "if", "inline", "register", "return", "sizeof", "static", "struct",
        "switch", "typedef", "union", "volatile", "while", "NULL", "true", "false",
    ];
    const TYS: &[&str] = &[
        "int", "char", "float", "double", "long", "short", "signed", "unsigned", "void", "bool",
        "size_t", "FILE",
    ];

    let (comment, string, preproc, number, keyword, ty, default) = if is_dark {
        (
            Color32::from_rgb(106, 153, 85),
            Color32::from_rgb(206, 145, 120),
            Color32::from_rgb(197, 134, 192),
            Color32::from_rgb(181, 206, 168),
            Color32::from_rgb(86, 156, 214),
            Color32::from_rgb(78, 201, 176),
            Color32::from_rgb(218, 222, 228),
        )
    } else {
        (
            Color32::from_rgb(0, 128, 0),
            Color32::from_rgb(163, 21, 21),
            Color32::from_rgb(155, 45, 160),
            Color32::from_rgb(9, 134, 88),
            Color32::from_rgb(0, 0, 220),
            Color32::from_rgb(38, 127, 153),
            Color32::from_rgb(30, 32, 38),
        )
    };

    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let start = i;
        let c = chars[i];
        let color;
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            color = comment;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < len && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i = (i + 2).min(len);
            color = comment;
        } else if c == '"' || c == '\'' {
            i += 1;
            while i < len && chars[i] != c && chars[i] != '\n' {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(len);
            color = string;
        } else if c == '#' {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            color = preproc;
        } else if c.is_ascii_digit() {
            while i < len && (chars[i].is_alphanumeric() || chars[i] == '.') {
                i += 1;
            }
            color = number;
        } else if c.is_alphabetic() || c == '_' {
            while i < len && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            color = if KWS.contains(&w.as_str()) {
                keyword
            } else if TYS.contains(&w.as_str()) {
                ty
            } else {
                default
            };
        } else {
            i += 1;
            color = default;
        }
        let seg: String = chars[start..i.min(len)].iter().collect();
        job.append(
            &seg,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            },
        );
    }
    job
}

// ───────────────────────────── Code Extraction ─────────────────────────────

/// Extracts the most complete C code block from an AI Markdown response.
pub fn extract_c_code_block(reply: &str) -> Option<String> {
    let lines: Vec<&str> = reply.lines().collect();
    let mut i = 0;
    let mut best_c: Option<String> = None;
    let mut best_any: Option<String> = None;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(lang_raw) = trimmed.strip_prefix("```") {
            let lang = lang_raw.trim().to_lowercase();
            i += 1;
            let mut block = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                block.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let code = block.join("\n");
            let code_trimmed = code.trim();
            if code_trimmed.is_empty() {
                continue;
            }
            if matches!(lang.as_str(), "c" | "cpp" | "c++" | "h" | "cc") {
                best_c = Some(code);
            } else if lang.is_empty()
                && (code_trimmed.contains("#include")
                    || code_trimmed.contains("int main")
                    || code_trimmed.contains("void main"))
            {
                best_any = Some(code);
            }
        } else {
            i += 1;
        }
    }

    best_c.or(best_any)
}

// ───────────────────────────── Local Port Probe & Live Model Fetching ─────────────────────────────

fn probe_local_port(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

fn clean_api_key(raw: &str) -> String {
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
         1. When writing, modifying, or fixing a C program, ALWAYS include the COMPLETE, ready-to-compile C file inside a single ```c ... ``` fenced code block so the IDE can automatically fill the user's file.\n\
         2. When explaining compiler or runtime errors, clearly structure your answer with:\n\
            - **Why the error occurred** (exact line & root cause)\n\
            - **How to resolve it** (clear explanation)\n\
            - The complete fixed code in a ```c ... ``` block.\n\
         3. Write clean, modern, standard C code with proper #include headers and no missing semicolons.\n",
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
        "No AI provider configured. Open Settings -> AI Assistant and enter an API key.".to_string()
    })?;
    let model = cfg.effective_model();
    let api_key_owned = clean_api_key(&cfg.api_key);
    let api_key = api_key_owned.as_str();
    let system_prompt = build_system_prompt(file_name, code, recent_error);

    if let Some(port) = provider.local_port() {
        if !probe_local_port(port) {
            return Err(format!(
                "{} is not running on localhost:{port}. Start the local server or switch to a cloud provider in Settings -> AI Assistant.",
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
                return Err("Please enter your Gemini API key in Settings -> AI Assistant.".into());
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
                    "Please enter your Anthropic Claude API key in Settings -> AI Assistant.".into(),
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
                return Err("Please enter a Custom API Base URL in Settings -> AI Assistant.".into());
            }
            if !provider.is_local() && provider != AiProvider::Custom && api_key.is_empty() {
                return Err(format!(
                    "Please enter your {} API key in Settings -> AI Assistant.",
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