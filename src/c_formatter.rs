//! Professional K&R / LLVM-style C Code Formatter in pure Rust.
//!
//! Designed as a drop-in replacement for `format_c_code` in `v14-latest.rs`.
//!
//! Features:
//! - Accurate C lexer preserving strings, char literals, escape sequences,
//!   multi-line `#define` continuations, and inline vs standalone comments.
//! - Clean 4-space indentation with proper handling of nested blocks,
//!   unbraced single-statement `if` / `else` / `for` / `while`, `do { ... } while`,
//!   and `switch` / `case` / `default` fallthroughs.
//! - Smart spacing for binary vs unary operators, pointers (`int *p`, `Node *next`,
//!   `char **argv`), casts (`(int *)ptr`), ternary (`? :`), bitfields, and `goto` labels.
//! - Keeps `typedef struct { ... } Name;` and inline initializers (`{1, 2, 3}`) intact,
//!   while formatting multi-line initializers and enums neatly.
//! - Normalizes `#include <...>` spacing, removes trailing spaces, collapses excess
//!   blank lines, and ensures clean vertical separation between sections & functions.
//! - Includes `format_c_code_auto` to optionally use `clang-format` when available on
//!   the system, seamlessly falling back to the built-in Rust formatter.

use std::io::Write;
use std::process::{Command, Stdio};

const INDENT: &str = "    ";

// ───────────────────────────── Token Definitions ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokKind {
    Preproc,
    LineComment,
    BlockComment,
    StrLit,
    CharLit,
    Word,
    Number,
    Op,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Semi,
    Comma,
    Colon,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokKind,
    text: String,
    /// Number of `\n` characters that appeared immediately before this token in the source.
    newlines_before: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Normal { is_do: bool },
    Switch { in_case: bool },
    StructOrUnion,
    Enum,
    Initializer { multiline: bool },
}

