# C Compiler IDE (Rust / egui)

A lightweight, fast desktop C Compiler IDE written in Rust (`edition = "2021"`) using `eframe`/`egui 0.29` and `tree-sitter-c`, designed for Windows and Linux with minimal dependencies.

## Project Structure

```text
src/
├── main.rs                    # Entry point, native window options, module wiring
├── app_types.rs               # Core application state, tab, filter, config, and UI enums/structs
├── app_core.rs                # File I/O, compiler runner, formatter dispatch, background polling
├── app_ui.rs                  # Top bar, status bar, explorer dock, editor workspace & deferred actions
├── ui_output_panel.rs         # Unified right-hand Output & AI Chat dock, interactive stdin, error jump
├── ui_autocomplete.rs         # Two-pane IntelliSense popup (virtual suggestion list + live preview)
├── ui_helpers.rs              # Reusable UI components (cards, backdrops, surface palette, FNV-1a hash)
├── ui_theme.rs                # Built-in themes & custom color palettes
├── ui_settings.rs             # Tabbed Settings modal (themes, colors, editor, border effects, AI)
├── ui_github_modal.rs         # GitHub connection, repository selector, and OAuth/PAT flows
├── ui_modals.rs               # New File/Folder, Select & Publish, Quick Open, Toolchain/Git setup dialogs
├── file_explorer.rs           # Full-row explorer tree, pinned files, View Files filter (.c/.txt/.exe/All)
├── editor_helpers.rs          # Theme application, smart auto-close/indent, header auto-include
├── syntax_highlighting.rs     # Tree-sitter-c syntax highlighting + search match highlighting
├── c_intellisense.rs          # Code-aware C completion engine, diagnostics, struct/member inference
├── c_smart_ai.rs              # Basic-First 4-tier local C snippet/pattern engine (arrays, matrices, math)
├── c_formatter.rs             # Built-in C code formatter + optional clang-format bridge
├── ai_assistant/
│   ├── mod.rs                 # AI provider registry, AiConfig, AiState, animated border painter
│   ├── settings_ui.rs         # AI Settings card (provider credentials, model picker, automation)
│   ├── chat_ui.rs             # Styled AI Chatbox (header, model bar, message stream, hero, composer)
│   ├── markdown.rs            # Rich Markdown renderer (tables, lists, code cards) & C block extractor
│   └── client.rs              # Zero-dependency curl HTTP client, local port probe, pure-Rust JSON
├── git_tools.rs               # Git detection, GitHub OAuth/publishing, repository discovery
├── system_tools.rs            # Compiler/toolchain detection, process runner, shared file-type utilities
└── config.rs                  # Persistent key=value user configuration loader/saver
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for module responsibilities, data flow, and threading design.

## Key Shortcuts

- `F5` — Compile & Run active C file
- `Ctrl+S` — Save active file (with optional Format on Save for `.c`/`.h`)
- `Ctrl+O` — Quick Open file or folder
- `Ctrl+F` — Find & Replace
- `Ctrl+W` — Close active tab
- `Ctrl+/` — Toggle line comment
- `Ctrl+Shift+F` — Format code (`clang-format` if installed, else built-in C formatter)
- `Tab` — Accept inline ghost-text or selected suggestion
- `Alt+]` / `Alt+[` — Cycle inline suggestions
- `Ctrl+Space` — Open two-pane IntelliSense suggestion popup
- `Esc` — Dismiss suggestions or find bar

## Build, Test & Verification

```bash
cargo fmt --check
cargo check
cargo test
cargo clippy
cargo run --release
```

On lower-memory machines, limit parallel codegen jobs if needed:

```bash
cargo run --release -j 1
```
