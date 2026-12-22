# Architecture Overview

`rust-ide` is a single-binary desktop C Compiler IDE built on `eframe`/`egui 0.29` and `tree-sitter-c` with zero heavyweight HTTP/JSON crates (HTTP uses system `curl` and JSON uses a dedicated zero-dependency parser/encoder).

## Module Boundaries

### 1. Application Core & State
- `src/main.rs` — Native viewport configuration, icon bootstrapping, and module wiring (`mod ai_assistant`, `mod c_formatter`, `mod c_intellisense`, plus crate-root UI/core modules).
- `src/app_types.rs` — Core data structures (`App`, `Tab`, `ExplorerFilter`, `GitConfig`, `AcState`, background `Msg` channel events).
- `src/app_core.rs` — Tab lifecycle, file creation/saving/formatting, background message polling, compiler execution dispatch, and AI action execution.
- `src/config.rs` — Backward-compatible key=value configuration persistence across Windows (`%APPDATA%`) and Linux (`$XDG_CONFIG_HOME` / `~/.config`).

### 2. UI Layer
- `src/app_ui.rs` — Top toolbar, status bar, Explorer side panel, central tab bar & code editor, and deferred action dispatch.
- `src/ui_output_panel.rs` — Right-hand unified `Output | AI Chat` dock, compiler output console, post-output blinking cursor, error jump-to-line, live stdin input, and Ask AI strip.
- `src/ui_autocomplete.rs` — Two-pane IntelliSense popup with never-cover cursor positioning, virtual windowed suggestion list, custom scrollbar thumb, and live explanation/code-preview drawer.
- `src/ui_settings.rs` — Tabbed Settings dialog (Appearance, Editor, Border Effects, AI).
- `src/ui_github_modal.rs` & `src/ui_modals.rs` — GitHub OAuth/PAT connection, Select & Publish modal, Quick Open, New File/Folder modal, and Toolchain/Git setup dialogs.
- `src/ui_helpers.rs` & `src/ui_theme.rs` — Shared surfaces, cards, backdrops, color presets, and FNV-1a hashing.

### 3. C Language Engine
- `src/syntax_highlighting.rs` — `tree-sitter-c` syntax highlighter with search-match overlay (automatically skipped for non-C files such as `.txt` or `.csv`).
- `src/c_intellisense.rs` — Scope-aware C symbol table, struct/pointer member resolution, header auto-include suggestions, and lightweight inline diagnostics.
- `src/c_smart_ai.rs` — 4-tier Basic-First local pattern & snippet engine (loops, arrays, 1D/2D/3D matrices, primes, string utilities, file I/O).
- `src/c_formatter.rs` — Built-in C formatter with optional `clang-format` delegation.
- `src/editor_helpers.rs` — Smart auto-indent, bracket/quote pairing, header auto-insertion on `(`.

### 4. AI Assistant (`src/ai_assistant/`)
- `mod.rs` — Provider registry (`AiProvider`), configuration (`AiConfig`), chat state (`AiState`), animated border renderer (`paint_animated_border`), and public re-exports.
- `settings_ui.rs` — Provider credentials, live model discovery trigger, and coding automation settings.
- `chat_ui.rs` — Styled chatbox header, edge-to-edge model bar, file-context/auto-fill bar, welcome hero, message cards, and multi-line composer.
- `markdown.rs` — Rich Markdown renderer (fenced code cards with line numbers & copy feedback, tables, headings, blockquotes, nested lists) and `extract_c_code_block`.
- `client.rs` — Background HTTP requests via `curl`, local Ollama/LM Studio TCP port probing, live model fetching, and pure-Rust JSON codec.

### 5. System, File & Git Tools
- `src/system_tools.rs` — GCC/Clang detection, background compile-and-run process management (with safe non-panicking `Option` pipe handling and unbuffered stdout/stderr injection), and shared file-type utilities (`file_ext_lower`, `is_c_header_or_source`, `is_c_family_file`, `file_badge_for_ext`, `lang_label`, `file_kind_preview`, `template_for`).
- `src/file_explorer.rs` — Directory tree scanner, pinned files, sorting, and Explorer `View Files` filtering.
- `src/git_tools.rs` — Git CLI integration, GitHub device-flow OAuth, repository creation, and batch publishing.

## Threading & Responsiveness Model
- The `egui` UI thread never blocks on compilation, program execution, Git commands, or AI HTTP requests.
- Long-running operations run on dedicated worker threads and stream incremental `Msg` updates over `std::sync::mpsc::channel`, calling `ctx.request_repaint()` only when new output or state arrives.
- Cancellation is coordinated via `Arc<AtomicBool>` flags for both running C executables and in-flight AI requests.
