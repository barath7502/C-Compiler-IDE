#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
//! C Compiler  -  a modern VS Code / online-compiler style desktop IDE in Rust.
//!
//!  ┌───────────────┬──────────────────────────┬────────────────────┐
//!  │  EXPLORER     │  EDITOR (tabs, syntax,   │  RUNTIME OUTPUT    │
//!  │  + GitHub     │  IntelliSense, format)   │  + AI ASSISTANT    │
//!  └───────────────┴──────────────────────────┴────────────────────┘
//!
//! F5 = run, Ctrl+S = save, Ctrl+F = find/replace, Ctrl+W = close tab,
//! Ctrl+/ = toggle comment, Ctrl+Shift+F = format code, Ctrl+/- = zoom.

mod ai_assistant;
mod c_formatter;
mod c_intellisense;

use ai_assistant::{
    AiConfig, AiProvider, AiResponseKind, AiState, AiUiAction, BorderConfig, BorderEffectMode,
    BorderTrigger, paint_animated_border, ChatMessage, ChatRole,
};
use eframe::egui::{
    self, text::LayoutJob, vec2, Align2, Color32, Event, FontFamily, FontId, Key, Margin,
    Modifiers, Pos2, RichText, Sense, Stroke, TextFormat,
};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

const APP_NAME: &str = "C Compiler";
const AUTOSAVE_DELAY: Duration = Duration::from_millis(1200);
const AUTOPUBLISH_DELAY: Duration = Duration::from_secs(8);
const MAX_OUTPUT: usize = 400_000;

const C_TEMPLATE: &str = "#include <stdio.h>\n\nint main() {\n    // Write C code here\n    printf(\"Hello, World!\\n\");\n\n    return 0;\n}\n";
const CPP_TEMPLATE: &str = "#include <iostream>\n\nint main() {\n    std::cout << \"Hello, World!\" << std::endl;\n    return 0;\n}\n";
const RS_TEMPLATE: &str = "fn main() {\n    println!(\"Hello, World!\");\n}\n";
const PY_TEMPLATE: &str = "print(\"Hello, World!\")\n";

/// Forces stdout/stderr to be unbuffered so prompts such as
/// printf("Enter a number: ") appear immediately (like an online compiler).
const UNBUF_HEADER: &str = "#include <stdio.h>\n__attribute__((constructor)) static void __ide_unbuffer(void) { setvbuf(stdout, NULL, _IONBF, 0); setvbuf(stderr, NULL, _IONBF, 0); }\n";

// ───────────────────────────── types ─────────────────────────────

// ── Split source sections (included at crate root to preserve existing visibility) ──
include!("app_types.rs");
include!("app_core.rs");
include!("ui_helpers.rs");
include!("ui_theme.rs");
include!("ui_settings.rs");
include!("ui_github_modal.rs");
include!("ui_modals.rs");
include!("app_ui.rs");
include!("ui_output_panel.rs");
include!("ui_autocomplete.rs");
include!("editor_helpers.rs");
include!("c_smart_ai.rs");
include!("config.rs");
include!("file_explorer.rs");
include!("system_tools.rs");
include!("git_tools.rs");
include!("syntax_highlighting.rs");

fn main() -> eframe::Result<()> {
    let icon = load_assets_icon().unwrap_or_else(make_c_icon);
    ensure_blood_moon_desktop_icon(&icon);
    let options = eframe::NativeOptions {
        persist_window: false,
        viewport: egui::ViewportBuilder::default()
            .with_app_id("c-compiler-ide")
            .with_inner_size([1360.0, 850.0])
            .with_min_inner_size([900.0, 600.0])
            .with_maximized(true)
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