#[derive(Debug, Clone, Copy)]
struct BlockFrame {
    kind: BlockKind,
    /// Indentation level for the closing `}`.
    close_indent: usize,
    /// Base indentation level for statements inside the block.
    body_indent: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParenKind {
    Normal,
    Control,
    ForHeader,
    DoWhileCond,
}

// ───────────────────────────── Public Entry Points ─────────────────────────────

/// Formats C source code using `clang-format` if it is installed on `PATH`,
/// otherwise falls back to the built-in pure-Rust `format_c_code` formatter.
#[allow(dead_code)]
pub fn format_c_code_auto(src: &str) -> String {
    if let Some(formatted) = try_clang_format(src) {
        return formatted;
    }
    format_c_code(src)
}

/// Attempts to run `clang-format` with LLVM 4-space style via stdin/stdout.
fn try_clang_format(src: &str) -> Option<String> {
    #[allow(unused_mut)]
    let mut cmd = Command::new("clang-format");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = cmd
        .args([
            "--assume-filename=main.c",
            "--style={BasedOnStyle: LLVM, IndentWidth: 4, TabWidth: 4, UseTab: Never, ColumnLimit: 100, BreakBeforeBraces: Attach, IndentCaseLabels: true}",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(src.as_bytes()).is_err() {
            return None;
        }
    }

    let output = child.wait_with_output().ok()?;
    if output.status.success() {
        String::from_utf8(output.stdout).ok()
    } else {
        None
    }
}

/// Pure-Rust professional K&R / LLVM-style C code formatter.
pub fn format_c_code(src: &str) -> String {
    let tokens = tokenize(src);
    if tokens.is_empty() {
        return String::new();
    }

    let mut fmt = CFormatter::new(tokens, src.len() + 128);
    fmt.run();
    cleanup_output(fmt.out)
}

// ───────────────────────────── Stage 1: C Lexer ─────────────────────────────

fn tokenize(src: &str) -> Vec<Token> {
    let normalized = src.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let n = chars.len();
    let mut toks: Vec<Token> = Vec::new();
    let mut i = 0;
    let mut pending_nl: usize = 0;
    let mut at_src_line_start = true;

    while i < n {
        let c = chars[i];

        if c == '\n' {
            pending_nl += 1;
            at_src_line_start = true;
            i += 1;
            continue;
        }

        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // Preprocessor directive (starts with `#` as the first non-whitespace on a line)
        if c == '#' && at_src_line_start {
            let start = i;
            while i < n && chars[i] != '\n' {
                if chars[i] == '\\' && i + 1 < n && chars[i + 1] == '\n' {
                    i += 2;
                    continue;
                }
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            toks.push(Token {
                kind: TokKind::Preproc,
                text: normalize_preproc(&raw),
                newlines_before: pending_nl,
            });
            pending_nl = 0;
            at_src_line_start = false;
            continue;
        }

        // Single-line comment `// ...`
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            let start = i;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            toks.push(Token {
                kind: TokKind::LineComment,
                text: raw.trim_end().to_string(),
                newlines_before: pending_nl,
            });
            pending_nl = 0;
            at_src_line_start = false;
            continue;
        }

        // Block comment `/* ... */`
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            let start = i;
            i += 2;
            while i < n && !(chars[i] == '*' && i + 1 < n && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(n);
            let raw: String = chars[start..i].iter().collect();
            toks.push(Token {
                kind: TokKind::BlockComment,
                text: raw,
                newlines_before: pending_nl,
            });
            pending_nl = 0;
            at_src_line_start = false;
            continue;
        }

        // Wide / UTF string or char prefixes: L"...", u8"...", u'...', U'...'
        if matches!(c, 'L' | 'u' | 'U') {
            let prefix_len = if c == 'u'
                && i + 2 < n
                && chars[i + 1] == '8'
                && (chars[i + 2] == '"' || chars[i + 2] == '\'')
            {
                2
            } else if i + 1 < n && (chars[i + 1] == '"' || chars[i + 1] == '\'') {
                1
            } else {
                0
            };
            if prefix_len > 0 {
                let start = i;
                let q = chars[i + prefix_len];
                i += prefix_len + 1;
                while i < n && chars[i] != q && chars[i] != '\n' {
                    if chars[i] == '\\' && i + 1 < n {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                if i < n && chars[i] == q {
                    i += 1;
                }
                toks.push(Token {
                    kind: if q == '"' {
                        TokKind::StrLit
                    } else {
                        TokKind::CharLit
                    },
                    text: chars[start..i].iter().collect(),
                    newlines_before: pending_nl,
                });
                pending_nl = 0;
                at_src_line_start = false;
                continue;
            }
        }

        // String or char literal
        if c == '"' || c == '\'' {
            let q = c;
            let start = i;
            i += 1;
            while i < n && chars[i] != q && chars[i] != '\n' {
                if chars[i] == '\\' && i + 1 < n {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < n && chars[i] == q {
                i += 1;
            }
            toks.push(Token {
                kind: if q == '"' {
                    TokKind::StrLit
                } else {
                    TokKind::CharLit
                },
                text: chars[start..i].iter().collect(),
                newlines_before: pending_nl,
            });
            pending_nl = 0;
            at_src_line_start = false;
            continue;
        }

        // Identifier or keyword
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < n && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            toks.push(Token {
                kind: TokKind::Word,
                text: chars[start..i].iter().collect(),
                newlines_before: pending_nl,
            });
            pending_nl = 0;
            at_src_line_start = false;
            continue;
        }

        // Numeric literal (int, hex, binary, float with exponent)
        if c.is_ascii_digit()
            || (c == '.' && i + 1 < n && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            i += 1;
            while i < n
                && (chars[i].is_alphanumeric()
                    || chars[i] == '.'
                    || chars[i] == '_'
                    || ((chars[i] == '+' || chars[i] == '-')
                        && i > start
                        && matches!(chars[i - 1], 'e' | 'E' | 'p' | 'P')))
            {
                i += 1;
            }
            toks.push(Token {
                kind: TokKind::Number,
                text: chars[start..i].iter().collect(),
                newlines_before: pending_nl,
            });
            pending_nl = 0;
            at_src_line_start = false;
            continue;
        }

        // 3-character operators
        if i + 3 <= n {
            let rem3: String = chars[i..i + 3].iter().collect();
            if matches!(rem3.as_str(), "<<=" | ">>=" | "...") {
                toks.push(Token {
                    kind: TokKind::Op,
                    text: rem3,
                    newlines_before: pending_nl,
                });
                pending_nl = 0;
                at_src_line_start = false;
                i += 3;
                continue;
            }
        }

        // 2-character operators
        if i + 2 <= n {
            let rem2: String = chars[i..i + 2].iter().collect();
            if matches!(
                rem2.as_str(),
                "++" | "--"
                    | "=="
                    | "!="
                    | "<="
                    | ">="
                    | "&&"
                    | "||"
                    | "+="
                    | "-="
                    | "*="
                    | "/="
                    | "%="
                    | "&="
                    | "|="
                    | "^="
                    | "<<"
                    | ">>"
                    | "->"
            ) {
                toks.push(Token {
                    kind: TokKind::Op,
                    text: rem2,
                    newlines_before: pending_nl,
                });
                pending_nl = 0;
                at_src_line_start = false;
                i += 2;
                continue;
            }
        }

        // Single-character punctuation / operators
        let kind = match c {
            '(' => TokKind::LParen,
            ')' => TokKind::RParen,
            '[' => TokKind::LBracket,
            ']' => TokKind::RBracket,
            '{' => TokKind::LBrace,
            '}' => TokKind::RBrace,
            ';' => TokKind::Semi,
            ',' => TokKind::Comma,
            ':' => TokKind::Colon,
            _ => TokKind::Op,
        };
        toks.push(Token {
            kind,
            text: c.to_string(),
            newlines_before: pending_nl,
        });
        pending_nl = 0;
        at_src_line_start = false;
        i += 1;
    }

    toks
}

/// Cleans up `#include <...>` / `#include "..."` and trims excess whitespace on `#` lines.
fn normalize_preproc(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains('\n') {
        // Multi-line macro: trim leading spaces on first line, preserve continuation lines cleanly
        let mut lines = trimmed.lines();
        let mut out = String::new();
        if let Some(first) = lines.next() {
            out.push_str(first.trim_end());
        }
        for line in lines {
            out.push('\n');
            out.push_str(line.trim_end());
        }
        return out;
    }

    let after_hash = trimmed.strip_prefix('#').unwrap_or(trimmed).trim_start();
    if let Some(rest) = after_hash.strip_prefix("include") {
        let r = rest.trim();
        if r.starts_with('<') || r.starts_with('"') {
            return format!("#include {r}");
        }
    }
    format!("#{after_hash}")
}

// ───────────────────────────── Stage 2: Formatter Engine ─────────────────────────────

struct CFormatter {
    toks: Vec<Token>,
    out: String,
    blocks: Vec<BlockFrame>,
    parens: Vec<ParenKind>,

    /// Extra indentation levels from unbraced `if` / `else` / `for` / `while` statements.
    single_stmt_indent: usize,
    /// Tracks nested ternary `? ... : ...` expressions so `:` is formatted accurately.
    ternary_depth: usize,

    /// Context flags for upcoming tokens.
    pending_paren_kind: Option<ParenKind>,
    pending_block_kind: Option<BlockKind>,
    after_do_brace: bool,
    in_case_label: bool,

    at_line_start: bool,
    line_sig_count: usize,
    prev_sig: Option<(TokKind, String)>,
    prev_prev_sig: Option<(TokKind, String)>,
}

impl CFormatter {
    fn new(toks: Vec<Token>, cap: usize) -> Self {
        Self {
            toks,
            out: String::with_capacity(cap),
            blocks: Vec::new(),
            parens: Vec::new(),
            single_stmt_indent: 0,
            ternary_depth: 0,
            pending_paren_kind: None,
            pending_block_kind: None,
            after_do_brace: false,
            in_case_label: false,
            at_line_start: true,
            line_sig_count: 0,
            prev_sig: None,
            prev_prev_sig: None,
        }
    }

    fn current_indent(&self) -> usize {
        let base = match self.blocks.last() {
            Some(f) => match f.kind {
                BlockKind::Switch { in_case: true } => f.body_indent + 1,
                _ => f.body_indent,
            },
            None => 0,
        };
        base + self.single_stmt_indent
    }

    fn in_initializer(&self) -> bool {
        matches!(
            self.blocks.last().map(|b| b.kind),
            Some(BlockKind::Initializer { .. })
        )
    }

    fn in_struct_or_union(&self) -> bool {
        matches!(
            self.blocks.last().map(|b| b.kind),
            Some(BlockKind::StructOrUnion)
        )
    }

    fn in_enum(&self) -> bool {
        matches!(self.blocks.last().map(|b| b.kind), Some(BlockKind::Enum))
    }

    fn push_indent(&mut self, level: usize) {
        for _ in 0..level {
            self.out.push_str(INDENT);
        }
    }

    fn end_line(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        self.at_line_start = true;
        self.line_sig_count = 0;
    }

    fn ensure_blank_line(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") && !self.out.ends_with("{\n") {
            if !self.out.ends_with('\n') {
                self.out.push('\n');
            }
            self.out.push('\n');
        }
    }

    fn next_tok(&self, idx: usize) -> Option<&Token> {
        self.toks.get(idx + 1)
    }

    fn next_non_comment(&self, idx: usize) -> Option<&Token> {
        let mut j = idx + 1;
        while j < self.toks.len() {
            if !matches!(
                self.toks[j].kind,
                TokKind::LineComment | TokKind::BlockComment
            ) {
                return Some(&self.toks[j]);
            }
            j += 1;
        }
        None
    }

    fn record_sig(&mut self, kind: TokKind, text: String) {
        self.prev_prev_sig = self.prev_sig.take();
        self.prev_sig = Some((kind, text));
    }

    fn is_inline_comment_next(&self, idx: usize) -> bool {
        matches!(
            self.next_tok(idx),
            Some(nt)
                if matches!(nt.kind, TokKind::LineComment | TokKind::BlockComment)
                    && nt.newlines_before == 0
        )
    }

    fn run(&mut self) {
        let len = self.toks.len();
        for idx in 0..len {
            let tok = self.toks[idx].clone();

            // Preserve intentional single blank line from source between statements/sections
            if self.at_line_start
                && tok.newlines_before >= 2
                && tok.kind != TokKind::RBrace
                && !self.out.is_empty()
                && !self.out.ends_with("\n\n")
                && !self.out.ends_with("{\n")
            {
                self.out.push('\n');
            }

            // Ensure a clean blank line after a preprocessor block before top-level code
            if self.at_line_start
                && self.blocks.is_empty()
                && !matches!(
                    tok.kind,
                    TokKind::Preproc | TokKind::LineComment | TokKind::BlockComment
                )
                && matches!(self.prev_sig.as_ref().map(|(k, _)| k), Some(TokKind::Preproc))
            {
                self.ensure_blank_line();
            }

            match tok.kind {
                TokKind::Preproc => self.handle_preproc(&tok),
                TokKind::LineComment => self.handle_line_comment(&tok),
                TokKind::BlockComment => self.handle_block_comment(&tok),
                TokKind::LBrace => self.handle_lbrace(idx, &tok),
                TokKind::RBrace => self.handle_rbrace(idx),
                TokKind::Semi => self.handle_semi(idx),
                TokKind::Comma => self.handle_comma(idx),
                TokKind::Colon => self.handle_colon(),
                TokKind::LParen => self.handle_lparen(),
                TokKind::RParen => self.handle_rparen(idx),
                TokKind::LBracket => self.handle_lbracket(),
                TokKind::RBracket => self.handle_rbracket(),
                TokKind::Op => self.handle_op(idx, &tok),
                TokKind::Word | TokKind::Number | TokKind::StrLit | TokKind::CharLit => {
                    self.handle_atom(idx, &tok)
                }
            }
        }
    }

    fn handle_preproc(&mut self, tok: &Token) {
        if !self.at_line_start {
            self.end_line();
        }
        // Separate `#include` group from `#define` group when source had no blank line
        if let Some((TokKind::Preproc, ref prev_p)) = self.prev_sig {
            let prev_inc = prev_p.starts_with("#include");
            let cur_inc = tok.text.starts_with("#include");
            if prev_inc && !cur_inc {
                self.ensure_blank_line();
            }
        }
        self.out.push_str(&tok.text);
        self.out.push('\n');
        self.at_line_start = true;
        self.line_sig_count = 0;
        self.record_sig(TokKind::Preproc, tok.text.clone());
    }

    fn handle_line_comment(&mut self, tok: &Token) {
        if self.at_line_start {
            let lvl = self.current_indent();
            self.push_indent(lvl);
            self.out.push_str(&tok.text);
            self.out.push('\n');
            self.at_line_start = true;
            self.line_sig_count = 0;
        } else {
            while self.out.ends_with(' ') {
                self.out.pop();
            }
            self.out.push_str("  ");
            self.out.push_str(&tok.text);
            self.out.push('\n');
            self.at_line_start = true;
            self.line_sig_count = 0;
        }
    }

    fn handle_block_comment(&mut self, tok: &Token) {
        if self.at_line_start {
            let lvl = self.current_indent();
            let lines: Vec<&str> = tok.text.lines().collect();
            for (li, line) in lines.iter().enumerate() {
                if li > 0 {
                    self.out.push('\n');
                }
                let t = line.trim();
                self.push_indent(lvl);
                if li > 0 && t.starts_with('*') {
                    // Align leading `*` under the `*` in `/*`
                    self.out.push(' ');
                }
                self.out.push_str(t);
            }
            self.out.push('\n');
            self.at_line_start = true;
            self.line_sig_count = 0;
        } else {
            if !self.out.ends_with(' ') && !self.out.ends_with('(') {
                self.out.push(' ');
            }
            self.out.push_str(&tok.text);
            self.at_line_start = false;
        }
    }

    fn handle_lbrace(&mut self, idx: usize, _tok: &Token) {
        let is_initializer = self.in_initializer()
            || matches!(
                self.prev_sig.as_ref().map(|(k, s)| (k, s.as_str())),
                Some((TokKind::Op, "="))
                    | Some((TokKind::Comma, _))
                    | Some((TokKind::LParen, _))
                    | Some((TokKind::LBracket, _))
            )
            || (matches!(self.prev_sig.as_ref().map(|(k, _)| k), Some(TokKind::RParen))
                && self.is_compound_literal_start(idx));

        if is_initializer {
            let multiline = self
                .next_tok(idx)
                .map(|nt| nt.newlines_before > 0)
                .unwrap_or(false);
            let close_indent = self.current_indent();
            if self.at_line_start {
                self.push_indent(close_indent);
            } else if !self.out.ends_with(' ')
                && !self.out.ends_with('(')
                && !self.out.ends_with('{')
            {
                self.out.push(' ');
            }
            self.out.push('{');
            self.blocks.push(BlockFrame {
                kind: BlockKind::Initializer { multiline },
                close_indent,
                body_indent: close_indent + 1,
            });
            if multiline {
                self.out.push('\n');
                self.at_line_start = true;
                self.line_sig_count = 0;
            } else {
                self.at_line_start = false;
                self.line_sig_count += 1;
            }
            self.record_sig(TokKind::LBrace, "{".into());
            return;
        }

        // Standard code / struct / enum / switch block (K&R style: `{` on same line)
        let close_indent = self.current_indent();
        if self.at_line_start {
            // Pull `{` up onto the preceding header line if it was placed on a new line (Allman -> K&R)
            let can_attach = self.out.ends_with('\n')
                && !self.out.ends_with("\n\n")
                && !self.out.ends_with("{\n")
                && !self.out.ends_with(";\n")
                && !self.out.ends_with("}\n")
                && !self.out.is_empty()
                && !matches!(
                    self.prev_sig.as_ref().map(|(k, _)| k),
                    Some(TokKind::Preproc)
                );
            if can_attach {
                self.out.pop();
                while self.out.ends_with(' ') {
                    self.out.pop();
                }
                self.out.push_str(" {");
            } else {
                self.push_indent(close_indent);
                self.out.push('{');
            }
        } else {
            if !self.out.ends_with(' ') {
                self.out.push(' ');
            }
            self.out.push('{');
        }

        let kind = self
            .pending_block_kind
            .take()
            .unwrap_or(BlockKind::Normal { is_do: false });

        self.blocks.push(BlockFrame {
            kind,
            close_indent,
            body_indent: close_indent + 1,
        });
        self.single_stmt_indent = 0;

        if !self.is_inline_comment_next(idx) {
            self.out.push('\n');
            self.at_line_start = true;
            self.line_sig_count = 0;
        } else {
            self.at_line_start = false;
        }
        self.record_sig(TokKind::LBrace, "{".into());
    }

    fn handle_rbrace(&mut self, idx: usize) {
        let frame = self.blocks.pop().unwrap_or(BlockFrame {
            kind: BlockKind::Normal { is_do: false },
            close_indent: 0,
            body_indent: 1,
        });

        match frame.kind {
            BlockKind::Initializer { multiline: false } => {
                while self.out.ends_with(' ') {
                    self.out.pop();
                }
                self.out.push('}');
                self.at_line_start = false;
                self.line_sig_count += 1;
                self.record_sig(TokKind::RBrace, "}".into());
                return;
            }
            BlockKind::Initializer { multiline: true } => {
                if !self.at_line_start {
                    self.end_line();
                }
                while self.out.ends_with("\n\n") {
                    self.out.pop();
                }
                self.push_indent(frame.close_indent);
                self.out.push('}');
                self.at_line_start = false;
                self.line_sig_count = 1;
                self.record_sig(TokKind::RBrace, "}".into());
                return;
            }
            _ => {}
        }

        if !self.at_line_start {
            self.end_line();
        }
        // Never leave a blank line immediately before `}`
        while self.out.ends_with("\n\n") {
            self.out.pop();
        }

        self.single_stmt_indent = 0;
        self.push_indent(frame.close_indent);
        self.out.push('}');
        self.at_line_start = false;
        self.line_sig_count = 1;

        if matches!(frame.kind, BlockKind::Normal { is_do: true }) {
            self.after_do_brace = true;
        }

        let next_sig = self.next_non_comment(idx);
        let has_next_sig = next_sig.is_some();
        let stay_same_line = self.is_inline_comment_next(idx)
            || match next_sig {
                Some(nt) => {
                    nt.kind == TokKind::Semi
                        || nt.kind == TokKind::Comma
                        || (nt.kind == TokKind::Word && nt.text == "else")
                        || (nt.kind == TokKind::Word
                            && nt.text == "while"
                            && self.after_do_brace)
                        || (matches!(frame.kind, BlockKind::StructOrUnion | BlockKind::Enum)
                            && (nt.kind == TokKind::Word
                                || (nt.kind == TokKind::Op && nt.text == "*")))
                }
                None => false,
            };

        if !stay_same_line {
            self.out.push('\n');
            // Insert a clean blank line between top-level functions / definitions
            if self.blocks.is_empty() && has_next_sig {
                self.out.push('\n');
            }
            self.at_line_start = true;
            self.line_sig_count = 0;
        }

        self.record_sig(TokKind::RBrace, "}".into());
    }

    fn handle_semi(&mut self, idx: usize) {
        if self.at_line_start {
            let lvl = self.current_indent();
            self.push_indent(lvl);
        }
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        self.out.push(';');
        self.pending_block_kind = None;
        self.ternary_depth = 0;

        if !self.parens.is_empty() {
            // Inside `for (init; cond; step)`
            let add_space = self
                .next_tok(idx)
                .map(|nt| !matches!(nt.kind, TokKind::RParen | TokKind::Semi))
                .unwrap_or(false);
            if add_space {
                self.out.push(' ');
            }
            self.at_line_start = false;
            self.line_sig_count += 1;
        } else if self.is_inline_comment_next(idx) {
            self.single_stmt_indent = 0;
            self.at_line_start = false;
        } else {
            self.out.push('\n');
            // Add a blank line after top-level `typedef struct { ... } Name;` or `enum/struct { ... };`
            if self.blocks.is_empty()
                && (matches!(self.prev_sig.as_ref().map(|(k, _)| k), Some(TokKind::RBrace))
                    || matches!(
                        self.prev_prev_sig.as_ref().map(|(k, _)| k),
                        Some(TokKind::RBrace)
                    ))
                && self.next_non_comment(idx).is_some()
            {
                self.out.push('\n');
            }
            self.at_line_start = true;
            self.line_sig_count = 0;
            self.single_stmt_indent = 0;
        }

        self.record_sig(TokKind::Semi, ";".into());
    }

    fn handle_comma(&mut self, idx: usize) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        self.out.push(',');

        let multiline_list = self.in_enum()
            || matches!(
                self.blocks.last().map(|b| b.kind),
                Some(BlockKind::Initializer { multiline: true })
            );

        if multiline_list && self.parens.is_empty() {
            if !self.is_inline_comment_next(idx) {
                self.out.push('\n');
                self.at_line_start = true;
                self.line_sig_count = 0;
            } else {
                self.at_line_start = false;
            }
        } else {
            self.out.push(' ');
            self.at_line_start = false;
            self.line_sig_count += 1;
        }

        self.record_sig(TokKind::Comma, ",".into());
    }

    fn handle_colon(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }

        if self.ternary_depth > 0 {
            self.ternary_depth -= 1;
            self.out.push_str(" : ");
            self.at_line_start = false;
            self.line_sig_count += 1;
        } else if self.in_case_label {
            self.out.push_str(":\n");
            self.at_line_start = true;
            self.line_sig_count = 0;
            self.in_case_label = false;
            if let Some(BlockFrame {
                kind: BlockKind::Switch { in_case },
                ..
            }) = self.blocks.last_mut()
            {
                *in_case = true;
            }
        } else if self.in_struct_or_union() {
            // Struct bitfield, e.g. `unsigned int flags : 3;`
            self.out.push_str(" : ");
            self.at_line_start = false;
            self.line_sig_count += 1;
        } else if self.line_sig_count == 1
            && self.parens.is_empty()
            && matches!(self.prev_sig.as_ref().map(|(k, _)| k), Some(TokKind::Word))
        {
            // `goto` label, e.g. `cleanup:`
            self.out.push_str(":\n");
            self.at_line_start = true;
            self.line_sig_count = 0;
        } else {
            self.out.push_str(" : ");
            self.at_line_start = false;
            self.line_sig_count += 1;
        }

        self.record_sig(TokKind::Colon, ":".into());
    }

    fn handle_lparen(&mut self) {
        if self.at_line_start {
            let lvl = self.current_indent();
            self.push_indent(lvl);
        } else if let Some((TokKind::Word, ref w)) = self.prev_sig {
            if is_control_kw(w) && !self.out.ends_with(' ') {
                self.out.push(' ');
            }
        } else if let Some((TokKind::Op, ref op)) = self.prev_sig {
            if is_binary_op(op) && !self.out.ends_with(' ') && !self.out.ends_with('(') {
                self.out.push(' ');
            }
        }

        self.out.push('(');
        let pkind = self.pending_paren_kind.take().unwrap_or(ParenKind::Normal);
        self.parens.push(pkind);
        // A `(` cancels a pending struct/enum block (e.g. `struct Node *foo(...)`),
        // but must preserve `BlockKind::Switch` across `switch (expr)`
        if matches!(
            self.pending_block_kind,
            Some(BlockKind::StructOrUnion | BlockKind::Enum)
        ) {
            self.pending_block_kind = None;
        }
        self.at_line_start = false;
        self.line_sig_count += 1;
        self.record_sig(TokKind::LParen, "(".into());
    }

    fn handle_rparen(&mut self, idx: usize) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        self.out.push(')');
        let closed = self.parens.pop().unwrap_or(ParenKind::Normal);
        self.at_line_start = false;
        self.line_sig_count += 1;

        // If a `if (...)`, `for (...)`, or `while (...)` header just closed without `{`
        if matches!(closed, ParenKind::Control | ParenKind::ForHeader) && self.parens.is_empty() {
            if let Some(nt) = self.next_non_comment(idx) {
                if !matches!(nt.kind, TokKind::LBrace | TokKind::Semi) {
                    if !self.is_inline_comment_next(idx) {
                        self.out.push('\n');
                        self.at_line_start = true;
                        self.line_sig_count = 0;
                    }
                    self.single_stmt_indent += 1;
                }
            }
        }

        self.record_sig(TokKind::RParen, ")".into());
    }

    fn handle_lbracket(&mut self) {
        if self.at_line_start {
            let lvl = self.current_indent();
            self.push_indent(lvl);
        } else {
            while self.out.ends_with(' ') {
                self.out.pop();
            }
        }
        self.out.push('[');
        self.at_line_start = false;
        self.line_sig_count += 1;
        self.record_sig(TokKind::LBracket, "[".into());
    }

    fn handle_rbracket(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        self.out.push(']');
        self.at_line_start = false;
        self.line_sig_count += 1;
        self.record_sig(TokKind::RBracket, "]".into());
    }

    fn handle_op(&mut self, idx: usize, tok: &Token) {
        if self.at_line_start {
            let lvl = self.current_indent();
            self.push_indent(lvl);
        }

        let op = tok.text.as_str();
        if op == "?" {
            self.ternary_depth += 1;
        }

        // Member access `.` and `->` (never spaces, except designated initializers `{.x = 1}`)
        if matches!(op, "." | "->") {
            let is_designated_init = op == "."
                && self.in_initializer()
                && matches!(
                    self.prev_sig.as_ref().map(|(k, _)| k),
                    Some(TokKind::LBrace | TokKind::Comma)
                );
            if !is_designated_init {
                while self.out.ends_with(' ') {
                    self.out.pop();
                }
            }
            self.out.push_str(op);
            self.at_line_start = false;
            self.line_sig_count += 1;
            self.record_sig(TokKind::Op, tok.text.clone());
            return;
        }

        // `++`, `--`, `!`, `~`
        if matches!(op, "++" | "--" | "!" | "~") {
            if matches!(op, "!" | "~")
                && !self.at_line_start
                && !self.out.ends_with(' ')
                && !self.out.ends_with('(')
                && !self.out.ends_with('[')
                && !self.out.ends_with('!')
                && !self.out.ends_with('~')
            {
                self.out.push(' ');
            }
            self.out.push_str(op);
            self.at_line_start = false;
            self.line_sig_count += 1;
            self.record_sig(TokKind::Op, tok.text.clone());
            return;
        }

        // Distinguish pointer `*` / unary `*`, `&`, `+`, `-` from binary operators
        let prev_is_type = self.prev_is_type_context(idx);
        let prev_is_val = !prev_is_type && self.prev_is_value();

        if op == "*" {
            let next_is_rparen_or_star = matches!(
                self.next_non_comment(idx).map(|t| (&t.kind, t.text.as_str())),
                Some((TokKind::RParen, _)) | Some((TokKind::Op, "*")) | Some((TokKind::Comma, _))
            );
            if prev_is_type || (next_is_rparen_or_star && !prev_is_val) {
                // Pointer declaration or cast: `int *p`, `Node *next`, `(char *)ptr`, `char **argv`
                if !self.at_line_start
                    && !self.out.ends_with(' ')
                    && !self.out.ends_with('*')
                    && !self.out.ends_with('(')
                {
                    self.out.push(' ');
                }
                self.out.push('*');
            } else if !prev_is_val {
                // Unary dereference: `*ptr = 5`, `return *p`, `(*fn)(a)`
                if !self.at_line_start
                    && !self.out.ends_with(' ')
                    && !self.out.ends_with('(')
                    && !self.out.ends_with('[')
                    && !self.out.ends_with('*')
                    && !self.out.ends_with('!')
                    && !self.out.ends_with('-')
                    && !self.out.ends_with('+')
                {
                    self.out.push(' ');
                }
                self.out.push('*');
            } else {
                // Binary multiplication: `a * b`
                if !self.at_line_start && !self.out.ends_with(' ') {
                    self.out.push(' ');
                }
                self.out.push_str("* ");
            }
        } else if matches!(op, "+" | "-" | "&") && !prev_is_val {
            // Unary `+x`, `-x`, `&var`
            if !self.at_line_start
                && !self.out.ends_with(' ')
                && !self.out.ends_with('(')
                && !self.out.ends_with('[')
            {
                self.out.push(' ');
            }
            self.out.push_str(op);
        } else if is_binary_op(op) {
            if !self.at_line_start && !self.out.ends_with(' ') {
                self.out.push(' ');
            }
            self.out.push_str(op);
            self.out.push(' ');
        } else {
            self.out.push_str(op);
        }

        self.at_line_start = false;
        self.line_sig_count += 1;
        self.record_sig(TokKind::Op, tok.text.clone());
    }

    fn handle_atom(&mut self, idx: usize, tok: &Token) {
        let is_case_kw = tok.kind == TokKind::Word
            && matches!(tok.text.as_str(), "case" | "default");

        if is_case_kw {
            if !self.at_line_start {
                self.end_line();
            }
            if let Some(BlockFrame {
                kind: BlockKind::Switch { in_case },
                ..
            }) = self.blocks.last_mut()
            {
                *in_case = false;
            }
            self.single_stmt_indent = 0;
            let lvl = self.current_indent();
            self.push_indent(lvl);
            self.in_case_label = true;
        } else if self.at_line_start {
            let lvl = self.current_indent();
            self.push_indent(lvl);
        } else if let Some((ref pk, ref ps)) = self.prev_sig {
            let need_space = match pk {
                TokKind::Word
                | TokKind::Number
                | TokKind::StrLit
                | TokKind::CharLit
                | TokKind::RBrace => true,
                TokKind::RParen => !self.prev_rparen_was_cast(idx),
                TokKind::Op => {
                    is_binary_op(ps)
                        && !self.out.ends_with(' ')
                        && !self.out.ends_with('*')
                        && !self.out.ends_with('&')
                        && !self.out.ends_with('-')
                        && !self.out.ends_with('+')
                }
                _ => false,
            };
            if need_space && !self.out.ends_with(' ') {
                self.out.push(' ');
            }
        }

        self.out.push_str(&tok.text);
        self.at_line_start = false;
        self.line_sig_count += 1;

        // Track C control-flow & type keywords
        if tok.kind == TokKind::Word {
            match tok.text.as_str() {
                "if" => {
                    if self.parens.is_empty() {
                        self.pending_paren_kind = Some(ParenKind::Control);
                    }
                }
                "for" => {
                    if self.parens.is_empty() {
                        self.pending_paren_kind = Some(ParenKind::ForHeader);
                    }
                }
                "while" => {
                    if self.after_do_brace {
                        self.after_do_brace = false;
                        self.pending_paren_kind = Some(ParenKind::DoWhileCond);
                    } else if self.parens.is_empty() {
                        self.pending_paren_kind = Some(ParenKind::Control);
                    }
                }
                "do" => {
                    if self.parens.is_empty() {
                        self.pending_block_kind = Some(BlockKind::Normal { is_do: true });
                    }
                }
                "switch" => {
                    if self.parens.is_empty() {
                        self.pending_paren_kind = Some(ParenKind::Normal);
                        self.pending_block_kind = Some(BlockKind::Switch { in_case: false });
                    }
                }
                "struct" | "union" => {
                    if self.parens.is_empty() {
                        self.pending_block_kind = Some(BlockKind::StructOrUnion);
                    }
                }
                "enum" => {
                    if self.parens.is_empty() {
                        self.pending_block_kind = Some(BlockKind::Enum);
                    }
                }
                "else" => {
                    if let Some(nt) = self.next_non_comment(idx) {
                        let is_else_if = nt.kind == TokKind::Word && nt.text == "if";
                        if !is_else_if && nt.kind != TokKind::LBrace {
                            if !self.is_inline_comment_next(idx) {
                                self.out.push('\n');
                                self.at_line_start = true;
                                self.line_sig_count = 0;
                            }
                            self.single_stmt_indent += 1;
                        }
                    }
                }
                _ => {}
            }
        }

        self.record_sig(tok.kind.clone(), tok.text.clone());
    }

    // ───── Heuristics for accurate C disambiguation ─────

    fn prev_is_value(&self) -> bool {
        match self.prev_sig.as_ref() {
            Some((TokKind::Word, w)) => !is_control_kw(w) && !is_type_kw(w),
            Some((
                TokKind::Number
                | TokKind::RParen
                | TokKind::RBracket
                | TokKind::StrLit
                | TokKind::CharLit,
                _,
            )) => true,
            Some((TokKind::Op, op)) if matches!(op.as_str(), "++" | "--") => true,
            _ => false,
        }
    }

    fn prev_is_type_context(&self, idx: usize) -> bool {
        if let Some((TokKind::Word, ref w)) = self.prev_sig {
            if is_type_kw(w) {
                return true;
            }
            if matches!(
                self.prev_prev_sig.as_ref().map(|(k, s)| (k, s.as_str())),
                Some((
                    TokKind::Word,
                    "struct" | "union" | "enum" | "const" | "static" | "extern" | "typedef"
                ))
            ) {
                return true;
            }
            // Custom type heuristics: PascalCase (`Node *next`), `_t` (`uint32_t *p`), or cast `(MyType *)x`
            let looks_like_custom_type =
                w.ends_with("_t") || w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
            if looks_like_custom_type {
                let starts_decl = matches!(
                    self.prev_prev_sig.as_ref().map(|(k, _)| k),
                    None
                        | Some(
                            TokKind::Semi
                                | TokKind::LBrace
                                | TokKind::RBrace
                                | TokKind::LParen
                                | TokKind::Comma
                                | TokKind::Preproc
                        )
                );
                let next_is_decl_target = matches!(
                    self.next_non_comment(idx).map(|t| (&t.kind, t.text.as_str())),
                    Some((TokKind::Word, _))
                        | Some((TokKind::Op, "*"))
                        | Some((TokKind::RParen, _))
                );
                if starts_decl && next_is_decl_target {
                    return true;
                }
            }
        }
        matches!(self.prev_sig.as_ref().map(|(k, _)| k), Some(TokKind::RBrace))
    }

    /// Detects C99 compound literals like `(struct Point){1, 2}` or `(int[]){1, 2}`.
    fn is_compound_literal_start(&self, lbrace_idx: usize) -> bool {
        if lbrace_idx < 3 {
            return false;
        }
        let mut depth = 0usize;
        let mut j = lbrace_idx - 1;
        loop {
            match self.toks[j].kind {
                TokKind::RParen => depth += 1,
                TokKind::LParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        // Check if token before `(` is an expression context (`=`, `,`, `(`, `return`)
                        if j == 0 {
                            return false;
                        }
                        return matches!(
                            (&self.toks[j - 1].kind, self.toks[j - 1].text.as_str()),
                            (TokKind::Op, "=")
                                | (TokKind::Comma, _)
                                | (TokKind::LParen, _)
                                | (TokKind::Word, "return")
                        );
                    }
                }
                _ => {}
            }
            if j == 0 {
                break;
            }
            j -= 1;
        }
        false
    }

