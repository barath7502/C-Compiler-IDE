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

use eframe::egui::{self, Color32, Stroke};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
};

mod chat_ui;
mod client;
mod markdown;
mod settings_ui;

pub use chat_ui::draw_ai_chat_panel;
pub use client::{fetch_provider_models_bg, send_ai_request_bg, test_ai_connection_bg};
pub use markdown::extract_c_code_block;
pub use settings_ui::draw_ai_settings_ui;

// ───────────────────────────── Provider & Settings ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BorderEffectMode {
    Standard,
    Blinking,
    Circling,
    DualOrbit,
    NeonPulse,
    Scanner,
}

impl BorderEffectMode {
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::Blinking,
        Self::Circling,
        Self::DualOrbit,
        Self::NeonPulse,
        Self::Scanner,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Blinking => "Blinking",
            Self::Circling => "Circling",
            Self::DualOrbit => "Dual Orbit",
            Self::NeonPulse => "Neon Glow",
            Self::Scanner => "Scanner",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Blinking => "blinking",
            Self::Circling => "circling",
            Self::DualOrbit => "dual_orbit",
            Self::NeonPulse => "neon_pulse",
            Self::Scanner => "scanner",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "blinking" => Self::Blinking,
            "circling" | "rainbow" | "rainbow_wave" => Self::Circling,
            "dual_orbit" | "dualorbit" => Self::DualOrbit,
            "neon_pulse" | "neonpulse" | "neon" => Self::NeonPulse,
            "scanner" => Self::Scanner,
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
    pub color4: Option<[u8; 3]>,
    pub color5: Option<[u8; 3]>,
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
            color4: None,
            color5: None,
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
    for opt in [cfg.color2, cfg.color3, cfg.color4, cfg.color5] {
        if let Some([r, g, b]) = opt {
            colors.push(Color32::from_rgb(r, g, b));
        }
    }
    let p = ui.painter();
    let t = ui.ctx().input(|i| i.time) as f32;

    match cfg.mode {
        BorderEffectMode::Standard => {
            if colors.len() == 1 {
                p.rect_stroke(rect, rounding, Stroke::new(1.8_f32, colors[0]));
            } else {
                let steps: usize = 64;
                for i in 0..steps {
                    let u0 = i as f32 / steps as f32;
                    let u1 = (i + 1) as f32 / steps as f32;
                    let c = sample_palette(&colors, u0);
                    let p0 = rect_perimeter_point(rect, u0);
                    let p1 = rect_perimeter_point(rect, u1);
                    p.line_segment([p0, p1], Stroke::new(1.9_f32, c));
                }
            }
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
        BorderEffectMode::DualOrbit => {
            ui.ctx().request_repaint();
            let base = Color32::from_rgba_unmultiplied(colors[0].r(), colors[0].g(), colors[0].b(), 44);
            p.rect_stroke(rect, rounding, Stroke::new(1.1_f32, base));

            let steps: usize = 72;
            let head_a = (t * 0.36).fract();
            let head_b = (head_a + 0.5).fract();
            for i in 0..steps {
                let u0 = i as f32 / steps as f32;
                let u1 = (i + 1) as f32 / steps as f32;
                let dist_a = (head_a - u0).rem_euclid(1.0);
                let dist_b = (head_b - u0).rem_euclid(1.0);
                let tail = 0.36_f32;
                let ia = if dist_a < tail {
                    (1.0 - dist_a / tail).powf(1.45)
                } else {
                    0.0
                };
                let ib = if dist_b < tail {
                    (1.0 - dist_b / tail).powf(1.45)
                } else {
                    0.0
                };
                let intensity = ia.max(ib).max(0.07);
                let palette_pos = if ib > ia {
                    (u0 + 0.5 + t * 0.22).fract()
                } else {
                    (u0 + t * 0.22).fract()
                };
                let c = sample_palette(&colors, palette_pos);
                let a = (255.0 * intensity).clamp(18.0, 255.0) as u8;
                let seg_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
                let p0 = rect_perimeter_point(rect, u0);
                let p1 = rect_perimeter_point(rect, u1);
                p.line_segment([p0, p1], Stroke::new(2.5_f32, seg_col));
            }
        }
        BorderEffectMode::NeonPulse => {
            ui.ctx().request_repaint();
            let wave = 0.5 + 0.5 * (t * 2.6).sin();
            let c = sample_palette(&colors, t * 0.22);
            let outer_a = (35.0 + 85.0 * wave).clamp(0.0, 255.0) as u8;
            let mid_a = (95.0 + 115.0 * wave).clamp(0.0, 255.0) as u8;
            let core_a = (185.0 + 70.0 * wave).clamp(0.0, 255.0) as u8;
            let outer_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), outer_a);
            let mid_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), mid_a);
            let core_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), core_a);
            p.rect_stroke(rect.expand(1.4), rounding + 1.4, Stroke::new(3.6_f32, outer_col));
            p.rect_stroke(rect.expand(0.5), rounding + 0.5, Stroke::new(2.2_f32, mid_col));
            p.rect_stroke(rect, rounding, Stroke::new(1.4_f32, core_col));
        }
        BorderEffectMode::Scanner => {
            ui.ctx().request_repaint();
            let base = Color32::from_rgba_unmultiplied(colors[0].r(), colors[0].g(), colors[0].b(), 52);
            p.rect_stroke(rect, rounding, Stroke::new(1.1_f32, base));

            let steps: usize = 64;
            let sweep = 0.5 + 0.5 * (t * 2.4).sin();
            for i in 0..steps {
                let u0 = i as f32 / steps as f32;
                let u1 = (i + 1) as f32 / steps as f32;
                let p0 = rect_perimeter_point(rect, u0);
                let p1 = rect_perimeter_point(rect, u1);
                let nx = ((p0.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
                let ny = ((p0.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                let dx = (nx - sweep).abs();
                let dy = (ny - sweep).abs();
                let d = dx.min(dy);
                let beam = (1.0 - (d / 0.24).clamp(0.0, 1.0)).powf(1.6);
                let c = sample_palette(&colors, (sweep * 0.6 + u0 * 0.4).fract());
                let a = (38.0 + 217.0 * beam).clamp(24.0, 255.0) as u8;
                let seg_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
                p.line_segment([p0, p1], Stroke::new(1.4_f32 + 1.4_f32 * beam, seg_col));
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
    pub cached_models: std::collections::BTreeMap<String, Vec<String>>,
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
            cached_models: std::collections::BTreeMap::new(),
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
                text: "AI Assistant is ready to help you write, debug, optimize, and explain C programs.\n\nChoose any provider (Gemini, OpenAI, Claude, NVIDIA NIM, Groq, DeepSeek, OpenRouter, xAI, Mistral, Together, Perplexity, GitHub Models, or Local) in **AI Settings** (top bar)."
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