    /// Returns true if the immediately preceding `)` was a C-style cast like `(int)x` or `(char *)p`.
    fn prev_rparen_was_cast(&self, atom_idx: usize) -> bool {
        if atom_idx < 3 || self.toks[atom_idx - 1].kind != TokKind::RParen {
            return false;
        }
        let prev_inner = &self.toks[atom_idx - 2];
        let looks_like_type_end = (prev_inner.kind == TokKind::Op && prev_inner.text == "*")
            || (prev_inner.kind == TokKind::Word && is_type_kw(&prev_inner.text));
        if !looks_like_type_end {
            return false;
        }
        // Make sure the matching `(` was not preceded by a control keyword (`if`, `while`, `for`)
        let mut depth = 0usize;
        let mut j = atom_idx - 1;
        loop {
            match self.toks[j].kind {
                TokKind::RParen => depth += 1,
                TokKind::LParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        if j == 0 {
                            return true;
                        }
                        return !matches!(
                            (&self.toks[j - 1].kind, self.toks[j - 1].text.as_str()),
                            (TokKind::Word, w) if is_control_kw(w) || w == "sizeof"
                        );
                    }
                }
                _ => {}
            }
            if j == 0 {
                break;
            }
            j -= 1;
        }
        false
    }
}

// ───────────────────────────── Stage 3: Output Polish ─────────────────────────────

fn cleanup_output(raw: String) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut blank_run = 0usize;

    for line in raw.lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.is_empty() {
            if out.is_empty() {
                continue;
            }
            blank_run += 1;
            if blank_run == 1 {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(trimmed_end);
            out.push('\n');
        }
    }

    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

// ───────────────────────────── C Keyword & Operator Tables ─────────────────────────────

fn is_control_kw(w: &str) -> bool {
    matches!(
        w,
        "if" | "for" | "while" | "switch" | "else" | "do" | "return" | "case" | "goto"
    )
}

fn is_type_kw(w: &str) -> bool {
    matches!(
        w,
        "int"
            | "char"
            | "float"
            | "double"
            | "void"
            | "long"
            | "short"
            | "signed"
            | "unsigned"
            | "const"
            | "static"
            | "struct"
            | "union"
            | "enum"
            | "typedef"
            | "bool"
            | "size_t"
            | "ssize_t"
            | "ptrdiff_t"
            | "FILE"
            | "extern"
            | "volatile"
            | "register"
            | "auto"
            | "restrict"
            | "inline"
            | "int8_t"
            | "int16_t"
            | "int32_t"
            | "int64_t"
            | "uint8_t"
            | "uint16_t"
            | "uint32_t"
            | "uint64_t"
    )
}

fn is_binary_op(op: &str) -> bool {
    matches!(
        op,
        "=" | "=="
            | "!="
            | "<="
            | ">="
            | "&&"
            | "||"
            | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | "<<"
            | ">>"
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "<"
            | ">"
            | "&"
            | "|"
            | "^"
            | "?"
    )
}

// ───────────────────────────── Unit Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_messy_c_program_cleanly() {
        let messy = r#"#include<stdio.h>
#include<stdlib.h>
#define MAX 100
typedef struct Node{int data;struct Node*next;}Node;
int sum(int*arr,int n){int s=0;for(int i=0;i<n;i++){s+=arr[i];}return s;}
int main(int argc,char**argv){
int arr[]={1,2,3,4};// inline comment
int x=-5;
if(x<0)x=-x;else x+=1;
switch(x){case 1:case 5:printf("val=%d\n",sum(arr,4));break;default:break;}
do{x--;}while(x>0);
int y=(x==0)?10:20;
return 0;
}"#;

        let expected = "\
#include <stdio.h>
#include <stdlib.h>

#define MAX 100

typedef struct Node {
    int data;
    struct Node *next;
} Node;

int sum(int *arr, int n) {
    int s = 0;
    for (int i = 0; i < n; i++) {
        s += arr[i];
    }
    return s;
}

int main(int argc, char **argv) {
    int arr[] = {1, 2, 3, 4};  // inline comment
    int x = -5;
    if (x < 0)
        x = -x;
    else
        x += 1;
    switch (x) {
        case 1:
        case 5:
            printf(\"val=%d\\n\", sum(arr, 4));
            break;
        default:
            break;
    }
    do {
        x--;
    } while (x > 0);
    int y = (x == 0) ? 10 : 20;
    return 0;
}
";
        assert_eq!(format_c_code(messy), expected);
    }

    #[test]
    fn formats_for_loop_empty_clauses_and_casts() {
        let src = "void f(){for(;;){char*p=(char*)malloc(10);free(p);break;}}";
        let expected = "\
void f() {
    for (;;) {
        char *p = (char *)malloc(10);
        free(p);
        break;
    }
}
";
        assert_eq!(format_c_code(src), expected);
    }

    #[test]
    fn formats_enum_and_goto_labels() {
        let src = "enum Color{RED,GREEN,BLUE};void g(){goto end;end:return;}";
        let expected = "\
enum Color {
    RED,
    GREEN,
    BLUE
};

void g() {
    goto end;
    end:
    return;
}
";
        assert_eq!(format_c_code(src), expected);
    }
}