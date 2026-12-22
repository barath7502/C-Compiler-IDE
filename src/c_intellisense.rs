#![allow(dead_code)]
//! Standalone, Zero-Dependency, VS Code-Grade C89/C99/C11/C17/C23 + POSIX + Win32
//! Code Completion, IntelliSense, Signature Help, Hover Docs, Navigation, and
//! Static Semantic Diagnostics Engine (`c_intellisense.rs`).
//!
//! Features:
//! - 100% offline, 0 ms latency, pure Rust `std` (zero external crates or binaries)
//! - 100% drop-in compatible with `C_STD_CATALOG`, `lookup_c_std_signature`,
//!   and `lookup_user_fn_signature`
//! - Complete ISO C89/C99/C11/C17/C23 + POSIX + Win32 + SQLite3 + SDL2 + GCC Builtins catalog
//! - Built-in standard struct field definitions (`struct tm`, `struct stat`, `sockaddr_in`,
//!   `SYSTEMTIME`, `SDL_Rect`, etc.) for `.` and `->` member completion
//! - Comment/string-aware C lexer + local `#include "..."` recursive workspace header loader
//! - Scope-aware symbol indexer (structs, unions, enums, typedef chains, macros,
//!   functions, parameters, local & global variables)
//! - Chained member & expression type resolver (`a.b->c[i].d`, casts, deref, function calls)
//! - VS Code fuzzy matcher, multi-signal ranker, indentation-aligned snippets & ghost text
//! - Active-parameter signature help, rich hover docs with safety notes & examples
//! - Go-to-definition, find-all-references, document outline, rename, inlay hints & auto-include
//! - Offline semantic diagnostics & quick fixes (missing `#include`, unsafe `gets`/`sprintf`,
//!   `=` in `if`, `scanf` missing `&`, `printf` format mismatch, `strcmp` trap, div-by-zero, leaks)

use std::collections::{HashMap, HashSet};
use std::path::Path;

// ============================================================================
// 1. CORE PUBLIC DATA TYPES & CONFIGURATION
// ============================================================================

/// A standard C library symbol entry for instant offline autocomplete & parameter hints.
/// Preserved verbatim for 100% drop-in compatibility with existing IDE call sites.
#[derive(Clone, Copy, Debug)]
pub struct CStdSymbol {
    pub name: &'static str,
    pub insert: &'static str,
    pub signature: &'static str,
    pub header: &'static str,
    pub is_fn: bool,
    pub cursor_back: usize,
}

/// Built-in standard C/POSIX/Win32 struct field metadata for `.` and `->` completion.
#[derive(Clone, Copy, Debug)]
pub struct BuiltinFieldDef {
    pub name: &'static str,
    pub ty: &'static str,
    pub pointer_depth: usize,
    pub doc: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct BuiltinStructDef {
    pub name: &'static str,
    pub header: &'static str,
    pub fields: &'static [BuiltinFieldDef],
}

/// Kind of completion candidate returned by the full IntelliSense engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CSymbolKind {
    Function,
    Variable,
    Parameter,
    Field,
    Struct,
    Union,
    Enum,
    EnumMember,
    Typedef,
    Macro,
    Keyword,
    Snippet,
    Header,
    FormatSpec,
    Constant,
    Preprocessor,
}

/// A rich, ranked completion item produced by `CompletionEngine::complete`.
#[derive(Clone, Debug)]
pub struct CompletionCandidate {
    pub label: String,
    pub insert_text: String,
    pub detail: String,
    pub documentation: Option<String>,
    pub kind: CSymbolKind,
    pub required_header: Option<&'static str>,
    pub cursor_back: usize,
    pub score: i32,
}

/// Configuration flags for tuning IntelliSense behavior.
#[derive(Clone, Debug)]
pub struct CompletionConfig {
    pub max_results: usize,
    pub include_snippets: bool,
    pub include_keywords: bool,
    pub include_posix: bool,
    pub include_win32: bool,
    pub include_ecosystem: bool,
    pub smart_context: bool,
    pub ghost_text_enabled: bool,
    pub indent_width: usize,
    pub use_tabs: bool,
}

impl Default for CompletionConfig {
    fn default() -> Self {
        Self {
            max_results: 45,
            include_snippets: true,
            include_keywords: true,
            include_posix: true,
            include_win32: cfg!(windows),
            include_ecosystem: true,
            smart_context: true,
            ghost_text_enabled: true,
            indent_width: 4,
            use_tabs: false,
        }
    }
}

/// Severity of an offline static diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Hint,
}

/// Offline semantic diagnostic / quick-fix suggestion.
#[derive(Clone, Debug)]
pub struct DiagnosticHint {
    pub line: usize,
    pub col: usize,
    pub severity: DiagnosticSeverity,
    pub code: &'static str,
    pub message: String,
    pub quick_fix: Option<String>,
}

/// Source location for Go-to-Definition and Find-All-References.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLocation {
    pub line: usize,
    pub col: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub preview: String,
}

/// Document outline symbol (for VS Code-style outline / breadcrumb panel).
#[derive(Clone, Debug)]
pub struct DocumentSymbol {
    pub name: String,
    pub kind: CSymbolKind,
    pub detail: String,
    pub line: usize,
}

/// Inline parameter/type hint (VS Code-style inlay hint).
#[derive(Clone, Debug)]
pub struct InlayHint {
    pub byte_offset: usize,
    pub line: usize,
    pub label: String,
}

/// Text edit produced by auto-import `#include` or symbol rename.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub byte_start: usize,
    pub byte_end: usize,
    pub replacement: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagKind {
    Struct,
    Union,
    Enum,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CursorContext {
    InsideComment,
    InsideCharLiteral,
    InsideString {
        in_format_fn: bool,
        after_percent: bool,
        after_backslash: bool,
        prefix: String,
    },
    PreprocessorDirective {
        prefix: String,
    },
    IncludeHeader {
        is_system: bool,
        prefix: String,
    },
    MemberAccess {
        base_expr: String,
        is_arrow: bool,
        prefix: String,
    },
    TagPosition {
        tag_kind: TagKind,
        prefix: String,
        in_function: bool,
    },
    CallArgument {
        fn_name: String,
        arg_index: usize,
        prefix: String,
        in_function: bool,
    },
    Normal {
        prefix: String,
        in_function: bool,
        line_tail_empty: bool,
        after_return: bool,
    },
}

// ============================================================================
// 2. COMPLETE C89/C99/C11/C17/C23 + POSIX + WIN32 + ECOSYSTEM CATALOG
// ============================================================================

pub const C_STD_CATALOG: &[CStdSymbol] = &[
    CStdSymbol { name: "printf", insert: "printf(\"\");", signature: "int printf(const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "scanf", insert: "scanf(\"%d\", &);", signature: "int scanf(const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "fprintf", insert: "fprintf(fp, \"\");", signature: "int fprintf(FILE *fp, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "fscanf", insert: "fscanf(fp, \"%d\", &);", signature: "int fscanf(FILE *fp, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "sprintf", insert: "sprintf(buf, \"\");", signature: "int sprintf(char *buf, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "snprintf", insert: "snprintf(buf, sizeof(buf), \"\");", signature: "int snprintf(char *buf, size_t n, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "sscanf", insert: "sscanf(str, \"%d\", &);", signature: "int sscanf(const char *str, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "vprintf", insert: "vprintf(fmt, ap);", signature: "int vprintf(const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "vfprintf", insert: "vfprintf(fp, fmt, ap);", signature: "int vfprintf(FILE *fp, const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "vsprintf", insert: "vsprintf(buf, fmt, ap);", signature: "int vsprintf(char *buf, const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "vsnprintf", insert: "vsnprintf(buf, sizeof(buf), fmt, ap);", signature: "int vsnprintf(char *buf, size_t n, const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "vscanf", insert: "vscanf(fmt, ap);", signature: "int vscanf(const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "vfscanf", insert: "vfscanf(fp, fmt, ap);", signature: "int vfscanf(FILE *fp, const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "vsscanf", insert: "vsscanf(str, fmt, ap);", signature: "int vsscanf(const char *str, const char *fmt, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "puts", insert: "puts(\"\");", signature: "int puts(const char *s)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "fputs", insert: "fputs(, stdout);", signature: "int fputs(const char *s, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "putchar", insert: "putchar();", signature: "int putchar(int c)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "getchar", insert: "getchar()", signature: "int getchar(void)", header: "<stdio.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "fgets", insert: "fgets(buf, sizeof(buf), stdin);", signature: "char *fgets(char *buf, int n, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "fgetc", insert: "fgetc()", signature: "int fgetc(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "getc", insert: "getc()", signature: "int getc(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fputc", insert: "fputc(, fp);", signature: "int fputc(int c, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "putc", insert: "putc(, fp);", signature: "int putc(int c, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "ungetc", insert: "ungetc(, fp);", signature: "int ungetc(int c, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "fopen", insert: "fopen(\"\", \"r\");", signature: "FILE *fopen(const char *path, const char *mode)", header: "<stdio.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "freopen", insert: "freopen(\"\", \"r\", stdin);", signature: "FILE *freopen(const char *path, const char *mode, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "fclose", insert: "fclose();", signature: "int fclose(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "fread", insert: "fread(buf, 1, sizeof(buf), fp);", signature: "size_t fread(void *ptr, size_t sz, size_t n, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "fwrite", insert: "fwrite(buf, 1, len, fp);", signature: "size_t fwrite(const void *ptr, size_t sz, size_t n, FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "fseek", insert: "fseek(fp, 0, SEEK_SET);", signature: "int fseek(FILE *fp, long offset, int origin)", header: "<stdio.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "ftell", insert: "ftell()", signature: "long ftell(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fgetpos", insert: "fgetpos(fp, &pos);", signature: "int fgetpos(FILE *fp, fpos_t *pos)", header: "<stdio.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "fsetpos", insert: "fsetpos(fp, &pos);", signature: "int fsetpos(FILE *fp, const fpos_t *pos)", header: "<stdio.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "rewind", insert: "rewind();", signature: "void rewind(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "feof", insert: "feof()", signature: "int feof(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ferror", insert: "ferror()", signature: "int ferror(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "clearerr", insert: "clearerr();", signature: "void clearerr(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "fflush", insert: "fflush(stdout);", signature: "int fflush(FILE *fp)", header: "<stdio.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "setbuf", insert: "setbuf(fp, buf);", signature: "void setbuf(FILE *fp, char *buf)", header: "<stdio.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "setvbuf", insert: "setvbuf(fp, buf, _IOFBF, sizeof(buf));", signature: "int setvbuf(FILE *fp, char *buf, int mode, size_t sz)", header: "<stdio.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "perror", insert: "perror(\"\");", signature: "void perror(const char *msg)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "remove", insert: "remove(\"\");", signature: "int remove(const char *path)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "rename", insert: "rename(\"\", \"\");", signature: "int rename(const char *old_path, const char *new_path)", header: "<stdio.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "tmpfile", insert: "tmpfile()", signature: "FILE *tmpfile(void)", header: "<stdio.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "tmpnam", insert: "tmpnam(buf)", signature: "char *tmpnam(char *s)", header: "<stdio.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "FILE", insert: "FILE *", signature: "typedef /* opaque */ FILE", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "fpos_t", insert: "fpos_t ", signature: "typedef /* opaque */ fpos_t", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "stdin", insert: "stdin", signature: "FILE *stdin", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "stdout", insert: "stdout", signature: "FILE *stdout", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "stderr", insert: "stderr", signature: "FILE *stderr", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EOF", insert: "EOF", signature: "#define EOF (-1)", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BUFSIZ", insert: "BUFSIZ", signature: "#define BUFSIZ /* >= 256 */", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FILENAME_MAX", insert: "FILENAME_MAX", signature: "#define FILENAME_MAX /* platform */", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FOPEN_MAX", insert: "FOPEN_MAX", signature: "#define FOPEN_MAX /* >= 8 */", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SEEK_SET", insert: "SEEK_SET", signature: "#define SEEK_SET 0", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SEEK_CUR", insert: "SEEK_CUR", signature: "#define SEEK_CUR 1", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SEEK_END", insert: "SEEK_END", signature: "#define SEEK_END 2", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "malloc", insert: "malloc(sizeof());", signature: "void *malloc(size_t size)", header: "<stdlib.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "calloc", insert: "calloc(n, sizeof());", signature: "void *calloc(size_t count, size_t size)", header: "<stdlib.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "realloc", insert: "realloc(ptr, new_size);", signature: "void *realloc(void *ptr, size_t size)", header: "<stdlib.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "aligned_alloc", insert: "aligned_alloc(align, size);", signature: "void *aligned_alloc(size_t align, size_t size)", header: "<stdlib.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "free", insert: "free();", signature: "void free(void *ptr)", header: "<stdlib.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "exit", insert: "exit(0);", signature: "void exit(int status)", header: "<stdlib.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "quick_exit", insert: "quick_exit(0);", signature: "void quick_exit(int status)", header: "<stdlib.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "_Exit", insert: "_Exit(0);", signature: "void _Exit(int status)", header: "<stdlib.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "atexit", insert: "atexit();", signature: "int atexit(void (*func)(void))", header: "<stdlib.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "abort", insert: "abort();", signature: "void abort(void)", header: "<stdlib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "atoi", insert: "atoi()", signature: "int atoi(const char *s)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atol", insert: "atol()", signature: "long atol(const char *s)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atoll", insert: "atoll()", signature: "long long atoll(const char *s)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atof", insert: "atof()", signature: "double atof(const char *s)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "strtol", insert: "strtol(str, NULL, 10)", signature: "long strtol(const char *s, char **end, int base)", header: "<stdlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "strtoul", insert: "strtoul(str, NULL, 10)", signature: "unsigned long strtoul(const char *s, char **end, int base)", header: "<stdlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "strtoll", insert: "strtoll(str, NULL, 10)", signature: "long long strtoll(const char *s, char **end, int base)", header: "<stdlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "strtoull", insert: "strtoull(str, NULL, 10)", signature: "unsigned long long strtoull(const char *s, char **end, int base)", header: "<stdlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "strtof", insert: "strtof(str, NULL)", signature: "float strtof(const char *s, char **end)", header: "<stdlib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strtod", insert: "strtod(str, NULL)", signature: "double strtod(const char *s, char **end)", header: "<stdlib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strtold", insert: "strtold(str, NULL)", signature: "long double strtold(const char *s, char **end)", header: "<stdlib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "abs", insert: "abs()", signature: "int abs(int x)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "labs", insert: "labs()", signature: "long labs(long x)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "llabs", insert: "llabs()", signature: "long long llabs(long long x)", header: "<stdlib.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "div", insert: "div(numer, denom)", signature: "div_t div(int numer, int denom)", header: "<stdlib.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "ldiv", insert: "ldiv(numer, denom)", signature: "ldiv_t ldiv(long numer, long denom)", header: "<stdlib.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "lldiv", insert: "lldiv(numer, denom)", signature: "lldiv_t lldiv(long long numer, long long denom)", header: "<stdlib.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "rand", insert: "rand()", signature: "int rand(void)", header: "<stdlib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "srand", insert: "srand((unsigned)time(NULL));", signature: "void srand(unsigned int seed)", header: "<stdlib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "qsort", insert: "qsort(arr, n, sizeof(arr[0]), cmp);", signature: "void qsort(void *base, size_t n, size_t sz, int (*cmp)(const void*, const void*))", header: "<stdlib.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "bsearch", insert: "bsearch(&key, arr, n, sizeof(arr[0]), cmp);", signature: "void *bsearch(const void *key, const void *base, size_t n, size_t sz, int (*cmp)(const void*, const void*))", header: "<stdlib.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "system", insert: "system(\"\");", signature: "int system(const char *cmd)", header: "<stdlib.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "getenv", insert: "getenv(\"\")", signature: "char *getenv(const char *name)", header: "<stdlib.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "mblen", insert: "mblen(s, n)", signature: "int mblen(const char *s, size_t n)", header: "<stdlib.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "mbtowc", insert: "mbtowc(&wc, s, n)", signature: "int mbtowc(wchar_t *pwc, const char *s, size_t n)", header: "<stdlib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "wctomb", insert: "wctomb(buf, wc)", signature: "int wctomb(char *s, wchar_t wc)", header: "<stdlib.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "mbstowcs", insert: "mbstowcs(dst, src, n);", signature: "size_t mbstowcs(wchar_t *dst, const char *src, size_t n)", header: "<stdlib.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "wcstombs", insert: "wcstombs(dst, src, n);", signature: "size_t wcstombs(char *dst, const wchar_t *src, size_t n)", header: "<stdlib.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "div_t", insert: "div_t ", signature: "typedef struct { int quot; int rem; } div_t", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ldiv_t", insert: "ldiv_t ", signature: "typedef struct { long quot; long rem; } ldiv_t", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "lldiv_t", insert: "lldiv_t ", signature: "typedef struct { long long quot; long long rem; } lldiv_t", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "NULL", insert: "NULL", signature: "#define NULL ((void *)0)", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EXIT_SUCCESS", insert: "EXIT_SUCCESS", signature: "#define EXIT_SUCCESS 0", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EXIT_FAILURE", insert: "EXIT_FAILURE", signature: "#define EXIT_FAILURE 1", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "RAND_MAX", insert: "RAND_MAX", signature: "#define RAND_MAX /* >= 32767 */", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "strlen", insert: "strlen()", signature: "size_t strlen(const char *s)", header: "<string.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "strcpy", insert: "strcpy(dst, src);", signature: "char *strcpy(char *dst, const char *src)", header: "<string.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strncpy", insert: "strncpy(dst, src, n);", signature: "char *strncpy(char *dst, const char *src, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "strcat", insert: "strcat(dst, src);", signature: "char *strcat(char *dst, const char *src)", header: "<string.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strncat", insert: "strncat(dst, src, n);", signature: "char *strncat(char *dst, const char *src, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "strcmp", insert: "strcmp(a, b)", signature: "int strcmp(const char *a, const char *b)", header: "<string.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "strncmp", insert: "strncmp(a, b, n)", signature: "int strncmp(const char *a, const char *b, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "strcoll", insert: "strcoll(a, b)", signature: "int strcoll(const char *a, const char *b)", header: "<string.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "strxfrm", insert: "strxfrm(dst, src, n)", signature: "size_t strxfrm(char *dst, const char *src, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "strchr", insert: "strchr(s, ch)", signature: "char *strchr(const char *s, int ch)", header: "<string.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "strrchr", insert: "strrchr(s, ch)", signature: "char *strrchr(const char *s, int ch)", header: "<string.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "strspn", insert: "strspn(s, accept)", signature: "size_t strspn(const char *s, const char *accept)", header: "<string.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strcspn", insert: "strcspn(s, \"\\n\")", signature: "size_t strcspn(const char *s, const char *reject)", header: "<string.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "strpbrk", insert: "strpbrk(s, accept)", signature: "char *strpbrk(const char *s, const char *accept)", header: "<string.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strstr", insert: "strstr(haystack, needle)", signature: "char *strstr(const char *hay, const char *needle)", header: "<string.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "strtok", insert: "strtok(str, \" \")", signature: "char *strtok(char *str, const char *delim)", header: "<string.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "strdup", insert: "strdup()", signature: "char *strdup(const char *s)", header: "<string.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "strndup", insert: "strndup(s, n)", signature: "char *strndup(const char *s, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "strerror", insert: "strerror(errno)", signature: "char *strerror(int errnum)", header: "<string.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "memcpy", insert: "memcpy(dst, src, n);", signature: "void *memcpy(void *dst, const void *src, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "memmove", insert: "memmove(dst, src, n);", signature: "void *memmove(void *dst, const void *src, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "memset", insert: "memset(ptr, 0, sizeof(ptr));", signature: "void *memset(void *ptr, int val, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 21 },
    CStdSymbol { name: "memcmp", insert: "memcmp(a, b, n)", signature: "int memcmp(const void *a, const void *b, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "memchr", insert: "memchr(ptr, val, n)", signature: "void *memchr(const void *ptr, int val, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "sqrt", insert: "sqrt()", signature: "double sqrt(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sqrtf", insert: "sqrtf()", signature: "float sqrtf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sqrtl", insert: "sqrtl()", signature: "long double sqrtl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cbrt", insert: "cbrt()", signature: "double cbrt(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cbrtf", insert: "cbrtf()", signature: "float cbrtf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cbrtl", insert: "cbrtl()", signature: "long double cbrtl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fabs", insert: "fabs()", signature: "double fabs(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fabsf", insert: "fabsf()", signature: "float fabsf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fabsl", insert: "fabsl()", signature: "long double fabsl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ceil", insert: "ceil()", signature: "double ceil(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ceilf", insert: "ceilf()", signature: "float ceilf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ceill", insert: "ceill()", signature: "long double ceill(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "floor", insert: "floor()", signature: "double floor(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "floorf", insert: "floorf()", signature: "float floorf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "floorl", insert: "floorl()", signature: "long double floorl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "trunc", insert: "trunc()", signature: "double trunc(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "truncf", insert: "truncf()", signature: "float truncf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "truncl", insert: "truncl()", signature: "long double truncl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "round", insert: "round()", signature: "double round(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "roundf", insert: "roundf()", signature: "float roundf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "roundl", insert: "roundl()", signature: "long double roundl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "nearbyint", insert: "nearbyint()", signature: "double nearbyint(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "nearbyintf", insert: "nearbyintf()", signature: "float nearbyintf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "nearbyintl", insert: "nearbyintl()", signature: "long double nearbyintl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "rint", insert: "rint()", signature: "double rint(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "rintf", insert: "rintf()", signature: "float rintf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "rintl", insert: "rintl()", signature: "long double rintl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sin", insert: "sin()", signature: "double sin(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sinf", insert: "sinf()", signature: "float sinf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sinl", insert: "sinl()", signature: "long double sinl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cos", insert: "cos()", signature: "double cos(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cosf", insert: "cosf()", signature: "float cosf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cosl", insert: "cosl()", signature: "long double cosl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tan", insert: "tan()", signature: "double tan(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tanf", insert: "tanf()", signature: "float tanf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tanl", insert: "tanl()", signature: "long double tanl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "asin", insert: "asin()", signature: "double asin(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "asinf", insert: "asinf()", signature: "float asinf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "asinl", insert: "asinl()", signature: "long double asinl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "acos", insert: "acos()", signature: "double acos(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "acosf", insert: "acosf()", signature: "float acosf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "acosl", insert: "acosl()", signature: "long double acosl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atan", insert: "atan()", signature: "double atan(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atanf", insert: "atanf()", signature: "float atanf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atanl", insert: "atanl()", signature: "long double atanl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sinh", insert: "sinh()", signature: "double sinh(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sinhf", insert: "sinhf()", signature: "float sinhf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "sinhl", insert: "sinhl()", signature: "long double sinhl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cosh", insert: "cosh()", signature: "double cosh(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "coshf", insert: "coshf()", signature: "float coshf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "coshl", insert: "coshl()", signature: "long double coshl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tanh", insert: "tanh()", signature: "double tanh(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tanhf", insert: "tanhf()", signature: "float tanhf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tanhl", insert: "tanhl()", signature: "long double tanhl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "asinh", insert: "asinh()", signature: "double asinh(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "asinhf", insert: "asinhf()", signature: "float asinhf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "asinhl", insert: "asinhl()", signature: "long double asinhl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "acosh", insert: "acosh()", signature: "double acosh(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "acoshf", insert: "acoshf()", signature: "float acoshf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "acoshl", insert: "acoshl()", signature: "long double acoshl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atanh", insert: "atanh()", signature: "double atanh(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atanhf", insert: "atanhf()", signature: "float atanhf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "atanhl", insert: "atanhl()", signature: "long double atanhl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "exp", insert: "exp()", signature: "double exp(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "expf", insert: "expf()", signature: "float expf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "expl", insert: "expl()", signature: "long double expl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "exp2", insert: "exp2()", signature: "double exp2(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "exp2f", insert: "exp2f()", signature: "float exp2f(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "exp2l", insert: "exp2l()", signature: "long double exp2l(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "expm1", insert: "expm1()", signature: "double expm1(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "expm1f", insert: "expm1f()", signature: "float expm1f(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "expm1l", insert: "expm1l()", signature: "long double expm1l(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log", insert: "log()", signature: "double log(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "logf", insert: "logf()", signature: "float logf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "logl", insert: "logl()", signature: "long double logl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log10", insert: "log10()", signature: "double log10(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log10f", insert: "log10f()", signature: "float log10f(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log10l", insert: "log10l()", signature: "long double log10l(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log2", insert: "log2()", signature: "double log2(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log2f", insert: "log2f()", signature: "float log2f(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log2l", insert: "log2l()", signature: "long double log2l(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log1p", insert: "log1p()", signature: "double log1p(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log1pf", insert: "log1pf()", signature: "float log1pf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "log1pl", insert: "log1pl()", signature: "long double log1pl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "logb", insert: "logb()", signature: "double logb(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "logbf", insert: "logbf()", signature: "float logbf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "logbl", insert: "logbl()", signature: "long double logbl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "erf", insert: "erf()", signature: "double erf(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "erff", insert: "erff()", signature: "float erff(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "erfl", insert: "erfl()", signature: "long double erfl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "erfc", insert: "erfc()", signature: "double erfc(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "erfcf", insert: "erfcf()", signature: "float erfcf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "erfcl", insert: "erfcl()", signature: "long double erfcl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tgamma", insert: "tgamma()", signature: "double tgamma(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tgammaf", insert: "tgammaf()", signature: "float tgammaf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tgammal", insert: "tgammal()", signature: "long double tgammal(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "lgamma", insert: "lgamma()", signature: "double lgamma(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "lgammaf", insert: "lgammaf()", signature: "float lgammaf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "lgammal", insert: "lgammal()", signature: "long double lgammal(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "pow", insert: "pow(base, exp)", signature: "double pow(double base, double exp)", header: "<math.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "powf", insert: "powf(base, exp)", signature: "float powf(float base, float exp)", header: "<math.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "powl", insert: "powl(base, exp)", signature: "long double powl(long double base, long double exp)", header: "<math.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "hypot", insert: "hypot(x, y)", signature: "double hypot(double x, double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "hypotf", insert: "hypotf(x, y)", signature: "float hypotf(float x, float y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "hypotl", insert: "hypotl(x, y)", signature: "long double hypotl(long double x, long double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmod", insert: "fmod(x, y)", signature: "double fmod(double x, double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmodf", insert: "fmodf(x, y)", signature: "float fmodf(float x, float y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmodl", insert: "fmodl(x, y)", signature: "long double fmodl(long double x, long double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "remainder", insert: "remainder(x, y)", signature: "double remainder(double x, double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "remainderf", insert: "remainderf(x, y)", signature: "float remainderf(float x, float y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "remainderl", insert: "remainderl(x, y)", signature: "long double remainderl(long double x, long double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "atan2", insert: "atan2(y, x)", signature: "double atan2(double y, double x)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "atan2f", insert: "atan2f(y, x)", signature: "float atan2f(float y, float x)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "atan2l", insert: "atan2l(y, x)", signature: "long double atan2l(long double y, long double x)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmax", insert: "fmax(a, b)", signature: "double fmax(double a, double b)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmaxf", insert: "fmaxf(a, b)", signature: "float fmaxf(float a, float b)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmaxl", insert: "fmaxl(a, b)", signature: "long double fmaxl(long double a, long double b)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fmin", insert: "fmin(a, b)", signature: "double fmin(double a, double b)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fminf", insert: "fminf(a, b)", signature: "float fminf(float a, float b)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fminl", insert: "fminl(a, b)", signature: "long double fminl(long double a, long double b)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fdim", insert: "fdim(x, y)", signature: "double fdim(double x, double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fdimf", insert: "fdimf(x, y)", signature: "float fdimf(float x, float y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fdiml", insert: "fdiml(x, y)", signature: "long double fdiml(long double x, long double y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "copysign", insert: "copysign(mag, sgn)", signature: "double copysign(double mag, double sgn)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "copysignf", insert: "copysignf(mag, sgn)", signature: "float copysignf(float mag, float sgn)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "copysignl", insert: "copysignl(mag, sgn)", signature: "long double copysignl(long double mag, long double sgn)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "nextafter", insert: "nextafter(from, to)", signature: "double nextafter(double from, double to)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "nextafterf", insert: "nextafterf(from, to)", signature: "float nextafterf(float from, float to)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "nextafterl", insert: "nextafterl(from, to)", signature: "long double nextafterl(long double from, long double to)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "fma", insert: "fma(x, y, z)", signature: "double fma(double x, double y, double z)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "fmaf", insert: "fmaf(x, y, z)", signature: "float fmaf(float x, float y, float z)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "lround", insert: "lround()", signature: "long lround(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "llround", insert: "llround()", signature: "long long llround(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ldexp", insert: "ldexp(x, exp)", signature: "double ldexp(double x, int exp)", header: "<math.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "frexp", insert: "frexp(x, &exp)", signature: "double frexp(double x, int *exp)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "modf", insert: "modf(x, &iptr)", signature: "double modf(double x, double *iptr)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "scalbn", insert: "scalbn(x, n)", signature: "double scalbn(double x, int n)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "isnan", insert: "isnan()", signature: "int isnan(real x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isinf", insert: "isinf()", signature: "int isinf(real x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isfinite", insert: "isfinite()", signature: "int isfinite(real x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isnormal", insert: "isnormal()", signature: "int isnormal(real x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "signbit", insert: "signbit()", signature: "int signbit(real x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fpclassify", insert: "fpclassify()", signature: "int fpclassify(real x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "INFINITY", insert: "INFINITY", signature: "#define INFINITY /* +inf */", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "NAN", insert: "NAN", signature: "#define NAN /* quiet NaN */", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "HUGE_VAL", insert: "HUGE_VAL", signature: "#define HUGE_VAL /* overflow */", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_PI", insert: "M_PI", signature: "#define M_PI 3.14159265358979323846", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_E", insert: "M_E", signature: "#define M_E 2.7182818284590452354", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "cabs", insert: "cabs()", signature: "double cabs(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cabsf", insert: "cabsf()", signature: "float cabsf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cabsl", insert: "cabsl()", signature: "long double cabsl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "carg", insert: "carg()", signature: "double carg(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cargf", insert: "cargf()", signature: "float cargf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cargl", insert: "cargl()", signature: "long double cargl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "creal", insert: "creal()", signature: "double creal(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "crealf", insert: "crealf()", signature: "float crealf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "creall", insert: "creall()", signature: "long double creall(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cimag", insert: "cimag()", signature: "double cimag(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cimagf", insert: "cimagf()", signature: "float cimagf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cimagl", insert: "cimagl()", signature: "long double cimagl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "conj", insert: "conj()", signature: "double complex conj(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "conjf", insert: "conjf()", signature: "float complex conjf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "conjl", insert: "conjl()", signature: "long double complex conjl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cproj", insert: "cproj()", signature: "double complex cproj(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cprojf", insert: "cprojf()", signature: "float complex cprojf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cprojl", insert: "cprojl()", signature: "long double complex cprojl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csqrt", insert: "csqrt()", signature: "double complex csqrt(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csqrtf", insert: "csqrtf()", signature: "float complex csqrtf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csqrtl", insert: "csqrtl()", signature: "long double complex csqrtl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cexp", insert: "cexp()", signature: "double complex cexp(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cexpf", insert: "cexpf()", signature: "float complex cexpf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cexpl", insert: "cexpl()", signature: "long double complex cexpl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "clog", insert: "clog()", signature: "double complex clog(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "clogf", insert: "clogf()", signature: "float complex clogf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "clogl", insert: "clogl()", signature: "long double complex clogl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csin", insert: "csin()", signature: "double complex csin(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csinf", insert: "csinf()", signature: "float complex csinf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csinl", insert: "csinl()", signature: "long double complex csinl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ccos", insert: "ccos()", signature: "double complex ccos(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ccosf", insert: "ccosf()", signature: "float complex ccosf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ccosl", insert: "ccosl()", signature: "long double complex ccosl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ctan", insert: "ctan()", signature: "double complex ctan(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ctanf", insert: "ctanf()", signature: "float complex ctanf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ctanl", insert: "ctanl()", signature: "long double complex ctanl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "casin", insert: "casin()", signature: "double complex casin(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "casinf", insert: "casinf()", signature: "float complex casinf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "casinl", insert: "casinl()", signature: "long double complex casinl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cacos", insert: "cacos()", signature: "double complex cacos(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cacosf", insert: "cacosf()", signature: "float complex cacosf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cacosl", insert: "cacosl()", signature: "long double complex cacosl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "catan", insert: "catan()", signature: "double complex catan(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "catanf", insert: "catanf()", signature: "float complex catanf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "catanl", insert: "catanl()", signature: "long double complex catanl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csinh", insert: "csinh()", signature: "double complex csinh(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csinhf", insert: "csinhf()", signature: "float complex csinhf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "csinhl", insert: "csinhl()", signature: "long double complex csinhl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ccosh", insert: "ccosh()", signature: "double complex ccosh(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ccoshf", insert: "ccoshf()", signature: "float complex ccoshf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ccoshl", insert: "ccoshl()", signature: "long double complex ccoshl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ctanh", insert: "ctanh()", signature: "double complex ctanh(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ctanhf", insert: "ctanhf()", signature: "float complex ctanhf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ctanhl", insert: "ctanhl()", signature: "long double complex ctanhl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "casinh", insert: "casinh()", signature: "double complex casinh(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "casinhf", insert: "casinhf()", signature: "float complex casinhf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "casinhl", insert: "casinhl()", signature: "long double complex casinhl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cacosh", insert: "cacosh()", signature: "double complex cacosh(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cacoshf", insert: "cacoshf()", signature: "float complex cacoshf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cacoshl", insert: "cacoshl()", signature: "long double complex cacoshl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "catanh", insert: "catanh()", signature: "double complex catanh(double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "catanhf", insert: "catanhf()", signature: "float complex catanhf(float complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "catanhl", insert: "catanhl()", signature: "long double complex catanhl(long double complex z)", header: "<complex.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "cpow", insert: "cpow(z, w)", signature: "double complex cpow(double complex z, double complex w)", header: "<complex.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "feclearexcept", insert: "feclearexcept(FE_ALL_EXCEPT);", signature: "int feclearexcept(int excepts)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "fetestexcept", insert: "fetestexcept(FE_ALL_EXCEPT)", signature: "int fetestexcept(int excepts)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "feraiseexcept", insert: "feraiseexcept(FE_INVALID);", signature: "int feraiseexcept(int excepts)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "fegetround", insert: "fegetround()", signature: "int fegetround(void)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "fesetround", insert: "fesetround(FE_TONEAREST);", signature: "int fesetround(int round)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "fegetenv", insert: "fegetenv(&env);", signature: "int fegetenv(fenv_t *envp)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "fesetenv", insert: "fesetenv(&env);", signature: "int fesetenv(const fenv_t *envp)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "feholdexcept", insert: "feholdexcept(&env);", signature: "int feholdexcept(fenv_t *envp)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "feupdateenv", insert: "feupdateenv(&env);", signature: "int feupdateenv(const fenv_t *envp)", header: "<fenv.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "FE_ALL_EXCEPT", insert: "FE_ALL_EXCEPT", signature: "#define FE_ALL_EXCEPT", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_DIVBYZERO", insert: "FE_DIVBYZERO", signature: "#define FE_DIVBYZERO", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_INEXACT", insert: "FE_INEXACT", signature: "#define FE_INEXACT", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_INVALID", insert: "FE_INVALID", signature: "#define FE_INVALID", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_OVERFLOW", insert: "FE_OVERFLOW", signature: "#define FE_OVERFLOW", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_UNDERFLOW", insert: "FE_UNDERFLOW", signature: "#define FE_UNDERFLOW", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_TONEAREST", insert: "FE_TONEAREST", signature: "#define FE_TONEAREST", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_UPWARD", insert: "FE_UPWARD", signature: "#define FE_UPWARD", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_DOWNWARD", insert: "FE_DOWNWARD", signature: "#define FE_DOWNWARD", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FE_TOWARDZERO", insert: "FE_TOWARDZERO", signature: "#define FE_TOWARDZERO", header: "<fenv.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "isalpha", insert: "isalpha()", signature: "int isalpha(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswalpha", insert: "iswalpha()", signature: "int iswalpha(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isdigit", insert: "isdigit()", signature: "int isdigit(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswdigit", insert: "iswdigit()", signature: "int iswdigit(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isalnum", insert: "isalnum()", signature: "int isalnum(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswalnum", insert: "iswalnum()", signature: "int iswalnum(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isxdigit", insert: "isxdigit()", signature: "int isxdigit(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswxdigit", insert: "iswxdigit()", signature: "int iswxdigit(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isspace", insert: "isspace()", signature: "int isspace(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswspace", insert: "iswspace()", signature: "int iswspace(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isblank", insert: "isblank()", signature: "int isblank(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswblank", insert: "iswblank()", signature: "int iswblank(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isupper", insert: "isupper()", signature: "int isupper(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswupper", insert: "iswupper()", signature: "int iswupper(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "islower", insert: "islower()", signature: "int islower(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswlower", insert: "iswlower()", signature: "int iswlower(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ispunct", insert: "ispunct()", signature: "int ispunct(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswpunct", insert: "iswpunct()", signature: "int iswpunct(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isprint", insert: "isprint()", signature: "int isprint(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswprint", insert: "iswprint()", signature: "int iswprint(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "isgraph", insert: "isgraph()", signature: "int isgraph(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswgraph", insert: "iswgraph()", signature: "int iswgraph(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iscntrl", insert: "iscntrl()", signature: "int iscntrl(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "iswcntrl", insert: "iswcntrl()", signature: "int iswcntrl(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "toupper", insert: "toupper()", signature: "int toupper(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "towupper", insert: "towupper()", signature: "int towupper(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "tolower", insert: "tolower()", signature: "int tolower(int c)", header: "<ctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "towlower", insert: "towlower()", signature: "int towlower(wint_t wc)", header: "<wctype.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "wcslen", insert: "wcslen()", signature: "size_t wcslen(const wchar_t *s)", header: "<wchar.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "wcscpy", insert: "wcscpy(dst, src);", signature: "wchar_t *wcscpy(wchar_t *dst, const wchar_t *src)", header: "<wchar.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "wcsncpy", insert: "wcsncpy(dst, src, n);", signature: "wchar_t *wcsncpy(wchar_t *dst, const wchar_t *src, size_t n)", header: "<wchar.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "wcscat", insert: "wcscat(dst, src);", signature: "wchar_t *wcscat(wchar_t *dst, const wchar_t *src)", header: "<wchar.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "wcscmp", insert: "wcscmp(a, b)", signature: "int wcscmp(const wchar_t *a, const wchar_t *b)", header: "<wchar.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "wcsncmp", insert: "wcsncmp(a, b, n)", signature: "int wcsncmp(const wchar_t *a, const wchar_t *b, size_t n)", header: "<wchar.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "wcschr", insert: "wcschr(s, wc)", signature: "wchar_t *wcschr(const wchar_t *s, wchar_t wc)", header: "<wchar.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "wcsstr", insert: "wcsstr(hay, needle)", signature: "wchar_t *wcsstr(const wchar_t *hay, const wchar_t *needle)", header: "<wchar.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "wmemcpy", insert: "wmemcpy(dst, src, n);", signature: "wchar_t *wmemcpy(wchar_t *dst, const wchar_t *src, size_t n)", header: "<wchar.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "wmemmove", insert: "wmemmove(dst, src, n);", signature: "wchar_t *wmemmove(wchar_t *dst, const wchar_t *src, size_t n)", header: "<wchar.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "wmemset", insert: "wmemset(dst, wc, n);", signature: "wchar_t *wmemset(wchar_t *dst, wchar_t wc, size_t n)", header: "<wchar.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "wprintf", insert: "wprintf(L\"\");", signature: "int wprintf(const wchar_t *fmt, ...)", header: "<wchar.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "swprintf", insert: "swprintf(buf, n, L\"\");", signature: "int swprintf(wchar_t *buf, size_t n, const wchar_t *fmt, ...)", header: "<wchar.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "fgetws", insert: "fgetws(buf, n, fp);", signature: "wchar_t *fgetws(wchar_t *buf, int n, FILE *fp)", header: "<wchar.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "fputws", insert: "fputws(s, fp);", signature: "int fputws(const wchar_t *s, FILE *fp)", header: "<wchar.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "mbrtowc", insert: "mbrtowc(&wc, s, n, &st)", signature: "size_t mbrtowc(wchar_t *pwc, const char *s, size_t n, mbstate_t *ps)", header: "<wchar.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "wcrtomb", insert: "wcrtomb(buf, wc, &st)", signature: "size_t wcrtomb(char *s, wchar_t wc, mbstate_t *ps)", header: "<wchar.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "bool", insert: "bool ", signature: "Boolean type (C99/C23)", header: "<stdbool.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "true", insert: "true", signature: "#define true 1", header: "<stdbool.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "false", insert: "false", signature: "#define false 0", header: "<stdbool.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "size_t", insert: "size_t ", signature: "typedef /* unsigned */ size_t", header: "<stddef.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ptrdiff_t", insert: "ptrdiff_t ", signature: "typedef /* signed */ ptrdiff_t", header: "<stddef.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "max_align_t", insert: "max_align_t ", signature: "typedef /* max aligned */ max_align_t", header: "<stddef.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "offsetof", insert: "offsetof(type, member)", signature: "size_t offsetof(type, member)", header: "<stddef.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "int8_t", insert: "int8_t ", signature: "typedef /* 8-bit */ int8_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_least8_t", insert: "int_least8_t ", signature: "typedef /* 8-bit */ int_least8_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_fast8_t", insert: "int_fast8_t ", signature: "typedef /* 8-bit */ int_fast8_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT8_MAX", insert: "INT8_MAX", signature: "#define INT8_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT8_MIN", insert: "INT8_MIN", signature: "#define INT8_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint8_t", insert: "uint8_t ", signature: "typedef /* 8-bit */ uint8_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_least8_t", insert: "uint_least8_t ", signature: "typedef /* 8-bit */ uint_least8_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_fast8_t", insert: "uint_fast8_t ", signature: "typedef /* 8-bit */ uint_fast8_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT8_MAX", insert: "UINT8_MAX", signature: "#define UINT8_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRId8", insert: "PRId8", signature: "#define PRId8 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNd8", insert: "SCNd8", signature: "#define SCNd8 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIu8", insert: "PRIu8", signature: "#define PRIu8 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNu8", insert: "SCNu8", signature: "#define SCNu8 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIx8", insert: "PRIx8", signature: "#define PRIx8 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNx8", insert: "SCNx8", signature: "#define SCNx8 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIX8", insert: "PRIX8", signature: "#define PRIX8 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNX8", insert: "SCNX8", signature: "#define SCNX8 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int16_t", insert: "int16_t ", signature: "typedef /* 16-bit */ int16_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_least16_t", insert: "int_least16_t ", signature: "typedef /* 16-bit */ int_least16_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_fast16_t", insert: "int_fast16_t ", signature: "typedef /* 16-bit */ int_fast16_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT16_MAX", insert: "INT16_MAX", signature: "#define INT16_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT16_MIN", insert: "INT16_MIN", signature: "#define INT16_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint16_t", insert: "uint16_t ", signature: "typedef /* 16-bit */ uint16_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_least16_t", insert: "uint_least16_t ", signature: "typedef /* 16-bit */ uint_least16_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_fast16_t", insert: "uint_fast16_t ", signature: "typedef /* 16-bit */ uint_fast16_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT16_MAX", insert: "UINT16_MAX", signature: "#define UINT16_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRId16", insert: "PRId16", signature: "#define PRId16 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNd16", insert: "SCNd16", signature: "#define SCNd16 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIu16", insert: "PRIu16", signature: "#define PRIu16 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNu16", insert: "SCNu16", signature: "#define SCNu16 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIx16", insert: "PRIx16", signature: "#define PRIx16 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNx16", insert: "SCNx16", signature: "#define SCNx16 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIX16", insert: "PRIX16", signature: "#define PRIX16 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNX16", insert: "SCNX16", signature: "#define SCNX16 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int32_t", insert: "int32_t ", signature: "typedef /* 32-bit */ int32_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_least32_t", insert: "int_least32_t ", signature: "typedef /* 32-bit */ int_least32_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_fast32_t", insert: "int_fast32_t ", signature: "typedef /* 32-bit */ int_fast32_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT32_MAX", insert: "INT32_MAX", signature: "#define INT32_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT32_MIN", insert: "INT32_MIN", signature: "#define INT32_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint32_t", insert: "uint32_t ", signature: "typedef /* 32-bit */ uint32_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_least32_t", insert: "uint_least32_t ", signature: "typedef /* 32-bit */ uint_least32_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_fast32_t", insert: "uint_fast32_t ", signature: "typedef /* 32-bit */ uint_fast32_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT32_MAX", insert: "UINT32_MAX", signature: "#define UINT32_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRId32", insert: "PRId32", signature: "#define PRId32 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNd32", insert: "SCNd32", signature: "#define SCNd32 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIu32", insert: "PRIu32", signature: "#define PRIu32 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNu32", insert: "SCNu32", signature: "#define SCNu32 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIx32", insert: "PRIx32", signature: "#define PRIx32 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNx32", insert: "SCNx32", signature: "#define SCNx32 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIX32", insert: "PRIX32", signature: "#define PRIX32 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNX32", insert: "SCNX32", signature: "#define SCNX32 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int64_t", insert: "int64_t ", signature: "typedef /* 64-bit */ int64_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_least64_t", insert: "int_least64_t ", signature: "typedef /* 64-bit */ int_least64_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "int_fast64_t", insert: "int_fast64_t ", signature: "typedef /* 64-bit */ int_fast64_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT64_MAX", insert: "INT64_MAX", signature: "#define INT64_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT64_MIN", insert: "INT64_MIN", signature: "#define INT64_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint64_t", insert: "uint64_t ", signature: "typedef /* 64-bit */ uint64_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_least64_t", insert: "uint_least64_t ", signature: "typedef /* 64-bit */ uint_least64_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uint_fast64_t", insert: "uint_fast64_t ", signature: "typedef /* 64-bit */ uint_fast64_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT64_MAX", insert: "UINT64_MAX", signature: "#define UINT64_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRId64", insert: "PRId64", signature: "#define PRId64 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNd64", insert: "SCNd64", signature: "#define SCNd64 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIu64", insert: "PRIu64", signature: "#define PRIu64 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNu64", insert: "SCNu64", signature: "#define SCNu64 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIx64", insert: "PRIx64", signature: "#define PRIx64 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNx64", insert: "SCNx64", signature: "#define SCNx64 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIX64", insert: "PRIX64", signature: "#define PRIX64 /* printf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNX64", insert: "SCNX64", signature: "#define SCNX64 /* scanf format */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "intptr_t", insert: "intptr_t ", signature: "intptr_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uintptr_t", insert: "uintptr_t ", signature: "uintptr_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "intmax_t", insert: "intmax_t ", signature: "intmax_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "uintmax_t", insert: "uintmax_t ", signature: "uintmax_t", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIZE_MAX", insert: "SIZE_MAX", signature: "SIZE_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTRDIFF_MAX", insert: "PTRDIFF_MAX", signature: "PTRDIFF_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CHAR_BIT", insert: "CHAR_BIT", signature: "#define CHAR_BIT", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCHAR_MIN", insert: "SCHAR_MIN", signature: "#define SCHAR_MIN", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCHAR_MAX", insert: "SCHAR_MAX", signature: "#define SCHAR_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UCHAR_MAX", insert: "UCHAR_MAX", signature: "#define UCHAR_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CHAR_MIN", insert: "CHAR_MIN", signature: "#define CHAR_MIN", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CHAR_MAX", insert: "CHAR_MAX", signature: "#define CHAR_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SHRT_MIN", insert: "SHRT_MIN", signature: "#define SHRT_MIN", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SHRT_MAX", insert: "SHRT_MAX", signature: "#define SHRT_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "USHRT_MAX", insert: "USHRT_MAX", signature: "#define USHRT_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_MIN", insert: "INT_MIN", signature: "#define INT_MIN", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_MAX", insert: "INT_MAX", signature: "#define INT_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_MAX", insert: "UINT_MAX", signature: "#define UINT_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LONG_MIN", insert: "LONG_MIN", signature: "#define LONG_MIN", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LONG_MAX", insert: "LONG_MAX", signature: "#define LONG_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ULONG_MAX", insert: "ULONG_MAX", signature: "#define ULONG_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LLONG_MIN", insert: "LLONG_MIN", signature: "#define LLONG_MIN", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LLONG_MAX", insert: "LLONG_MAX", signature: "#define LLONG_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ULLONG_MAX", insert: "ULLONG_MAX", signature: "#define ULLONG_MAX", header: "<limits.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FLT_MAX", insert: "FLT_MAX", signature: "#define FLT_MAX", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FLT_MIN", insert: "FLT_MIN", signature: "#define FLT_MIN", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FLT_EPSILON", insert: "FLT_EPSILON", signature: "#define FLT_EPSILON", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FLT_DIG", insert: "FLT_DIG", signature: "#define FLT_DIG", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FLT_MANT_DIG", insert: "FLT_MANT_DIG", signature: "#define FLT_MANT_DIG", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DBL_MAX", insert: "DBL_MAX", signature: "#define DBL_MAX", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DBL_MIN", insert: "DBL_MIN", signature: "#define DBL_MIN", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DBL_EPSILON", insert: "DBL_EPSILON", signature: "#define DBL_EPSILON", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DBL_DIG", insert: "DBL_DIG", signature: "#define DBL_DIG", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DBL_MANT_DIG", insert: "DBL_MANT_DIG", signature: "#define DBL_MANT_DIG", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LDBL_MAX", insert: "LDBL_MAX", signature: "#define LDBL_MAX", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LDBL_MIN", insert: "LDBL_MIN", signature: "#define LDBL_MIN", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LDBL_EPSILON", insert: "LDBL_EPSILON", signature: "#define LDBL_EPSILON", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LDBL_DIG", insert: "LDBL_DIG", signature: "#define LDBL_DIG", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LDBL_MANT_DIG", insert: "LDBL_MANT_DIG", signature: "#define LDBL_MANT_DIG", header: "<float.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "time", insert: "time(NULL)", signature: "time_t time(time_t *t)", header: "<time.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "clock", insert: "clock()", signature: "clock_t clock(void)", header: "<time.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "difftime", insert: "difftime(end, start)", signature: "double difftime(time_t t1, time_t t0)", header: "<time.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "mktime", insert: "mktime(&tm_val)", signature: "time_t mktime(struct tm *tm)", header: "<time.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "localtime", insert: "localtime(&now)", signature: "struct tm *localtime(const time_t *t)", header: "<time.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "gmtime", insert: "gmtime(&now)", signature: "struct tm *gmtime(const time_t *t)", header: "<time.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "strftime", insert: "strftime(buf, sizeof(buf), \"%Y-%m-%d %H:%M:%S\", tm_ptr);", signature: "size_t strftime(char *s, size_t max, const char *fmt, const struct tm *tm)", header: "<time.h>", is_fn: true, cursor_back: 47 },
    CStdSymbol { name: "ctime", insert: "ctime(&now)", signature: "char *ctime(const time_t *t)", header: "<time.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "asctime", insert: "asctime(tm_ptr)", signature: "char *asctime(const struct tm *tm)", header: "<time.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "timespec_get", insert: "timespec_get(&ts, TIME_UTC);", signature: "int timespec_get(struct timespec *ts, int base)", header: "<time.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "time_t", insert: "time_t ", signature: "typedef /* arithmetic */ time_t", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "clock_t", insert: "clock_t ", signature: "typedef /* arithmetic */ clock_t", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CLOCKS_PER_SEC", insert: "CLOCKS_PER_SEC", signature: "#define CLOCKS_PER_SEC", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "TIME_UTC", insert: "TIME_UTC", signature: "#define TIME_UTC 1", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "assert", insert: "assert();", signature: "void assert(int expr)", header: "<assert.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "static_assert", insert: "static_assert(, \"\");", signature: "static_assert(expr, msg)", header: "<assert.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "va_list", insert: "va_list ", signature: "typedef /* opaque */ va_list", header: "<stdarg.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "va_start", insert: "va_start(ap, last);", signature: "void va_start(va_list ap, last_param)", header: "<stdarg.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "va_arg", insert: "va_arg(ap, int)", signature: "T va_arg(va_list ap, T)", header: "<stdarg.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "va_end", insert: "va_end(ap);", signature: "void va_end(va_list ap)", header: "<stdarg.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "va_copy", insert: "va_copy(dest, src);", signature: "void va_copy(va_list dest, va_list src)", header: "<stdarg.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "jmp_buf", insert: "jmp_buf ", signature: "typedef /* opaque */ jmp_buf", header: "<setjmp.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "setjmp", insert: "setjmp(env)", signature: "int setjmp(jmp_buf env)", header: "<setjmp.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "longjmp", insert: "longjmp(env, 1);", signature: "void longjmp(jmp_buf env, int val)", header: "<setjmp.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "setlocale", insert: "setlocale(LC_ALL, \"\");", signature: "char *setlocale(int category, const char *locale)", header: "<locale.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "localeconv", insert: "localeconv()", signature: "struct lconv *localeconv(void)", header: "<locale.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "LC_ALL", insert: "LC_ALL", signature: "#define LC_ALL", header: "<locale.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "errno", insert: "errno", signature: "extern int errno", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPERM", insert: "EPERM", signature: "#define EPERM", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENOENT", insert: "ENOENT", signature: "#define ENOENT", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ESRCH", insert: "ESRCH", signature: "#define ESRCH", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EINTR", insert: "EINTR", signature: "#define EINTR", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EIO", insert: "EIO", signature: "#define EIO", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENXIO", insert: "ENXIO", signature: "#define ENXIO", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "E2BIG", insert: "E2BIG", signature: "#define E2BIG", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENOEXEC", insert: "ENOEXEC", signature: "#define ENOEXEC", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EBADF", insert: "EBADF", signature: "#define EBADF", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ECHILD", insert: "ECHILD", signature: "#define ECHILD", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EAGAIN", insert: "EAGAIN", signature: "#define EAGAIN", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENOMEM", insert: "ENOMEM", signature: "#define ENOMEM", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EACCES", insert: "EACCES", signature: "#define EACCES", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EFAULT", insert: "EFAULT", signature: "#define EFAULT", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EBUSY", insert: "EBUSY", signature: "#define EBUSY", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EEXIST", insert: "EEXIST", signature: "#define EEXIST", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENOTDIR", insert: "ENOTDIR", signature: "#define ENOTDIR", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EISDIR", insert: "EISDIR", signature: "#define EISDIR", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EINVAL", insert: "EINVAL", signature: "#define EINVAL", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EMFILE", insert: "EMFILE", signature: "#define EMFILE", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENOSPC", insert: "ENOSPC", signature: "#define ENOSPC", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPIPE", insert: "EPIPE", signature: "#define EPIPE", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EDOM", insert: "EDOM", signature: "#define EDOM", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ERANGE", insert: "ERANGE", signature: "#define ERANGE", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EILSEQ", insert: "EILSEQ", signature: "#define EILSEQ", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ETIMEDOUT", insert: "ETIMEDOUT", signature: "#define ETIMEDOUT", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ECONNREFUSED", insert: "ECONNREFUSED", signature: "#define ECONNREFUSED", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ECONNRESET", insert: "ECONNRESET", signature: "#define ECONNRESET", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EADDRINUSE", insert: "EADDRINUSE", signature: "#define EADDRINUSE", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENETUNREACH", insert: "ENETUNREACH", signature: "#define ENETUNREACH", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EWOULDBLOCK", insert: "EWOULDBLOCK", signature: "#define EWOULDBLOCK", header: "<errno.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "signal", insert: "signal(SIGINT, handler);", signature: "void (*signal(int sig, void (*fn)(int)))(int)", header: "<signal.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "raise", insert: "raise(SIGINT);", signature: "int raise(int sig)", header: "<signal.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "sig_atomic_t", insert: "sig_atomic_t ", signature: "typedef /* atomic */ sig_atomic_t", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGINT", insert: "SIGINT", signature: "#define SIGINT", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGTERM", insert: "SIGTERM", signature: "#define SIGTERM", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGABRT", insert: "SIGABRT", signature: "#define SIGABRT", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGSEGV", insert: "SIGSEGV", signature: "#define SIGSEGV", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGFPE", insert: "SIGFPE", signature: "#define SIGFPE", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGILL", insert: "SIGILL", signature: "#define SIGILL", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGPIPE", insert: "SIGPIPE", signature: "#define SIGPIPE", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIGKILL", insert: "SIGKILL", signature: "#define SIGKILL", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIG_IGN", insert: "SIG_IGN", signature: "#define SIG_IGN", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIG_DFL", insert: "SIG_DFL", signature: "#define SIG_DFL", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SIG_ERR", insert: "SIG_ERR", signature: "#define SIG_ERR", header: "<signal.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_bool", insert: "atomic_bool ", signature: "typedef _Atomic _Bool atomic_bool", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_int", insert: "atomic_int ", signature: "typedef _Atomic int atomic_int", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_uint", insert: "atomic_uint ", signature: "typedef _Atomic unsigned int atomic_uint", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_size_t", insert: "atomic_size_t ", signature: "typedef _Atomic size_t atomic_size_t", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_flag", insert: "atomic_flag ", signature: "typedef struct atomic_flag atomic_flag", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_init", insert: "atomic_init(&obj, val);", signature: "void atomic_init(volatile A *obj, C val)", header: "<stdatomic.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "atomic_load", insert: "atomic_load(&obj)", signature: "C atomic_load(const volatile A *obj)", header: "<stdatomic.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "atomic_store", insert: "atomic_store(&obj, val);", signature: "void atomic_store(volatile A *obj, C val)", header: "<stdatomic.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "atomic_exchange", insert: "atomic_exchange(&obj, val)", signature: "C atomic_exchange(volatile A *obj, C val)", header: "<stdatomic.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "atomic_compare_exchange_strong", insert: "atomic_compare_exchange_strong(&obj, &expected, desired)", signature: "bool atomic_compare_exchange_strong(volatile A *obj, C *expected, C desired)", header: "<stdatomic.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "atomic_compare_exchange_weak", insert: "atomic_compare_exchange_weak(&obj, &expected, desired)", signature: "bool atomic_compare_exchange_weak(volatile A *obj, C *expected, C desired)", header: "<stdatomic.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "atomic_fetch_add", insert: "atomic_fetch_add(&obj, 1);", signature: "C atomic_fetch_add(volatile A *obj, M arg)", header: "<stdatomic.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "atomic_fetch_sub", insert: "atomic_fetch_sub(&obj, 1);", signature: "C atomic_fetch_sub(volatile A *obj, M arg)", header: "<stdatomic.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "atomic_fetch_or", insert: "atomic_fetch_or(&obj, mask);", signature: "C atomic_fetch_or(volatile A *obj, M arg)", header: "<stdatomic.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "atomic_fetch_and", insert: "atomic_fetch_and(&obj, mask);", signature: "C atomic_fetch_and(volatile A *obj, M arg)", header: "<stdatomic.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "atomic_thread_fence", insert: "atomic_thread_fence(memory_order_seq_cst);", signature: "void atomic_thread_fence(memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "memory_order_relaxed", insert: "memory_order_relaxed", signature: "enum memory_order", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "memory_order_acquire", insert: "memory_order_acquire", signature: "enum memory_order", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "memory_order_release", insert: "memory_order_release", signature: "enum memory_order", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "memory_order_acq_rel", insert: "memory_order_acq_rel", signature: "enum memory_order", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "memory_order_seq_cst", insert: "memory_order_seq_cst", signature: "enum memory_order", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "thrd_t", insert: "thrd_t ", signature: "C11 thread identifier", header: "<threads.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "mtx_t", insert: "mtx_t ", signature: "C11 mutex type", header: "<threads.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "cnd_t", insert: "cnd_t ", signature: "C11 condition variable type", header: "<threads.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "thrd_create", insert: "thrd_create(&thr, fn, arg);", signature: "int thrd_create(thrd_t *thr, thrd_start_t func, void *arg)", header: "<threads.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "thrd_join", insert: "thrd_join(thr, &res);", signature: "int thrd_join(thrd_t thr, int *res)", header: "<threads.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "thrd_detach", insert: "thrd_detach(thr);", signature: "int thrd_detach(thrd_t thr)", header: "<threads.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "thrd_sleep", insert: "thrd_sleep(&dur, NULL);", signature: "int thrd_sleep(const struct timespec *dur, struct timespec *rem)", header: "<threads.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "mtx_init", insert: "mtx_init(&mtx, mtx_plain);", signature: "int mtx_init(mtx_t *mtx, int type)", header: "<threads.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "mtx_lock", insert: "mtx_lock(&mtx);", signature: "int mtx_lock(mtx_t *mtx)", header: "<threads.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "mtx_unlock", insert: "mtx_unlock(&mtx);", signature: "int mtx_unlock(mtx_t *mtx)", header: "<threads.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "mtx_destroy", insert: "mtx_destroy(&mtx);", signature: "void mtx_destroy(mtx_t *mtx)", header: "<threads.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "read", insert: "read(fd, buf, sizeof(buf));", signature: "ssize_t read(int fd, void *buf, size_t count)", header: "<unistd.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "write", insert: "write(fd, buf, len);", signature: "ssize_t write(int fd, const void *buf, size_t count)", header: "<unistd.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "close", insert: "close(fd);", signature: "int close(int fd)", header: "<unistd.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "lseek", insert: "lseek(fd, 0, SEEK_SET);", signature: "off_t lseek(int fd, off_t offset, int whence)", header: "<unistd.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "sleep", insert: "sleep(1);", signature: "unsigned int sleep(unsigned int seconds)", header: "<unistd.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "usleep", insert: "usleep(1000);", signature: "int usleep(useconds_t usec)", header: "<unistd.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "getcwd", insert: "getcwd(buf, sizeof(buf));", signature: "char *getcwd(char *buf, size_t size)", header: "<unistd.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "chdir", insert: "chdir(\"\");", signature: "int chdir(const char *path)", header: "<unistd.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "fork", insert: "fork()", signature: "pid_t fork(void)", header: "<unistd.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "execvp", insert: "execvp(argv[0], argv);", signature: "int execvp(const char *file, char *const argv[])", header: "<unistd.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "pipe", insert: "pipe(fds);", signature: "int pipe(int pipefd[2])", header: "<unistd.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "dup2", insert: "dup2(oldfd, newfd);", signature: "int dup2(int oldfd, int newfd)", header: "<unistd.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "getpid", insert: "getpid()", signature: "pid_t getpid(void)", header: "<unistd.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "access", insert: "access(path, F_OK)", signature: "int access(const char *path, int mode)", header: "<unistd.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "unlink", insert: "unlink(\"\");", signature: "int unlink(const char *path)", header: "<unistd.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "isatty", insert: "isatty(STDIN_FILENO)", signature: "int isatty(int fd)", header: "<unistd.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "getopt", insert: "getopt(argc, argv, \"hf:\")", signature: "int getopt(int argc, char *const argv[], const char *optstring)", header: "<unistd.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "open", insert: "open(\"\", O_RDONLY);", signature: "int open(const char *path, int flags, ...)", header: "<fcntl.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "fcntl", insert: "fcntl(fd, F_GETFL, 0);", signature: "int fcntl(int fd, int cmd, ...)", header: "<fcntl.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "stat", insert: "stat(path, &st);", signature: "int stat(const char *path, struct stat *buf)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "mkdir", insert: "mkdir(path, 0755);", signature: "int mkdir(const char *path, mode_t mode)", header: "<sys/stat.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "waitpid", insert: "waitpid(pid, &status, 0);", signature: "pid_t waitpid(pid_t pid, int *status, int options)", header: "<sys/wait.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "mmap", insert: "mmap(NULL, len, PROT_READ, MAP_PRIVATE, fd, 0);", signature: "void *mmap(void *addr, size_t len, int prot, int flags, int fd, off_t off)", header: "<sys/mman.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "munmap", insert: "munmap(addr, len);", signature: "int munmap(void *addr, size_t len)", header: "<sys/mman.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "opendir", insert: "opendir(\".\");", signature: "DIR *opendir(const char *name)", header: "<dirent.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "readdir", insert: "readdir(dir)", signature: "struct dirent *readdir(DIR *dirp)", header: "<dirent.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "closedir", insert: "closedir(dir);", signature: "int closedir(DIR *dirp)", header: "<dirent.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "socket", insert: "socket(AF_INET, SOCK_STREAM, 0);", signature: "int socket(int domain, int type, int protocol)", header: "<sys/socket.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "bind", insert: "bind(fd, (struct sockaddr *)&addr, sizeof(addr));", signature: "int bind(int sockfd, const struct sockaddr *addr, socklen_t addrlen)", header: "<sys/socket.h>", is_fn: true, cursor_back: 43 },
    CStdSymbol { name: "listen", insert: "listen(fd, 16);", signature: "int listen(int sockfd, int backlog)", header: "<sys/socket.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "accept", insert: "accept(fd, NULL, NULL);", signature: "int accept(int sockfd, struct sockaddr *addr, socklen_t *addrlen)", header: "<sys/socket.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "connect", insert: "connect(fd, (struct sockaddr *)&addr, sizeof(addr));", signature: "int connect(int sockfd, const struct sockaddr *addr, socklen_t addrlen)", header: "<sys/socket.h>", is_fn: true, cursor_back: 43 },
    CStdSymbol { name: "send", insert: "send(fd, buf, len, 0);", signature: "ssize_t send(int sockfd, const void *buf, size_t len, int flags)", header: "<sys/socket.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "recv", insert: "recv(fd, buf, sizeof(buf), 0);", signature: "ssize_t recv(int sockfd, void *buf, size_t len, int flags)", header: "<sys/socket.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "setsockopt", insert: "setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &opt, sizeof(opt));", signature: "int setsockopt(int fd, int level, int optname, const void *optval, socklen_t optlen)", header: "<sys/socket.h>", is_fn: true, cursor_back: 49 },
    CStdSymbol { name: "htons", insert: "htons(port)", signature: "uint16_t htons(uint16_t hostshort)", header: "<arpa/inet.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "htonl", insert: "htonl(val)", signature: "uint32_t htonl(uint32_t hostlong)", header: "<arpa/inet.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "ntohs", insert: "ntohs(netshort)", signature: "uint16_t ntohs(uint16_t netshort)", header: "<arpa/inet.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "ntohl", insert: "ntohl(netlong)", signature: "uint32_t ntohl(uint32_t netlong)", header: "<arpa/inet.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "inet_pton", insert: "inet_pton(AF_INET, \"127.0.0.1\", &addr.sin_addr);", signature: "int inet_pton(int af, const char *src, void *dst)", header: "<arpa/inet.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "inet_ntop", insert: "inet_ntop(AF_INET, &addr.sin_addr, ip, sizeof(ip));", signature: "const char *inet_ntop(int af, const void *src, char *dst, socklen_t size)", header: "<arpa/inet.h>", is_fn: true, cursor_back: 40 },
    CStdSymbol { name: "getaddrinfo", insert: "getaddrinfo(host, port, &hints, &res);", signature: "int getaddrinfo(const char *node, const char *service, const struct addrinfo *hints, struct addrinfo **res)", header: "<netdb.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "freeaddrinfo", insert: "freeaddrinfo(res);", signature: "void freeaddrinfo(struct addrinfo *res)", header: "<netdb.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "poll", insert: "poll(fds, nfds, timeout_ms);", signature: "int poll(struct pollfd *fds, nfds_t nfds, int timeout)", header: "<poll.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "pthread_t", insert: "pthread_t ", signature: "POSIX thread handle type", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "pthread_mutex_t", insert: "pthread_mutex_t ", signature: "POSIX mutex type", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "pthread_cond_t", insert: "pthread_cond_t ", signature: "POSIX condition variable type", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "pthread_create", insert: "pthread_create(&tid, NULL, worker, arg);", signature: "int pthread_create(pthread_t *t, const pthread_attr_t *a, void *(*fn)(void*), void *arg)", header: "<pthread.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "pthread_join", insert: "pthread_join(tid, NULL);", signature: "int pthread_join(pthread_t t, void **retval)", header: "<pthread.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "pthread_detach", insert: "pthread_detach(tid);", signature: "int pthread_detach(pthread_t t)", header: "<pthread.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "pthread_mutex_init", insert: "pthread_mutex_init(&mtx, NULL);", signature: "int pthread_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "pthread_mutex_lock", insert: "pthread_mutex_lock(&mtx);", signature: "int pthread_mutex_lock(pthread_mutex_t *m)", header: "<pthread.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "pthread_mutex_trylock", insert: "pthread_mutex_trylock(&mtx)", signature: "int pthread_mutex_trylock(pthread_mutex_t *m)", header: "<pthread.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "pthread_mutex_unlock", insert: "pthread_mutex_unlock(&mtx);", signature: "int pthread_mutex_unlock(pthread_mutex_t *m)", header: "<pthread.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "pthread_mutex_destroy", insert: "pthread_mutex_destroy(&mtx);", signature: "int pthread_mutex_destroy(pthread_mutex_t *m)", header: "<pthread.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "pthread_cond_wait", insert: "pthread_cond_wait(&cv, &mtx);", signature: "int pthread_cond_wait(pthread_cond_t *cv, pthread_mutex_t *m)", header: "<pthread.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "pthread_cond_signal", insert: "pthread_cond_signal(&cv);", signature: "int pthread_cond_signal(pthread_cond_t *cv)", header: "<pthread.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "pthread_cond_broadcast", insert: "pthread_cond_broadcast(&cv);", signature: "int pthread_cond_broadcast(pthread_cond_t *cv)", header: "<pthread.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "regcomp", insert: "regcomp(&re, pattern, REG_EXTENDED);", signature: "int regcomp(regex_t *preg, const char *regex, int cflags)", header: "<regex.h>", is_fn: true, cursor_back: 27 },
    CStdSymbol { name: "regexec", insert: "regexec(&re, text, 0, NULL, 0)", signature: "int regexec(const regex_t *preg, const char *str, size_t nmatch, regmatch_t pmatch[], int eflags)", header: "<regex.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "regfree", insert: "regfree(&re);", signature: "void regfree(regex_t *preg)", header: "<regex.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "Sleep", insert: "Sleep(1000);", signature: "void Sleep(DWORD dwMilliseconds)", header: "<windows.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "GetTickCount64", insert: "GetTickCount64()", signature: "ULONGLONG GetTickCount64(void)", header: "<windows.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "QueryPerformanceCounter", insert: "QueryPerformanceCounter(&t);", signature: "BOOL QueryPerformanceCounter(LARGE_INTEGER *lpCount)", header: "<windows.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "QueryPerformanceFrequency", insert: "QueryPerformanceFrequency(&freq);", signature: "BOOL QueryPerformanceFrequency(LARGE_INTEGER *lpFreq)", header: "<windows.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "GetLocalTime", insert: "GetLocalTime(&st);", signature: "void GetLocalTime(LPSYSTEMTIME lpSystemTime)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "GetLastError", insert: "GetLastError()", signature: "DWORD GetLastError(void)", header: "<windows.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "GetStdHandle", insert: "GetStdHandle(STD_OUTPUT_HANDLE)", signature: "HANDLE GetStdHandle(DWORD nStdHandle)", header: "<windows.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "SetConsoleTextAttribute", insert: "SetConsoleTextAttribute(hOut, FOREGROUND_GREEN);", signature: "BOOL SetConsoleTextAttribute(HANDLE hConsole, WORD wAttr)", header: "<windows.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "SetConsoleCursorPosition", insert: "SetConsoleCursorPosition(hOut, pos);", signature: "BOOL SetConsoleCursorPosition(HANDLE hConsole, COORD pos)", header: "<windows.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "SetConsoleOutputCP", insert: "SetConsoleOutputCP(CP_UTF8);", signature: "BOOL SetConsoleOutputCP(UINT wCodePageID)", header: "<windows.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "MessageBoxA", insert: "MessageBoxA(NULL, \"Message\", \"Title\", MB_OK);", signature: "int MessageBoxA(HWND hWnd, LPCSTR lpText, LPCSTR lpCaption, UINT uType)", header: "<windows.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "CreateThread", insert: "CreateThread(NULL, 0, worker, arg, 0, NULL);", signature: "HANDLE CreateThread(LPSECURITY_ATTRIBUTES sa, SIZE_T stack, LPTHREAD_START_ROUTINE fn, LPVOID arg, DWORD flags, LPDWORD tid)", header: "<windows.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "WaitForSingleObject", insert: "WaitForSingleObject(hThread, INFINITE);", signature: "DWORD WaitForSingleObject(HANDLE hHandle, DWORD dwMilliseconds)", header: "<windows.h>", is_fn: true, cursor_back: 19 },
    CStdSymbol { name: "CloseHandle", insert: "CloseHandle(h);", signature: "BOOL CloseHandle(HANDLE hObject)", header: "<windows.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "FindFirstFileA", insert: "FindFirstFileA(\"*\", &ffd);", signature: "HANDLE FindFirstFileA(LPCSTR lpFileName, LPWIN32_FIND_DATAA lpFindFileData)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "FindNextFileA", insert: "FindNextFileA(hFind, &ffd)", signature: "BOOL FindNextFileA(HANDLE hFindFile, LPWIN32_FIND_DATAA lpFindFileData)", header: "<windows.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "FindClose", insert: "FindClose(hFind);", signature: "BOOL FindClose(HANDLE hFindFile)", header: "<windows.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "WSAStartup", insert: "WSAStartup(MAKEWORD(2, 2), &wsa);", signature: "int WSAStartup(WORD wVersionRequested, LPWSADATA lpWSAData)", header: "<winsock2.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "WSACleanup", insert: "WSACleanup();", signature: "int WSACleanup(void)", header: "<winsock2.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "getch", insert: "getch()", signature: "int getch(void)", header: "<conio.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "getche", insert: "getche()", signature: "int getche(void)", header: "<conio.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "kbhit", insert: "kbhit()", signature: "int kbhit(void)", header: "<conio.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "__builtin_popcount", insert: "__builtin_popcount()", signature: "int __builtin_popcount(unsigned int x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_popcountll", insert: "__builtin_popcountll()", signature: "int __builtin_popcountll(unsigned long long x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_clz", insert: "__builtin_clz()", signature: "int __builtin_clz(unsigned int x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_clzll", insert: "__builtin_clzll()", signature: "int __builtin_clzll(unsigned long long x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_ctz", insert: "__builtin_ctz()", signature: "int __builtin_ctz(unsigned int x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_ctzll", insert: "__builtin_ctzll()", signature: "int __builtin_ctzll(unsigned long long x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_parity", insert: "__builtin_parity()", signature: "int __builtin_parity(unsigned int x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_bswap16", insert: "__builtin_bswap16()", signature: "uint16_t __builtin_bswap16(uint16_t x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_bswap32", insert: "__builtin_bswap32()", signature: "uint32_t __builtin_bswap32(uint32_t x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_bswap64", insert: "__builtin_bswap64()", signature: "uint64_t __builtin_bswap64(uint64_t x)", header: "<builtin>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "__builtin_expect", insert: "__builtin_expect(expr, 1)", signature: "long __builtin_expect(long expr, long expected)", header: "<builtin>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "__builtin_unreachable", insert: "__builtin_unreachable();", signature: "void __builtin_unreachable(void)", header: "<builtin>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "__builtin_prefetch", insert: "__builtin_prefetch(addr, 0, 3);", signature: "void __builtin_prefetch(const void *addr, ...)", header: "<builtin>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "__builtin_add_overflow", insert: "__builtin_add_overflow(a, b, &res)", signature: "bool __builtin_add_overflow(a, b, &res)", header: "<builtin>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "__builtin_mul_overflow", insert: "__builtin_mul_overflow(a, b, &res)", signature: "bool __builtin_mul_overflow(a, b, &res)", header: "<builtin>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "stdc_leading_zeros", insert: "stdc_leading_zeros()", signature: "unsigned int stdc_leading_zeros(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_zeros_uc", insert: "stdc_leading_zeros_uc()", signature: "unsigned int stdc_leading_zeros_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_zeros_us", insert: "stdc_leading_zeros_us()", signature: "unsigned int stdc_leading_zeros_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_zeros_ui", insert: "stdc_leading_zeros_ui()", signature: "unsigned int stdc_leading_zeros_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_zeros_ul", insert: "stdc_leading_zeros_ul()", signature: "unsigned int stdc_leading_zeros_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_zeros_ull", insert: "stdc_leading_zeros_ull()", signature: "unsigned int stdc_leading_zeros_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_ones", insert: "stdc_leading_ones()", signature: "unsigned int stdc_leading_ones(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_ones_uc", insert: "stdc_leading_ones_uc()", signature: "unsigned int stdc_leading_ones_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_ones_us", insert: "stdc_leading_ones_us()", signature: "unsigned int stdc_leading_ones_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_ones_ui", insert: "stdc_leading_ones_ui()", signature: "unsigned int stdc_leading_ones_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_ones_ul", insert: "stdc_leading_ones_ul()", signature: "unsigned int stdc_leading_ones_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_leading_ones_ull", insert: "stdc_leading_ones_ull()", signature: "unsigned int stdc_leading_ones_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_zeros", insert: "stdc_trailing_zeros()", signature: "unsigned int stdc_trailing_zeros(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_zeros_uc", insert: "stdc_trailing_zeros_uc()", signature: "unsigned int stdc_trailing_zeros_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_zeros_us", insert: "stdc_trailing_zeros_us()", signature: "unsigned int stdc_trailing_zeros_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_zeros_ui", insert: "stdc_trailing_zeros_ui()", signature: "unsigned int stdc_trailing_zeros_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_zeros_ul", insert: "stdc_trailing_zeros_ul()", signature: "unsigned int stdc_trailing_zeros_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_zeros_ull", insert: "stdc_trailing_zeros_ull()", signature: "unsigned int stdc_trailing_zeros_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_ones", insert: "stdc_trailing_ones()", signature: "unsigned int stdc_trailing_ones(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_ones_uc", insert: "stdc_trailing_ones_uc()", signature: "unsigned int stdc_trailing_ones_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_ones_us", insert: "stdc_trailing_ones_us()", signature: "unsigned int stdc_trailing_ones_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_ones_ui", insert: "stdc_trailing_ones_ui()", signature: "unsigned int stdc_trailing_ones_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_ones_ul", insert: "stdc_trailing_ones_ul()", signature: "unsigned int stdc_trailing_ones_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_trailing_ones_ull", insert: "stdc_trailing_ones_ull()", signature: "unsigned int stdc_trailing_ones_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_zero", insert: "stdc_first_leading_zero()", signature: "unsigned int stdc_first_leading_zero(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_zero_uc", insert: "stdc_first_leading_zero_uc()", signature: "unsigned int stdc_first_leading_zero_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_zero_us", insert: "stdc_first_leading_zero_us()", signature: "unsigned int stdc_first_leading_zero_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_zero_ui", insert: "stdc_first_leading_zero_ui()", signature: "unsigned int stdc_first_leading_zero_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_zero_ul", insert: "stdc_first_leading_zero_ul()", signature: "unsigned int stdc_first_leading_zero_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_zero_ull", insert: "stdc_first_leading_zero_ull()", signature: "unsigned int stdc_first_leading_zero_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_one", insert: "stdc_first_leading_one()", signature: "unsigned int stdc_first_leading_one(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_one_uc", insert: "stdc_first_leading_one_uc()", signature: "unsigned int stdc_first_leading_one_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_one_us", insert: "stdc_first_leading_one_us()", signature: "unsigned int stdc_first_leading_one_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_one_ui", insert: "stdc_first_leading_one_ui()", signature: "unsigned int stdc_first_leading_one_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_one_ul", insert: "stdc_first_leading_one_ul()", signature: "unsigned int stdc_first_leading_one_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_leading_one_ull", insert: "stdc_first_leading_one_ull()", signature: "unsigned int stdc_first_leading_one_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_zero", insert: "stdc_first_trailing_zero()", signature: "unsigned int stdc_first_trailing_zero(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_zero_uc", insert: "stdc_first_trailing_zero_uc()", signature: "unsigned int stdc_first_trailing_zero_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_zero_us", insert: "stdc_first_trailing_zero_us()", signature: "unsigned int stdc_first_trailing_zero_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_zero_ui", insert: "stdc_first_trailing_zero_ui()", signature: "unsigned int stdc_first_trailing_zero_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_zero_ul", insert: "stdc_first_trailing_zero_ul()", signature: "unsigned int stdc_first_trailing_zero_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_zero_ull", insert: "stdc_first_trailing_zero_ull()", signature: "unsigned int stdc_first_trailing_zero_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_one", insert: "stdc_first_trailing_one()", signature: "unsigned int stdc_first_trailing_one(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_one_uc", insert: "stdc_first_trailing_one_uc()", signature: "unsigned int stdc_first_trailing_one_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_one_us", insert: "stdc_first_trailing_one_us()", signature: "unsigned int stdc_first_trailing_one_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_one_ui", insert: "stdc_first_trailing_one_ui()", signature: "unsigned int stdc_first_trailing_one_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_one_ul", insert: "stdc_first_trailing_one_ul()", signature: "unsigned int stdc_first_trailing_one_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_first_trailing_one_ull", insert: "stdc_first_trailing_one_ull()", signature: "unsigned int stdc_first_trailing_one_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_zeros", insert: "stdc_count_zeros()", signature: "unsigned int stdc_count_zeros(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_zeros_uc", insert: "stdc_count_zeros_uc()", signature: "unsigned int stdc_count_zeros_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_zeros_us", insert: "stdc_count_zeros_us()", signature: "unsigned int stdc_count_zeros_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_zeros_ui", insert: "stdc_count_zeros_ui()", signature: "unsigned int stdc_count_zeros_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_zeros_ul", insert: "stdc_count_zeros_ul()", signature: "unsigned int stdc_count_zeros_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_zeros_ull", insert: "stdc_count_zeros_ull()", signature: "unsigned int stdc_count_zeros_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_ones", insert: "stdc_count_ones()", signature: "unsigned int stdc_count_ones(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_ones_uc", insert: "stdc_count_ones_uc()", signature: "unsigned int stdc_count_ones_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_ones_us", insert: "stdc_count_ones_us()", signature: "unsigned int stdc_count_ones_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_ones_ui", insert: "stdc_count_ones_ui()", signature: "unsigned int stdc_count_ones_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_ones_ul", insert: "stdc_count_ones_ul()", signature: "unsigned int stdc_count_ones_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_count_ones_ull", insert: "stdc_count_ones_ull()", signature: "unsigned int stdc_count_ones_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_has_single_bit", insert: "stdc_has_single_bit()", signature: "bool stdc_has_single_bit(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_has_single_bit_uc", insert: "stdc_has_single_bit_uc()", signature: "bool stdc_has_single_bit_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_has_single_bit_us", insert: "stdc_has_single_bit_us()", signature: "bool stdc_has_single_bit_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_has_single_bit_ui", insert: "stdc_has_single_bit_ui()", signature: "bool stdc_has_single_bit_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_has_single_bit_ul", insert: "stdc_has_single_bit_ul()", signature: "bool stdc_has_single_bit_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_has_single_bit_ull", insert: "stdc_has_single_bit_ull()", signature: "bool stdc_has_single_bit_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_width", insert: "stdc_bit_width()", signature: "unsigned int stdc_bit_width(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_width_uc", insert: "stdc_bit_width_uc()", signature: "unsigned int stdc_bit_width_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_width_us", insert: "stdc_bit_width_us()", signature: "unsigned int stdc_bit_width_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_width_ui", insert: "stdc_bit_width_ui()", signature: "unsigned int stdc_bit_width_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_width_ul", insert: "stdc_bit_width_ul()", signature: "unsigned int stdc_bit_width_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_width_ull", insert: "stdc_bit_width_ull()", signature: "unsigned int stdc_bit_width_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_floor", insert: "stdc_bit_floor()", signature: "unsigned int stdc_bit_floor(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_floor_uc", insert: "stdc_bit_floor_uc()", signature: "unsigned char stdc_bit_floor_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_floor_us", insert: "stdc_bit_floor_us()", signature: "unsigned short stdc_bit_floor_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_floor_ui", insert: "stdc_bit_floor_ui()", signature: "unsigned int stdc_bit_floor_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_floor_ul", insert: "stdc_bit_floor_ul()", signature: "unsigned long stdc_bit_floor_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_floor_ull", insert: "stdc_bit_floor_ull()", signature: "unsigned long long stdc_bit_floor_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_ceil", insert: "stdc_bit_ceil()", signature: "unsigned int stdc_bit_ceil(T value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_ceil_uc", insert: "stdc_bit_ceil_uc()", signature: "unsigned char stdc_bit_ceil_uc(unsigned char value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_ceil_us", insert: "stdc_bit_ceil_us()", signature: "unsigned short stdc_bit_ceil_us(unsigned short value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_ceil_ui", insert: "stdc_bit_ceil_ui()", signature: "unsigned int stdc_bit_ceil_ui(unsigned int value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_ceil_ul", insert: "stdc_bit_ceil_ul()", signature: "unsigned long stdc_bit_ceil_ul(unsigned long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "stdc_bit_ceil_ull", insert: "stdc_bit_ceil_ull()", signature: "unsigned long long stdc_bit_ceil_ull(unsigned long long value)", header: "<stdbit.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ckd_add", insert: "ckd_add(&res, a, b)", signature: "bool ckd_add(T *result, A a, B b)", header: "<stdckdint.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "ckd_sub", insert: "ckd_sub(&res, a, b)", signature: "bool ckd_sub(T *result, A a, B b)", header: "<stdckdint.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "ckd_mul", insert: "ckd_mul(&res, a, b)", signature: "bool ckd_mul(T *result, A a, B b)", header: "<stdckdint.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "sem_init", insert: "sem_init(&sem, 0, 1);", signature: "int sem_init(sem_t *sem, int pshared, unsigned int value)", header: "<semaphore.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "sem_wait", insert: "sem_wait(&sem);", signature: "int sem_wait(sem_t *sem)", header: "<semaphore.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "sem_trywait", insert: "sem_trywait(&sem)", signature: "int sem_trywait(sem_t *sem)", header: "<semaphore.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "sem_post", insert: "sem_post(&sem);", signature: "int sem_post(sem_t *sem)", header: "<semaphore.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "sem_destroy", insert: "sem_destroy(&sem);", signature: "int sem_destroy(sem_t *sem)", header: "<semaphore.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "sem_open", insert: "sem_open(\"/name\", O_CREAT, 0644, 1);", signature: "sem_t *sem_open(const char *name, int oflag, ...)", header: "<semaphore.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "sem_close", insert: "sem_close(sem);", signature: "int sem_close(sem_t *sem)", header: "<semaphore.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "sem_unlink", insert: "sem_unlink(\"/name\");", signature: "int sem_unlink(const char *name)", header: "<semaphore.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "dlopen", insert: "dlopen(\"lib.so\", RTLD_LAZY);", signature: "void *dlopen(const char *filename, int flags)", header: "<dlfcn.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "dlsym", insert: "dlsym(handle, \"symbol\");", signature: "void *dlsym(void *handle, const char *symbol)", header: "<dlfcn.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "dlclose", insert: "dlclose(handle);", signature: "int dlclose(void *handle)", header: "<dlfcn.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "dlerror", insert: "dlerror()", signature: "char *dlerror(void)", header: "<dlfcn.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "tcgetattr", insert: "tcgetattr(STDIN_FILENO, &orig);", signature: "int tcgetattr(int fd, struct termios *termios_p)", header: "<termios.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "tcsetattr", insert: "tcsetattr(STDIN_FILENO, TCSANOW, &raw);", signature: "int tcsetattr(int fd, int optional_actions, const struct termios *termios_p)", header: "<termios.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "cfmakeraw", insert: "cfmakeraw(&raw);", signature: "void cfmakeraw(struct termios *termios_p)", header: "<termios.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "mprotect", insert: "mprotect(addr, len, PROT_READ | PROT_WRITE);", signature: "int mprotect(void *addr, size_t len, int prot)", header: "<sys/mman.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "msync", insert: "msync(addr, len, MS_SYNC);", signature: "int msync(void *addr, size_t len, int flags)", header: "<sys/mman.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "shm_open", insert: "shm_open(\"/shm\", O_CREAT | O_RDWR, 0666);", signature: "int shm_open(const char *name, int oflag, mode_t mode)", header: "<sys/mman.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "shm_unlink", insert: "shm_unlink(\"/shm\");", signature: "int shm_unlink(const char *name)", header: "<sys/mman.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "ftruncate", insert: "ftruncate(fd, size);", signature: "int ftruncate(int fd, off_t length)", header: "<unistd.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "fsync", insert: "fsync(fd);", signature: "int fsync(int fd)", header: "<unistd.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "pread", insert: "pread(fd, buf, len, offset);", signature: "ssize_t pread(int fd, void *buf, size_t count, off_t offset)", header: "<unistd.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "pwrite", insert: "pwrite(fd, buf, len, offset);", signature: "ssize_t pwrite(int fd, const void *buf, size_t count, off_t offset)", header: "<unistd.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "shutdown", insert: "shutdown(fd, SHUT_RDWR);", signature: "int shutdown(int sockfd, int how)", header: "<sys/socket.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "sendto", insert: "sendto(fd, buf, len, 0, (struct sockaddr *)&addr, sizeof(addr));", signature: "ssize_t sendto(int fd, const void *buf, size_t len, int flags, const struct sockaddr *dest, socklen_t addrlen)", header: "<sys/socket.h>", is_fn: true, cursor_back: 55 },
    CStdSymbol { name: "recvfrom", insert: "recvfrom(fd, buf, sizeof(buf), 0, (struct sockaddr *)&src, &src_len);", signature: "ssize_t recvfrom(int fd, void *buf, size_t len, int flags, struct sockaddr *src, socklen_t *addrlen)", header: "<sys/socket.h>", is_fn: true, cursor_back: 60 },
    CStdSymbol { name: "select", insert: "select(nfds, &rfds, NULL, NULL, &tv);", signature: "int select(int nfds, fd_set *rfds, fd_set *wfds, fd_set *efds, struct timeval *timeout)", header: "<sys/select.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "gettimeofday", insert: "gettimeofday(&tv, NULL);", signature: "int gettimeofday(struct timeval *tv, void *tz)", header: "<sys/time.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "clock_gettime", insert: "clock_gettime(CLOCK_MONOTONIC, &ts);", signature: "int clock_gettime(clockid_t clk_id, struct timespec *tp)", header: "<time.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "nanosleep", insert: "nanosleep(&req, NULL);", signature: "int nanosleep(const struct timespec *req, struct timespec *rem)", header: "<time.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "getline", insert: "getline(&line, &cap, fp)", signature: "ssize_t getline(char **lineptr, size_t *n, FILE *stream)", header: "<stdio.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "asprintf", insert: "asprintf(&out, \"%s\", s);", signature: "int asprintf(char **strp, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "strcasecmp", insert: "strcasecmp(a, b)", signature: "int strcasecmp(const char *s1, const char *s2)", header: "<strings.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "strncasecmp", insert: "strncasecmp(a, b, n)", signature: "int strncasecmp(const char *s1, const char *s2, size_t n)", header: "<strings.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "O_RDONLY", insert: "O_RDONLY", signature: "#define O_RDONLY", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_WRONLY", insert: "O_WRONLY", signature: "#define O_WRONLY", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_RDWR", insert: "O_RDWR", signature: "#define O_RDWR", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_CREAT", insert: "O_CREAT", signature: "#define O_CREAT", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_TRUNC", insert: "O_TRUNC", signature: "#define O_TRUNC", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_APPEND", insert: "O_APPEND", signature: "#define O_APPEND", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_NONBLOCK", insert: "O_NONBLOCK", signature: "#define O_NONBLOCK", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_CLOEXEC", insert: "O_CLOEXEC", signature: "#define O_CLOEXEC", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "STDIN_FILENO", insert: "STDIN_FILENO", signature: "#define STDIN_FILENO", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "STDOUT_FILENO", insert: "STDOUT_FILENO", signature: "#define STDOUT_FILENO", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "STDERR_FILENO", insert: "STDERR_FILENO", signature: "#define STDERR_FILENO", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "F_OK", insert: "F_OK", signature: "#define F_OK", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "R_OK", insert: "R_OK", signature: "#define R_OK", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "W_OK", insert: "W_OK", signature: "#define W_OK", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "X_OK", insert: "X_OK", signature: "#define X_OK", header: "<unistd.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "AF_INET", insert: "AF_INET", signature: "#define AF_INET", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "AF_INET6", insert: "AF_INET6", signature: "#define AF_INET6", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "AF_UNIX", insert: "AF_UNIX", signature: "#define AF_UNIX", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SOCK_STREAM", insert: "SOCK_STREAM", signature: "#define SOCK_STREAM", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SOCK_DGRAM", insert: "SOCK_DGRAM", signature: "#define SOCK_DGRAM", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SOL_SOCKET", insert: "SOL_SOCKET", signature: "#define SOL_SOCKET", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SO_REUSEADDR", insert: "SO_REUSEADDR", signature: "#define SO_REUSEADDR", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INADDR_ANY", insert: "INADDR_ANY", signature: "#define INADDR_ANY", header: "<netinet/in.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INADDR_LOOPBACK", insert: "INADDR_LOOPBACK", signature: "#define INADDR_LOOPBACK", header: "<netinet/in.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "POLLIN", insert: "POLLIN", signature: "#define POLLIN", header: "<poll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "POLLOUT", insert: "POLLOUT", signature: "#define POLLOUT", header: "<poll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "POLLERR", insert: "POLLERR", signature: "#define POLLERR", header: "<poll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "POLLHUP", insert: "POLLHUP", signature: "#define POLLHUP", header: "<poll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PROT_READ", insert: "PROT_READ", signature: "#define PROT_READ", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PROT_WRITE", insert: "PROT_WRITE", signature: "#define PROT_WRITE", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PROT_EXEC", insert: "PROT_EXEC", signature: "#define PROT_EXEC", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MAP_SHARED", insert: "MAP_SHARED", signature: "#define MAP_SHARED", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MAP_PRIVATE", insert: "MAP_PRIVATE", signature: "#define MAP_PRIVATE", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MAP_FAILED", insert: "MAP_FAILED", signature: "#define MAP_FAILED", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CLOCK_MONOTONIC", insert: "CLOCK_MONOTONIC", signature: "#define CLOCK_MONOTONIC", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CLOCK_REALTIME", insert: "CLOCK_REALTIME", signature: "#define CLOCK_REALTIME", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_MUTEX_INITIALIZER", insert: "PTHREAD_MUTEX_INITIALIZER", signature: "#define PTHREAD_MUTEX_INITIALIZER", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_COND_INITIALIZER", insert: "PTHREAD_COND_INITIALIZER", signature: "#define PTHREAD_COND_INITIALIZER", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "sqlite3_open", insert: "sqlite3_open(\"app.db\", &db);", signature: "int sqlite3_open(const char *filename, sqlite3 **ppDb)", header: "<sqlite3.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "sqlite3_close", insert: "sqlite3_close(db);", signature: "int sqlite3_close(sqlite3 *db)", header: "<sqlite3.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "sqlite3_exec", insert: "sqlite3_exec(db, sql, NULL, NULL, &err);", signature: "int sqlite3_exec(sqlite3 *db, const char *sql, int (*cb)(void*,int,char**,char**), void *arg, char **errmsg)", header: "<sqlite3.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "sqlite3_prepare_v2", insert: "sqlite3_prepare_v2(db, sql, -1, &stmt, NULL);", signature: "int sqlite3_prepare_v2(sqlite3 *db, const char *zSql, int nByte, sqlite3_stmt **ppStmt, const char **pzTail)", header: "<sqlite3.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "sqlite3_bind_int", insert: "sqlite3_bind_int(stmt, 1, val);", signature: "int sqlite3_bind_int(sqlite3_stmt *stmt, int idx, int val)", header: "<sqlite3.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "sqlite3_bind_int64", insert: "sqlite3_bind_int64(stmt, 1, val);", signature: "int sqlite3_bind_int64(sqlite3_stmt *stmt, int idx, sqlite3_int64 val)", header: "<sqlite3.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "sqlite3_bind_double", insert: "sqlite3_bind_double(stmt, 1, val);", signature: "int sqlite3_bind_double(sqlite3_stmt *stmt, int idx, double val)", header: "<sqlite3.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "sqlite3_bind_text", insert: "sqlite3_bind_text(stmt, 1, str, -1, SQLITE_TRANSIENT);", signature: "int sqlite3_bind_text(sqlite3_stmt *stmt, int idx, const char *val, int n, void (*destructor)(void*))", header: "<sqlite3.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "sqlite3_step", insert: "sqlite3_step(stmt)", signature: "int sqlite3_step(sqlite3_stmt *stmt)", header: "<sqlite3.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "sqlite3_column_int", insert: "sqlite3_column_int(stmt, 0)", signature: "int sqlite3_column_int(sqlite3_stmt *stmt, int iCol)", header: "<sqlite3.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "sqlite3_column_double", insert: "sqlite3_column_double(stmt, 0)", signature: "double sqlite3_column_double(sqlite3_stmt *stmt, int iCol)", header: "<sqlite3.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "sqlite3_column_text", insert: "sqlite3_column_text(stmt, 0)", signature: "const unsigned char *sqlite3_column_text(sqlite3_stmt *stmt, int iCol)", header: "<sqlite3.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "sqlite3_reset", insert: "sqlite3_reset(stmt);", signature: "int sqlite3_reset(sqlite3_stmt *stmt)", header: "<sqlite3.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "sqlite3_finalize", insert: "sqlite3_finalize(stmt);", signature: "int sqlite3_finalize(sqlite3_stmt *stmt)", header: "<sqlite3.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "sqlite3_errmsg", insert: "sqlite3_errmsg(db)", signature: "const char *sqlite3_errmsg(sqlite3 *db)", header: "<sqlite3.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "SQLITE_OK", insert: "SQLITE_OK", signature: "#define SQLITE_OK 0", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_ROW", insert: "SQLITE_ROW", signature: "#define SQLITE_ROW 100", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_DONE", insert: "SQLITE_DONE", signature: "#define SQLITE_DONE 101", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_Init", insert: "SDL_Init(SDL_INIT_VIDEO);", signature: "int SDL_Init(Uint32 flags)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "SDL_Quit", insert: "SDL_Quit();", signature: "void SDL_Quit(void)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "SDL_CreateWindow", insert: "SDL_CreateWindow(\"App\", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED, 800, 600, SDL_WINDOW_SHOWN);", signature: "SDL_Window *SDL_CreateWindow(const char *title, int x, int y, int w, int h, Uint32 flags)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 80 },
    CStdSymbol { name: "SDL_DestroyWindow", insert: "SDL_DestroyWindow(win);", signature: "void SDL_DestroyWindow(SDL_Window *window)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SDL_CreateRenderer", insert: "SDL_CreateRenderer(win, -1, SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC);", signature: "SDL_Renderer *SDL_CreateRenderer(SDL_Window *win, int index, Uint32 flags)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 65 },
    CStdSymbol { name: "SDL_DestroyRenderer", insert: "SDL_DestroyRenderer(ren);", signature: "void SDL_DestroyRenderer(SDL_Renderer *renderer)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SDL_SetRenderDrawColor", insert: "SDL_SetRenderDrawColor(ren, 20, 24, 30, 255);", signature: "int SDL_SetRenderDrawColor(SDL_Renderer *ren, Uint8 r, Uint8 g, Uint8 b, Uint8 a)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "SDL_RenderClear", insert: "SDL_RenderClear(ren);", signature: "int SDL_RenderClear(SDL_Renderer *renderer)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SDL_RenderPresent", insert: "SDL_RenderPresent(ren);", signature: "void SDL_RenderPresent(SDL_Renderer *renderer)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SDL_RenderFillRect", insert: "SDL_RenderFillRect(ren, &rect);", signature: "int SDL_RenderFillRect(SDL_Renderer *ren, const SDL_Rect *rect)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "SDL_RenderDrawLine", insert: "SDL_RenderDrawLine(ren, x1, y1, x2, y2);", signature: "int SDL_RenderDrawLine(SDL_Renderer *ren, int x1, int y1, int x2, int y2)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "SDL_PollEvent", insert: "SDL_PollEvent(&ev)", signature: "int SDL_PollEvent(SDL_Event *event)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SDL_Delay", insert: "SDL_Delay(16);", signature: "void SDL_Delay(Uint32 ms)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SDL_GetTicks64", insert: "SDL_GetTicks64()", signature: "Uint64 SDL_GetTicks64(void)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "SDL_GetError", insert: "SDL_GetError()", signature: "const char *SDL_GetError(void)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "PRIdLEAST8", insert: "PRIdLEAST8", signature: "#define PRIdLEAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdLEAST16", insert: "PRIdLEAST16", signature: "#define PRIdLEAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdLEAST32", insert: "PRIdLEAST32", signature: "#define PRIdLEAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdLEAST64", insert: "PRIdLEAST64", signature: "#define PRIdLEAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdFAST8", insert: "PRIdFAST8", signature: "#define PRIdFAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdFAST16", insert: "PRIdFAST16", signature: "#define PRIdFAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdFAST32", insert: "PRIdFAST32", signature: "#define PRIdFAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdFAST64", insert: "PRIdFAST64", signature: "#define PRIdFAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdMAX", insert: "PRIdMAX", signature: "#define PRIdMAX /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIdPTR", insert: "PRIdPTR", signature: "#define PRIdPTR /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiLEAST8", insert: "PRIiLEAST8", signature: "#define PRIiLEAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiLEAST16", insert: "PRIiLEAST16", signature: "#define PRIiLEAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiLEAST32", insert: "PRIiLEAST32", signature: "#define PRIiLEAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiLEAST64", insert: "PRIiLEAST64", signature: "#define PRIiLEAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiFAST8", insert: "PRIiFAST8", signature: "#define PRIiFAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiFAST16", insert: "PRIiFAST16", signature: "#define PRIiFAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiFAST32", insert: "PRIiFAST32", signature: "#define PRIiFAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiFAST64", insert: "PRIiFAST64", signature: "#define PRIiFAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiMAX", insert: "PRIiMAX", signature: "#define PRIiMAX /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIiPTR", insert: "PRIiPTR", signature: "#define PRIiPTR /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuLEAST8", insert: "PRIuLEAST8", signature: "#define PRIuLEAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuLEAST16", insert: "PRIuLEAST16", signature: "#define PRIuLEAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuLEAST32", insert: "PRIuLEAST32", signature: "#define PRIuLEAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuLEAST64", insert: "PRIuLEAST64", signature: "#define PRIuLEAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuFAST8", insert: "PRIuFAST8", signature: "#define PRIuFAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuFAST16", insert: "PRIuFAST16", signature: "#define PRIuFAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuFAST32", insert: "PRIuFAST32", signature: "#define PRIuFAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuFAST64", insert: "PRIuFAST64", signature: "#define PRIuFAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuMAX", insert: "PRIuMAX", signature: "#define PRIuMAX /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIuPTR", insert: "PRIuPTR", signature: "#define PRIuPTR /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoLEAST8", insert: "PRIoLEAST8", signature: "#define PRIoLEAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoLEAST16", insert: "PRIoLEAST16", signature: "#define PRIoLEAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoLEAST32", insert: "PRIoLEAST32", signature: "#define PRIoLEAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoLEAST64", insert: "PRIoLEAST64", signature: "#define PRIoLEAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoFAST8", insert: "PRIoFAST8", signature: "#define PRIoFAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoFAST16", insert: "PRIoFAST16", signature: "#define PRIoFAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoFAST32", insert: "PRIoFAST32", signature: "#define PRIoFAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoFAST64", insert: "PRIoFAST64", signature: "#define PRIoFAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoMAX", insert: "PRIoMAX", signature: "#define PRIoMAX /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIoPTR", insert: "PRIoPTR", signature: "#define PRIoPTR /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxLEAST8", insert: "PRIxLEAST8", signature: "#define PRIxLEAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxLEAST16", insert: "PRIxLEAST16", signature: "#define PRIxLEAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxLEAST32", insert: "PRIxLEAST32", signature: "#define PRIxLEAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxLEAST64", insert: "PRIxLEAST64", signature: "#define PRIxLEAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxFAST8", insert: "PRIxFAST8", signature: "#define PRIxFAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxFAST16", insert: "PRIxFAST16", signature: "#define PRIxFAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxFAST32", insert: "PRIxFAST32", signature: "#define PRIxFAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxFAST64", insert: "PRIxFAST64", signature: "#define PRIxFAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxMAX", insert: "PRIxMAX", signature: "#define PRIxMAX /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIxPTR", insert: "PRIxPTR", signature: "#define PRIxPTR /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXLEAST8", insert: "PRIXLEAST8", signature: "#define PRIXLEAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXLEAST16", insert: "PRIXLEAST16", signature: "#define PRIXLEAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXLEAST32", insert: "PRIXLEAST32", signature: "#define PRIXLEAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXLEAST64", insert: "PRIXLEAST64", signature: "#define PRIXLEAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXFAST8", insert: "PRIXFAST8", signature: "#define PRIXFAST8 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXFAST16", insert: "PRIXFAST16", signature: "#define PRIXFAST16 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXFAST32", insert: "PRIXFAST32", signature: "#define PRIXFAST32 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXFAST64", insert: "PRIXFAST64", signature: "#define PRIXFAST64 /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXMAX", insert: "PRIXMAX", signature: "#define PRIXMAX /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PRIXPTR", insert: "PRIXPTR", signature: "#define PRIXPTR /* printf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdLEAST8", insert: "SCNdLEAST8", signature: "#define SCNdLEAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdLEAST16", insert: "SCNdLEAST16", signature: "#define SCNdLEAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdLEAST32", insert: "SCNdLEAST32", signature: "#define SCNdLEAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdLEAST64", insert: "SCNdLEAST64", signature: "#define SCNdLEAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdFAST8", insert: "SCNdFAST8", signature: "#define SCNdFAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdFAST16", insert: "SCNdFAST16", signature: "#define SCNdFAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdFAST32", insert: "SCNdFAST32", signature: "#define SCNdFAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdFAST64", insert: "SCNdFAST64", signature: "#define SCNdFAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdMAX", insert: "SCNdMAX", signature: "#define SCNdMAX /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNdPTR", insert: "SCNdPTR", signature: "#define SCNdPTR /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiLEAST8", insert: "SCNiLEAST8", signature: "#define SCNiLEAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiLEAST16", insert: "SCNiLEAST16", signature: "#define SCNiLEAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiLEAST32", insert: "SCNiLEAST32", signature: "#define SCNiLEAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiLEAST64", insert: "SCNiLEAST64", signature: "#define SCNiLEAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiFAST8", insert: "SCNiFAST8", signature: "#define SCNiFAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiFAST16", insert: "SCNiFAST16", signature: "#define SCNiFAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiFAST32", insert: "SCNiFAST32", signature: "#define SCNiFAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiFAST64", insert: "SCNiFAST64", signature: "#define SCNiFAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiMAX", insert: "SCNiMAX", signature: "#define SCNiMAX /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNiPTR", insert: "SCNiPTR", signature: "#define SCNiPTR /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuLEAST8", insert: "SCNuLEAST8", signature: "#define SCNuLEAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuLEAST16", insert: "SCNuLEAST16", signature: "#define SCNuLEAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuLEAST32", insert: "SCNuLEAST32", signature: "#define SCNuLEAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuLEAST64", insert: "SCNuLEAST64", signature: "#define SCNuLEAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuFAST8", insert: "SCNuFAST8", signature: "#define SCNuFAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuFAST16", insert: "SCNuFAST16", signature: "#define SCNuFAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuFAST32", insert: "SCNuFAST32", signature: "#define SCNuFAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuFAST64", insert: "SCNuFAST64", signature: "#define SCNuFAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuMAX", insert: "SCNuMAX", signature: "#define SCNuMAX /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNuPTR", insert: "SCNuPTR", signature: "#define SCNuPTR /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoLEAST8", insert: "SCNoLEAST8", signature: "#define SCNoLEAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoLEAST16", insert: "SCNoLEAST16", signature: "#define SCNoLEAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoLEAST32", insert: "SCNoLEAST32", signature: "#define SCNoLEAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoLEAST64", insert: "SCNoLEAST64", signature: "#define SCNoLEAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoFAST8", insert: "SCNoFAST8", signature: "#define SCNoFAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoFAST16", insert: "SCNoFAST16", signature: "#define SCNoFAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoFAST32", insert: "SCNoFAST32", signature: "#define SCNoFAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoFAST64", insert: "SCNoFAST64", signature: "#define SCNoFAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoMAX", insert: "SCNoMAX", signature: "#define SCNoMAX /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNoPTR", insert: "SCNoPTR", signature: "#define SCNoPTR /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxLEAST8", insert: "SCNxLEAST8", signature: "#define SCNxLEAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxLEAST16", insert: "SCNxLEAST16", signature: "#define SCNxLEAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxLEAST32", insert: "SCNxLEAST32", signature: "#define SCNxLEAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxLEAST64", insert: "SCNxLEAST64", signature: "#define SCNxLEAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxFAST8", insert: "SCNxFAST8", signature: "#define SCNxFAST8 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxFAST16", insert: "SCNxFAST16", signature: "#define SCNxFAST16 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxFAST32", insert: "SCNxFAST32", signature: "#define SCNxFAST32 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxFAST64", insert: "SCNxFAST64", signature: "#define SCNxFAST64 /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxMAX", insert: "SCNxMAX", signature: "#define SCNxMAX /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SCNxPTR", insert: "SCNxPTR", signature: "#define SCNxPTR /* scanf format macro */", header: "<inttypes.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "imaxabs", insert: "imaxabs()", signature: "intmax_t imaxabs(intmax_t j)", header: "<inttypes.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "imaxdiv", insert: "imaxdiv()", signature: "imaxdiv_t imaxdiv(intmax_t numer, intmax_t denom)", header: "<inttypes.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "strtoimax", insert: "strtoimax()", signature: "intmax_t strtoimax(const char *s, char **end, int base)", header: "<inttypes.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "strtoumax", insert: "strtoumax()", signature: "uintmax_t strtoumax(const char *s, char **end, int base)", header: "<inttypes.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "char8_t", insert: "char8_t ", signature: "typedef unsigned char char8_t", header: "<uchar.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "char16_t", insert: "char16_t ", signature: "typedef uint_least16_t char16_t", header: "<uchar.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "char32_t", insert: "char32_t ", signature: "typedef uint_least32_t char32_t", header: "<uchar.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "mbrtoc16", insert: "mbrtoc16(&c16, s, n, &st)", signature: "size_t mbrtoc16(char16_t *pc16, const char *s, size_t n, mbstate_t *ps)", header: "<uchar.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "c16rtomb", insert: "c16rtomb(buf, c16, &st)", signature: "size_t c16rtomb(char *s, char16_t c16, mbstate_t *ps)", header: "<uchar.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "mbrtoc32", insert: "mbrtoc32(&c32, s, n, &st)", signature: "size_t mbrtoc32(char32_t *pc32, const char *s, size_t n, mbstate_t *ps)", header: "<uchar.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "c32rtomb", insert: "c32rtomb(buf, c32, &st)", signature: "size_t c32rtomb(char *s, char32_t c32, mbstate_t *ps)", header: "<uchar.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "fopen_s", insert: "fopen_s(&fp, \"\", \"r\");", signature: "errno_t fopen_s(FILE **pFile, const char *path, const char *mode)", header: "<stdio.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "strcpy_s", insert: "strcpy_s(dst, sizeof(dst), src);", signature: "errno_t strcpy_s(char *dst, rsize_t dstsz, const char *src)", header: "<string.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "strncpy_s", insert: "strncpy_s(dst, sizeof(dst), src, n);", signature: "errno_t strncpy_s(char *dst, rsize_t dstsz, const char *src, rsize_t count)", header: "<string.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "strcat_s", insert: "strcat_s(dst, sizeof(dst), src);", signature: "errno_t strcat_s(char *dst, rsize_t dstsz, const char *src)", header: "<string.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "memcpy_s", insert: "memcpy_s(dst, sizeof(dst), src, n);", signature: "errno_t memcpy_s(void *dst, rsize_t dstsz, const void *src, rsize_t count)", header: "<string.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "memmove_s", insert: "memmove_s(dst, sizeof(dst), src, n);", signature: "errno_t memmove_s(void *dst, rsize_t dstsz, const void *src, rsize_t count)", header: "<string.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "sprintf_s", insert: "sprintf_s(buf, sizeof(buf), \"\");", signature: "int sprintf_s(char *buf, rsize_t bufsz, const char *fmt, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "strtok_s", insert: "strtok_s(str, \" \", &ctx)", signature: "char *strtok_s(char *str, const char *delim, char **ctx)", header: "<string.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "strtok_r", insert: "strtok_r(str, \" \", &saveptr)", signature: "char *strtok_r(char *str, const char *delim, char **saveptr)", header: "<string.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "strerror_r", insert: "strerror_r(errno, buf, sizeof(buf));", signature: "int strerror_r(int errnum, char *buf, size_t buflen)", header: "<string.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "strnlen", insert: "strnlen(s, max_len)", signature: "size_t strnlen(const char *s, size_t maxlen)", header: "<string.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "memmem", insert: "memmem(hay, haylen, needle, nlen)", signature: "void *memmem(const void *hay, size_t haylen, const void *needle, size_t nlen)", header: "<string.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "stpcpy", insert: "stpcpy(dst, src)", signature: "char *stpcpy(char *dst, const char *src)", header: "<string.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "strsep", insert: "strsep(&str, \",\")", signature: "char *strsep(char **stringp, const char *delim)", header: "<string.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "localtime_r", insert: "localtime_r(&now, &tm_out);", signature: "struct tm *localtime_r(const time_t *timep, struct tm *result)", header: "<time.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "gmtime_r", insert: "gmtime_r(&now, &tm_out);", signature: "struct tm *gmtime_r(const time_t *timep, struct tm *result)", header: "<time.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "rand_r", insert: "rand_r(&seed)", signature: "int rand_r(unsigned int *seedp)", header: "<stdlib.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "setenv", insert: "setenv(\"KEY\", \"VAL\", 1);", signature: "int setenv(const char *name, const char *value, int overwrite)", header: "<stdlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "unsetenv", insert: "unsetenv(\"KEY\");", signature: "int unsetenv(const char *name)", header: "<stdlib.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "realpath", insert: "realpath(rel, abs_buf);", signature: "char *realpath(const char *path, char *resolved_path)", header: "<stdlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "mkstemp", insert: "mkstemp(tmpl);", signature: "int mkstemp(char *template)", header: "<stdlib.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "epoll_create1", insert: "epoll_create1(EPOLL_CLOEXEC);", signature: "int epoll_create1(int flags)", header: "<sys/epoll.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "epoll_ctl", insert: "epoll_ctl(epfd, EPOLL_CTL_ADD, fd, &ev);", signature: "int epoll_ctl(int epfd, int op, int fd, struct epoll_event *event)", header: "<sys/epoll.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "epoll_wait", insert: "epoll_wait(epfd, events, max_events, timeout_ms);", signature: "int epoll_wait(int epfd, struct epoll_event *events, int maxevents, int timeout)", header: "<sys/epoll.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "ioctl", insert: "ioctl(fd, request, &arg);", signature: "int ioctl(int fd, unsigned long request, ...)", header: "<sys/ioctl.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "getrusage", insert: "getrusage(RUSAGE_SELF, &ru);", signature: "int getrusage(int who, struct rusage *usage)", header: "<sys/resource.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "getrlimit", insert: "getrlimit(RLIMIT_NOFILE, &rl);", signature: "int getrlimit(int resource, struct rlimit *rlim)", header: "<sys/resource.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "uname", insert: "uname(&uts);", signature: "int uname(struct utsname *buf)", header: "<sys/utsname.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "sigaction", insert: "sigaction(SIGINT, &sa, NULL);", signature: "int sigaction(int signum, const struct sigaction *act, struct sigaction *oldact)", header: "<signal.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "sigemptyset", insert: "sigemptyset(&sa.sa_mask);", signature: "int sigemptyset(sigset_t *set)", header: "<signal.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "sigaddset", insert: "sigaddset(&set, SIGINT);", signature: "int sigaddset(sigset_t *set, int signum)", header: "<signal.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "sigprocmask", insert: "sigprocmask(SIG_BLOCK, &set, NULL);", signature: "int sigprocmask(int how, const sigset_t *set, sigset_t *oldset)", header: "<signal.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "kill", insert: "kill(pid, SIGTERM);", signature: "int kill(pid_t pid, int sig)", header: "<signal.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "chmod", insert: "chmod(path, 0644);", signature: "int chmod(const char *path, mode_t mode)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "symlink", insert: "symlink(target, linkpath);", signature: "int symlink(const char *target, const char *linkpath)", header: "<unistd.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "readlink", insert: "readlink(path, buf, sizeof(buf) - 1);", signature: "ssize_t readlink(const char *path, char *buf, size_t bufsiz)", header: "<unistd.h>", is_fn: true, cursor_back: 27 },
    CStdSymbol { name: "sysconf", insert: "sysconf(_SC_NPROCESSORS_ONLN)", signature: "long sysconf(int name)", header: "<unistd.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "getuid", insert: "getuid()", signature: "uid_t getuid(void)", header: "<unistd.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "geteuid", insert: "geteuid()", signature: "uid_t geteuid(void)", header: "<unistd.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "glob", insert: "glob(\"*.c\", 0, NULL, &g);", signature: "int glob(const char *pattern, int flags, int (*errfunc)(const char*, int), glob_t *pglob)", header: "<glob.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "globfree", insert: "globfree(&g);", signature: "void globfree(glob_t *pglob)", header: "<glob.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "fnmatch", insert: "fnmatch(\"*.c\", name, 0)", signature: "int fnmatch(const char *pattern, const char *string, int flags)", header: "<fnmatch.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "sched_yield", insert: "sched_yield();", signature: "int sched_yield(void)", header: "<sched.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "hcreate", insert: "hcreate(1024);", signature: "int hcreate(size_t nel)", header: "<search.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "hsearch", insert: "hsearch(entry, FIND)", signature: "ENTRY *hsearch(ENTRY item, ACTION action)", header: "<search.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "hdestroy", insert: "hdestroy();", signature: "void hdestroy(void)", header: "<search.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "CreateFileA", insert: "CreateFileA(\"file.bin\", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);", signature: "HANDLE CreateFileA(LPCSTR lpFileName, DWORD dwDesiredAccess, DWORD dwShareMode, LPSECURITY_ATTRIBUTES lpSA, DWORD dwCreation, DWORD dwFlags, HANDLE hTemplate)", header: "<windows.h>", is_fn: true, cursor_back: 90 },
    CStdSymbol { name: "ReadFile", insert: "ReadFile(hFile, buf, sizeof(buf), &bytesRead, NULL);", signature: "BOOL ReadFile(HANDLE hFile, LPVOID lpBuffer, DWORD nBytesToRead, LPDWORD lpBytesRead, LPOVERLAPPED lpOverlapped)", header: "<windows.h>", is_fn: true, cursor_back: 40 },
    CStdSymbol { name: "WriteFile", insert: "WriteFile(hFile, buf, len, &bytesWritten, NULL);", signature: "BOOL WriteFile(HANDLE hFile, LPCVOID lpBuffer, DWORD nBytesToWrite, LPDWORD lpBytesWritten, LPOVERLAPPED lpOverlapped)", header: "<windows.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "DeleteFileA", insert: "DeleteFileA(\"temp.txt\");", signature: "BOOL DeleteFileA(LPCSTR lpFileName)", header: "<windows.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "CopyFileA", insert: "CopyFileA(\"src.txt\", \"dst.txt\", FALSE);", signature: "BOOL CopyFileA(LPCSTR lpExisting, LPCSTR lpNew, BOOL bFailIfExists)", header: "<windows.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "MoveFileA", insert: "MoveFileA(\"old.txt\", \"new.txt\");", signature: "BOOL MoveFileA(LPCSTR lpExisting, LPCSTR lpNew)", header: "<windows.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "CreateDirectoryA", insert: "CreateDirectoryA(\"out\", NULL);", signature: "BOOL CreateDirectoryA(LPCSTR lpPathName, LPSECURITY_ATTRIBUTES lpSA)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "RemoveDirectoryA", insert: "RemoveDirectoryA(\"out\");", signature: "BOOL RemoveDirectoryA(LPCSTR lpPathName)", header: "<windows.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "GetFileSizeEx", insert: "GetFileSizeEx(hFile, &fsize);", signature: "BOOL GetFileSizeEx(HANDLE hFile, PLARGE_INTEGER lpFileSize)", header: "<windows.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "GetCurrentDirectoryA", insert: "GetCurrentDirectoryA(sizeof(buf), buf);", signature: "DWORD GetCurrentDirectoryA(DWORD nBufferLength, LPSTR lpBuffer)", header: "<windows.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "SetCurrentDirectoryA", insert: "SetCurrentDirectoryA(\"C:\\\\\");", signature: "BOOL SetCurrentDirectoryA(LPCSTR lpPathName)", header: "<windows.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "VirtualAlloc", insert: "VirtualAlloc(NULL, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);", signature: "LPVOID VirtualAlloc(LPVOID lpAddress, SIZE_T dwSize, DWORD flAllocationType, DWORD flProtect)", header: "<windows.h>", is_fn: true, cursor_back: 50 },
    CStdSymbol { name: "VirtualFree", insert: "VirtualFree(ptr, 0, MEM_RELEASE);", signature: "BOOL VirtualFree(LPVOID lpAddress, SIZE_T dwSize, DWORD dwFreeType)", header: "<windows.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "VirtualProtect", insert: "VirtualProtect(ptr, size, PAGE_EXECUTE_READ, &oldProt);", signature: "BOOL VirtualProtect(LPVOID lpAddress, SIZE_T dwSize, DWORD flNewProtect, PDWORD lpflOldProtect)", header: "<windows.h>", is_fn: true, cursor_back: 40 },
    CStdSymbol { name: "HeapAlloc", insert: "HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, size);", signature: "LPVOID HeapAlloc(HANDLE hHeap, DWORD dwFlags, SIZE_T dwBytes)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "HeapFree", insert: "HeapFree(GetProcessHeap(), 0, ptr);", signature: "BOOL HeapFree(HANDLE hHeap, DWORD dwFlags, LPVOID lpMem)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "GetProcessHeap", insert: "GetProcessHeap()", signature: "HANDLE GetProcessHeap(void)", header: "<windows.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "CreateMutexA", insert: "CreateMutexA(NULL, FALSE, NULL);", signature: "HANDLE CreateMutexA(LPSECURITY_ATTRIBUTES lpSA, BOOL bInitialOwner, LPCSTR lpName)", header: "<windows.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "ReleaseMutex", insert: "ReleaseMutex(hMutex);", signature: "BOOL ReleaseMutex(HANDLE hMutex)", header: "<windows.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "CreateEventA", insert: "CreateEventA(NULL, TRUE, FALSE, NULL);", signature: "HANDLE CreateEventA(LPSECURITY_ATTRIBUTES lpSA, BOOL bManualReset, BOOL bInitialState, LPCSTR lpName)", header: "<windows.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "SetEvent", insert: "SetEvent(hEvent);", signature: "BOOL SetEvent(HANDLE hEvent)", header: "<windows.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "ResetEvent", insert: "ResetEvent(hEvent);", signature: "BOOL ResetEvent(HANDLE hEvent)", header: "<windows.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "InitializeCriticalSection", insert: "InitializeCriticalSection(&cs);", signature: "void InitializeCriticalSection(LPCRITICAL_SECTION lpCS)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "EnterCriticalSection", insert: "EnterCriticalSection(&cs);", signature: "void EnterCriticalSection(LPCRITICAL_SECTION lpCS)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "LeaveCriticalSection", insert: "LeaveCriticalSection(&cs);", signature: "void LeaveCriticalSection(LPCRITICAL_SECTION lpCS)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "DeleteCriticalSection", insert: "DeleteCriticalSection(&cs);", signature: "void DeleteCriticalSection(LPCRITICAL_SECTION lpCS)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "LoadLibraryA", insert: "LoadLibraryA(\"user32.dll\");", signature: "HMODULE LoadLibraryA(LPCSTR lpLibFileName)", header: "<windows.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "GetProcAddress", insert: "GetProcAddress(hMod, \"FuncName\");", signature: "FARPROC GetProcAddress(HMODULE hModule, LPCSTR lpProcName)", header: "<windows.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "FreeLibrary", insert: "FreeLibrary(hMod);", signature: "BOOL FreeLibrary(HMODULE hLibModule)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "CreateProcessA", insert: "CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);", signature: "BOOL CreateProcessA(LPCSTR app, LPSTR cmd, LPSECURITY_ATTRIBUTES pa, LPSECURITY_ATTRIBUTES ta, BOOL inherit, DWORD flags, LPVOID env, LPCSTR cwd, LPSTARTUPINFOA si, LPPROCESS_INFORMATION pi)", header: "<windows.h>", is_fn: true, cursor_back: 55 },
    CStdSymbol { name: "GetCurrentProcessId", insert: "GetCurrentProcessId()", signature: "DWORD GetCurrentProcessId(void)", header: "<windows.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "GetCurrentThreadId", insert: "GetCurrentThreadId()", signature: "DWORD GetCurrentThreadId(void)", header: "<windows.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "ExitProcess", insert: "ExitProcess(0);", signature: "void ExitProcess(UINT uExitCode)", header: "<windows.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "GetSystemInfo", insert: "GetSystemInfo(&sysInfo);", signature: "void GetSystemInfo(LPSYSTEM_INFO lpSystemInfo)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "GetAsyncKeyState", insert: "GetAsyncKeyState(VK_ESCAPE)", signature: "SHORT GetAsyncKeyState(int vKey)", header: "<windows.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "Beep", insert: "Beep(750, 300);", signature: "BOOL Beep(DWORD dwFreq, DWORD dwDuration)", header: "<windows.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "RegisterClassExA", insert: "RegisterClassExA(&wc);", signature: "ATOM RegisterClassExA(const WNDCLASSEXA *lpwcx)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "CreateWindowExA", insert: "CreateWindowExA(0, cls, \"Title\", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 800, 600, NULL, NULL, hInst, NULL);", signature: "HWND CreateWindowExA(DWORD exStyle, LPCSTR cls, LPCSTR name, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE inst, LPVOID param)", header: "<windows.h>", is_fn: true, cursor_back: 95 },
    CStdSymbol { name: "ShowWindow", insert: "ShowWindow(hwnd, SW_SHOW);", signature: "BOOL ShowWindow(HWND hWnd, int nCmdShow)", header: "<windows.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "UpdateWindow", insert: "UpdateWindow(hwnd);", signature: "BOOL UpdateWindow(HWND hWnd)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "GetMessageA", insert: "GetMessageA(&msg, NULL, 0, 0)", signature: "BOOL GetMessageA(LPMSG lpMsg, HWND hWnd, UINT min, UINT max)", header: "<windows.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "PeekMessageA", insert: "PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)", signature: "BOOL PeekMessageA(LPMSG lpMsg, HWND hWnd, UINT min, UINT max, UINT wRemoveMsg)", header: "<windows.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "TranslateMessage", insert: "TranslateMessage(&msg);", signature: "BOOL TranslateMessage(const MSG *lpMsg)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "DispatchMessageA", insert: "DispatchMessageA(&msg);", signature: "LRESULT DispatchMessageA(const MSG *lpMsg)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "DefWindowProcA", insert: "DefWindowProcA(hwnd, msg, wParam, lParam)", signature: "LRESULT DefWindowProcA(HWND hWnd, UINT Msg, WPARAM wParam, LPARAM lParam)", header: "<windows.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "PostQuitMessage", insert: "PostQuitMessage(0);", signature: "void PostQuitMessage(int nExitCode)", header: "<windows.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "INVALID_HANDLE_VALUE", insert: "INVALID_HANDLE_VALUE", signature: "#define INVALID_HANDLE_VALUE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GENERIC_READ", insert: "GENERIC_READ", signature: "#define GENERIC_READ", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GENERIC_WRITE", insert: "GENERIC_WRITE", signature: "#define GENERIC_WRITE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CREATE_ALWAYS", insert: "CREATE_ALWAYS", signature: "#define CREATE_ALWAYS", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "OPEN_EXISTING", insert: "OPEN_EXISTING", signature: "#define OPEN_EXISTING", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MEM_COMMIT", insert: "MEM_COMMIT", signature: "#define MEM_COMMIT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MEM_RESERVE", insert: "MEM_RESERVE", signature: "#define MEM_RESERVE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MEM_RELEASE", insert: "MEM_RELEASE", signature: "#define MEM_RELEASE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PAGE_READWRITE", insert: "PAGE_READWRITE", signature: "#define PAGE_READWRITE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INFINITE", insert: "INFINITE", signature: "#define INFINITE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WAIT_OBJECT_0", insert: "WAIT_OBJECT_0", signature: "#define WAIT_OBJECT_0", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "STD_OUTPUT_HANDLE", insert: "STD_OUTPUT_HANDLE", signature: "#define STD_OUTPUT_HANDLE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "STD_INPUT_HANDLE", insert: "STD_INPUT_HANDLE", signature: "#define STD_INPUT_HANDLE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CP_UTF8", insert: "CP_UTF8", signature: "#define CP_UTF8", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_PAINT", insert: "WM_PAINT", signature: "#define WM_PAINT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_DESTROY", insert: "WM_DESTROY", signature: "#define WM_DESTROY", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_KEYDOWN", insert: "WM_KEYDOWN", signature: "#define WM_KEYDOWN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_LBUTTONDOWN", insert: "WM_LBUTTONDOWN", signature: "#define WM_LBUTTONDOWN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_ESCAPE", insert: "VK_ESCAPE", signature: "#define VK_ESCAPE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_SPACE", insert: "VK_SPACE", signature: "#define VK_SPACE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_RETURN", insert: "VK_RETURN", signature: "#define VK_RETURN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_LEFT", insert: "VK_LEFT", signature: "#define VK_LEFT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_RIGHT", insert: "VK_RIGHT", signature: "#define VK_RIGHT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_UP", insert: "VK_UP", signature: "#define VK_UP", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_DOWN", insert: "VK_DOWN", signature: "#define VK_DOWN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "glClear", insert: "glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);", signature: "void glClear(GLbitfield mask)", header: "<GL/gl.h>", is_fn: true, cursor_back: 41 },
    CStdSymbol { name: "glClearColor", insert: "glClearColor(0.1f, 0.1f, 0.12f, 1.0f);", signature: "void glClearColor(GLfloat r, GLfloat g, GLfloat b, GLfloat a)", header: "<GL/gl.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "glViewport", insert: "glViewport(0, 0, width, height);", signature: "void glViewport(GLint x, GLint y, GLsizei width, GLsizei height)", header: "<GL/gl.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "glEnable", insert: "glEnable(GL_DEPTH_TEST);", signature: "void glEnable(GLenum cap)", header: "<GL/gl.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "glDisable", insert: "glDisable(GL_DEPTH_TEST);", signature: "void glDisable(GLenum cap)", header: "<GL/gl.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "glBlendFunc", insert: "glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);", signature: "void glBlendFunc(GLenum sfactor, GLenum dfactor)", header: "<GL/gl.h>", is_fn: true, cursor_back: 38 },
    CStdSymbol { name: "glGenBuffers", insert: "glGenBuffers(1, &vbo);", signature: "void glGenBuffers(GLsizei n, GLuint *buffers)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glBindBuffer", insert: "glBindBuffer(GL_ARRAY_BUFFER, vbo);", signature: "void glBindBuffer(GLenum target, GLuint buffer)", header: "<GL/gl.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "glBufferData", insert: "glBufferData(GL_ARRAY_BUFFER, sizeof(verts), verts, GL_STATIC_DRAW);", signature: "void glBufferData(GLenum target, GLsizeiptr size, const void *data, GLenum usage)", header: "<GL/gl.h>", is_fn: true, cursor_back: 55 },
    CStdSymbol { name: "glGenVertexArrays", insert: "glGenVertexArrays(1, &vao);", signature: "void glGenVertexArrays(GLsizei n, GLuint *arrays)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glBindVertexArray", insert: "glBindVertexArray(vao);", signature: "void glBindVertexArray(GLuint array)", header: "<GL/gl.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "glVertexAttribPointer", insert: "glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, 3 * sizeof(float), (void *)0);", signature: "void glVertexAttribPointer(GLuint index, GLint size, GLenum type, GLboolean norm, GLsizei stride, const void *ptr)", header: "<GL/gl.h>", is_fn: true, cursor_back: 60 },
    CStdSymbol { name: "glEnableVertexAttribArray", insert: "glEnableVertexAttribArray(0);", signature: "void glEnableVertexAttribArray(GLuint index)", header: "<GL/gl.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "glCreateShader", insert: "glCreateShader(GL_VERTEX_SHADER)", signature: "GLuint glCreateShader(GLenum shaderType)", header: "<GL/gl.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "glShaderSource", insert: "glShaderSource(shader, 1, &src, NULL);", signature: "void glShaderSource(GLuint shader, GLsizei count, const GLchar **string, const GLint *length)", header: "<GL/gl.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "glCompileShader", insert: "glCompileShader(shader);", signature: "void glCompileShader(GLuint shader)", header: "<GL/gl.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "glCreateProgram", insert: "glCreateProgram()", signature: "GLuint glCreateProgram(void)", header: "<GL/gl.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "glAttachShader", insert: "glAttachShader(prog, shader);", signature: "void glAttachShader(GLuint program, GLuint shader)", header: "<GL/gl.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "glLinkProgram", insert: "glLinkProgram(prog);", signature: "void glLinkProgram(GLuint program)", header: "<GL/gl.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "glUseProgram", insert: "glUseProgram(prog);", signature: "void glUseProgram(GLuint program)", header: "<GL/gl.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "glGetUniformLocation", insert: "glGetUniformLocation(prog, \"uMVP\")", signature: "GLint glGetUniformLocation(GLuint program, const GLchar *name)", header: "<GL/gl.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "glUniform1i", insert: "glUniform1i(loc, val);", signature: "void glUniform1i(GLint location, GLint v0)", header: "<GL/gl.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "glUniform1f", insert: "glUniform1f(loc, val);", signature: "void glUniform1f(GLint location, GLfloat v0)", header: "<GL/gl.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "glUniform3f", insert: "glUniform3f(loc, x, y, z);", signature: "void glUniform3f(GLint location, GLfloat v0, GLfloat v1, GLfloat v2)", header: "<GL/gl.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "glUniform4f", insert: "glUniform4f(loc, x, y, z, w);", signature: "void glUniform4f(GLint location, GLfloat v0, GLfloat v1, GLfloat v2, GLfloat v3)", header: "<GL/gl.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "glUniformMatrix4fv", insert: "glUniformMatrix4fv(loc, 1, GL_FALSE, &mat[0][0]);", signature: "void glUniformMatrix4fv(GLint loc, GLsizei count, GLboolean transpose, const GLfloat *value)", header: "<GL/gl.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "glDrawArrays", insert: "glDrawArrays(GL_TRIANGLES, 0, count);", signature: "void glDrawArrays(GLenum mode, GLint first, GLsizei count)", header: "<GL/gl.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "glDrawElements", insert: "glDrawElements(GL_TRIANGLES, count, GL_UNSIGNED_INT, 0);", signature: "void glDrawElements(GLenum mode, GLsizei count, GLenum type, const void *indices)", header: "<GL/gl.h>", is_fn: true, cursor_back: 42 },
    CStdSymbol { name: "glGenTextures", insert: "glGenTextures(1, &tex);", signature: "void glGenTextures(GLsizei n, GLuint *textures)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glBindTexture", insert: "glBindTexture(GL_TEXTURE_2D, tex);", signature: "void glBindTexture(GLenum target, GLuint texture)", header: "<GL/gl.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "glTexImage2D", insert: "glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, data);", signature: "void glTexImage2D(GLenum target, GLint level, GLint internalformat, GLsizei width, GLsizei height, GLint border, GLenum format, GLenum type, const void *data)", header: "<GL/gl.h>", is_fn: true, cursor_back: 65 },
    CStdSymbol { name: "glTexParameteri", insert: "glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);", signature: "void glTexParameteri(GLenum target, GLenum pname, GLint param)", header: "<GL/gl.h>", is_fn: true, cursor_back: 48 },
    CStdSymbol { name: "glfwInit", insert: "glfwInit()", signature: "int glfwInit(void)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "glfwTerminate", insert: "glfwTerminate();", signature: "void glfwTerminate(void)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "glfwCreateWindow", insert: "glfwCreateWindow(800, 600, \"App\", NULL, NULL);", signature: "GLFWwindow *glfwCreateWindow(int width, int height, const char *title, GLFWmonitor *monitor, GLFWwindow *share)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "glfwMakeContextCurrent", insert: "glfwMakeContextCurrent(win);", signature: "void glfwMakeContextCurrent(GLFWwindow *window)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "glfwWindowShouldClose", insert: "glfwWindowShouldClose(win)", signature: "int glfwWindowShouldClose(GLFWwindow *window)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "glfwSwapBuffers", insert: "glfwSwapBuffers(win);", signature: "void glfwSwapBuffers(GLFWwindow *window)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "glfwPollEvents", insert: "glfwPollEvents();", signature: "void glfwPollEvents(void)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "glfwGetKey", insert: "glfwGetKey(win, GLFW_KEY_ESCAPE)", signature: "int glfwGetKey(GLFWwindow *window, int key)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "glfwGetTime", insert: "glfwGetTime()", signature: "double glfwGetTime(void)", header: "<GLFW/glfw3.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "InitWindow", insert: "InitWindow(800, 600, \"Raylib App\");", signature: "void InitWindow(int width, int height, const char *title)", header: "<raylib.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "CloseWindow", insert: "CloseWindow();", signature: "void CloseWindow(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "WindowShouldClose", insert: "WindowShouldClose()", signature: "bool WindowShouldClose(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "SetTargetFPS", insert: "SetTargetFPS(60);", signature: "void SetTargetFPS(int fps)", header: "<raylib.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "GetFrameTime", insert: "GetFrameTime()", signature: "float GetFrameTime(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "BeginDrawing", insert: "BeginDrawing();", signature: "void BeginDrawing(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EndDrawing", insert: "EndDrawing();", signature: "void EndDrawing(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "ClearBackground", insert: "ClearBackground(RAYWHITE);", signature: "void ClearBackground(Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "DrawText", insert: "DrawText(\"Hello!\", 20, 20, 24, DARKGRAY);", signature: "void DrawText(const char *text, int posX, int posY, int fontSize, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "DrawFPS", insert: "DrawFPS(10, 10);", signature: "void DrawFPS(int posX, int posY)", header: "<raylib.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "DrawLine", insert: "DrawLine(x1, y1, x2, y2, BLACK);", signature: "void DrawLine(int x1, int y1, int x2, int y2, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "DrawCircle", insert: "DrawCircle(cx, cy, r, RED);", signature: "void DrawCircle(int centerX, int centerY, float radius, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "DrawRectangle", insert: "DrawRectangle(x, y, w, h, BLUE);", signature: "void DrawRectangle(int posX, int posY, int width, int height, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "DrawRectangleRec", insert: "DrawRectangleRec(rec, BLUE);", signature: "void DrawRectangleRec(Rectangle rec, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "IsKeyDown", insert: "IsKeyDown(KEY_RIGHT)", signature: "bool IsKeyDown(int key)", header: "<raylib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "IsKeyPressed", insert: "IsKeyPressed(KEY_SPACE)", signature: "bool IsKeyPressed(int key)", header: "<raylib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "IsMouseButtonPressed", insert: "IsMouseButtonPressed(MOUSE_BUTTON_LEFT)", signature: "bool IsMouseButtonPressed(int button)", header: "<raylib.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "GetMousePosition", insert: "GetMousePosition()", signature: "Vector2 GetMousePosition(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "LoadTexture", insert: "LoadTexture(\"sprite.png\");", signature: "Texture2D LoadTexture(const char *fileName)", header: "<raylib.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "DrawTexture", insert: "DrawTexture(tex, x, y, WHITE);", signature: "void DrawTexture(Texture2D texture, int posX, int posY, Color tint)", header: "<raylib.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "UnloadTexture", insert: "UnloadTexture(tex);", signature: "void UnloadTexture(Texture2D texture)", header: "<raylib.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "CheckCollisionRecs", insert: "CheckCollisionRecs(rec1, rec2)", signature: "bool CheckCollisionRecs(Rectangle rec1, Rectangle rec2)", header: "<raylib.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "CheckCollisionCircles", insert: "CheckCollisionCircles(c1, r1, c2, r2)", signature: "bool CheckCollisionCircles(Vector2 c1, float r1, Vector2 c2, float r2)", header: "<raylib.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "compress", insert: "compress(dst, &dst_len, src, src_len);", signature: "int compress(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen)", header: "<zlib.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "compress2", insert: "compress2(dst, &dst_len, src, src_len, Z_BEST_COMPRESSION);", signature: "int compress2(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen, int level)", header: "<zlib.h>", is_fn: true, cursor_back: 45 },
    CStdSymbol { name: "uncompress", insert: "uncompress(dst, &dst_len, src, src_len);", signature: "int uncompress(Bytef *dest, uLongf *destLen, const Bytef *source, uLong sourceLen)", header: "<zlib.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "crc32", insert: "crc32(0L, buf, len)", signature: "uLong crc32(uLong crc, const Bytef *buf, uInt len)", header: "<zlib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "adler32", insert: "adler32(1L, buf, len)", signature: "uLong adler32(uLong adler, const Bytef *buf, uInt len)", header: "<zlib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "gzopen", insert: "gzopen(\"file.gz\", \"rb\");", signature: "gzFile gzopen(const char *path, const char *mode)", header: "<zlib.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "gzread", insert: "gzread(gz, buf, sizeof(buf));", signature: "int gzread(gzFile file, voidp buf, unsigned len)", header: "<zlib.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "gzwrite", insert: "gzwrite(gz, buf, len);", signature: "int gzwrite(gzFile file, voidpc buf, unsigned len)", header: "<zlib.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "gzclose", insert: "gzclose(gz);", signature: "int gzclose(gzFile file)", header: "<zlib.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "curl_global_init", insert: "curl_global_init(CURL_GLOBAL_DEFAULT);", signature: "CURLcode curl_global_init(long flags)", header: "<curl/curl.h>", is_fn: true, cursor_back: 21 },
    CStdSymbol { name: "curl_global_cleanup", insert: "curl_global_cleanup();", signature: "void curl_global_cleanup(void)", header: "<curl/curl.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "curl_easy_init", insert: "curl_easy_init()", signature: "CURL *curl_easy_init(void)", header: "<curl/curl.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "curl_easy_setopt", insert: "curl_easy_setopt(curl, CURLOPT_URL, \"https://example.com\");", signature: "CURLcode curl_easy_setopt(CURL *handle, CURLoption option, ...)", header: "<curl/curl.h>", is_fn: true, cursor_back: 40 },
    CStdSymbol { name: "curl_easy_perform", insert: "curl_easy_perform(curl);", signature: "CURLcode curl_easy_perform(CURL *easy_handle)", header: "<curl/curl.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "curl_easy_cleanup", insert: "curl_easy_cleanup(curl);", signature: "void curl_easy_cleanup(CURL *handle)", header: "<curl/curl.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "curl_easy_strerror", insert: "curl_easy_strerror(res)", signature: "const char *curl_easy_strerror(CURLcode errornum)", header: "<curl/curl.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "curl_slist_append", insert: "curl_slist_append(headers, \"Content-Type: application/json\");", signature: "struct curl_slist *curl_slist_append(struct curl_slist *list, const char *string)", header: "<curl/curl.h>", is_fn: true, cursor_back: 40 },
    CStdSymbol { name: "curl_slist_free_all", insert: "curl_slist_free_all(headers);", signature: "void curl_slist_free_all(struct curl_slist *list)", header: "<curl/curl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "SHA256", insert: "SHA256(data, len, digest);", signature: "unsigned char *SHA256(const unsigned char *d, size_t n, unsigned char *md)", header: "<openssl/sha.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "EVP_MD_CTX_new", insert: "EVP_MD_CTX_new()", signature: "EVP_MD_CTX *EVP_MD_CTX_new(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_DigestInit_ex", insert: "EVP_DigestInit_ex(ctx, EVP_sha256(), NULL);", signature: "int EVP_DigestInit_ex(EVP_MD_CTX *ctx, const EVP_MD *type, ENGINE *impl)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "EVP_DigestUpdate", insert: "EVP_DigestUpdate(ctx, data, len);", signature: "int EVP_DigestUpdate(EVP_MD_CTX *ctx, const void *d, size_t cnt)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "EVP_DigestFinal_ex", insert: "EVP_DigestFinal_ex(ctx, md, &md_len);", signature: "int EVP_DigestFinal_ex(EVP_MD_CTX *ctx, unsigned char *md, unsigned int *s)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "EVP_MD_CTX_free", insert: "EVP_MD_CTX_free(ctx);", signature: "void EVP_MD_CTX_free(EVP_MD_CTX *ctx)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "RAND_bytes", insert: "RAND_bytes(buf, sizeof(buf));", signature: "int RAND_bytes(unsigned char *buf, int num)", header: "<openssl/rand.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "initscr", insert: "initscr();", signature: "WINDOW *initscr(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "endwin", insert: "endwin();", signature: "int endwin(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "cbreak", insert: "cbreak();", signature: "int cbreak(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "noecho", insert: "noecho();", signature: "int noecho(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "keypad", insert: "keypad(stdscr, TRUE);", signature: "int keypad(WINDOW *win, bool bf)", header: "<ncurses.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "curs_set", insert: "curs_set(0);", signature: "int curs_set(int visibility)", header: "<ncurses.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "start_color", insert: "start_color();", signature: "int start_color(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "init_pair", insert: "init_pair(1, COLOR_GREEN, COLOR_BLACK);", signature: "int init_pair(short pair, short fg, short bg)", header: "<ncurses.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "printw", insert: "printw(\"\");", signature: "int printw(const char *fmt, ...)", header: "<ncurses.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "mvprintw", insert: "mvprintw(y, x, \"\");", signature: "int mvprintw(int y, int x, const char *fmt, ...)", header: "<ncurses.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "refresh", insert: "refresh();", signature: "int refresh(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "attron", insert: "attron(A_BOLD);", signature: "int attron(int attrs)", header: "<ncurses.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "attroff", insert: "attroff(A_BOLD);", signature: "int attroff(int attrs)", header: "<ncurses.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "INT_LEAST8_MIN", insert: "INT_LEAST8_MIN", signature: "#define INT_LEAST8_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_LEAST8_MAX", insert: "INT_LEAST8_MAX", signature: "#define INT_LEAST8_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_LEAST8_MAX", insert: "UINT_LEAST8_MAX", signature: "#define UINT_LEAST8_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST8_MIN", insert: "INT_FAST8_MIN", signature: "#define INT_FAST8_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST8_MAX", insert: "INT_FAST8_MAX", signature: "#define INT_FAST8_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_FAST8_MAX", insert: "UINT_FAST8_MAX", signature: "#define UINT_FAST8_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT8_C", insert: "INT8_C()", signature: "int_least8_t INT8_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "UINT8_C", insert: "UINT8_C()", signature: "uint_least8_t UINT8_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "INT_LEAST16_MIN", insert: "INT_LEAST16_MIN", signature: "#define INT_LEAST16_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_LEAST16_MAX", insert: "INT_LEAST16_MAX", signature: "#define INT_LEAST16_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_LEAST16_MAX", insert: "UINT_LEAST16_MAX", signature: "#define UINT_LEAST16_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST16_MIN", insert: "INT_FAST16_MIN", signature: "#define INT_FAST16_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST16_MAX", insert: "INT_FAST16_MAX", signature: "#define INT_FAST16_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_FAST16_MAX", insert: "UINT_FAST16_MAX", signature: "#define UINT_FAST16_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT16_C", insert: "INT16_C()", signature: "int_least16_t INT16_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "UINT16_C", insert: "UINT16_C()", signature: "uint_least16_t UINT16_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "INT_LEAST32_MIN", insert: "INT_LEAST32_MIN", signature: "#define INT_LEAST32_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_LEAST32_MAX", insert: "INT_LEAST32_MAX", signature: "#define INT_LEAST32_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_LEAST32_MAX", insert: "UINT_LEAST32_MAX", signature: "#define UINT_LEAST32_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST32_MIN", insert: "INT_FAST32_MIN", signature: "#define INT_FAST32_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST32_MAX", insert: "INT_FAST32_MAX", signature: "#define INT_FAST32_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_FAST32_MAX", insert: "UINT_FAST32_MAX", signature: "#define UINT_FAST32_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT32_C", insert: "INT32_C()", signature: "int_least32_t INT32_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "UINT32_C", insert: "UINT32_C()", signature: "uint_least32_t UINT32_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "INT_LEAST64_MIN", insert: "INT_LEAST64_MIN", signature: "#define INT_LEAST64_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_LEAST64_MAX", insert: "INT_LEAST64_MAX", signature: "#define INT_LEAST64_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_LEAST64_MAX", insert: "UINT_LEAST64_MAX", signature: "#define UINT_LEAST64_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST64_MIN", insert: "INT_FAST64_MIN", signature: "#define INT_FAST64_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT_FAST64_MAX", insert: "INT_FAST64_MAX", signature: "#define INT_FAST64_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINT_FAST64_MAX", insert: "UINT_FAST64_MAX", signature: "#define UINT_FAST64_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INT64_C", insert: "INT64_C()", signature: "int_least64_t INT64_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "UINT64_C", insert: "UINT64_C()", signature: "uint_least64_t UINT64_C(c)", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "INTPTR_MIN", insert: "INTPTR_MIN", signature: "#define INTPTR_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INTPTR_MAX", insert: "INTPTR_MAX", signature: "#define INTPTR_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINTPTR_MAX", insert: "UINTPTR_MAX", signature: "#define UINTPTR_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INTMAX_MIN", insert: "INTMAX_MIN", signature: "#define INTMAX_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INTMAX_MAX", insert: "INTMAX_MAX", signature: "#define INTMAX_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "UINTMAX_MAX", insert: "UINTMAX_MAX", signature: "#define UINTMAX_MAX", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTRDIFF_MIN", insert: "PTRDIFF_MIN", signature: "#define PTRDIFF_MIN", header: "<stdint.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "INTMAX_C", insert: "INTMAX_C()", signature: "#define INTMAX_C", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "UINTMAX_C", insert: "UINTMAX_C()", signature: "#define UINTMAX_C", header: "<stdint.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "nan", insert: "nan(\"\")", signature: "double nan(const char *tagp)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "nanf", insert: "nanf(\"\")", signature: "float nanf(const char *tagp)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "nanl", insert: "nanl(\"\")", signature: "long double nanl(const char *tagp)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "ilogb", insert: "ilogb()", signature: "int ilogb(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ilogbf", insert: "ilogbf()", signature: "int ilogbf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "ilogbl", insert: "ilogbl()", signature: "int ilogbl(long double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "lrint", insert: "lrint()", signature: "long lrint(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "llrint", insert: "llrint()", signature: "long long llrint(double x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "lrintf", insert: "lrintf()", signature: "long lrintf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "llrintf", insert: "llrintf()", signature: "long long llrintf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "lroundf", insert: "lroundf()", signature: "long lroundf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "llroundf", insert: "llroundf()", signature: "long long llroundf(float x)", header: "<math.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "fmal", insert: "fmal(x, y, z)", signature: "long double fmal(long double x, long double y, long double z)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "ldexpf", insert: "ldexpf(x, exp)", signature: "float ldexpf(float x, int exp)", header: "<math.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "ldexpl", insert: "ldexpl(x, exp)", signature: "long double ldexpl(long double x, int exp)", header: "<math.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "frexpf", insert: "frexpf(x, &exp)", signature: "float frexpf(float x, int *exp)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "frexpl", insert: "frexpl(x, &exp)", signature: "long double frexpl(long double x, int *exp)", header: "<math.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "modff", insert: "modff(x, &ip)", signature: "float modff(float x, float *iptr)", header: "<math.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "modfl", insert: "modfl(x, &ip)", signature: "long double modfl(long double x, long double *iptr)", header: "<math.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "remquo", insert: "remquo(x, y, &q)", signature: "double remquo(double x, double y, int *quo)", header: "<math.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "isgreater", insert: "isgreater(x, y)", signature: "int isgreater(real x, real y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "isgreaterequal", insert: "isgreaterequal(x, y)", signature: "int isgreaterequal(real x, real y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "isless", insert: "isless(x, y)", signature: "int isless(real x, real y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "islessequal", insert: "islessequal(x, y)", signature: "int islessequal(real x, real y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "isunordered", insert: "isunordered(x, y)", signature: "int isunordered(real x, real y)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "atomic_load_explicit", insert: "atomic_load_explicit(&obj, memory_order_acquire)", signature: "C atomic_load_explicit(const volatile A *obj, memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "atomic_store_explicit", insert: "atomic_store_explicit(&obj, val, memory_order_release);", signature: "void atomic_store_explicit(volatile A *obj, C val, memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "atomic_exchange_explicit", insert: "atomic_exchange_explicit(&obj, val, memory_order_acq_rel)", signature: "C atomic_exchange_explicit(volatile A *obj, C val, memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "atomic_compare_exchange_strong_explicit", insert: "atomic_compare_exchange_strong_explicit(&obj, &exp, des, memory_order_acq_rel, memory_order_acquire)", signature: "bool atomic_compare_exchange_strong_explicit(volatile A *obj, C *expected, C desired, memory_order succ, memory_order fail)", header: "<stdatomic.h>", is_fn: true, cursor_back: 55 },
    CStdSymbol { name: "atomic_compare_exchange_weak_explicit", insert: "atomic_compare_exchange_weak_explicit(&obj, &exp, des, memory_order_acq_rel, memory_order_acquire)", signature: "bool atomic_compare_exchange_weak_explicit(volatile A *obj, C *expected, C desired, memory_order succ, memory_order fail)", header: "<stdatomic.h>", is_fn: true, cursor_back: 55 },
    CStdSymbol { name: "atomic_fetch_add_explicit", insert: "atomic_fetch_add_explicit(&obj, 1, memory_order_relaxed);", signature: "C atomic_fetch_add_explicit(volatile A *obj, M arg, memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "atomic_fetch_sub_explicit", insert: "atomic_fetch_sub_explicit(&obj, 1, memory_order_relaxed);", signature: "C atomic_fetch_sub_explicit(volatile A *obj, M arg, memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "atomic_fetch_xor", insert: "atomic_fetch_xor(&obj, mask);", signature: "C atomic_fetch_xor(volatile A *obj, M arg)", header: "<stdatomic.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "atomic_flag_test_and_set", insert: "atomic_flag_test_and_set(&flag)", signature: "bool atomic_flag_test_and_set(volatile atomic_flag *obj)", header: "<stdatomic.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "atomic_flag_clear", insert: "atomic_flag_clear(&flag);", signature: "void atomic_flag_clear(volatile atomic_flag *obj)", header: "<stdatomic.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "atomic_is_lock_free", insert: "atomic_is_lock_free(&obj)", signature: "bool atomic_is_lock_free(const volatile A *obj)", header: "<stdatomic.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "atomic_signal_fence", insert: "atomic_signal_fence(memory_order_seq_cst);", signature: "void atomic_signal_fence(memory_order order)", header: "<stdatomic.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "atomic_char", insert: "atomic_char ", signature: "typedef _Atomic char atomic_char", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_uchar", insert: "atomic_uchar ", signature: "typedef _Atomic unsigned char atomic_uchar", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_short", insert: "atomic_short ", signature: "typedef _Atomic short atomic_short", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_ushort", insert: "atomic_ushort ", signature: "typedef _Atomic unsigned short atomic_ushort", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_long", insert: "atomic_long ", signature: "typedef _Atomic long atomic_long", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_ulong", insert: "atomic_ulong ", signature: "typedef _Atomic unsigned long atomic_ulong", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_llong", insert: "atomic_llong ", signature: "typedef _Atomic long long atomic_llong", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_ullong", insert: "atomic_ullong ", signature: "typedef _Atomic unsigned long long atomic_ullong", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_intptr_t", insert: "atomic_intptr_t ", signature: "typedef _Atomic intptr_t atomic_intptr_t", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "atomic_uintptr_t", insert: "atomic_uintptr_t ", signature: "typedef _Atomic uintptr_t atomic_uintptr_t", header: "<stdatomic.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "and", insert: "and", signature: "#define and &&", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "and_eq", insert: "and_eq", signature: "#define and_eq &=", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "bitand", insert: "bitand", signature: "#define bitand &", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "bitor", insert: "bitor", signature: "#define bitor |", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "compl", insert: "compl", signature: "#define compl ~", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "not", insert: "not", signature: "#define not !", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "not_eq", insert: "not_eq", signature: "#define not_eq !=", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "or", insert: "or", signature: "#define or ||", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "or_eq", insert: "or_eq", signature: "#define or_eq |=", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "xor", insert: "xor", signature: "#define xor ^", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "xor_eq", insert: "xor_eq", signature: "#define xor_eq ^=", header: "<iso646.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LC_COLLATE", insert: "LC_COLLATE", signature: "#define LC_COLLATE LC_COLLATE", header: "<locale.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LC_CTYPE", insert: "LC_CTYPE", signature: "#define LC_CTYPE LC_CTYPE", header: "<locale.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LC_MONETARY", insert: "LC_MONETARY", signature: "#define LC_MONETARY LC_MONETARY", header: "<locale.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LC_NUMERIC", insert: "LC_NUMERIC", signature: "#define LC_NUMERIC LC_NUMERIC", header: "<locale.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LC_TIME", insert: "LC_TIME", signature: "#define LC_TIME LC_TIME", header: "<locale.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "_IOFBF", insert: "_IOFBF", signature: "#define _IOFBF _IOFBF", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "_IOLBF", insert: "_IOLBF", signature: "#define _IOLBF _IOLBF", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "_IONBF", insert: "_IONBF", signature: "#define _IONBF _IONBF", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "L_tmpnam", insert: "L_tmpnam", signature: "#define L_tmpnam L_tmpnam", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "TMP_MAX", insert: "TMP_MAX", signature: "#define TMP_MAX TMP_MAX", header: "<stdio.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_CUR_MAX", insert: "MB_CUR_MAX", signature: "#define MB_CUR_MAX MB_CUR_MAX", header: "<stdlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "glDeleteBuffers", insert: "glDeleteBuffers(1, &vbo);", signature: "void glDeleteBuffers(GLsizei n, const GLuint *buffers)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glDeleteVertexArrays", insert: "glDeleteVertexArrays(1, &vao);", signature: "void glDeleteVertexArrays(GLsizei n, const GLuint *arrays)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glDeleteTextures", insert: "glDeleteTextures(1, &tex);", signature: "void glDeleteTextures(GLsizei n, const GLuint *textures)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glDeleteShader", insert: "glDeleteShader(shader);", signature: "void glDeleteShader(GLuint shader)", header: "<GL/gl.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "glDeleteProgram", insert: "glDeleteProgram(prog);", signature: "void glDeleteProgram(GLuint program)", header: "<GL/gl.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "glGetShaderiv", insert: "glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);", signature: "void glGetShaderiv(GLuint shader, GLenum pname, GLint *params)", header: "<GL/gl.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "glGetShaderInfoLog", insert: "glGetShaderInfoLog(shader, sizeof(log), NULL, log);", signature: "void glGetShaderInfoLog(GLuint shader, GLsizei maxLen, GLsizei *len, GLchar *infoLog)", header: "<GL/gl.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "glGetProgramiv", insert: "glGetProgramiv(prog, GL_LINK_STATUS, &ok);", signature: "void glGetProgramiv(GLuint program, GLenum pname, GLint *params)", header: "<GL/gl.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "glGetProgramInfoLog", insert: "glGetProgramInfoLog(prog, sizeof(log), NULL, log);", signature: "void glGetProgramInfoLog(GLuint program, GLsizei maxLen, GLsizei *len, GLchar *infoLog)", header: "<GL/gl.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "glActiveTexture", insert: "glActiveTexture(GL_TEXTURE0);", signature: "void glActiveTexture(GLenum texture)", header: "<GL/gl.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "glGenerateMipmap", insert: "glGenerateMipmap(GL_TEXTURE_2D);", signature: "void glGenerateMipmap(GLenum target)", header: "<GL/gl.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "glPolygonMode", insert: "glPolygonMode(GL_FRONT_AND_BACK, GL_LINE);", signature: "void glPolygonMode(GLenum face, GLenum mode)", header: "<GL/gl.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "glCullFace", insert: "glCullFace(GL_BACK);", signature: "void glCullFace(GLenum mode)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glDepthFunc", insert: "glDepthFunc(GL_LESS);", signature: "void glDepthFunc(GLenum func)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glScissor", insert: "glScissor(x, y, w, h);", signature: "void glScissor(GLint x, GLint y, GLsizei width, GLsizei height)", header: "<GL/gl.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "glGetError", insert: "glGetError()", signature: "GLenum glGetError(void)", header: "<GL/gl.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "glGetString", insert: "glGetString(GL_VERSION)", signature: "const GLubyte *glGetString(GLenum name)", header: "<GL/gl.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "glGenFramebuffers", insert: "glGenFramebuffers(1, &fbo);", signature: "void glGenFramebuffers(GLsizei n, GLuint *framebuffers)", header: "<GL/gl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "glBindFramebuffer", insert: "glBindFramebuffer(GL_FRAMEBUFFER, fbo);", signature: "void glBindFramebuffer(GLenum target, GLuint framebuffer)", header: "<GL/gl.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "glFramebufferTexture2D", insert: "glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);", signature: "void glFramebufferTexture2D(GLenum target, GLenum attachment, GLenum textarget, GLuint texture, GLint level)", header: "<GL/gl.h>", is_fn: true, cursor_back: 65 },
    CStdSymbol { name: "glCheckFramebufferStatus", insert: "glCheckFramebufferStatus(GL_FRAMEBUFFER)", signature: "GLenum glCheckFramebufferStatus(GLenum target)", header: "<GL/gl.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "glReadPixels", insert: "glReadPixels(0, 0, w, h, GL_RGBA, GL_UNSIGNED_BYTE, pixels);", signature: "void glReadPixels(GLint x, GLint y, GLsizei w, GLsizei h, GLenum format, GLenum type, void *data)", header: "<GL/gl.h>", is_fn: true, cursor_back: 45 },
    CStdSymbol { name: "glUniform2f", insert: "glUniform2f(loc, x, y);", signature: "void glUniform2f(GLint location, GLfloat v0, GLfloat v1)", header: "<GL/gl.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "glUniform1ui", insert: "glUniform1ui(loc, val);", signature: "void glUniform1ui(GLint location, GLuint v0)", header: "<GL/gl.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "glUniformMatrix3fv", insert: "glUniformMatrix3fv(loc, 1, GL_FALSE, &mat[0][0]);", signature: "void glUniformMatrix3fv(GLint loc, GLsizei count, GLboolean transpose, const GLfloat *value)", header: "<GL/gl.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "GL_COLOR_BUFFER_BIT", insert: "GL_COLOR_BUFFER_BIT", signature: "#define GL_COLOR_BUFFER_BIT", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_DEPTH_BUFFER_BIT", insert: "GL_DEPTH_BUFFER_BIT", signature: "#define GL_DEPTH_BUFFER_BIT", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_STENCIL_BUFFER_BIT", insert: "GL_STENCIL_BUFFER_BIT", signature: "#define GL_STENCIL_BUFFER_BIT", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TRIANGLES", insert: "GL_TRIANGLES", signature: "#define GL_TRIANGLES", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TRIANGLE_STRIP", insert: "GL_TRIANGLE_STRIP", signature: "#define GL_TRIANGLE_STRIP", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TRIANGLE_FAN", insert: "GL_TRIANGLE_FAN", signature: "#define GL_TRIANGLE_FAN", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_LINES", insert: "GL_LINES", signature: "#define GL_LINES", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_LINE_STRIP", insert: "GL_LINE_STRIP", signature: "#define GL_LINE_STRIP", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_POINTS", insert: "GL_POINTS", signature: "#define GL_POINTS", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_ARRAY_BUFFER", insert: "GL_ARRAY_BUFFER", signature: "#define GL_ARRAY_BUFFER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_ELEMENT_ARRAY_BUFFER", insert: "GL_ELEMENT_ARRAY_BUFFER", signature: "#define GL_ELEMENT_ARRAY_BUFFER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_STATIC_DRAW", insert: "GL_STATIC_DRAW", signature: "#define GL_STATIC_DRAW", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_DYNAMIC_DRAW", insert: "GL_DYNAMIC_DRAW", signature: "#define GL_DYNAMIC_DRAW", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_STREAM_DRAW", insert: "GL_STREAM_DRAW", signature: "#define GL_STREAM_DRAW", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_VERTEX_SHADER", insert: "GL_VERTEX_SHADER", signature: "#define GL_VERTEX_SHADER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_FRAGMENT_SHADER", insert: "GL_FRAGMENT_SHADER", signature: "#define GL_FRAGMENT_SHADER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_GEOMETRY_SHADER", insert: "GL_GEOMETRY_SHADER", signature: "#define GL_GEOMETRY_SHADER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_COMPUTE_SHADER", insert: "GL_COMPUTE_SHADER", signature: "#define GL_COMPUTE_SHADER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_COMPILE_STATUS", insert: "GL_COMPILE_STATUS", signature: "#define GL_COMPILE_STATUS", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_LINK_STATUS", insert: "GL_LINK_STATUS", signature: "#define GL_LINK_STATUS", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE_2D", insert: "GL_TEXTURE_2D", signature: "#define GL_TEXTURE_2D", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE_MIN_FILTER", insert: "GL_TEXTURE_MIN_FILTER", signature: "#define GL_TEXTURE_MIN_FILTER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE_MAG_FILTER", insert: "GL_TEXTURE_MAG_FILTER", signature: "#define GL_TEXTURE_MAG_FILTER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE_WRAP_S", insert: "GL_TEXTURE_WRAP_S", signature: "#define GL_TEXTURE_WRAP_S", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE_WRAP_T", insert: "GL_TEXTURE_WRAP_T", signature: "#define GL_TEXTURE_WRAP_T", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_LINEAR", insert: "GL_LINEAR", signature: "#define GL_LINEAR", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_NEAREST", insert: "GL_NEAREST", signature: "#define GL_NEAREST", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_REPEAT", insert: "GL_REPEAT", signature: "#define GL_REPEAT", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_CLAMP_TO_EDGE", insert: "GL_CLAMP_TO_EDGE", signature: "#define GL_CLAMP_TO_EDGE", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_RGBA", insert: "GL_RGBA", signature: "#define GL_RGBA", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_RGB", insert: "GL_RGB", signature: "#define GL_RGB", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_UNSIGNED_BYTE", insert: "GL_UNSIGNED_BYTE", signature: "#define GL_UNSIGNED_BYTE", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_FLOAT", insert: "GL_FLOAT", signature: "#define GL_FLOAT", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_UNSIGNED_INT", insert: "GL_UNSIGNED_INT", signature: "#define GL_UNSIGNED_INT", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TRUE", insert: "GL_TRUE", signature: "#define GL_TRUE", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_FALSE", insert: "GL_FALSE", signature: "#define GL_FALSE", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_DEPTH_TEST", insert: "GL_DEPTH_TEST", signature: "#define GL_DEPTH_TEST", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_BLEND", insert: "GL_BLEND", signature: "#define GL_BLEND", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_CULL_FACE", insert: "GL_CULL_FACE", signature: "#define GL_CULL_FACE", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_SRC_ALPHA", insert: "GL_SRC_ALPHA", signature: "#define GL_SRC_ALPHA", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_ONE_MINUS_SRC_ALPHA", insert: "GL_ONE_MINUS_SRC_ALPHA", signature: "#define GL_ONE_MINUS_SRC_ALPHA", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_FRAMEBUFFER", insert: "GL_FRAMEBUFFER", signature: "#define GL_FRAMEBUFFER", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_FRAMEBUFFER_COMPLETE", insert: "GL_FRAMEBUFFER_COMPLETE", signature: "#define GL_FRAMEBUFFER_COMPLETE", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_NO_ERROR", insert: "GL_NO_ERROR", signature: "#define GL_NO_ERROR", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE0", insert: "GL_TEXTURE0", signature: "#define GL_TEXTURE0", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE1", insert: "GL_TEXTURE1", signature: "#define GL_TEXTURE1", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE2", insert: "GL_TEXTURE2", signature: "#define GL_TEXTURE2", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE3", insert: "GL_TEXTURE3", signature: "#define GL_TEXTURE3", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE4", insert: "GL_TEXTURE4", signature: "#define GL_TEXTURE4", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE5", insert: "GL_TEXTURE5", signature: "#define GL_TEXTURE5", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE6", insert: "GL_TEXTURE6", signature: "#define GL_TEXTURE6", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE7", insert: "GL_TEXTURE7", signature: "#define GL_TEXTURE7", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE8", insert: "GL_TEXTURE8", signature: "#define GL_TEXTURE8", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE9", insert: "GL_TEXTURE9", signature: "#define GL_TEXTURE9", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE10", insert: "GL_TEXTURE10", signature: "#define GL_TEXTURE10", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE11", insert: "GL_TEXTURE11", signature: "#define GL_TEXTURE11", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE12", insert: "GL_TEXTURE12", signature: "#define GL_TEXTURE12", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE13", insert: "GL_TEXTURE13", signature: "#define GL_TEXTURE13", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE14", insert: "GL_TEXTURE14", signature: "#define GL_TEXTURE14", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GL_TEXTURE15", insert: "GL_TEXTURE15", signature: "#define GL_TEXTURE15", header: "<GL/gl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_A", insert: "GLFW_KEY_A", signature: "#define GLFW_KEY_A", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_B", insert: "GLFW_KEY_B", signature: "#define GLFW_KEY_B", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_C", insert: "GLFW_KEY_C", signature: "#define GLFW_KEY_C", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_D", insert: "GLFW_KEY_D", signature: "#define GLFW_KEY_D", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_E", insert: "GLFW_KEY_E", signature: "#define GLFW_KEY_E", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_F", insert: "GLFW_KEY_F", signature: "#define GLFW_KEY_F", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_G", insert: "GLFW_KEY_G", signature: "#define GLFW_KEY_G", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_H", insert: "GLFW_KEY_H", signature: "#define GLFW_KEY_H", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_I", insert: "GLFW_KEY_I", signature: "#define GLFW_KEY_I", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_J", insert: "GLFW_KEY_J", signature: "#define GLFW_KEY_J", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_K", insert: "GLFW_KEY_K", signature: "#define GLFW_KEY_K", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_L", insert: "GLFW_KEY_L", signature: "#define GLFW_KEY_L", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_M", insert: "GLFW_KEY_M", signature: "#define GLFW_KEY_M", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_N", insert: "GLFW_KEY_N", signature: "#define GLFW_KEY_N", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_O", insert: "GLFW_KEY_O", signature: "#define GLFW_KEY_O", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_P", insert: "GLFW_KEY_P", signature: "#define GLFW_KEY_P", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_Q", insert: "GLFW_KEY_Q", signature: "#define GLFW_KEY_Q", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_R", insert: "GLFW_KEY_R", signature: "#define GLFW_KEY_R", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_S", insert: "GLFW_KEY_S", signature: "#define GLFW_KEY_S", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_T", insert: "GLFW_KEY_T", signature: "#define GLFW_KEY_T", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_U", insert: "GLFW_KEY_U", signature: "#define GLFW_KEY_U", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_V", insert: "GLFW_KEY_V", signature: "#define GLFW_KEY_V", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_W", insert: "GLFW_KEY_W", signature: "#define GLFW_KEY_W", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_X", insert: "GLFW_KEY_X", signature: "#define GLFW_KEY_X", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_Y", insert: "GLFW_KEY_Y", signature: "#define GLFW_KEY_Y", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_Z", insert: "GLFW_KEY_Z", signature: "#define GLFW_KEY_Z", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_0", insert: "GLFW_KEY_0", signature: "#define GLFW_KEY_0", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_1", insert: "GLFW_KEY_1", signature: "#define GLFW_KEY_1", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_2", insert: "GLFW_KEY_2", signature: "#define GLFW_KEY_2", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_3", insert: "GLFW_KEY_3", signature: "#define GLFW_KEY_3", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_4", insert: "GLFW_KEY_4", signature: "#define GLFW_KEY_4", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_5", insert: "GLFW_KEY_5", signature: "#define GLFW_KEY_5", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_6", insert: "GLFW_KEY_6", signature: "#define GLFW_KEY_6", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_7", insert: "GLFW_KEY_7", signature: "#define GLFW_KEY_7", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_8", insert: "GLFW_KEY_8", signature: "#define GLFW_KEY_8", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_9", insert: "GLFW_KEY_9", signature: "#define GLFW_KEY_9", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_ESCAPE", insert: "GLFW_KEY_ESCAPE", signature: "#define GLFW_KEY_ESCAPE", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_ENTER", insert: "GLFW_KEY_ENTER", signature: "#define GLFW_KEY_ENTER", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_SPACE", insert: "GLFW_KEY_SPACE", signature: "#define GLFW_KEY_SPACE", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_TAB", insert: "GLFW_KEY_TAB", signature: "#define GLFW_KEY_TAB", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_BACKSPACE", insert: "GLFW_KEY_BACKSPACE", signature: "#define GLFW_KEY_BACKSPACE", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_UP", insert: "GLFW_KEY_UP", signature: "#define GLFW_KEY_UP", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_DOWN", insert: "GLFW_KEY_DOWN", signature: "#define GLFW_KEY_DOWN", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_LEFT", insert: "GLFW_KEY_LEFT", signature: "#define GLFW_KEY_LEFT", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_RIGHT", insert: "GLFW_KEY_RIGHT", signature: "#define GLFW_KEY_RIGHT", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_LEFT_SHIFT", insert: "GLFW_KEY_LEFT_SHIFT", signature: "#define GLFW_KEY_LEFT_SHIFT", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_KEY_LEFT_CONTROL", insert: "GLFW_KEY_LEFT_CONTROL", signature: "#define GLFW_KEY_LEFT_CONTROL", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_PRESS", insert: "GLFW_PRESS", signature: "#define GLFW_PRESS", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_RELEASE", insert: "GLFW_RELEASE", signature: "#define GLFW_RELEASE", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_REPEAT", insert: "GLFW_REPEAT", signature: "#define GLFW_REPEAT", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_MOUSE_BUTTON_LEFT", insert: "GLFW_MOUSE_BUTTON_LEFT", signature: "#define GLFW_MOUSE_BUTTON_LEFT", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GLFW_MOUSE_BUTTON_RIGHT", insert: "GLFW_MOUSE_BUTTON_RIGHT", signature: "#define GLFW_MOUSE_BUTTON_RIGHT", header: "<GLFW/glfw3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_LoadBMP", insert: "SDL_LoadBMP(\"img.bmp\");", signature: "SDL_Surface *SDL_LoadBMP(const char *file)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SDL_FreeSurface", insert: "SDL_FreeSurface(surf);", signature: "void SDL_FreeSurface(SDL_Surface *surface)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "SDL_CreateTextureFromSurface", insert: "SDL_CreateTextureFromSurface(ren, surf);", signature: "SDL_Texture *SDL_CreateTextureFromSurface(SDL_Renderer *ren, SDL_Surface *surf)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "SDL_DestroyTexture", insert: "SDL_DestroyTexture(tex);", signature: "void SDL_DestroyTexture(SDL_Texture *texture)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SDL_RenderCopy", insert: "SDL_RenderCopy(ren, tex, NULL, &dst);", signature: "int SDL_RenderCopy(SDL_Renderer *ren, SDL_Texture *tex, const SDL_Rect *src, const SDL_Rect *dst)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "SDL_RenderCopyEx", insert: "SDL_RenderCopyEx(ren, tex, NULL, &dst, angle, NULL, SDL_FLIP_NONE);", signature: "int SDL_RenderCopyEx(SDL_Renderer *ren, SDL_Texture *tex, const SDL_Rect *src, const SDL_Rect *dst, double angle, const SDL_Point *center, SDL_RendererFlip flip)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 42 },
    CStdSymbol { name: "SDL_RenderDrawRect", insert: "SDL_RenderDrawRect(ren, &rect);", signature: "int SDL_RenderDrawRect(SDL_Renderer *ren, const SDL_Rect *rect)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "SDL_RenderDrawPoint", insert: "SDL_RenderDrawPoint(ren, x, y);", signature: "int SDL_RenderDrawPoint(SDL_Renderer *ren, int x, int y)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "SDL_SetWindowTitle", insert: "SDL_SetWindowTitle(win, \"Title\");", signature: "void SDL_SetWindowTitle(SDL_Window *window, const char *title)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SDL_GetWindowSize", insert: "SDL_GetWindowSize(win, &w, &h);", signature: "void SDL_GetWindowSize(SDL_Window *window, int *w, int *h)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "SDL_GetKeyboardState", insert: "SDL_GetKeyboardState(NULL)", signature: "const Uint8 *SDL_GetKeyboardState(int *numkeys)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "SDL_GetMouseState", insert: "SDL_GetMouseState(&mx, &my)", signature: "Uint32 SDL_GetMouseState(int *x, int *y)", header: "<SDL2/SDL.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "SDL_INIT_VIDEO", insert: "SDL_INIT_VIDEO", signature: "#define SDL_INIT_VIDEO", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_INIT_AUDIO", insert: "SDL_INIT_AUDIO", signature: "#define SDL_INIT_AUDIO", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_INIT_TIMER", insert: "SDL_INIT_TIMER", signature: "#define SDL_INIT_TIMER", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_INIT_EVENTS", insert: "SDL_INIT_EVENTS", signature: "#define SDL_INIT_EVENTS", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_INIT_EVERYTHING", insert: "SDL_INIT_EVERYTHING", signature: "#define SDL_INIT_EVERYTHING", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_QUIT", insert: "SDL_QUIT", signature: "#define SDL_QUIT", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_KEYDOWN", insert: "SDL_KEYDOWN", signature: "#define SDL_KEYDOWN", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_KEYUP", insert: "SDL_KEYUP", signature: "#define SDL_KEYUP", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_MOUSEMOTION", insert: "SDL_MOUSEMOTION", signature: "#define SDL_MOUSEMOTION", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_MOUSEBUTTONDOWN", insert: "SDL_MOUSEBUTTONDOWN", signature: "#define SDL_MOUSEBUTTONDOWN", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_MOUSEBUTTONUP", insert: "SDL_MOUSEBUTTONUP", signature: "#define SDL_MOUSEBUTTONUP", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_MOUSEWHEEL", insert: "SDL_MOUSEWHEEL", signature: "#define SDL_MOUSEWHEEL", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_WINDOWEVENT", insert: "SDL_WINDOWEVENT", signature: "#define SDL_WINDOWEVENT", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_WINDOW_SHOWN", insert: "SDL_WINDOW_SHOWN", signature: "#define SDL_WINDOW_SHOWN", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_WINDOW_RESIZABLE", insert: "SDL_WINDOW_RESIZABLE", signature: "#define SDL_WINDOW_RESIZABLE", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_WINDOW_FULLSCREEN", insert: "SDL_WINDOW_FULLSCREEN", signature: "#define SDL_WINDOW_FULLSCREEN", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_WINDOWPOS_CENTERED", insert: "SDL_WINDOWPOS_CENTERED", signature: "#define SDL_WINDOWPOS_CENTERED", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_RENDERER_ACCELERATED", insert: "SDL_RENDERER_ACCELERATED", signature: "#define SDL_RENDERER_ACCELERATED", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDL_RENDERER_PRESENTVSYNC", insert: "SDL_RENDERER_PRESENTVSYNC", signature: "#define SDL_RENDERER_PRESENTVSYNC", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_a", insert: "SDLK_a", signature: "#define SDLK_a", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_b", insert: "SDLK_b", signature: "#define SDLK_b", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_c", insert: "SDLK_c", signature: "#define SDLK_c", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_d", insert: "SDLK_d", signature: "#define SDLK_d", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_e", insert: "SDLK_e", signature: "#define SDLK_e", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_f", insert: "SDLK_f", signature: "#define SDLK_f", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_g", insert: "SDLK_g", signature: "#define SDLK_g", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_h", insert: "SDLK_h", signature: "#define SDLK_h", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_i", insert: "SDLK_i", signature: "#define SDLK_i", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_j", insert: "SDLK_j", signature: "#define SDLK_j", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_k", insert: "SDLK_k", signature: "#define SDLK_k", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_l", insert: "SDLK_l", signature: "#define SDLK_l", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_m", insert: "SDLK_m", signature: "#define SDLK_m", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_n", insert: "SDLK_n", signature: "#define SDLK_n", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_o", insert: "SDLK_o", signature: "#define SDLK_o", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_p", insert: "SDLK_p", signature: "#define SDLK_p", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_q", insert: "SDLK_q", signature: "#define SDLK_q", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_r", insert: "SDLK_r", signature: "#define SDLK_r", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_s", insert: "SDLK_s", signature: "#define SDLK_s", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_t", insert: "SDLK_t", signature: "#define SDLK_t", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_u", insert: "SDLK_u", signature: "#define SDLK_u", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_v", insert: "SDLK_v", signature: "#define SDLK_v", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_w", insert: "SDLK_w", signature: "#define SDLK_w", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_x", insert: "SDLK_x", signature: "#define SDLK_x", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_y", insert: "SDLK_y", signature: "#define SDLK_y", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_z", insert: "SDLK_z", signature: "#define SDLK_z", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_0", insert: "SDLK_0", signature: "#define SDLK_0", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_1", insert: "SDLK_1", signature: "#define SDLK_1", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_2", insert: "SDLK_2", signature: "#define SDLK_2", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_3", insert: "SDLK_3", signature: "#define SDLK_3", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_4", insert: "SDLK_4", signature: "#define SDLK_4", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_5", insert: "SDLK_5", signature: "#define SDLK_5", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_6", insert: "SDLK_6", signature: "#define SDLK_6", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_7", insert: "SDLK_7", signature: "#define SDLK_7", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_8", insert: "SDLK_8", signature: "#define SDLK_8", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_9", insert: "SDLK_9", signature: "#define SDLK_9", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_UP", insert: "SDLK_UP", signature: "#define SDLK_UP", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_DOWN", insert: "SDLK_DOWN", signature: "#define SDLK_DOWN", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_LEFT", insert: "SDLK_LEFT", signature: "#define SDLK_LEFT", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_RIGHT", insert: "SDLK_RIGHT", signature: "#define SDLK_RIGHT", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_SPACE", insert: "SDLK_SPACE", signature: "#define SDLK_SPACE", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_RETURN", insert: "SDLK_RETURN", signature: "#define SDLK_RETURN", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_ESCAPE", insert: "SDLK_ESCAPE", signature: "#define SDLK_ESCAPE", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_TAB", insert: "SDLK_TAB", signature: "#define SDLK_TAB", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SDLK_BACKSPACE", insert: "SDLK_BACKSPACE", signature: "#define SDLK_BACKSPACE", header: "<SDL2/SDL.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "RAYWHITE", insert: "RAYWHITE", signature: "#define RAYWHITE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WHITE", insert: "WHITE", signature: "#define WHITE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BLACK", insert: "BLACK", signature: "#define BLACK /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "RED", insert: "RED", signature: "#define RED /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GREEN", insert: "GREEN", signature: "#define GREEN /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BLUE", insert: "BLUE", signature: "#define BLUE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "YELLOW", insert: "YELLOW", signature: "#define YELLOW /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ORANGE", insert: "ORANGE", signature: "#define ORANGE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PURPLE", insert: "PURPLE", signature: "#define PURPLE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PINK", insert: "PINK", signature: "#define PINK /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GRAY", insert: "GRAY", signature: "#define GRAY /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DARKGRAY", insert: "DARKGRAY", signature: "#define DARKGRAY /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LIGHTGRAY", insert: "LIGHTGRAY", signature: "#define LIGHTGRAY /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SKYBLUE", insert: "SKYBLUE", signature: "#define SKYBLUE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "GOLD", insert: "GOLD", signature: "#define GOLD /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LIME", insert: "LIME", signature: "#define LIME /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MAROON", insert: "MAROON", signature: "#define MAROON /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BEIGE", insert: "BEIGE", signature: "#define BEIGE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BROWN", insert: "BROWN", signature: "#define BROWN /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DARKBLUE", insert: "DARKBLUE", signature: "#define DARKBLUE /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DARKGREEN", insert: "DARKGREEN", signature: "#define DARKGREEN /* Color */", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_A", insert: "KEY_A", signature: "#define KEY_A", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_B", insert: "KEY_B", signature: "#define KEY_B", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_C", insert: "KEY_C", signature: "#define KEY_C", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_D", insert: "KEY_D", signature: "#define KEY_D", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_E", insert: "KEY_E", signature: "#define KEY_E", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_F", insert: "KEY_F", signature: "#define KEY_F", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_G", insert: "KEY_G", signature: "#define KEY_G", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_H", insert: "KEY_H", signature: "#define KEY_H", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_I", insert: "KEY_I", signature: "#define KEY_I", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_J", insert: "KEY_J", signature: "#define KEY_J", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_K", insert: "KEY_K", signature: "#define KEY_K", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_L", insert: "KEY_L", signature: "#define KEY_L", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_M", insert: "KEY_M", signature: "#define KEY_M", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_N", insert: "KEY_N", signature: "#define KEY_N", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_O", insert: "KEY_O", signature: "#define KEY_O", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_P", insert: "KEY_P", signature: "#define KEY_P", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_Q", insert: "KEY_Q", signature: "#define KEY_Q", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_R", insert: "KEY_R", signature: "#define KEY_R", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_S", insert: "KEY_S", signature: "#define KEY_S", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_T", insert: "KEY_T", signature: "#define KEY_T", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_U", insert: "KEY_U", signature: "#define KEY_U", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_V", insert: "KEY_V", signature: "#define KEY_V", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_W", insert: "KEY_W", signature: "#define KEY_W", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_X", insert: "KEY_X", signature: "#define KEY_X", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_Y", insert: "KEY_Y", signature: "#define KEY_Y", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_Z", insert: "KEY_Z", signature: "#define KEY_Z", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_UP", insert: "KEY_UP", signature: "#define KEY_UP", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_DOWN", insert: "KEY_DOWN", signature: "#define KEY_DOWN", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_LEFT", insert: "KEY_LEFT", signature: "#define KEY_LEFT", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_RIGHT", insert: "KEY_RIGHT", signature: "#define KEY_RIGHT", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_SPACE", insert: "KEY_SPACE", signature: "#define KEY_SPACE", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_ENTER", insert: "KEY_ENTER", signature: "#define KEY_ENTER", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_ESCAPE", insert: "KEY_ESCAPE", signature: "#define KEY_ESCAPE", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_TAB", insert: "KEY_TAB", signature: "#define KEY_TAB", header: "<raylib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BeginMode3D", insert: "BeginMode3D(camera);", signature: "void BeginMode3D(Camera3D camera)", header: "<raylib.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "EndMode3D", insert: "EndMode3D();", signature: "void EndMode3D(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "DrawCube", insert: "DrawCube(pos, w, h, l, RED);", signature: "void DrawCube(Vector3 pos, float w, float h, float l, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "DrawCubeWires", insert: "DrawCubeWires(pos, w, h, l, MAROON);", signature: "void DrawCubeWires(Vector3 pos, float w, float h, float l, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "DrawSphere", insert: "DrawSphere(center, radius, BLUE);", signature: "void DrawSphere(Vector3 center, float radius, Color color)", header: "<raylib.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "DrawGrid", insert: "DrawGrid(10, 1.0f);", signature: "void DrawGrid(int slices, float spacing)", header: "<raylib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "InitAudioDevice", insert: "InitAudioDevice();", signature: "void InitAudioDevice(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "CloseAudioDevice", insert: "CloseAudioDevice();", signature: "void CloseAudioDevice(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "LoadSound", insert: "LoadSound(\"sfx.wav\");", signature: "Sound LoadSound(const char *fileName)", header: "<raylib.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "PlaySound", insert: "PlaySound(sfx);", signature: "void PlaySound(Sound sound)", header: "<raylib.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "UnloadSound", insert: "UnloadSound(sfx);", signature: "void UnloadSound(Sound sound)", header: "<raylib.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "GetRandomValue", insert: "GetRandomValue(min, max)", signature: "int GetRandomValue(int min, int max)", header: "<raylib.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "MeasureText", insert: "MeasureText(\"text\", 20)", signature: "int MeasureText(const char *text, int fontSize)", header: "<raylib.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "GetScreenWidth", insert: "GetScreenWidth()", signature: "int GetScreenWidth(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "GetScreenHeight", insert: "GetScreenHeight()", signature: "int GetScreenHeight(void)", header: "<raylib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "VK_F1", insert: "VK_F1", signature: "#define VK_F1", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F2", insert: "VK_F2", signature: "#define VK_F2", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F3", insert: "VK_F3", signature: "#define VK_F3", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F4", insert: "VK_F4", signature: "#define VK_F4", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F5", insert: "VK_F5", signature: "#define VK_F5", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F6", insert: "VK_F6", signature: "#define VK_F6", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F7", insert: "VK_F7", signature: "#define VK_F7", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F8", insert: "VK_F8", signature: "#define VK_F8", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F9", insert: "VK_F9", signature: "#define VK_F9", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F10", insert: "VK_F10", signature: "#define VK_F10", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F11", insert: "VK_F11", signature: "#define VK_F11", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_F12", insert: "VK_F12", signature: "#define VK_F12", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_SHIFT", insert: "VK_SHIFT", signature: "#define VK_SHIFT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_CONTROL", insert: "VK_CONTROL", signature: "#define VK_CONTROL", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_MENU", insert: "VK_MENU", signature: "#define VK_MENU", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_TAB", insert: "VK_TAB", signature: "#define VK_TAB", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_BACK", insert: "VK_BACK", signature: "#define VK_BACK", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_DELETE", insert: "VK_DELETE", signature: "#define VK_DELETE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_HOME", insert: "VK_HOME", signature: "#define VK_HOME", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_END", insert: "VK_END", signature: "#define VK_END", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FOREGROUND_RED", insert: "FOREGROUND_RED", signature: "#define FOREGROUND_RED", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FOREGROUND_GREEN", insert: "FOREGROUND_GREEN", signature: "#define FOREGROUND_GREEN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FOREGROUND_BLUE", insert: "FOREGROUND_BLUE", signature: "#define FOREGROUND_BLUE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FOREGROUND_INTENSITY", insert: "FOREGROUND_INTENSITY", signature: "#define FOREGROUND_INTENSITY", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BACKGROUND_RED", insert: "BACKGROUND_RED", signature: "#define BACKGROUND_RED", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BACKGROUND_GREEN", insert: "BACKGROUND_GREEN", signature: "#define BACKGROUND_GREEN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BACKGROUND_BLUE", insert: "BACKGROUND_BLUE", signature: "#define BACKGROUND_BLUE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BACKGROUND_INTENSITY", insert: "BACKGROUND_INTENSITY", signature: "#define BACKGROUND_INTENSITY", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_OK", insert: "MB_OK", signature: "#define MB_OK", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_OKCANCEL", insert: "MB_OKCANCEL", signature: "#define MB_OKCANCEL", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_YESNO", insert: "MB_YESNO", signature: "#define MB_YESNO", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_ICONINFORMATION", insert: "MB_ICONINFORMATION", signature: "#define MB_ICONINFORMATION", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_ICONWARNING", insert: "MB_ICONWARNING", signature: "#define MB_ICONWARNING", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MB_ICONERROR", insert: "MB_ICONERROR", signature: "#define MB_ICONERROR", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IDOK", insert: "IDOK", signature: "#define IDOK", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IDCANCEL", insert: "IDCANCEL", signature: "#define IDCANCEL", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IDYES", insert: "IDYES", signature: "#define IDYES", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IDNO", insert: "IDNO", signature: "#define IDNO", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SW_SHOW", insert: "SW_SHOW", signature: "#define SW_SHOW", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SW_HIDE", insert: "SW_HIDE", signature: "#define SW_HIDE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SW_MAXIMIZE", insert: "SW_MAXIMIZE", signature: "#define SW_MAXIMIZE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SW_MINIMIZE", insert: "SW_MINIMIZE", signature: "#define SW_MINIMIZE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WS_OVERLAPPEDWINDOW", insert: "WS_OVERLAPPEDWINDOW", signature: "#define WS_OVERLAPPEDWINDOW", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WS_VISIBLE", insert: "WS_VISIBLE", signature: "#define WS_VISIBLE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CW_USEDEFAULT", insert: "CW_USEDEFAULT", signature: "#define CW_USEDEFAULT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_CREATE", insert: "WM_CREATE", signature: "#define WM_CREATE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_CLOSE", insert: "WM_CLOSE", signature: "#define WM_CLOSE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_SIZE", insert: "WM_SIZE", signature: "#define WM_SIZE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_KEYUP", insert: "WM_KEYUP", signature: "#define WM_KEYUP", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_CHAR", insert: "WM_CHAR", signature: "#define WM_CHAR", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_MOUSEMOVE", insert: "WM_MOUSEMOVE", signature: "#define WM_MOUSEMOVE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_RBUTTONDOWN", insert: "WM_RBUTTONDOWN", signature: "#define WM_RBUTTONDOWN", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WM_TIMER", insert: "WM_TIMER", signature: "#define WM_TIMER", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "BeginPaint", insert: "BeginPaint(hwnd, &ps);", signature: "HDC BeginPaint(HWND hWnd, LPPAINTSTRUCT lpPaint)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "EndPaint", insert: "EndPaint(hwnd, &ps);", signature: "BOOL EndPaint(HWND hWnd, const PAINTSTRUCT *lpPaint)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "TextOutA", insert: "TextOutA(hdc, x, y, \"Hi\", 2);", signature: "BOOL TextOutA(HDC hdc, int x, int y, LPCSTR lpString, int c)", header: "<windows.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "InvalidateRect", insert: "InvalidateRect(hwnd, NULL, TRUE);", signature: "BOOL InvalidateRect(HWND hWnd, const RECT *lpRect, BOOL bErase)", header: "<windows.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "GetClientRect", insert: "GetClientRect(hwnd, &rc);", signature: "BOOL GetClientRect(HWND hWnd, LPRECT lpRect)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "FillRect", insert: "FillRect(hdc, &rc, hBrush);", signature: "int FillRect(HDC hDC, const RECT *lprc, HBRUSH hbr)", header: "<windows.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "CreateSolidBrush", insert: "CreateSolidBrush(RGB(30, 30, 40));", signature: "HBRUSH CreateSolidBrush(COLORREF color)", header: "<windows.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "DeleteObject", insert: "DeleteObject(hObj);", signature: "BOOL DeleteObject(HGDIOBJ ho)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "SelectObject", insert: "SelectObject(hdc, hObj);", signature: "HGDIOBJ SelectObject(HDC hdc, HGDIOBJ h)", header: "<windows.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "SetTimer", insert: "SetTimer(hwnd, 1, 16, NULL);", signature: "UINT_PTR SetTimer(HWND hWnd, UINT_PTR nIDEvent, UINT uElapse, TIMERPROC lpTimerFunc)", header: "<windows.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "KillTimer", insert: "KillTimer(hwnd, 1);", signature: "BOOL KillTimer(HWND hWnd, UINT_PTR uIDEvent)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "CURLOPT_URL", insert: "CURLOPT_URL", signature: "#define CURLOPT_URL", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_WRITEFUNCTION", insert: "CURLOPT_WRITEFUNCTION", signature: "#define CURLOPT_WRITEFUNCTION", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_WRITEDATA", insert: "CURLOPT_WRITEDATA", signature: "#define CURLOPT_WRITEDATA", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_POSTFIELDS", insert: "CURLOPT_POSTFIELDS", signature: "#define CURLOPT_POSTFIELDS", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_HTTPHEADER", insert: "CURLOPT_HTTPHEADER", signature: "#define CURLOPT_HTTPHEADER", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_FOLLOWLOCATION", insert: "CURLOPT_FOLLOWLOCATION", signature: "#define CURLOPT_FOLLOWLOCATION", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_TIMEOUT", insert: "CURLOPT_TIMEOUT", signature: "#define CURLOPT_TIMEOUT", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLOPT_USERAGENT", insert: "CURLOPT_USERAGENT", signature: "#define CURLOPT_USERAGENT", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURLE_OK", insert: "CURLE_OK", signature: "#define CURLE_OK", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CURL_GLOBAL_DEFAULT", insert: "CURL_GLOBAL_DEFAULT", signature: "#define CURL_GLOBAL_DEFAULT", header: "<curl/curl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_TRANSIENT", insert: "SQLITE_TRANSIENT", signature: "#define SQLITE_TRANSIENT", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_STATIC", insert: "SQLITE_STATIC", signature: "#define SQLITE_STATIC", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_ERROR", insert: "SQLITE_ERROR", signature: "#define SQLITE_ERROR", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_BUSY", insert: "SQLITE_BUSY", signature: "#define SQLITE_BUSY", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SQLITE_CONSTRAINT", insert: "SQLITE_CONSTRAINT", signature: "#define SQLITE_CONSTRAINT", header: "<sqlite3.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "Z_OK", insert: "Z_OK", signature: "#define Z_OK", header: "<zlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "Z_STREAM_END", insert: "Z_STREAM_END", signature: "#define Z_STREAM_END", header: "<zlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "Z_DEFAULT_COMPRESSION", insert: "Z_DEFAULT_COMPRESSION", signature: "#define Z_DEFAULT_COMPRESSION", header: "<zlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "Z_BEST_SPEED", insert: "Z_BEST_SPEED", signature: "#define Z_BEST_SPEED", header: "<zlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "Z_BEST_COMPRESSION", insert: "Z_BEST_COMPRESSION", signature: "#define Z_BEST_COMPRESSION", header: "<zlib.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "A_BOLD", insert: "A_BOLD", signature: "#define A_BOLD", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "A_UNDERLINE", insert: "A_UNDERLINE", signature: "#define A_UNDERLINE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "A_REVERSE", insert: "A_REVERSE", signature: "#define A_REVERSE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_BLACK", insert: "COLOR_BLACK", signature: "#define COLOR_BLACK", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_RED", insert: "COLOR_RED", signature: "#define COLOR_RED", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_GREEN", insert: "COLOR_GREEN", signature: "#define COLOR_GREEN", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_YELLOW", insert: "COLOR_YELLOW", signature: "#define COLOR_YELLOW", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_BLUE", insert: "COLOR_BLUE", signature: "#define COLOR_BLUE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_CYAN", insert: "COLOR_CYAN", signature: "#define COLOR_CYAN", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLOR_WHITE", insert: "COLOR_WHITE", signature: "#define COLOR_WHITE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "pthread_rwlock_init", insert: "pthread_rwlock_init(&rwlock, NULL);", signature: "int pthread_rwlock_init(pthread_rwlock_t *restrict rwlock, const pthread_rwlockattr_t *restrict attr)", header: "<pthread.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "pthread_rwlock_destroy", insert: "pthread_rwlock_destroy(&rwlock);", signature: "int pthread_rwlock_destroy(pthread_rwlock_t *rwlock)", header: "<pthread.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "pthread_rwlock_rdlock", insert: "pthread_rwlock_rdlock(&rwlock);", signature: "int pthread_rwlock_rdlock(pthread_rwlock_t *rwlock)", header: "<pthread.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "pthread_rwlock_tryrdlock", insert: "pthread_rwlock_tryrdlock(&rwlock)", signature: "int pthread_rwlock_tryrdlock(pthread_rwlock_t *rwlock)", header: "<pthread.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "pthread_rwlock_wrlock", insert: "pthread_rwlock_wrlock(&rwlock);", signature: "int pthread_rwlock_wrlock(pthread_rwlock_t *rwlock)", header: "<pthread.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "pthread_rwlock_trywrlock", insert: "pthread_rwlock_trywrlock(&rwlock)", signature: "int pthread_rwlock_trywrlock(pthread_rwlock_t *rwlock)", header: "<pthread.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "pthread_rwlock_unlock", insert: "pthread_rwlock_unlock(&rwlock);", signature: "int pthread_rwlock_unlock(pthread_rwlock_t *rwlock)", header: "<pthread.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "pthread_barrier_init", insert: "pthread_barrier_init(&barrier, NULL, count);", signature: "int pthread_barrier_init(pthread_barrier_t *restrict barrier, const pthread_barrierattr_t *restrict attr, unsigned count)", header: "<pthread.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "pthread_barrier_destroy", insert: "pthread_barrier_destroy(&barrier);", signature: "int pthread_barrier_destroy(pthread_barrier_t *barrier)", header: "<pthread.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "pthread_barrier_wait", insert: "pthread_barrier_wait(&barrier);", signature: "int pthread_barrier_wait(pthread_barrier_t *barrier)", header: "<pthread.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "pthread_spin_init", insert: "pthread_spin_init(&spin, PTHREAD_PROCESS_PRIVATE);", signature: "int pthread_spin_init(pthread_spinlock_t *lock, int pshared)", header: "<pthread.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "pthread_spin_destroy", insert: "pthread_spin_destroy(&spin);", signature: "int pthread_spin_destroy(pthread_spinlock_t *lock)", header: "<pthread.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "pthread_spin_lock", insert: "pthread_spin_lock(&spin);", signature: "int pthread_spin_lock(pthread_spinlock_t *lock)", header: "<pthread.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "pthread_spin_trylock", insert: "pthread_spin_trylock(&spin)", signature: "int pthread_spin_trylock(pthread_spinlock_t *lock)", header: "<pthread.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "pthread_spin_unlock", insert: "pthread_spin_unlock(&spin);", signature: "int pthread_spin_unlock(pthread_spinlock_t *lock)", header: "<pthread.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "pthread_attr_init", insert: "pthread_attr_init(&attr);", signature: "int pthread_attr_init(pthread_attr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "pthread_attr_destroy", insert: "pthread_attr_destroy(&attr);", signature: "int pthread_attr_destroy(pthread_attr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "pthread_attr_setdetachstate", insert: "pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);", signature: "int pthread_attr_setdetachstate(pthread_attr_t *attr, int detachstate)", header: "<pthread.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "pthread_attr_setstacksize", insert: "pthread_attr_setstacksize(&attr, stack_size);", signature: "int pthread_attr_setstacksize(pthread_attr_t *attr, size_t stacksize)", header: "<pthread.h>", is_fn: true, cursor_back: 19 },
    CStdSymbol { name: "pthread_attr_getstacksize", insert: "pthread_attr_getstacksize(&attr, &stack_size);", signature: "int pthread_attr_getstacksize(const pthread_attr_t *restrict attr, size_t *restrict stacksize)", header: "<pthread.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "pthread_mutexattr_init", insert: "pthread_mutexattr_init(&mattr);", signature: "int pthread_mutexattr_init(pthread_mutexattr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "pthread_mutexattr_destroy", insert: "pthread_mutexattr_destroy(&mattr);", signature: "int pthread_mutexattr_destroy(pthread_mutexattr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "pthread_mutexattr_settype", insert: "pthread_mutexattr_settype(&mattr, PTHREAD_MUTEX_RECURSIVE);", signature: "int pthread_mutexattr_settype(pthread_mutexattr_t *attr, int type)", header: "<pthread.h>", is_fn: true, cursor_back: 33 },
    CStdSymbol { name: "pthread_condattr_init", insert: "pthread_condattr_init(&cattr);", signature: "int pthread_condattr_init(pthread_condattr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "pthread_condattr_destroy", insert: "pthread_condattr_destroy(&cattr);", signature: "int pthread_condattr_destroy(pthread_condattr_t *attr)", header: "<pthread.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "pthread_condattr_setclock", insert: "pthread_condattr_setclock(&cattr, CLOCK_MONOTONIC);", signature: "int pthread_condattr_setclock(pthread_condattr_t *attr, clockid_t clock_id)", header: "<pthread.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "pthread_once", insert: "pthread_once(&once_ctrl, init_fn);", signature: "int pthread_once(pthread_once_t *once_control, void (*init_routine)(void))", header: "<pthread.h>", is_fn: true, cursor_back: 21 },
    CStdSymbol { name: "pthread_key_create", insert: "pthread_key_create(&key, destructor);", signature: "int pthread_key_create(pthread_key_t *key, void (*destructor)(void *))", header: "<pthread.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "pthread_key_delete", insert: "pthread_key_delete(key);", signature: "int pthread_key_delete(pthread_key_t key)", header: "<pthread.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "pthread_getspecific", insert: "pthread_getspecific(key)", signature: "void *pthread_getspecific(pthread_key_t key)", header: "<pthread.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "pthread_setspecific", insert: "pthread_setspecific(key, value);", signature: "int pthread_setspecific(pthread_key_t key, const void *value)", header: "<pthread.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "pthread_self", insert: "pthread_self()", signature: "pthread_t pthread_self(void)", header: "<pthread.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "pthread_equal", insert: "pthread_equal(t1, t2)", signature: "int pthread_equal(pthread_t t1, pthread_t t2)", header: "<pthread.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "pthread_cancel", insert: "pthread_cancel(tid);", signature: "int pthread_cancel(pthread_t thread)", header: "<pthread.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "pthread_setcancelstate", insert: "pthread_setcancelstate(PTHREAD_CANCEL_DISABLE, NULL);", signature: "int pthread_setcancelstate(int state, int *oldstate)", header: "<pthread.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "pthread_testcancel", insert: "pthread_testcancel();", signature: "void pthread_testcancel(void)", header: "<pthread.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "pthread_kill", insert: "pthread_kill(tid, sig);", signature: "int pthread_kill(pthread_t thread, int sig)", header: "<pthread.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "pthread_sigmask", insert: "pthread_sigmask(SIG_BLOCK, &set, NULL);", signature: "int pthread_sigmask(int how, const sigset_t *restrict set, sigset_t *restrict oldset)", header: "<pthread.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "PTHREAD_RWLOCK_INITIALIZER", insert: "PTHREAD_RWLOCK_INITIALIZER", signature: "#define PTHREAD_RWLOCK_INITIALIZER", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_ONCE_INIT", insert: "PTHREAD_ONCE_INIT", signature: "#define PTHREAD_ONCE_INIT", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_CREATE_DETACHED", insert: "PTHREAD_CREATE_DETACHED", signature: "#define PTHREAD_CREATE_DETACHED", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_CREATE_JOINABLE", insert: "PTHREAD_CREATE_JOINABLE", signature: "#define PTHREAD_CREATE_JOINABLE", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_MUTEX_NORMAL", insert: "PTHREAD_MUTEX_NORMAL", signature: "#define PTHREAD_MUTEX_NORMAL", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_MUTEX_RECURSIVE", insert: "PTHREAD_MUTEX_RECURSIVE", signature: "#define PTHREAD_MUTEX_RECURSIVE", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_MUTEX_ERRORCHECK", insert: "PTHREAD_MUTEX_ERRORCHECK", signature: "#define PTHREAD_MUTEX_ERRORCHECK", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_BARRIER_SERIAL_THREAD", insert: "PTHREAD_BARRIER_SERIAL_THREAD", signature: "#define PTHREAD_BARRIER_SERIAL_THREAD", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_PROCESS_PRIVATE", insert: "PTHREAD_PROCESS_PRIVATE", signature: "#define PTHREAD_PROCESS_PRIVATE", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_PROCESS_SHARED", insert: "PTHREAD_PROCESS_SHARED", signature: "#define PTHREAD_PROCESS_SHARED", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_CANCEL_ENABLE", insert: "PTHREAD_CANCEL_ENABLE", signature: "#define PTHREAD_CANCEL_ENABLE", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PTHREAD_CANCEL_DISABLE", insert: "PTHREAD_CANCEL_DISABLE", signature: "#define PTHREAD_CANCEL_DISABLE", header: "<pthread.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SSL_CTX_new", insert: "SSL_CTX_new(TLS_client_method())", signature: "SSL_CTX *SSL_CTX_new(const SSL_METHOD *method)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 1 },
    CStdSymbol { name: "SSL_CTX_free", insert: "SSL_CTX_free(ctx);", signature: "void SSL_CTX_free(SSL_CTX *ctx)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SSL_CTX_use_certificate_file", insert: "SSL_CTX_use_certificate_file(ctx, \"cert.pem\", SSL_FILETYPE_PEM)", signature: "int SSL_CTX_use_certificate_file(SSL_CTX *ctx, const char *file, int type)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 34 },
    CStdSymbol { name: "SSL_CTX_use_PrivateKey_file", insert: "SSL_CTX_use_PrivateKey_file(ctx, \"key.pem\", SSL_FILETYPE_PEM)", signature: "int SSL_CTX_use_PrivateKey_file(SSL_CTX *ctx, const char *file, int type)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 33 },
    CStdSymbol { name: "SSL_CTX_check_private_key", insert: "SSL_CTX_check_private_key(ctx)", signature: "int SSL_CTX_check_private_key(const SSL_CTX *ctx)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SSL_CTX_set_verify", insert: "SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);", signature: "void SSL_CTX_set_verify(SSL_CTX *ctx, int mode, SSL_verify_cb callback)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "SSL_CTX_load_verify_locations", insert: "SSL_CTX_load_verify_locations(ctx, ca_file, NULL)", signature: "int SSL_CTX_load_verify_locations(SSL_CTX *ctx, const char *CAfile, const char *CApath)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 19 },
    CStdSymbol { name: "TLS_client_method", insert: "TLS_client_method()", signature: "const SSL_METHOD *TLS_client_method(void)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "TLS_server_method", insert: "TLS_server_method()", signature: "const SSL_METHOD *TLS_server_method(void)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "SSL_new", insert: "SSL_new(ctx)", signature: "SSL *SSL_new(SSL_CTX *ctx)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SSL_free", insert: "SSL_free(ssl);", signature: "void SSL_free(SSL *ssl)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SSL_set_fd", insert: "SSL_set_fd(ssl, sockfd)", signature: "int SSL_set_fd(SSL *ssl, int fd)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "SSL_set_tlsext_host_name", insert: "SSL_set_tlsext_host_name(ssl, hostname)", signature: "long SSL_set_tlsext_host_name(SSL *ssl, const char *name)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "SSL_connect", insert: "SSL_connect(ssl)", signature: "int SSL_connect(SSL *ssl)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SSL_accept", insert: "SSL_accept(ssl)", signature: "int SSL_accept(SSL *ssl)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "SSL_read", insert: "SSL_read(ssl, buf, sizeof(buf))", signature: "int SSL_read(SSL *ssl, void *buf, int num)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "SSL_write", insert: "SSL_write(ssl, buf, len)", signature: "int SSL_write(SSL *ssl, const void *buf, int num)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "SSL_shutdown", insert: "SSL_shutdown(ssl);", signature: "int SSL_shutdown(SSL *ssl)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SSL_get_error", insert: "SSL_get_error(ssl, ret)", signature: "int SSL_get_error(const SSL *ssl, int ret)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "SSL_get_verify_result", insert: "SSL_get_verify_result(ssl)", signature: "long SSL_get_verify_result(const SSL *ssl)", header: "<openssl/ssl.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "EVP_CIPHER_CTX_new", insert: "EVP_CIPHER_CTX_new()", signature: "EVP_CIPHER_CTX *EVP_CIPHER_CTX_new(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_CIPHER_CTX_free", insert: "EVP_CIPHER_CTX_free(ctx);", signature: "void EVP_CIPHER_CTX_free(EVP_CIPHER_CTX *ctx)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "EVP_EncryptInit_ex", insert: "EVP_EncryptInit_ex(ctx, EVP_aes_256_gcm(), NULL, key, iv)", signature: "int EVP_EncryptInit_ex(EVP_CIPHER_CTX *ctx, const EVP_CIPHER *type, ENGINE *impl, const unsigned char *key, const unsigned char *iv)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 38 },
    CStdSymbol { name: "EVP_EncryptUpdate", insert: "EVP_EncryptUpdate(ctx, out, &outlen, in, inlen)", signature: "int EVP_EncryptUpdate(EVP_CIPHER_CTX *ctx, unsigned char *out, int *outl, const unsigned char *in, int inl)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "EVP_EncryptFinal_ex", insert: "EVP_EncryptFinal_ex(ctx, out + outlen, &tmplen)", signature: "int EVP_EncryptFinal_ex(EVP_CIPHER_CTX *ctx, unsigned char *out, int *outl)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 27 },
    CStdSymbol { name: "EVP_DecryptInit_ex", insert: "EVP_DecryptInit_ex(ctx, EVP_aes_256_gcm(), NULL, key, iv)", signature: "int EVP_DecryptInit_ex(EVP_CIPHER_CTX *ctx, const EVP_CIPHER *type, ENGINE *impl, const unsigned char *key, const unsigned char *iv)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 38 },
    CStdSymbol { name: "EVP_DecryptUpdate", insert: "EVP_DecryptUpdate(ctx, out, &outlen, in, inlen)", signature: "int EVP_DecryptUpdate(EVP_CIPHER_CTX *ctx, unsigned char *out, int *outl, const unsigned char *in, int inl)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "EVP_DecryptFinal_ex", insert: "EVP_DecryptFinal_ex(ctx, out + outlen, &tmplen)", signature: "int EVP_DecryptFinal_ex(EVP_CIPHER_CTX *ctx, unsigned char *out, int *outl)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 27 },
    CStdSymbol { name: "EVP_CIPHER_CTX_ctrl", insert: "EVP_CIPHER_CTX_ctrl(ctx, EVP_CTRL_GCM_GET_TAG, 16, tag)", signature: "int EVP_CIPHER_CTX_ctrl(EVP_CIPHER_CTX *ctx, int type, int arg, void *ptr)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "EVP_aes_256_gcm", insert: "EVP_aes_256_gcm()", signature: "const EVP_CIPHER *EVP_aes_256_gcm(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_aes_256_cbc", insert: "EVP_aes_256_cbc()", signature: "const EVP_CIPHER *EVP_aes_256_cbc(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_aes_128_gcm", insert: "EVP_aes_128_gcm()", signature: "const EVP_CIPHER *EVP_aes_128_gcm(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_chacha20_poly1305", insert: "EVP_chacha20_poly1305()", signature: "const EVP_CIPHER *EVP_chacha20_poly1305(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_sha256", insert: "EVP_sha256()", signature: "const EVP_MD *EVP_sha256(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_sha512", insert: "EVP_sha512()", signature: "const EVP_MD *EVP_sha512(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "EVP_sha3_256", insert: "EVP_sha3_256()", signature: "const EVP_MD *EVP_sha3_256(void)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "PKCS5_PBKDF2_HMAC", insert: "PKCS5_PBKDF2_HMAC(pass, passlen, salt, saltlen, 600000, EVP_sha256(), keylen, out)", signature: "int PKCS5_PBKDF2_HMAC(const char *pass, int passlen, const unsigned char *salt, int saltlen, int iter, const EVP_MD *digest, int keylen, unsigned char *out)", header: "<openssl/evp.h>", is_fn: true, cursor_back: 64 },
    CStdSymbol { name: "ERR_get_error", insert: "ERR_get_error()", signature: "unsigned long ERR_get_error(void)", header: "<openssl/err.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "ERR_error_string_n", insert: "ERR_error_string_n(err, buf, sizeof(buf));", signature: "void ERR_error_string_n(unsigned long e, char *buf, size_t len)", header: "<openssl/err.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "ERR_print_errors_fp", insert: "ERR_print_errors_fp(stderr);", signature: "void ERR_print_errors_fp(FILE *fp)", header: "<openssl/err.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "vkCreateInstance", insert: "vkCreateInstance(&createInfo, NULL, &instance)", signature: "VkResult vkCreateInstance(const VkInstanceCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkInstance *pInstance)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "vkDestroyInstance", insert: "vkDestroyInstance(instance, NULL);", signature: "void vkDestroyInstance(VkInstance instance, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "vkEnumeratePhysicalDevices", insert: "vkEnumeratePhysicalDevices(instance, &count, devices)", signature: "VkResult vkEnumeratePhysicalDevices(VkInstance instance, uint32_t *pPhysicalDeviceCount, VkPhysicalDevice *pPhysicalDevices)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "vkGetPhysicalDeviceProperties", insert: "vkGetPhysicalDeviceProperties(physDev, &props);", signature: "void vkGetPhysicalDeviceProperties(VkPhysicalDevice physicalDevice, VkPhysicalDeviceProperties *pProperties)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "vkGetPhysicalDeviceFeatures", insert: "vkGetPhysicalDeviceFeatures(physDev, &features);", signature: "void vkGetPhysicalDeviceFeatures(VkPhysicalDevice physicalDevice, VkPhysicalDeviceFeatures *pFeatures)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "vkGetPhysicalDeviceQueueFamilyProperties", insert: "vkGetPhysicalDeviceQueueFamilyProperties(physDev, &count, families);", signature: "void vkGetPhysicalDeviceQueueFamilyProperties(VkPhysicalDevice physicalDevice, uint32_t *pQueueFamilyPropertyCount, VkQueueFamilyProperties *pQueueFamilyProperties)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 27 },
    CStdSymbol { name: "vkGetPhysicalDeviceMemoryProperties", insert: "vkGetPhysicalDeviceMemoryProperties(physDev, &memProps);", signature: "void vkGetPhysicalDeviceMemoryProperties(VkPhysicalDevice physicalDevice, VkPhysicalDeviceMemoryProperties *pMemoryProperties)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "vkCreateDevice", insert: "vkCreateDevice(physDev, &createInfo, NULL, &device)", signature: "VkResult vkCreateDevice(VkPhysicalDevice physicalDevice, const VkDeviceCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkDevice *pDevice)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "vkDestroyDevice", insert: "vkDestroyDevice(device, NULL);", signature: "void vkDestroyDevice(VkDevice device, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "vkGetDeviceQueue", insert: "vkGetDeviceQueue(device, familyIndex, 0, &queue);", signature: "void vkGetDeviceQueue(VkDevice device, uint32_t queueFamilyIndex, uint32_t queueIndex, VkQueue *pQueue)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "vkDeviceWaitIdle", insert: "vkDeviceWaitIdle(device);", signature: "VkResult vkDeviceWaitIdle(VkDevice device)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "vkQueueSubmit", insert: "vkQueueSubmit(queue, 1, &submitInfo, fence)", signature: "VkResult vkQueueSubmit(VkQueue queue, uint32_t submitCount, const VkSubmitInfo *pSubmits, VkFence fence)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "vkQueueWaitIdle", insert: "vkQueueWaitIdle(queue);", signature: "VkResult vkQueueWaitIdle(VkQueue queue)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "vkCreateCommandPool", insert: "vkCreateCommandPool(device, &poolInfo, NULL, &cmdPool)", signature: "VkResult vkCreateCommandPool(VkDevice device, const VkCommandPoolCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkCommandPool *pCommandPool)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 34 },
    CStdSymbol { name: "vkDestroyCommandPool", insert: "vkDestroyCommandPool(device, cmdPool, NULL);", signature: "void vkDestroyCommandPool(VkDevice device, VkCommandPool commandPool, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "vkAllocateCommandBuffers", insert: "vkAllocateCommandBuffers(device, &allocInfo, cmdBufs)", signature: "VkResult vkAllocateCommandBuffers(VkDevice device, const VkCommandBufferAllocateInfo *pAllocateInfo, VkCommandBuffer *pCommandBuffers)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 28 },
    CStdSymbol { name: "vkFreeCommandBuffers", insert: "vkFreeCommandBuffers(device, cmdPool, count, cmdBufs);", signature: "void vkFreeCommandBuffers(VkDevice device, VkCommandPool commandPool, uint32_t commandBufferCount, const VkCommandBuffer *pCommandBuffers)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 33 },
    CStdSymbol { name: "vkBeginCommandBuffer", insert: "vkBeginCommandBuffer(cmdBuf, &beginInfo)", signature: "VkResult vkBeginCommandBuffer(VkCommandBuffer commandBuffer, const VkCommandBufferBeginInfo *pBeginInfo)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 19 },
    CStdSymbol { name: "vkEndCommandBuffer", insert: "vkEndCommandBuffer(cmdBuf)", signature: "VkResult vkEndCommandBuffer(VkCommandBuffer commandBuffer)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "vkResetCommandBuffer", insert: "vkResetCommandBuffer(cmdBuf, 0)", signature: "VkResult vkResetCommandBuffer(VkCommandBuffer commandBuffer, VkCommandBufferResetFlags flags)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 10 },
    CStdSymbol { name: "vkCreateBuffer", insert: "vkCreateBuffer(device, &bufInfo, NULL, &buffer)", signature: "VkResult vkCreateBuffer(VkDevice device, const VkBufferCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkBuffer *pBuffer)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "vkDestroyBuffer", insert: "vkDestroyBuffer(device, buffer, NULL);", signature: "void vkDestroyBuffer(VkDevice device, VkBuffer buffer, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "vkGetBufferMemoryRequirements", insert: "vkGetBufferMemoryRequirements(device, buffer, &memReqs);", signature: "void vkGetBufferMemoryRequirements(VkDevice device, VkBuffer buffer, VkMemoryRequirements *pMemoryRequirements)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "vkAllocateMemory", insert: "vkAllocateMemory(device, &allocInfo, NULL, &memory)", signature: "VkResult vkAllocateMemory(VkDevice device, const VkMemoryAllocateInfo *pAllocateInfo, const VkAllocationCallbacks *pAllocator, VkDeviceMemory *pMemory)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 34 },
    CStdSymbol { name: "vkFreeMemory", insert: "vkFreeMemory(device, memory, NULL);", signature: "void vkFreeMemory(VkDevice device, VkDeviceMemory memory, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "vkBindBufferMemory", insert: "vkBindBufferMemory(device, buffer, memory, 0)", signature: "VkResult vkBindBufferMemory(VkDevice device, VkBuffer buffer, VkDeviceMemory memory, VkDeviceSize memoryOffset)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "vkMapMemory", insert: "vkMapMemory(device, memory, 0, size, 0, &mapped)", signature: "VkResult vkMapMemory(VkDevice device, VkDeviceMemory memory, VkDeviceSize offset, VkDeviceSize size, VkMemoryMapFlags flags, void **ppData)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "vkUnmapMemory", insert: "vkUnmapMemory(device, memory);", signature: "void vkUnmapMemory(VkDevice device, VkDeviceMemory memory)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 16 },
    CStdSymbol { name: "vkCreateImage", insert: "vkCreateImage(device, &imgInfo, NULL, &image)", signature: "VkResult vkCreateImage(VkDevice device, const VkImageCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkImage *pImage)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 31 },
    CStdSymbol { name: "vkDestroyImage", insert: "vkDestroyImage(device, image, NULL);", signature: "void vkDestroyImage(VkDevice device, VkImage image, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 21 },
    CStdSymbol { name: "vkCreateImageView", insert: "vkCreateImageView(device, &viewInfo, NULL, &imageView)", signature: "VkResult vkCreateImageView(VkDevice device, const VkImageViewCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkImageView *pView)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "vkDestroyImageView", insert: "vkDestroyImageView(device, imageView, NULL);", signature: "void vkDestroyImageView(VkDevice device, VkImageView imageView, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "vkCreateSampler", insert: "vkCreateSampler(device, &samplerInfo, NULL, &sampler)", signature: "VkResult vkCreateSampler(VkDevice device, const VkSamplerCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkSampler *pSampler)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 37 },
    CStdSymbol { name: "vkDestroySampler", insert: "vkDestroySampler(device, sampler, NULL);", signature: "void vkDestroySampler(VkDevice device, VkSampler sampler, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "vkCreateShaderModule", insert: "vkCreateShaderModule(device, &shaderInfo, NULL, &shader)", signature: "VkResult vkCreateShaderModule(VkDevice device, const VkShaderModuleCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkShaderModule *pShaderModule)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "vkDestroyShaderModule", insert: "vkDestroyShaderModule(device, shader, NULL);", signature: "void vkDestroyShaderModule(VkDevice device, VkShaderModule shaderModule, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "vkCreatePipelineLayout", insert: "vkCreatePipelineLayout(device, &layoutInfo, NULL, &layout)", signature: "VkResult vkCreatePipelineLayout(VkDevice device, const VkPipelineLayoutCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkPipelineLayout *pPipelineLayout)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "vkDestroyPipelineLayout", insert: "vkDestroyPipelineLayout(device, layout, NULL);", signature: "void vkDestroyPipelineLayout(VkDevice device, VkPipelineLayout pipelineLayout, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "vkCreateRenderPass", insert: "vkCreateRenderPass(device, &rpInfo, NULL, &renderPass)", signature: "VkResult vkCreateRenderPass(VkDevice device, const VkRenderPassCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkRenderPass *pRenderPass)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "vkDestroyRenderPass", insert: "vkDestroyRenderPass(device, renderPass, NULL);", signature: "void vkDestroyRenderPass(VkDevice device, VkRenderPass renderPass, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 26 },
    CStdSymbol { name: "vkCreateGraphicsPipelines", insert: "vkCreateGraphicsPipelines(device, VK_NULL_HANDLE, 1, &pipeInfo, NULL, &pipeline)", signature: "VkResult vkCreateGraphicsPipelines(VkDevice device, VkPipelineCache pipelineCache, uint32_t createInfoCount, const VkGraphicsPipelineCreateInfo *pCreateInfos, const VkAllocationCallbacks *pAllocator, VkPipeline *pPipelines)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 54 },
    CStdSymbol { name: "vkCreateComputePipelines", insert: "vkCreateComputePipelines(device, VK_NULL_HANDLE, 1, &pipeInfo, NULL, &pipeline)", signature: "VkResult vkCreateComputePipelines(VkDevice device, VkPipelineCache pipelineCache, uint32_t createInfoCount, const VkComputePipelineCreateInfo *pCreateInfos, const VkAllocationCallbacks *pAllocator, VkPipeline *pPipelines)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 54 },
    CStdSymbol { name: "vkDestroyPipeline", insert: "vkDestroyPipeline(device, pipeline, NULL);", signature: "void vkDestroyPipeline(VkDevice device, VkPipeline pipeline, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "vkCreateFramebuffer", insert: "vkCreateFramebuffer(device, &fbInfo, NULL, &framebuffer)", signature: "VkResult vkCreateFramebuffer(VkDevice device, const VkFramebufferCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkFramebuffer *pFramebuffer)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "vkDestroyFramebuffer", insert: "vkDestroyFramebuffer(device, framebuffer, NULL);", signature: "void vkDestroyFramebuffer(VkDevice device, VkFramebuffer framebuffer, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 27 },
    CStdSymbol { name: "vkCreateSemaphore", insert: "vkCreateSemaphore(device, &semInfo, NULL, &semaphore)", signature: "VkResult vkCreateSemaphore(VkDevice device, const VkSemaphoreCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkSemaphore *pSemaphore)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 35 },
    CStdSymbol { name: "vkDestroySemaphore", insert: "vkDestroySemaphore(device, semaphore, NULL);", signature: "void vkDestroySemaphore(VkDevice device, VkSemaphore semaphore, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "vkCreateFence", insert: "vkCreateFence(device, &fenceInfo, NULL, &fence)", signature: "VkResult vkCreateFence(VkDevice device, const VkFenceCreateInfo *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkFence *pFence)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 33 },
    CStdSymbol { name: "vkDestroyFence", insert: "vkDestroyFence(device, fence, NULL);", signature: "void vkDestroyFence(VkDevice device, VkFence fence, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 21 },
    CStdSymbol { name: "vkWaitForFences", insert: "vkWaitForFences(device, 1, &fence, VK_TRUE, UINT64_MAX)", signature: "VkResult vkWaitForFences(VkDevice device, uint32_t fenceCount, const VkFence *pFences, VkBool32 waitAll, uint64_t timeout)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 39 },
    CStdSymbol { name: "vkResetFences", insert: "vkResetFences(device, 1, &fence)", signature: "VkResult vkResetFences(VkDevice device, uint32_t fenceCount, const VkFence *pFences)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "vkCreateSwapchainKHR", insert: "vkCreateSwapchainKHR(device, &scInfo, NULL, &swapchain)", signature: "VkResult vkCreateSwapchainKHR(VkDevice device, const VkSwapchainCreateInfoKHR *pCreateInfo, const VkAllocationCallbacks *pAllocator, VkSwapchainKHR *pSwapchain)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 34 },
    CStdSymbol { name: "vkDestroySwapchainKHR", insert: "vkDestroySwapchainKHR(device, swapchain, NULL);", signature: "void vkDestroySwapchainKHR(VkDevice device, VkSwapchainKHR swapchain, const VkAllocationCallbacks *pAllocator)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "vkAcquireNextImageKHR", insert: "vkAcquireNextImageKHR(device, swapchain, UINT64_MAX, sem, VK_NULL_HANDLE, &imgIdx)", signature: "VkResult vkAcquireNextImageKHR(VkDevice device, VkSwapchainKHR swapchain, uint64_t timeout, VkSemaphore semaphore, VkFence fence, uint32_t *pImageIndex)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 60 },
    CStdSymbol { name: "vkQueuePresentKHR", insert: "vkQueuePresentKHR(queue, &presentInfo)", signature: "VkResult vkQueuePresentKHR(VkQueue queue, const VkPresentInfoKHR *pPresentInfo)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "vkCmdBeginRenderPass", insert: "vkCmdBeginRenderPass(cmdBuf, &rpBegin, VK_SUBPASS_CONTENTS_INLINE);", signature: "void vkCmdBeginRenderPass(VkCommandBuffer commandBuffer, const VkRenderPassBeginInfo *pRenderPassBegin, VkSubpassContents contents)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 46 },
    CStdSymbol { name: "vkCmdEndRenderPass", insert: "vkCmdEndRenderPass(cmdBuf);", signature: "void vkCmdEndRenderPass(VkCommandBuffer commandBuffer)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "vkCmdBindPipeline", insert: "vkCmdBindPipeline(cmdBuf, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);", signature: "void vkCmdBindPipeline(VkCommandBuffer commandBuffer, VkPipelineBindPoint pipelineBindPoint, VkPipeline pipeline)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 51 },
    CStdSymbol { name: "vkCmdBindVertexBuffers", insert: "vkCmdBindVertexBuffers(cmdBuf, 0, 1, &vbo, &offset);", signature: "void vkCmdBindVertexBuffers(VkCommandBuffer commandBuffer, uint32_t firstBinding, uint32_t bindingCount, const VkBuffer *pBuffers, const VkDeviceSize *pOffsets)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 29 },
    CStdSymbol { name: "vkCmdBindIndexBuffer", insert: "vkCmdBindIndexBuffer(cmdBuf, ibo, 0, VK_INDEX_TYPE_UINT32);", signature: "void vkCmdBindIndexBuffer(VkCommandBuffer commandBuffer, VkBuffer buffer, VkDeviceSize offset, VkIndexType indexType)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 38 },
    CStdSymbol { name: "vkCmdDraw", insert: "vkCmdDraw(cmdBuf, vertexCount, 1, 0, 0);", signature: "void vkCmdDraw(VkCommandBuffer commandBuffer, uint32_t vertexCount, uint32_t instanceCount, uint32_t firstVertex, uint32_t firstInstance)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "vkCmdDrawIndexed", insert: "vkCmdDrawIndexed(cmdBuf, indexCount, 1, 0, 0, 0);", signature: "void vkCmdDrawIndexed(VkCommandBuffer commandBuffer, uint32_t indexCount, uint32_t instanceCount, uint32_t firstIndex, int32_t vertexOffset, uint32_t firstInstance)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "vkCmdDispatch", insert: "vkCmdDispatch(cmdBuf, groupX, groupY, groupZ);", signature: "void vkCmdDispatch(VkCommandBuffer commandBuffer, uint32_t groupCountX, uint32_t groupCountY, uint32_t groupCountZ)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "vkCmdCopyBuffer", insert: "vkCmdCopyBuffer(cmdBuf, srcBuf, dstBuf, 1, &region);", signature: "void vkCmdCopyBuffer(VkCommandBuffer commandBuffer, VkBuffer srcBuffer, VkBuffer dstBuffer, uint32_t regionCount, const VkBufferCopy *pRegions)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "vkCmdSetViewport", insert: "vkCmdSetViewport(cmdBuf, 0, 1, &viewport);", signature: "void vkCmdSetViewport(VkCommandBuffer commandBuffer, uint32_t firstViewport, uint32_t viewportCount, const VkViewport *pViewports)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 25 },
    CStdSymbol { name: "vkCmdSetScissor", insert: "vkCmdSetScissor(cmdBuf, 0, 1, &scissor);", signature: "void vkCmdSetScissor(VkCommandBuffer commandBuffer, uint32_t firstScissor, uint32_t scissorCount, const VkRect2D *pScissors)", header: "<vulkan/vulkan.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "VK_SUCCESS", insert: "VK_SUCCESS", signature: "#define VK_SUCCESS", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_NOT_READY", insert: "VK_NOT_READY", signature: "#define VK_NOT_READY", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_TIMEOUT", insert: "VK_TIMEOUT", signature: "#define VK_TIMEOUT", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_SUBOPTIMAL_KHR", insert: "VK_SUBOPTIMAL_KHR", signature: "#define VK_SUBOPTIMAL_KHR", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_ERROR_OUT_OF_DATE_KHR", insert: "VK_ERROR_OUT_OF_DATE_KHR", signature: "#define VK_ERROR_OUT_OF_DATE_KHR", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_ERROR_DEVICE_LOST", insert: "VK_ERROR_DEVICE_LOST", signature: "#define VK_ERROR_DEVICE_LOST", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_NULL_HANDLE", insert: "VK_NULL_HANDLE", signature: "#define VK_NULL_HANDLE", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_TRUE", insert: "VK_TRUE", signature: "#define VK_TRUE", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_FALSE", insert: "VK_FALSE", signature: "#define VK_FALSE", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_WHOLE_SIZE", insert: "VK_WHOLE_SIZE", signature: "#define VK_WHOLE_SIZE", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_API_VERSION_1_0", insert: "VK_API_VERSION_1_0", signature: "#define VK_API_VERSION_1_0", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_API_VERSION_1_2", insert: "VK_API_VERSION_1_2", signature: "#define VK_API_VERSION_1_2", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_API_VERSION_1_3", insert: "VK_API_VERSION_1_3", signature: "#define VK_API_VERSION_1_3", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_PIPELINE_BIND_POINT_GRAPHICS", insert: "VK_PIPELINE_BIND_POINT_GRAPHICS", signature: "#define VK_PIPELINE_BIND_POINT_GRAPHICS", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VK_PIPELINE_BIND_POINT_COMPUTE", insert: "VK_PIPELINE_BIND_POINT_COMPUTE", signature: "#define VK_PIPELINE_BIND_POINT_COMPUTE", header: "<vulkan/vulkan.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "TCSANOW", insert: "TCSANOW", signature: "#define TCSANOW", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "TCSADRAIN", insert: "TCSADRAIN", signature: "#define TCSADRAIN", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "TCSAFLUSH", insert: "TCSAFLUSH", signature: "#define TCSAFLUSH", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ECHO", insert: "ECHO", signature: "#define ECHO", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ICANON", insert: "ICANON", signature: "#define ICANON", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ISIG", insert: "ISIG", signature: "#define ISIG", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IXON", insert: "IXON", signature: "#define IXON", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ICRNL", insert: "ICRNL", signature: "#define ICRNL", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "OPOST", insert: "OPOST", signature: "#define OPOST", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CS8", insert: "CS8", signature: "#define CS8", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CSIZE", insert: "CSIZE", signature: "#define CSIZE", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PARENB", insert: "PARENB", signature: "#define PARENB", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CSTOPB", insert: "CSTOPB", signature: "#define CSTOPB", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CREAD", insert: "CREAD", signature: "#define CREAD", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CLOCAL", insert: "CLOCAL", signature: "#define CLOCAL", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VMIN", insert: "VMIN", signature: "#define VMIN", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "VTIME", insert: "VTIME", signature: "#define VTIME", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "B9600", insert: "B9600", signature: "#define B9600", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "B19200", insert: "B19200", signature: "#define B19200", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "B38400", insert: "B38400", signature: "#define B38400", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "B57600", insert: "B57600", signature: "#define B57600", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "B115200", insert: "B115200", signature: "#define B115200", header: "<termios.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLIN", insert: "EPOLLIN", signature: "#define EPOLLIN", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLOUT", insert: "EPOLLOUT", signature: "#define EPOLLOUT", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLRDHUP", insert: "EPOLLRDHUP", signature: "#define EPOLLRDHUP", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLPRI", insert: "EPOLLPRI", signature: "#define EPOLLPRI", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLERR", insert: "EPOLLERR", signature: "#define EPOLLERR", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLHUP", insert: "EPOLLHUP", signature: "#define EPOLLHUP", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLET", insert: "EPOLLET", signature: "#define EPOLLET", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLLONESHOT", insert: "EPOLLONESHOT", signature: "#define EPOLLONESHOT", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLL_CTL_ADD", insert: "EPOLL_CTL_ADD", signature: "#define EPOLL_CTL_ADD", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLL_CTL_MOD", insert: "EPOLL_CTL_MOD", signature: "#define EPOLL_CTL_MOD", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "EPOLL_CTL_DEL", insert: "EPOLL_CTL_DEL", signature: "#define EPOLL_CTL_DEL", header: "<sys/epoll.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WNOHANG", insert: "WNOHANG", signature: "#define WNOHANG", header: "<sys/wait.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WUNTRACED", insert: "WUNTRACED", signature: "#define WUNTRACED", header: "<sys/wait.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IRUSR", insert: "S_IRUSR", signature: "#define S_IRUSR", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IWUSR", insert: "S_IWUSR", signature: "#define S_IWUSR", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IXUSR", insert: "S_IXUSR", signature: "#define S_IXUSR", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IRGRP", insert: "S_IRGRP", signature: "#define S_IRGRP", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IWGRP", insert: "S_IWGRP", signature: "#define S_IWGRP", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IXGRP", insert: "S_IXGRP", signature: "#define S_IXGRP", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IROTH", insert: "S_IROTH", signature: "#define S_IROTH", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IWOTH", insert: "S_IWOTH", signature: "#define S_IWOTH", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "S_IXOTH", insert: "S_IXOTH", signature: "#define S_IXOTH", header: "<sys/stat.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DT_REG", insert: "DT_REG", signature: "#define DT_REG", header: "<dirent.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DT_DIR", insert: "DT_DIR", signature: "#define DT_DIR", header: "<dirent.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DT_LNK", insert: "DT_LNK", signature: "#define DT_LNK", header: "<dirent.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DT_FIFO", insert: "DT_FIFO", signature: "#define DT_FIFO", header: "<dirent.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DT_SOCK", insert: "DT_SOCK", signature: "#define DT_SOCK", header: "<dirent.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "DT_UNKNOWN", insert: "DT_UNKNOWN", signature: "#define DT_UNKNOWN", header: "<dirent.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "AF_UNSPEC", insert: "AF_UNSPEC", signature: "#define AF_UNSPEC", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SOCK_RAW", insert: "SOCK_RAW", signature: "#define SOCK_RAW", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SO_REUSEPORT", insert: "SO_REUSEPORT", signature: "#define SO_REUSEPORT", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SO_KEEPALIVE", insert: "SO_KEEPALIVE", signature: "#define SO_KEEPALIVE", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SO_RCVTIMEO", insert: "SO_RCVTIMEO", signature: "#define SO_RCVTIMEO", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SO_SNDTIMEO", insert: "SO_SNDTIMEO", signature: "#define SO_SNDTIMEO", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IPPROTO_TCP", insert: "IPPROTO_TCP", signature: "#define IPPROTO_TCP", header: "<netinet/in.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "IPPROTO_UDP", insert: "IPPROTO_UDP", signature: "#define IPPROTO_UDP", header: "<netinet/in.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MSG_PEEK", insert: "MSG_PEEK", signature: "#define MSG_PEEK", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MSG_DONTWAIT", insert: "MSG_DONTWAIT", signature: "#define MSG_DONTWAIT", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MSG_NOSIGNAL", insert: "MSG_NOSIGNAL", signature: "#define MSG_NOSIGNAL", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SHUT_RD", insert: "SHUT_RD", signature: "#define SHUT_RD", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SHUT_WR", insert: "SHUT_WR", signature: "#define SHUT_WR", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SHUT_RDWR", insert: "SHUT_RDWR", signature: "#define SHUT_RDWR", header: "<sys/socket.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "O_EXCL", insert: "O_EXCL", signature: "#define O_EXCL", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "F_GETFL", insert: "F_GETFL", signature: "#define F_GETFL", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "F_SETFL", insert: "F_SETFL", signature: "#define F_SETFL", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "F_GETFD", insert: "F_GETFD", signature: "#define F_GETFD", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "F_SETFD", insert: "F_SETFD", signature: "#define F_SETFD", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "FD_CLOEXEC", insert: "FD_CLOEXEC", signature: "#define FD_CLOEXEC", header: "<fcntl.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "PROT_NONE", insert: "PROT_NONE", signature: "#define PROT_NONE", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MAP_ANONYMOUS", insert: "MAP_ANONYMOUS", signature: "#define MAP_ANONYMOUS", header: "<sys/mman.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CLOCK_PROCESS_CPUTIME_ID", insert: "CLOCK_PROCESS_CPUTIME_ID", signature: "#define CLOCK_PROCESS_CPUTIME_ID", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "CLOCK_THREAD_CPUTIME_ID", insert: "CLOCK_THREAD_CPUTIME_ID", signature: "#define CLOCK_THREAD_CPUTIME_ID", header: "<time.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WIFEXITED", insert: "WIFEXITED(status)", signature: "int WIFEXITED(int status)", header: "<sys/wait.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "WEXITSTATUS", insert: "WEXITSTATUS(status)", signature: "int WEXITSTATUS(int status)", header: "<sys/wait.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "WIFSIGNALED", insert: "WIFSIGNALED(status)", signature: "int WIFSIGNALED(int status)", header: "<sys/wait.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "WTERMSIG", insert: "WTERMSIG(status)", signature: "int WTERMSIG(int status)", header: "<sys/wait.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "WIFSTOPPED", insert: "WIFSTOPPED(status)", signature: "int WIFSTOPPED(int status)", header: "<sys/wait.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "WSTOPSIG", insert: "WSTOPSIG(status)", signature: "int WSTOPSIG(int status)", header: "<sys/wait.h>", is_fn: true, cursor_back: 7 },
    CStdSymbol { name: "S_ISREG", insert: "S_ISREG(st.st_mode)", signature: "int S_ISREG(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "S_ISDIR", insert: "S_ISDIR(st.st_mode)", signature: "int S_ISDIR(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "S_ISLNK", insert: "S_ISLNK(st.st_mode)", signature: "int S_ISLNK(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "S_ISCHR", insert: "S_ISCHR(st.st_mode)", signature: "int S_ISCHR(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "S_ISBLK", insert: "S_ISBLK(st.st_mode)", signature: "int S_ISBLK(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "S_ISFIFO", insert: "S_ISFIFO(st.st_mode)", signature: "int S_ISFIFO(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "S_ISSOCK", insert: "S_ISSOCK(st.st_mode)", signature: "int S_ISSOCK(mode_t m)", header: "<sys/stat.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "fdopen", insert: "fdopen(fd, \"r\")", signature: "FILE *fdopen(int fd, const char *mode)", header: "<stdio.h>", is_fn: true, cursor_back: 8 },
    CStdSymbol { name: "fileno", insert: "fileno(fp)", signature: "int fileno(FILE *stream)", header: "<stdio.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "popen", insert: "popen(\"ls -la\", \"r\")", signature: "FILE *popen(const char *command, const char *type)", header: "<stdio.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "pclose", insert: "pclose(pipe_fp);", signature: "int pclose(FILE *stream)", header: "<stdio.h>", is_fn: true, cursor_back: 9 },
    CStdSymbol { name: "dprintf", insert: "dprintf(fd, \"%s\\n\", msg);", signature: "int dprintf(int fd, const char *restrict format, ...)", header: "<stdio.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "vdprintf", insert: "vdprintf(fd, fmt, ap);", signature: "int vdprintf(int fd, const char *restrict format, va_list ap)", header: "<stdio.h>", is_fn: true, cursor_back: 14 },
    CStdSymbol { name: "getdelim", insert: "getdelim(&line, &cap, ',', fp)", signature: "ssize_t getdelim(char **restrict lineptr, size_t *restrict n, int delim, FILE *restrict stream)", header: "<stdio.h>", is_fn: true, cursor_back: 21 },
    CStdSymbol { name: "fmemopen", insert: "fmemopen(buf, size, \"r\")", signature: "FILE *fmemopen(void *buf, size_t size, const char *mode)", header: "<stdio.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "open_memstream", insert: "open_memstream(&buf, &size)", signature: "FILE *open_memstream(char **ptr, size_t *sizeloc)", header: "<stdio.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "flockfile", insert: "flockfile(fp);", signature: "void flockfile(FILE *filehandle)", header: "<stdio.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "funlockfile", insert: "funlockfile(fp);", signature: "void funlockfile(FILE *filehandle)", header: "<stdio.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "strcasestr", insert: "strcasestr(haystack, needle)", signature: "char *strcasestr(const char *haystack, const char *needle)", header: "<string.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "memrchr", insert: "memrchr(buf, ch, n)", signature: "void *memrchr(const void *s, int c, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "explicit_bzero", insert: "explicit_bzero(secret, sizeof(secret));", signature: "void explicit_bzero(void *s, size_t n)", header: "<string.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "strlcpy", insert: "strlcpy(dst, src, sizeof(dst));", signature: "size_t strlcpy(char *dst, const char *src, size_t size)", header: "<string.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "strlcat", insert: "strlcat(dst, src, sizeof(dst));", signature: "size_t strlcat(char *dst, const char *src, size_t size)", header: "<string.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "ffs", insert: "ffs(mask)", signature: "int ffs(int i)", header: "<strings.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "arc4random", insert: "arc4random()", signature: "uint32_t arc4random(void)", header: "<stdlib.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "arc4random_uniform", insert: "arc4random_uniform(upper_bound)", signature: "uint32_t arc4random_uniform(uint32_t upper_bound)", header: "<stdlib.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "posix_memalign", insert: "posix_memalign(&ptr, 64, size)", signature: "int posix_memalign(void **memptr, size_t alignment, size_t size)", header: "<stdlib.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "mkdtemp", insert: "mkdtemp(tmpl)", signature: "char *mkdtemp(char *template)", header: "<stdlib.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "j0", insert: "j0(x)", signature: "double j0(double x)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "j1", insert: "j1(x)", signature: "double j1(double x)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "jn", insert: "jn(n, x)", signature: "double jn(int n, double x)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "y0", insert: "y0(x)", signature: "double y0(double x)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "y1", insert: "y1(x)", signature: "double y1(double x)", header: "<math.h>", is_fn: true, cursor_back: 2 },
    CStdSymbol { name: "yn", insert: "yn(n, x)", signature: "double yn(int n, double x)", header: "<math.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "fdatasync", insert: "fdatasync(fd);", signature: "int fdatasync(int fd)", header: "<unistd.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "gethostname", insert: "gethostname(buf, sizeof(buf));", signature: "int gethostname(char *name, size_t len)", header: "<unistd.h>", is_fn: true, cursor_back: 18 },
    CStdSymbol { name: "setsid", insert: "setsid()", signature: "pid_t setsid(void)", header: "<unistd.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "pipe2", insert: "pipe2(fds, O_CLOEXEC)", signature: "int pipe2(int pipefd[2], int flags)", header: "<unistd.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "M_LOG2E", insert: "M_LOG2E", signature: "#define M_LOG2E", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_LOG10E", insert: "M_LOG10E", signature: "#define M_LOG10E", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_LN2", insert: "M_LN2", signature: "#define M_LN2", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_LN10", insert: "M_LN10", signature: "#define M_LN10", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_PI_2", insert: "M_PI_2", signature: "#define M_PI_2", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_PI_4", insert: "M_PI_4", signature: "#define M_PI_4", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_1_PI", insert: "M_1_PI", signature: "#define M_1_PI", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_2_PI", insert: "M_2_PI", signature: "#define M_2_PI", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_SQRT2", insert: "M_SQRT2", signature: "#define M_SQRT2", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "M_SQRT1_2", insert: "M_SQRT1_2", signature: "#define M_SQRT1_2", header: "<math.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WSAGetLastError", insert: "WSAGetLastError()", signature: "int WSAGetLastError(void)", header: "<winsock2.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "closesocket", insert: "closesocket(sock);", signature: "int closesocket(SOCKET s)", header: "<winsock2.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "ioctlsocket", insert: "ioctlsocket(sock, FIONBIO, &mode);", signature: "int ioctlsocket(SOCKET s, long cmd, u_long *argp)", header: "<winsock2.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "WSAPoll", insert: "WSAPoll(fds, nfds, timeout_ms)", signature: "int WSAPoll(LPWSAPOLLFD fdArray, ULONG fds, INT timeout)", header: "<winsock2.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "InetPtonA", insert: "InetPtonA(AF_INET, ip_str, &addr.sin_addr)", signature: "INT InetPtonA(INT Family, PCSTR pszAddrString, PVOID pAddrBuf)", header: "<ws2tcpip.h>", is_fn: true, cursor_back: 32 },
    CStdSymbol { name: "InetNtopA", insert: "InetNtopA(AF_INET, &addr.sin_addr, buf, sizeof(buf))", signature: "PCSTR InetNtopA(INT Family, const VOID *pAddr, PSTR pStringBuf, size_t StringBufSize)", header: "<ws2tcpip.h>", is_fn: true, cursor_back: 42 },
    CStdSymbol { name: "GetConsoleScreenBufferInfo", insert: "GetConsoleScreenBufferInfo(hOut, &csbi);", signature: "BOOL GetConsoleScreenBufferInfo(HANDLE hConsoleOutput, PCONSOLE_SCREEN_BUFFER_INFO lpConsoleScreenBufferInfo)", header: "<windows.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "SetConsoleMode", insert: "SetConsoleMode(hOut, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);", signature: "BOOL SetConsoleMode(HANDLE hConsoleHandle, DWORD dwMode)", header: "<windows.h>", is_fn: true, cursor_back: 49 },
    CStdSymbol { name: "GetConsoleMode", insert: "GetConsoleMode(hOut, &mode);", signature: "BOOL GetConsoleMode(HANDLE hConsoleHandle, LPDWORD lpMode)", header: "<windows.h>", is_fn: true, cursor_back: 13 },
    CStdSymbol { name: "SetConsoleTitleA", insert: "SetConsoleTitleA(\"My C App\");", signature: "BOOL SetConsoleTitleA(LPCSTR lpConsoleTitle)", header: "<windows.h>", is_fn: true, cursor_back: 12 },
    CStdSymbol { name: "RegOpenKeyExA", insert: "RegOpenKeyExA(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &hKey)", signature: "LSTATUS RegOpenKeyExA(HKEY hKey, LPCSTR lpSubKey, DWORD ulOptions, REGSAM samDesired, PHKEY phkResult)", header: "<windows.h>", is_fn: true, cursor_back: 46 },
    CStdSymbol { name: "RegQueryValueExA", insert: "RegQueryValueExA(hKey, valName, NULL, &type, buf, &len)", signature: "LSTATUS RegQueryValueExA(HKEY hKey, LPCSTR lpValueName, LPDWORD lpReserved, LPDWORD lpType, LPBYTE lpData, LPDWORD lpcbData)", header: "<windows.h>", is_fn: true, cursor_back: 38 },
    CStdSymbol { name: "RegSetValueExA", insert: "RegSetValueExA(hKey, valName, 0, REG_SZ, data, len)", signature: "LSTATUS RegSetValueExA(HKEY hKey, LPCSTR lpValueName, DWORD Reserved, DWORD dwType, const BYTE *lpData, DWORD cbData)", header: "<windows.h>", is_fn: true, cursor_back: 36 },
    CStdSymbol { name: "RegCloseKey", insert: "RegCloseKey(hKey);", signature: "LSTATUS RegCloseKey(HKEY hKey)", header: "<windows.h>", is_fn: true, cursor_back: 6 },
    CStdSymbol { name: "GetModuleFileNameA", insert: "GetModuleFileNameA(NULL, path, MAX_PATH);", signature: "DWORD GetModuleFileNameA(HMODULE hModule, LPSTR lpFilename, DWORD nSize)", header: "<windows.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "GetExitCodeProcess", insert: "GetExitCodeProcess(pi.hProcess, &exitCode);", signature: "BOOL GetExitCodeProcess(HANDLE hProcess, LPDWORD lpExitCode)", header: "<windows.h>", is_fn: true, cursor_back: 24 },
    CStdSymbol { name: "GetSystemTime", insert: "GetSystemTime(&st);", signature: "void GetSystemTime(LPSYSTEMTIME lpSystemTime)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "OutputDebugStringA", insert: "OutputDebugStringA(msg);", signature: "void OutputDebugStringA(LPCSTR lpOutputString)", header: "<windows.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "SetLastError", insert: "SetLastError(0);", signature: "void SetLastError(DWORD dwErrCode)", header: "<windows.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "INVALID_SOCKET", insert: "INVALID_SOCKET", signature: "#define INVALID_SOCKET", header: "<winsock2.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "SOCKET_ERROR", insert: "SOCKET_ERROR", signature: "#define SOCKET_ERROR", header: "<winsock2.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "STD_ERROR_HANDLE", insert: "STD_ERROR_HANDLE", signature: "#define STD_ERROR_HANDLE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ENABLE_VIRTUAL_TERMINAL_PROCESSING", insert: "ENABLE_VIRTUAL_TERMINAL_PROCESSING", signature: "#define ENABLE_VIRTUAL_TERMINAL_PROCESSING", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "HKEY_CURRENT_USER", insert: "HKEY_CURRENT_USER", signature: "#define HKEY_CURRENT_USER", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "HKEY_LOCAL_MACHINE", insert: "HKEY_LOCAL_MACHINE", signature: "#define HKEY_LOCAL_MACHINE", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ERROR_SUCCESS", insert: "ERROR_SUCCESS", signature: "#define ERROR_SUCCESS", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "MAX_PATH", insert: "MAX_PATH", signature: "#define MAX_PATH", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "WAIT_TIMEOUT", insert: "WAIT_TIMEOUT", signature: "#define WAIT_TIMEOUT", header: "<windows.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "newwin", insert: "newwin(height, width, starty, startx)", signature: "WINDOW *newwin(int nlines, int ncols, int begin_y, int begin_x)", header: "<ncurses.h>", is_fn: true, cursor_back: 30 },
    CStdSymbol { name: "delwin", insert: "delwin(win);", signature: "int delwin(WINDOW *win)", header: "<ncurses.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "wrefresh", insert: "wrefresh(win);", signature: "int wrefresh(WINDOW *win)", header: "<ncurses.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "wnoutrefresh", insert: "wnoutrefresh(win);", signature: "int wnoutrefresh(WINDOW *win)", header: "<ncurses.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "doupdate", insert: "doupdate();", signature: "int doupdate(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "wclear", insert: "wclear(win);", signature: "int wclear(WINDOW *win)", header: "<ncurses.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "werase", insert: "werase(win);", signature: "int werase(WINDOW *win)", header: "<ncurses.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "wmove", insert: "wmove(win, y, x);", signature: "int wmove(WINDOW *win, int y, int x)", header: "<ncurses.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "wprintw", insert: "wprintw(win, \"%s\", text);", signature: "int wprintw(WINDOW *win, const char *fmt, ...)", header: "<ncurses.h>", is_fn: true, cursor_back: 17 },
    CStdSymbol { name: "mvwprintw", insert: "mvwprintw(win, y, x, \"%s\", text);", signature: "int mvwprintw(WINDOW *win, int y, int x, const char *fmt, ...)", header: "<ncurses.h>", is_fn: true, cursor_back: 23 },
    CStdSymbol { name: "wgetch", insert: "wgetch(win)", signature: "int wgetch(WINDOW *win)", header: "<ncurses.h>", is_fn: true, cursor_back: 4 },
    CStdSymbol { name: "wattron", insert: "wattron(win, COLOR_PAIR(1));", signature: "int wattron(WINDOW *win, int attrs)", header: "<ncurses.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "wattroff", insert: "wattroff(win, COLOR_PAIR(1));", signature: "int wattroff(WINDOW *win, int attrs)", header: "<ncurses.h>", is_fn: true, cursor_back: 20 },
    CStdSymbol { name: "box", insert: "box(win, 0, 0);", signature: "int box(WINDOW *win, chtype verch, chtype horch)", header: "<ncurses.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "wborder", insert: "wborder(win, '|', '|', '-', '-', '+', '+', '+', '+');", signature: "int wborder(WINDOW *win, chtype ls, chtype rs, chtype ts, chtype bs, chtype tl, chtype tr, chtype bl, chtype br)", header: "<ncurses.h>", is_fn: true, cursor_back: 45 },
    CStdSymbol { name: "nodelay", insert: "nodelay(stdscr, TRUE);", signature: "int nodelay(WINDOW *win, bool bf)", header: "<ncurses.h>", is_fn: true, cursor_back: 15 },
    CStdSymbol { name: "timeout", insert: "timeout(100);", signature: "void timeout(int delay)", header: "<ncurses.h>", is_fn: true, cursor_back: 5 },
    CStdSymbol { name: "halfdelay", insert: "halfdelay(1);", signature: "int halfdelay(int tenths)", header: "<ncurses.h>", is_fn: true, cursor_back: 3 },
    CStdSymbol { name: "flushinp", insert: "flushinp();", signature: "int flushinp(void)", header: "<ncurses.h>", is_fn: true, cursor_back: 0 },
    CStdSymbol { name: "getmaxyx", insert: "getmaxyx(stdscr, max_y, max_x);", signature: "void getmaxyx(WINDOW *win, int y, int x)", header: "<ncurses.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "getyx", insert: "getyx(stdscr, cur_y, cur_x);", signature: "void getyx(WINDOW *win, int y, int x)", header: "<ncurses.h>", is_fn: true, cursor_back: 22 },
    CStdSymbol { name: "scrollok", insert: "scrollok(win, TRUE);", signature: "int scrollok(WINDOW *win, bool bf)", header: "<ncurses.h>", is_fn: true, cursor_back: 11 },
    CStdSymbol { name: "KEY_HOME", insert: "KEY_HOME", signature: "#define KEY_HOME", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_END", insert: "KEY_END", signature: "#define KEY_END", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_PPAGE", insert: "KEY_PPAGE", signature: "#define KEY_PPAGE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_NPAGE", insert: "KEY_NPAGE", signature: "#define KEY_NPAGE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_DC", insert: "KEY_DC", signature: "#define KEY_DC", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_IC", insert: "KEY_IC", signature: "#define KEY_IC", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_BACKSPACE", insert: "KEY_BACKSPACE", signature: "#define KEY_BACKSPACE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_RESIZE", insert: "KEY_RESIZE", signature: "#define KEY_RESIZE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "KEY_MOUSE", insert: "KEY_MOUSE", signature: "#define KEY_MOUSE", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "ERR", insert: "ERR", signature: "#define ERR", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "OK", insert: "OK", signature: "#define OK", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "stdscr", insert: "stdscr", signature: "#define stdscr", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "LINES", insert: "LINES", signature: "#define LINES", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
    CStdSymbol { name: "COLS", insert: "COLS", signature: "#define COLS", header: "<ncurses.h>", is_fn: false, cursor_back: 0 },
];

// ============================================================================
// 3. BUILT-IN STANDARD C / POSIX / WIN32 STRUCT LAYOUTS
// ============================================================================

pub const BUILTIN_STRUCTS: &[BuiltinStructDef] = &[
    BuiltinStructDef {
        name: "tm",
        header: "<time.h>",
        fields: &[
            BuiltinFieldDef { name: "tm_sec", ty: "int", pointer_depth: 0, doc: "Seconds after the minute (0..60)" },
            BuiltinFieldDef { name: "tm_min", ty: "int", pointer_depth: 0, doc: "Minutes after the hour (0..59)" },
            BuiltinFieldDef { name: "tm_hour", ty: "int", pointer_depth: 0, doc: "Hours since midnight (0..23)" },
            BuiltinFieldDef { name: "tm_mday", ty: "int", pointer_depth: 0, doc: "Day of the month (1..31)" },
            BuiltinFieldDef { name: "tm_mon", ty: "int", pointer_depth: 0, doc: "Months since January (0..11)" },
            BuiltinFieldDef { name: "tm_year", ty: "int", pointer_depth: 0, doc: "Years since 1900" },
            BuiltinFieldDef { name: "tm_wday", ty: "int", pointer_depth: 0, doc: "Days since Sunday (0..6)" },
            BuiltinFieldDef { name: "tm_yday", ty: "int", pointer_depth: 0, doc: "Days since January 1 (0..365)" },
            BuiltinFieldDef { name: "tm_isdst", ty: "int", pointer_depth: 0, doc: "Daylight Saving Time flag" },
        ],
    },
    BuiltinStructDef {
        name: "timespec",
        header: "<time.h>",
        fields: &[
            BuiltinFieldDef { name: "tv_sec", ty: "time_t", pointer_depth: 0, doc: "Whole seconds" },
            BuiltinFieldDef { name: "tv_nsec", ty: "long", pointer_depth: 0, doc: "Nanoseconds (0..999999999)" },
        ],
    },
    BuiltinStructDef {
        name: "timeval",
        header: "<sys/time.h>",
        fields: &[
            BuiltinFieldDef { name: "tv_sec", ty: "time_t", pointer_depth: 0, doc: "Seconds" },
            BuiltinFieldDef { name: "tv_usec", ty: "long", pointer_depth: 0, doc: "Microseconds (0..999999)" },
        ],
    },
    BuiltinStructDef {
        name: "div_t",
        header: "<stdlib.h>",
        fields: &[
            BuiltinFieldDef { name: "quot", ty: "int", pointer_depth: 0, doc: "Integer quotient" },
            BuiltinFieldDef { name: "rem", ty: "int", pointer_depth: 0, doc: "Integer remainder" },
        ],
    },
    BuiltinStructDef {
        name: "ldiv_t",
        header: "<stdlib.h>",
        fields: &[
            BuiltinFieldDef { name: "quot", ty: "long", pointer_depth: 0, doc: "Long quotient" },
            BuiltinFieldDef { name: "rem", ty: "long", pointer_depth: 0, doc: "Long remainder" },
        ],
    },
    BuiltinStructDef {
        name: "lldiv_t",
        header: "<stdlib.h>",
        fields: &[
            BuiltinFieldDef { name: "quot", ty: "long long", pointer_depth: 0, doc: "Long long quotient" },
            BuiltinFieldDef { name: "rem", ty: "long long", pointer_depth: 0, doc: "Long long remainder" },
        ],
    },
    BuiltinStructDef {
        name: "lconv",
        header: "<locale.h>",
        fields: &[
            BuiltinFieldDef { name: "decimal_point", ty: "char", pointer_depth: 1, doc: "Decimal-point character" },
            BuiltinFieldDef { name: "thousands_sep", ty: "char", pointer_depth: 1, doc: "Thousands separator" },
            BuiltinFieldDef { name: "grouping", ty: "char", pointer_depth: 1, doc: "Digit grouping specification" },
            BuiltinFieldDef { name: "currency_symbol", ty: "char", pointer_depth: 1, doc: "Local currency symbol" },
            BuiltinFieldDef { name: "int_curr_symbol", ty: "char", pointer_depth: 1, doc: "ISO 4217 currency code" },
        ],
    },
    BuiltinStructDef {
        name: "stat",
        header: "<sys/stat.h>",
        fields: &[
            BuiltinFieldDef { name: "st_dev", ty: "dev_t", pointer_depth: 0, doc: "Device ID containing file" },
            BuiltinFieldDef { name: "st_ino", ty: "ino_t", pointer_depth: 0, doc: "Inode number" },
            BuiltinFieldDef { name: "st_mode", ty: "mode_t", pointer_depth: 0, doc: "File type and permission bits" },
            BuiltinFieldDef { name: "st_nlink", ty: "nlink_t", pointer_depth: 0, doc: "Number of hard links" },
            BuiltinFieldDef { name: "st_uid", ty: "uid_t", pointer_depth: 0, doc: "Owner user ID" },
            BuiltinFieldDef { name: "st_gid", ty: "gid_t", pointer_depth: 0, doc: "Owner group ID" },
            BuiltinFieldDef { name: "st_size", ty: "off_t", pointer_depth: 0, doc: "Total file size in bytes" },
            BuiltinFieldDef { name: "st_atime", ty: "time_t", pointer_depth: 0, doc: "Last access time" },
            BuiltinFieldDef { name: "st_mtime", ty: "time_t", pointer_depth: 0, doc: "Last modification time" },
            BuiltinFieldDef { name: "st_ctime", ty: "time_t", pointer_depth: 0, doc: "Last status change time" },
        ],
    },
    BuiltinStructDef {
        name: "dirent",
        header: "<dirent.h>",
        fields: &[
            BuiltinFieldDef { name: "d_ino", ty: "ino_t", pointer_depth: 0, doc: "Inode number" },
            BuiltinFieldDef { name: "d_type", ty: "unsigned char", pointer_depth: 0, doc: "Entry type (DT_REG, DT_DIR)" },
            BuiltinFieldDef { name: "d_name", ty: "char", pointer_depth: 0, doc: "Null-terminated filename" },
        ],
    },
    BuiltinStructDef {
        name: "in_addr",
        header: "<netinet/in.h>",
        fields: &[
            BuiltinFieldDef { name: "s_addr", ty: "uint32_t", pointer_depth: 0, doc: "IPv4 address in network byte order" },
        ],
    },
    BuiltinStructDef {
        name: "sockaddr_in",
        header: "<netinet/in.h>",
        fields: &[
            BuiltinFieldDef { name: "sin_family", ty: "sa_family_t", pointer_depth: 0, doc: "Address family (AF_INET)" },
            BuiltinFieldDef { name: "sin_port", ty: "uint16_t", pointer_depth: 0, doc: "Port in network byte order (use htons)" },
            BuiltinFieldDef { name: "sin_addr", ty: "struct in_addr", pointer_depth: 0, doc: "IPv4 internet address" },
        ],
    },
    BuiltinStructDef {
        name: "addrinfo",
        header: "<netdb.h>",
        fields: &[
            BuiltinFieldDef { name: "ai_flags", ty: "int", pointer_depth: 0, doc: "Input flags (AI_PASSIVE, AI_CANONNAME)" },
            BuiltinFieldDef { name: "ai_family", ty: "int", pointer_depth: 0, doc: "Address family (AF_UNSPEC, AF_INET, AF_INET6)" },
            BuiltinFieldDef { name: "ai_socktype", ty: "int", pointer_depth: 0, doc: "Socket type (SOCK_STREAM, SOCK_DGRAM)" },
            BuiltinFieldDef { name: "ai_protocol", ty: "int", pointer_depth: 0, doc: "Protocol (0 for any)" },
            BuiltinFieldDef { name: "ai_addrlen", ty: "socklen_t", pointer_depth: 0, doc: "Length of socket address" },
            BuiltinFieldDef { name: "ai_addr", ty: "struct sockaddr", pointer_depth: 1, doc: "Pointer to socket address" },
            BuiltinFieldDef { name: "ai_canonname", ty: "char", pointer_depth: 1, doc: "Canonical hostname" },
            BuiltinFieldDef { name: "ai_next", ty: "struct addrinfo", pointer_depth: 1, doc: "Pointer to next addrinfo node" },
        ],
    },
    BuiltinStructDef {
        name: "pollfd",
        header: "<poll.h>",
        fields: &[
            BuiltinFieldDef { name: "fd", ty: "int", pointer_depth: 0, doc: "File descriptor to monitor" },
            BuiltinFieldDef { name: "events", ty: "short", pointer_depth: 0, doc: "Requested events bitmask (POLLIN, POLLOUT)" },
            BuiltinFieldDef { name: "revents", ty: "short", pointer_depth: 0, doc: "Returned events bitmask" },
        ],
    },
    BuiltinStructDef {
        name: "regmatch_t",
        header: "<regex.h>",
        fields: &[
            BuiltinFieldDef { name: "rm_so", ty: "regoff_t", pointer_depth: 0, doc: "Start byte offset of regex match" },
            BuiltinFieldDef { name: "rm_eo", ty: "regoff_t", pointer_depth: 0, doc: "End byte offset of regex match" },
        ],
    },
    BuiltinStructDef {
        name: "SYSTEMTIME",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "wYear", ty: "WORD", pointer_depth: 0, doc: "Year (1601..30827)" },
            BuiltinFieldDef { name: "wMonth", ty: "WORD", pointer_depth: 0, doc: "Month (1..12)" },
            BuiltinFieldDef { name: "wDayOfWeek", ty: "WORD", pointer_depth: 0, doc: "Day of week (0=Sunday..6=Saturday)" },
            BuiltinFieldDef { name: "wDay", ty: "WORD", pointer_depth: 0, doc: "Day of month (1..31)" },
            BuiltinFieldDef { name: "wHour", ty: "WORD", pointer_depth: 0, doc: "Hour (0..23)" },
            BuiltinFieldDef { name: "wMinute", ty: "WORD", pointer_depth: 0, doc: "Minute (0..59)" },
            BuiltinFieldDef { name: "wSecond", ty: "WORD", pointer_depth: 0, doc: "Second (0..59)" },
            BuiltinFieldDef { name: "wMilliseconds", ty: "WORD", pointer_depth: 0, doc: "Milliseconds (0..999)" },
        ],
    },
    BuiltinStructDef {
        name: "COORD",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "X", ty: "SHORT", pointer_depth: 0, doc: "Horizontal console column" },
            BuiltinFieldDef { name: "Y", ty: "SHORT", pointer_depth: 0, doc: "Vertical console row" },
        ],
    },
    BuiltinStructDef {
        name: "RECT",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "left", ty: "LONG", pointer_depth: 0, doc: "Left x-coordinate" },
            BuiltinFieldDef { name: "top", ty: "LONG", pointer_depth: 0, doc: "Top y-coordinate" },
            BuiltinFieldDef { name: "right", ty: "LONG", pointer_depth: 0, doc: "Right x-coordinate" },
            BuiltinFieldDef { name: "bottom", ty: "LONG", pointer_depth: 0, doc: "Bottom y-coordinate" },
        ],
    },
    BuiltinStructDef {
        name: "POINT",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "x", ty: "LONG", pointer_depth: 0, doc: "Horizontal coordinate" },
            BuiltinFieldDef { name: "y", ty: "LONG", pointer_depth: 0, doc: "Vertical coordinate" },
        ],
    },
    BuiltinStructDef {
        name: "SDL_Rect",
        header: "<SDL2/SDL.h>",
        fields: &[
            BuiltinFieldDef { name: "x", ty: "int", pointer_depth: 0, doc: "X location of upper-left corner" },
            BuiltinFieldDef { name: "y", ty: "int", pointer_depth: 0, doc: "Y location of upper-left corner" },
            BuiltinFieldDef { name: "w", ty: "int", pointer_depth: 0, doc: "Width of rectangle" },
            BuiltinFieldDef { name: "h", ty: "int", pointer_depth: 0, doc: "Height of rectangle" },
        ],
    },
    BuiltinStructDef {
        name: "SDL_Event",
        header: "<SDL2/SDL.h>",
        fields: &[
            BuiltinFieldDef { name: "type", ty: "Uint32", pointer_depth: 0, doc: "Event type (SDL_QUIT, SDL_KEYDOWN, ...)" },
            BuiltinFieldDef { name: "key", ty: "SDL_KeyboardEvent", pointer_depth: 0, doc: "Keyboard event details" },
            BuiltinFieldDef { name: "motion", ty: "SDL_MouseMotionEvent", pointer_depth: 0, doc: "Mouse motion event" },
            BuiltinFieldDef { name: "button", ty: "SDL_MouseButtonEvent", pointer_depth: 0, doc: "Mouse button event" },
            BuiltinFieldDef { name: "window", ty: "SDL_WindowEvent", pointer_depth: 0, doc: "Window state event" },
        ],
    },
    BuiltinStructDef {
        name: "sigaction",
        header: "<signal.h>",
        fields: &[
            BuiltinFieldDef { name: "sa_handler", ty: "void (*)(int)", pointer_depth: 0, doc: "Signal handler function pointer or SIG_IGN/SIG_DFL" },
            BuiltinFieldDef { name: "sa_sigaction", ty: "void (*)(int, siginfo_t *, void *)", pointer_depth: 0, doc: "Extended handler when SA_SIGINFO is set" },
            BuiltinFieldDef { name: "sa_mask", ty: "sigset_t", pointer_depth: 0, doc: "Signals blocked while handler runs" },
            BuiltinFieldDef { name: "sa_flags", ty: "int", pointer_depth: 0, doc: "Behavior flags (SA_RESTART, SA_SIGINFO, SA_NOCLDWAIT)" },
        ],
    },
    BuiltinStructDef {
        name: "rusage",
        header: "<sys/resource.h>",
        fields: &[
            BuiltinFieldDef { name: "ru_utime", ty: "struct timeval", pointer_depth: 0, doc: "User CPU time used" },
            BuiltinFieldDef { name: "ru_stime", ty: "struct timeval", pointer_depth: 0, doc: "System (kernel) CPU time used" },
            BuiltinFieldDef { name: "ru_maxrss", ty: "long", pointer_depth: 0, doc: "Maximum resident set size (KB on Linux)" },
            BuiltinFieldDef { name: "ru_minflt", ty: "long", pointer_depth: 0, doc: "Page reclaims (soft page faults)" },
            BuiltinFieldDef { name: "ru_majflt", ty: "long", pointer_depth: 0, doc: "Page faults (hard I/O page faults)" },
            BuiltinFieldDef { name: "ru_nvcsw", ty: "long", pointer_depth: 0, doc: "Voluntary context switches" },
            BuiltinFieldDef { name: "ru_nivcsw", ty: "long", pointer_depth: 0, doc: "Involuntary context switches" },
        ],
    },
    BuiltinStructDef {
        name: "utsname",
        header: "<sys/utsname.h>",
        fields: &[
            BuiltinFieldDef { name: "sysname", ty: "char[65]", pointer_depth: 0, doc: "Operating system name (e.g., Linux)" },
            BuiltinFieldDef { name: "nodename", ty: "char[65]", pointer_depth: 0, doc: "Network node hostname" },
            BuiltinFieldDef { name: "release", ty: "char[65]", pointer_depth: 0, doc: "Kernel release version" },
            BuiltinFieldDef { name: "version", ty: "char[65]", pointer_depth: 0, doc: "Kernel build version" },
            BuiltinFieldDef { name: "machine", ty: "char[65]", pointer_depth: 0, doc: "Hardware architecture (e.g., x86_64)" },
        ],
    },
    BuiltinStructDef {
        name: "epoll_event",
        header: "<sys/epoll.h>",
        fields: &[
            BuiltinFieldDef { name: "events", ty: "uint32_t", pointer_depth: 0, doc: "Bitmask of epoll events (EPOLLIN, EPOLLOUT, EPOLLET)" },
            BuiltinFieldDef { name: "data", ty: "epoll_data_t", pointer_depth: 0, doc: "User data union (.fd, .ptr, .u32, .u64)" },
        ],
    },
    BuiltinStructDef {
        name: "termios",
        header: "<termios.h>",
        fields: &[
            BuiltinFieldDef { name: "c_iflag", ty: "tcflag_t", pointer_depth: 0, doc: "Input mode flags (ICRNL, IXON)" },
            BuiltinFieldDef { name: "c_oflag", ty: "tcflag_t", pointer_depth: 0, doc: "Output mode flags (OPOST)" },
            BuiltinFieldDef { name: "c_cflag", ty: "tcflag_t", pointer_depth: 0, doc: "Control mode flags (CS8, CREAD, CLOCAL)" },
            BuiltinFieldDef { name: "c_lflag", ty: "tcflag_t", pointer_depth: 0, doc: "Local mode flags (ECHO, ICANON, ISIG)" },
            BuiltinFieldDef { name: "c_cc", ty: "cc_t[32]", pointer_depth: 0, doc: "Special control characters (VMIN, VTIME)" },
        ],
    },
    BuiltinStructDef {
        name: "glob_t",
        header: "<glob.h>",
        fields: &[
            BuiltinFieldDef { name: "gl_pathc", ty: "size_t", pointer_depth: 0, doc: "Count of matched file paths" },
            BuiltinFieldDef { name: "gl_pathv", ty: "char **", pointer_depth: 0, doc: "Array of matched path strings" },
            BuiltinFieldDef { name: "gl_offs", ty: "size_t", pointer_depth: 0, doc: "Slots reserved at start of gl_pathv" },
        ],
    },
    BuiltinStructDef {
        name: "WIN32_FIND_DATAA",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "dwFileAttributes", ty: "DWORD", pointer_depth: 0, doc: "File attribute bitmask (FILE_ATTRIBUTE_DIRECTORY, etc.)" },
            BuiltinFieldDef { name: "ftCreationTime", ty: "FILETIME", pointer_depth: 0, doc: "File creation timestamp" },
            BuiltinFieldDef { name: "ftLastWriteTime", ty: "FILETIME", pointer_depth: 0, doc: "Last modification timestamp" },
            BuiltinFieldDef { name: "nFileSizeHigh", ty: "DWORD", pointer_depth: 0, doc: "High 32 bits of file size" },
            BuiltinFieldDef { name: "nFileSizeLow", ty: "DWORD", pointer_depth: 0, doc: "Low 32 bits of file size" },
            BuiltinFieldDef { name: "cFileName", ty: "CHAR[260]", pointer_depth: 0, doc: "Null-terminated file name" },
        ],
    },
    BuiltinStructDef {
        name: "STARTUPINFOA",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "cb", ty: "DWORD", pointer_depth: 0, doc: "Size of struct in bytes (must set to sizeof(STARTUPINFOA))" },
            BuiltinFieldDef { name: "dwFlags", ty: "DWORD", pointer_depth: 0, doc: "Flags (STARTF_USESTDHANDLES, STARTF_USESHOWWINDOW)" },
            BuiltinFieldDef { name: "wShowWindow", ty: "WORD", pointer_depth: 0, doc: "Initial window show state (SW_HIDE, SW_SHOW)" },
            BuiltinFieldDef { name: "hStdInput", ty: "HANDLE", pointer_depth: 0, doc: "Redirected standard input handle" },
            BuiltinFieldDef { name: "hStdOutput", ty: "HANDLE", pointer_depth: 0, doc: "Redirected standard output handle" },
            BuiltinFieldDef { name: "hStdError", ty: "HANDLE", pointer_depth: 0, doc: "Redirected standard error handle" },
        ],
    },
    BuiltinStructDef {
        name: "PROCESS_INFORMATION",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "hProcess", ty: "HANDLE", pointer_depth: 0, doc: "Handle to newly created child process" },
            BuiltinFieldDef { name: "hThread", ty: "HANDLE", pointer_depth: 0, doc: "Handle to primary thread of child process" },
            BuiltinFieldDef { name: "dwProcessId", ty: "DWORD", pointer_depth: 0, doc: "Child process ID" },
            BuiltinFieldDef { name: "dwThreadId", ty: "DWORD", pointer_depth: 0, doc: "Primary thread ID" },
        ],
    },
    BuiltinStructDef {
        name: "WSADATA",
        header: "<winsock2.h>",
        fields: &[
            BuiltinFieldDef { name: "wVersion", ty: "WORD", pointer_depth: 0, doc: "Negotiated Winsock version" },
            BuiltinFieldDef { name: "wHighVersion", ty: "WORD", pointer_depth: 0, doc: "Highest Winsock version supported by DLL" },
            BuiltinFieldDef { name: "szDescription", ty: "char[257]", pointer_depth: 0, doc: "Winsock implementation description" },
            BuiltinFieldDef { name: "szSystemStatus", ty: "char[129]", pointer_depth: 0, doc: "Status/configuration string" },
        ],
    },
    BuiltinStructDef {
        name: "CONSOLE_SCREEN_BUFFER_INFO",
        header: "<windows.h>",
        fields: &[
            BuiltinFieldDef { name: "dwSize", ty: "COORD", pointer_depth: 0, doc: "Console screen buffer columns and rows" },
            BuiltinFieldDef { name: "dwCursorPosition", ty: "COORD", pointer_depth: 0, doc: "Current cursor X/Y coordinates" },
            BuiltinFieldDef { name: "wAttributes", ty: "WORD", pointer_depth: 0, doc: "Current foreground/background color attributes" },
            BuiltinFieldDef { name: "srWindow", ty: "SMALL_RECT", pointer_depth: 0, doc: "Visible window coordinates" },
            BuiltinFieldDef { name: "dwMaximumWindowSize", ty: "COORD", pointer_depth: 0, doc: "Maximum possible console window size" },
        ],
    },
    BuiltinStructDef {
        name: "Vector2",
        header: "<raylib.h>",
        fields: &[
            BuiltinFieldDef { name: "x", ty: "float", pointer_depth: 0, doc: "X coordinate" },
            BuiltinFieldDef { name: "y", ty: "float", pointer_depth: 0, doc: "Y coordinate" },
        ],
    },
    BuiltinStructDef {
        name: "Vector3",
        header: "<raylib.h>",
        fields: &[
            BuiltinFieldDef { name: "x", ty: "float", pointer_depth: 0, doc: "X coordinate" },
            BuiltinFieldDef { name: "y", ty: "float", pointer_depth: 0, doc: "Y coordinate" },
            BuiltinFieldDef { name: "z", ty: "float", pointer_depth: 0, doc: "Z coordinate" },
        ],
    },
    BuiltinStructDef {
        name: "Color",
        header: "<raylib.h>",
        fields: &[
            BuiltinFieldDef { name: "r", ty: "unsigned char", pointer_depth: 0, doc: "Red channel (0..255)" },
            BuiltinFieldDef { name: "g", ty: "unsigned char", pointer_depth: 0, doc: "Green channel (0..255)" },
            BuiltinFieldDef { name: "b", ty: "unsigned char", pointer_depth: 0, doc: "Blue channel (0..255)" },
            BuiltinFieldDef { name: "a", ty: "unsigned char", pointer_depth: 0, doc: "Alpha opacity (0..255)" },
        ],
    },
    BuiltinStructDef {
        name: "Rectangle",
        header: "<raylib.h>",
        fields: &[
            BuiltinFieldDef { name: "x", ty: "float", pointer_depth: 0, doc: "Top-left X coordinate" },
            BuiltinFieldDef { name: "y", ty: "float", pointer_depth: 0, doc: "Top-left Y coordinate" },
            BuiltinFieldDef { name: "width", ty: "float", pointer_depth: 0, doc: "Rectangle width" },
            BuiltinFieldDef { name: "height", ty: "float", pointer_depth: 0, doc: "Rectangle height" },
        ],
    },
    BuiltinStructDef {
        name: "Camera3D",
        header: "<raylib.h>",
        fields: &[
            BuiltinFieldDef { name: "position", ty: "Vector3", pointer_depth: 0, doc: "Camera position in 3D world space" },
            BuiltinFieldDef { name: "target", ty: "Vector3", pointer_depth: 0, doc: "Point the camera is looking at" },
            BuiltinFieldDef { name: "up", ty: "Vector3", pointer_depth: 0, doc: "Camera up vector (typically {0, 1, 0})" },
            BuiltinFieldDef { name: "fovy", ty: "float", pointer_depth: 0, doc: "Vertical field-of-view in degrees" },
            BuiltinFieldDef { name: "projection", ty: "int", pointer_depth: 0, doc: "CAMERA_PERSPECTIVE or CAMERA_ORTHOGRAPHIC" },
        ],
    },
    BuiltinStructDef {
        name: "Texture2D",
        header: "<raylib.h>",
        fields: &[
            BuiltinFieldDef { name: "id", ty: "unsigned int", pointer_depth: 0, doc: "OpenGL texture ID" },
            BuiltinFieldDef { name: "width", ty: "int", pointer_depth: 0, doc: "Texture base width in pixels" },
            BuiltinFieldDef { name: "height", ty: "int", pointer_depth: 0, doc: "Texture base height in pixels" },
            BuiltinFieldDef { name: "mipmaps", ty: "int", pointer_depth: 0, doc: "Number of mipmap levels" },
            BuiltinFieldDef { name: "format", ty: "int", pointer_depth: 0, doc: "Pixel data format" },
        ],
    },
    BuiltinStructDef {
        name: "SDL_Color",
        header: "<SDL2/SDL.h>",
        fields: &[
            BuiltinFieldDef { name: "r", ty: "Uint8", pointer_depth: 0, doc: "Red component (0..255)" },
            BuiltinFieldDef { name: "g", ty: "Uint8", pointer_depth: 0, doc: "Green component (0..255)" },
            BuiltinFieldDef { name: "b", ty: "Uint8", pointer_depth: 0, doc: "Blue component (0..255)" },
            BuiltinFieldDef { name: "a", ty: "Uint8", pointer_depth: 0, doc: "Alpha component (0..255)" },
        ],
    },
];

// ============================================================================
// 4. COMPLETE VS CODE-GRADE HOVER DOCUMENTATION & REFERENCE DATABASE
// ============================================================================

pub struct CSnippet {
    pub trigger: &'static str,
    pub detail: &'static str,
    pub body: &'static str,
    pub cursor_back: usize,
    pub required_header: Option<&'static str>,
}

pub const C_SNIPPETS: &[CSnippet] = &[
    CSnippet {
        trigger: "fori",
        detail: "Basic for loop (0 to n)",
        body: "for (int i = 0; i < n; i++) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "forj",
        detail: "Nested for loop (j = 0 to n)",
        body: "for (int j = 0; j < n; j++) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "forr",
        detail: "Reverse for loop (n-1 down to 0)",
        body: "for (int i = n - 1; i >= 0; i--) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "ifelse",
        detail: "Basic if / else block",
        body: "if () {\n    \n} else {\n    \n}",
        cursor_back: 18,
        required_header: None,
    },
    CSnippet {
        trigger: "dowhile",
        detail: "Basic do-while loop",
        body: "do {\n    \n} while ();",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "pf",
        detail: "printf statement",
        body: "printf(\"%d\\n\", );",
        cursor_back: 2,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "sf",
        detail: "scanf integer input",
        body: "scanf(\"%d\", &);",
        cursor_back: 2,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "swap",
        detail: "Swap two variables",
        body: "int temp = a;\na = b;\nb = temp;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "fn",
        detail: "Function definition template",
        body: "int func(int x) {\n    return x;\n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "malloc_arr",
        detail: "Dynamic array with malloc + NULL check",
        body: "int *arr = (int *)malloc(n * sizeof(int));\nif (!arr) {\n    return 1;\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "fopen_r",
        detail: "Open file safely for reading",
        body: "FILE *fp = fopen(\"input.txt\", \"r\");\nif (!fp) {\n    perror(\"fopen\");\n    return 1;\n}",
        cursor_back: 0,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "node",
        detail: "Singly linked list Node struct",
        body: "typedef struct Node {\n    int data;\n    struct Node *next;\n} Node;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "qcmp",
        detail: "qsort integer comparator",
        body: "int cmp_int(const void *a, const void *b) {\n    return (*(const int *)a - *(const int *)b);\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "guard",
        detail: "Header include guard (#ifndef/#define/#endif)",
        body: "#ifndef HEADER_H\n#define HEADER_H\n\n\n#endif",
        cursor_back: 7,
        required_header: None,
    },
    CSnippet {
        trigger: "funcptr",
        detail: "Function pointer typedef (Advanced)",
        body: "typedef int (*FuncPtr)(int, int);",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "bitmask",
        detail: "Bit manipulation macro (Advanced)",
        body: "#define BIT(n) (1U << (n))",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "main",
        detail: "Standard int main(void) entry point",
        body: "int main(void) {\n    \n    return 0;\n}",
        cursor_back: 16,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "maina",
        detail: "int main(int argc, char *argv[])",
        body: "int main(int argc, char *argv[]) {\n    \n    return 0;\n}",
        cursor_back: 16,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "ife",
        detail: "if / else block",
        body: "if () {\n    \n} else {\n    \n}",
        cursor_back: 24,
        required_header: None,
    },
    CSnippet {
        trigger: "elif",
        detail: "else if block",
        body: "else if () {\n    \n}",
        cursor_back: 10,
        required_header: None,
    },
    CSnippet {
        trigger: "fori",
        detail: "Forward for loop (i = 0..n-1)",
        body: "for (int i = 0; i < n; i++) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "forj",
        detail: "Nested for loop (j = 0..n-1)",
        body: "for (int j = 0; j < n; j++) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "fork",
        detail: "Third-level for loop (k = 0..n-1)",
        body: "for (int k = 0; k < n; k++) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "forr",
        detail: "Reverse for loop (i = n-1..0)",
        body: "for (int i = n - 1; i >= 0; i--) {\n    \n}",
        cursor_back: 2,
        required_header: None,
    },
    CSnippet {
        trigger: "fors",
        detail: "size_t loop (i = 0..len-1)",
        body: "for (size_t i = 0; i < len; i++) {\n    \n}",
        cursor_back: 2,
        required_header: Some("<stddef.h>"),
    },
    CSnippet {
        trigger: "for2d",
        detail: "2D matrix nested loop (rows x cols)",
        body: "for (int r = 0; r < rows; r++) {\n    for (int c = 0; c < cols; c++) {\n        \n    }\n}",
        cursor_back: 8,
        required_header: None,
    },
    CSnippet {
        trigger: "tdstruct",
        detail: "typedef struct definition",
        body: "typedef struct {\n    \n} Name;",
        cursor_back: 8,
        required_header: None,
    },
    CSnippet {
        trigger: "tdenum",
        detail: "typedef enum definition",
        body: "typedef enum {\n    \n} Name;",
        cursor_back: 8,
        required_header: None,
    },
    CSnippet {
        trigger: "guard",
        detail: "Header include guard",
        body: "#ifndef HEADER_H\n#define HEADER_H\n\n\n\n#endif /* HEADER_H */",
        cursor_back: 23,
        required_header: None,
    },
    CSnippet {
        trigger: "malloc_arr",
        detail: "Heap allocate + NULL check",
        body: "int *arr = malloc((size_t)n * sizeof(*arr));\nif (!arr) {\n    perror(\"malloc\");\n    return 1;\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "calloc_arr",
        detail: "Zero-initialized heap array",
        body: "int *arr = calloc((size_t)n, sizeof(*arr));\nif (!arr) {\n    perror(\"calloc\");\n    return 1;\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "realloc_safe",
        detail: "Leak-safe realloc grow pattern",
        body: "size_t new_cap = cap ? cap * 2 : 16;\nint *tmp = realloc(arr, new_cap * sizeof(*arr));\nif (!tmp) {\n    perror(\"realloc\");\n    free(arr);\n    return 1;\n}\narr = tmp;\ncap = new_cap;",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "fopen_r",
        detail: "Open file for reading + error check",
        body: "FILE *fp = fopen(\"input.txt\", \"r\");\nif (!fp) {\n    perror(\"fopen\");\n    return 1;\n}\n\nfclose(fp);",
        cursor_back: 12,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "fopen_w",
        detail: "Open file for writing + error check",
        body: "FILE *fp = fopen(\"output.txt\", \"w\");\nif (!fp) {\n    perror(\"fopen\");\n    return 1;\n}\n\nfclose(fp);",
        cursor_back: 12,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "read_lines",
        detail: "Read file line-by-line safely with fgets",
        body: "char line[256];\nwhile (fgets(line, sizeof(line), fp)) {\n    line[strcspn(line, \"\\r\\n\")] = '\\0';\n    \n}",
        cursor_back: 2,
        required_header: Some("<string.h>"),
    },
    CSnippet {
        trigger: "read_all_file",
        detail: "Slurp entire file into heap buffer",
        body: "fseek(fp, 0, SEEK_END);\nlong fsz = ftell(fp);\nrewind(fp);\nchar *buf = malloc((size_t)fsz + 1);\nif (buf) {\n    fread(buf, 1, (size_t)fsz, fp);\n    buf[fsz] = '\\0';\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "arr_len",
        detail: "Compile-time array length macro/expr",
        body: "(sizeof(arr) / sizeof((arr)[0]))",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "min_max_macro",
        detail: "Type-safe MIN/MAX macros",
        body: "#define MIN(a, b) ((a) < (b) ? (a) : (b))\n#define MAX(a, b) ((a) > (b) ? (a) : (b))",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "swap",
        detail: "Swap two values via temp variable",
        body: "int tmp = a;\na = b;\nb = tmp;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "swap_fn",
        detail: "Pointer swap function",
        body: "void swap_int(int *a, int *b) {\n    int t = *a;\n    *a = *b;\n    *b = t;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "print_arr",
        detail: "Print integer array neatly",
        body: "for (int i = 0; i < n; i++) {\n    printf(\"%d%c\", arr[i], i + 1 == n ? '\\n' : ' ');\n}",
        cursor_back: 0,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "scan_arr",
        detail: "Read n integers from stdin",
        body: "int n = 0;\nif (scanf(\"%d\", &n) != 1) return 1;\nfor (int i = 0; i < n; i++) {\n    scanf(\"%d\", &arr[i]);\n}",
        cursor_back: 0,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "ll_node",
        detail: "Singly linked list Node",
        body: "typedef struct Node {\n    int data;\n    struct Node *next;\n} Node;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "dll_node",
        detail: "Doubly linked list Node",
        body: "typedef struct DNode {\n    int data;\n    struct DNode *prev;\n    struct DNode *next;\n} DNode;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "bst_node",
        detail: "Binary Search Tree Node",
        body: "typedef struct TreeNode {\n    int val;\n    struct TreeNode *left;\n    struct TreeNode *right;\n} TreeNode;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "stack_arr",
        detail: "Fixed-capacity array stack",
        body: "typedef struct {\n    int data[1024];\n    int top;\n} IntStack;\n\nstatic void stack_push(IntStack *s, int v) { s->data[s->top++] = v; }\nstatic int stack_pop(IntStack *s) { return s->data[--s->top]; }",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "queue_arr",
        detail: "Circular array queue",
        body: "typedef struct {\n    int data[1024];\n    int head, tail, size;\n} IntQueue;",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "qsort_cmp",
        detail: "Overflow-safe qsort int comparator",
        body: "int cmp_int(const void *a, const void *b) {\n    int x = *(const int *)a;\n    int y = *(const int *)b;\n    return (x > y) - (x < y);\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "qsort_str_cmp",
        detail: "qsort string array comparator",
        body: "int cmp_str(const void *a, const void *b) {\n    const char *s1 = *(const char *const *)a;\n    const char *s2 = *(const char *const *)b;\n    return strcmp(s1, s2);\n}",
        cursor_back: 0,
        required_header: Some("<string.h>"),
    },
    CSnippet {
        trigger: "bsearch_fn",
        detail: "Iterative binary search",
        body: "int binary_search(const int *arr, int n, int target) {\n    int lo = 0, hi = n - 1;\n    while (lo <= hi) {\n        int mid = lo + (hi - lo) / 2;\n        if (arr[mid] == target) return mid;\n        if (arr[mid] < target) lo = mid + 1;\n        else hi = mid - 1;\n    }\n    return -1;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "lower_bound",
        detail: "Binary search lower_bound (first >= target)",
        body: "int lower_bound(const int *arr, int n, int target) {\n    int lo = 0, hi = n;\n    while (lo < hi) {\n        int mid = lo + (hi - lo) / 2;\n        if (arr[mid] < target) lo = mid + 1;\n        else hi = mid;\n    }\n    return lo;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "merge_sort",
        detail: "Top-down merge sort implementation",
        body: "void merge_sort(int *a, int *tmp, int l, int r) {\n    if (r - l <= 1) return;\n    int m = l + (r - l) / 2;\n    merge_sort(a, tmp, l, m);\n    merge_sort(a, tmp, m, r);\n    int i = l, j = m, k = l;\n    while (i < m && j < r) tmp[k++] = (a[i] <= a[j]) ? a[i++] : a[j++];\n    while (i < m) tmp[k++] = a[i++];\n    while (j < r) tmp[k++] = a[j++];\n    memcpy(a + l, tmp + l, (size_t)(r - l) * sizeof(int));\n}",
        cursor_back: 0,
        required_header: Some("<string.h>"),
    },
    CSnippet {
        trigger: "gcd_fn",
        detail: "Euclidean GCD & LCM",
        body: "long long gcd(long long a, long long b) {\n    while (b != 0) {\n        long long t = a % b;\n        a = b;\n        b = t;\n    }\n    return a;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "pow_mod",
        detail: "Binary modular exponentiation (a^e mod m)",
        body: "long long pow_mod(long long base, long long exp, long long mod) {\n    long long res = 1 % mod;\n    base %= mod;\n    while (exp > 0) {\n        if (exp & 1) res = (res * base) % mod;\n        base = (base * base) % mod;\n        exp >>= 1;\n    }\n    return res;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "sieve",
        detail: "Sieve of Eratosthenes prime generator",
        body: "bool is_prime[100001];\nmemset(is_prime, true, sizeof(is_prime));\nis_prime[0] = is_prime[1] = false;\nfor (int p = 2; p * p <= 100000; p++) {\n    if (is_prime[p]) {\n        for (int m = p * p; m <= 100000; m += p) is_prime[m] = false;\n    }\n}",
        cursor_back: 0,
        required_header: Some("<stdbool.h>"),
    },
    CSnippet {
        trigger: "dsu",
        detail: "Disjoint Set Union (Union-Find with path compression)",
        body: "int dsu_find(int *parent, int x) {\n    return parent[x] == x ? x : (parent[x] = dsu_find(parent, parent[x]));\n}\nvoid dsu_unite(int *parent, int a, int b) {\n    a = dsu_find(parent, a);\n    b = dsu_find(parent, b);\n    if (a != b) parent[a] = b;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "fenwick",
        detail: "Fenwick Tree (Binary Indexed Tree) add & query",
        body: "void bit_add(long long *bit, int n, int i, long long delta) {\n    for (; i <= n; i += i & -i) bit[i] += delta;\n}\nlong long bit_sum(const long long *bit, int i) {\n    long long s = 0;\n    for (; i > 0; i -= i & -i) s += bit[i];\n    return s;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "bench_clock",
        detail: "Measure execution time with clock()",
        body: "clock_t t0 = clock();\n// work here\ndouble elapsed = (double)(clock() - t0) / CLOCKS_PER_SEC;\nprintf(\"Elapsed: %.4f s\\n\", elapsed);",
        cursor_back: 0,
        required_header: Some("<time.h>"),
    },
    CSnippet {
        trigger: "bit_ops",
        detail: "Common bit-manipulation macros",
        body: "#define BIT_SET(x, b)   ((x) |= (1ULL << (b)))\n#define BIT_CLR(x, b)   ((x) &= ~(1ULL << (b)))\n#define BIT_TGL(x, b)   ((x) ^= (1ULL << (b)))\n#define BIT_GET(x, b)   (((x) >> (b)) & 1ULL)",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "dyn_array",
        detail: "Generic dynamic int vector struct",
        body: "typedef struct {\n    int *data;\n    size_t len;\n    size_t cap;\n} IntVec;",
        cursor_back: 0,
        required_header: Some("<stddef.h>"),
    },
    CSnippet {
        trigger: "matrix_2d",
        detail: "Allocate contiguous 2D matrix (rows x cols)",
        body: "int *mat = calloc((size_t)(rows * cols), sizeof(int));\n// access element (r, c) via mat[r * cols + c]",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "tcp_server",
        detail: "Minimal POSIX TCP listener setup",
        body: "int sfd = socket(AF_INET, SOCK_STREAM, 0);\nint opt = 1;\nsetsockopt(sfd, SOL_SOCKET, SO_REUSEADDR, &opt, sizeof(opt));\nstruct sockaddr_in addr = { .sin_family = AF_INET, .sin_port = htons(8080), .sin_addr.s_addr = INADDR_ANY };\nbind(sfd, (struct sockaddr *)&addr, sizeof(addr));\nlisten(sfd, 16);",
        cursor_back: 0,
        required_header: Some("<sys/socket.h>"),
    },
    CSnippet {
        trigger: "dijkstra",
        detail: "Dijkstra Shortest Path - O(V^2) Dijkstra shortest path over adjacency matrix",
        body: "void dijkstra(int n, int graph[n][n], int src, int dist[n]) {\n    bool vis[n];\n    for (int i = 0; i < n; i++) { dist[i] = INT_MAX; vis[i] = false; }\n    dist[src] = 0;\n    for (int step = 0; step < n - 1; step++) {\n        int u = -1;\n        for (int i = 0; i < n; i++)\n            if (!vis[i] && (u == -1 || dist[i] < dist[u])) u = i;\n        if (u == -1 || dist[u] == INT_MAX) break;\n        vis[u] = true;\n        for (int v = 0; v < n; v++)\n            if (!vis[v] && graph[u][v] > 0 && dist[u] + graph[u][v] < dist[v])\n                dist[v] = dist[u] + graph[u][v];\n    }\n}",
        cursor_back: 0,
        required_header: Some("<limits.h>"),
    },
    CSnippet {
        trigger: "bfs",
        detail: "Breadth-First Search - Queue-based BFS traversal on graph",
        body: "void bfs(int n, int adj[n][n], int start) {\n    bool vis[n];\n    memset(vis, 0, sizeof(vis));\n    int q[n], head = 0, tail = 0;\n    vis[start] = true;\n    q[tail++] = start;\n    while (head < tail) {\n        int u = q[head++];\n        printf(\"%d \", u);\n        for (int v = 0; v < n; v++) {\n            if (adj[u][v] && !vis[v]) {\n                vis[v] = true;\n                q[tail++] = v;\n            }\n        }\n    }\n}",
        cursor_back: 0,
        required_header: Some("<stdbool.h>"),
    },
    CSnippet {
        trigger: "dfs",
        detail: "Depth-First Search - Recursive DFS traversal on graph",
        body: "void dfs(int n, int adj[n][n], bool vis[n], int u) {\n    vis[u] = true;\n    printf(\"%d \", u);\n    for (int v = 0; v < n; v++) {\n        if (adj[u][v] && !vis[v]) {\n            dfs(n, adj, vis, v);\n        }\n    }\n}",
        cursor_back: 0,
        required_header: Some("<stdbool.h>"),
    },
    CSnippet {
        trigger: "dsu",
        detail: "Disjoint Set Union (Union-Find) - Union-Find with path compression and union by rank",
        body: "typedef struct { int *parent, *rank; } DSU;\nint dsu_find(DSU *d, int x) {\n    return d->parent[x] == x ? x : (d->parent[x] = dsu_find(d, d->parent[x]));\n}\nbool dsu_unite(DSU *d, int a, int b) {\n    a = dsu_find(d, a); b = dsu_find(d, b);\n    if (a == b) return false;\n    if (d->rank[a] < d->rank[b]) { int t = a; a = b; b = t; }\n    d->parent[b] = a;\n    if (d->rank[a] == d->rank[b]) d->rank[a]++;\n    return true;\n}",
        cursor_back: 0,
        required_header: Some("<stdbool.h>"),
    },
    CSnippet {
        trigger: "trie",
        detail: "Trie Prefix Tree - 26-way lowercase ASCII Trie node & insert",
        body: "typedef struct TrieNode {\n    struct TrieNode *next[26];\n    bool is_end;\n} TrieNode;\nvoid trie_insert(TrieNode *root, const char *word) {\n    TrieNode *cur = root;\n    for (; *word; word++) {\n        int idx = *word - 'a';\n        if (!cur->next[idx]) cur->next[idx] = calloc(1, sizeof(TrieNode));\n        cur = cur->next[idx];\n    }\n    cur->is_end = true;\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "segtree",
        detail: "Segment Tree (Range Sum) - Iterative O(log n) point-update & range-sum segment tree",
        body: "void seg_build(int *tree, int n) {\n    for (int i = n - 1; i > 0; i--) tree[i] = tree[i << 1] + tree[i << 1 | 1];\n}\nvoid seg_update(int *tree, int n, int pos, int val) {\n    for (tree[pos += n] = val; pos > 1; pos >>= 1)\n        tree[pos >> 1] = tree[pos] + tree[pos ^ 1];\n}\nint seg_query(const int *tree, int n, int l, int r) {\n    int sum = 0;\n    for (l += n, r += n; l < r; l >>= 1, r >>= 1) {\n        if (l & 1) sum += tree[l++];\n        if (r & 1) sum += tree[--r];\n    }\n    return sum;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "fenwick",
        detail: "Fenwick Tree (BIT) - Binary Indexed Tree for prefix sums",
        body: "void bit_add(int *bit, int n, int idx, int delta) {\n    for (; idx <= n; idx += idx & -idx) bit[idx] += delta;\n}\nint bit_sum(const int *bit, int idx) {\n    int s = 0;\n    for (; idx > 0; idx -= idx & -idx) s += bit[idx];\n    return s;\n}",
        cursor_back: 0,
        required_header: None,
    },
    CSnippet {
        trigger: "arena",
        detail: "Arena Allocator - Fast bump-pointer linear arena allocator",
        body: "typedef struct {\n    unsigned char *buf;\n    size_t cap;\n    size_t offset;\n} Arena;\nvoid *arena_alloc(Arena *a, size_t size, size_t align) {\n    size_t p = (a->offset + (align - 1)) & ~(align - 1);\n    if (p + size > a->cap) return NULL;\n    a->offset = p + size;\n    return a->buf + p;\n}\nvoid arena_reset(Arena *a) { a->offset = 0; }",
        cursor_back: 0,
        required_header: Some("<stddef.h>"),
    },
    CSnippet {
        trigger: "ringbuf",
        detail: "Ring Buffer - Fixed-capacity circular byte queue",
        body: "typedef struct {\n    unsigned char *data;\n    size_t cap, head, tail, count;\n} RingBuf;\nbool rb_push(RingBuf *rb, unsigned char v) {\n    if (rb->count == rb->cap) return false;\n    rb->data[rb->tail] = v;\n    rb->tail = (rb->tail + 1) % rb->cap;\n    rb->count++;\n    return true;\n}\nbool rb_pop(RingBuf *rb, unsigned char *out) {\n    if (rb->count == 0) return false;\n    *out = rb->data[rb->head];\n    rb->head = (rb->head + 1) % rb->cap;\n    rb->count--;\n    return true;\n}",
        cursor_back: 0,
        required_header: Some("<stdbool.h>"),
    },
    CSnippet {
        trigger: "strbuilder",
        detail: "Dynamic String Builder - Growable NUL-terminated string buffer",
        body: "typedef struct {\n    char *data;\n    size_t len, cap;\n} StrBuf;\nvoid sb_append(StrBuf *sb, const char *s) {\n    size_t n = strlen(s);\n    if (sb->len + n + 1 > sb->cap) {\n        sb->cap = (sb->cap ? sb->cap * 2 : 64) + n;\n        sb->data = realloc(sb->data, sb->cap);\n    }\n    memcpy(sb->data + sb->len, s, n + 1);\n    sb->len += n;\n}",
        cursor_back: 0,
        required_header: Some("<stdlib.h>"),
    },
    CSnippet {
        trigger: "hexdump",
        detail: "Hex Dump Utility - Print memory buffer in classic 16-byte hex + ASCII view",
        body: "void hexdump(const void *data, size_t size) {\n    const unsigned char *p = (const unsigned char *)data;\n    for (size_t i = 0; i < size; i += 16) {\n        printf(\"%08zx  \", i);\n        for (size_t j = 0; j < 16; j++)\n            if (i + j < size) printf(\"%02x \", p[i + j]); else printf(\"   \");\n        printf(\" |\");\n        for (size_t j = 0; j < 16 && i + j < size; j++)\n            putchar((p[i + j] >= 32 && p[i + j] < 127) ? p[i + j] : '.');\n        printf(\"|\\n\");\n    }\n}",
        cursor_back: 0,
        required_header: Some("<stdio.h>"),
    },
    CSnippet {
        trigger: "cliargs",
        detail: "CLI Argument Parser - Parse flags and positional arguments from argc/argv",
        body: "for (int i = 1; i < argc; i++) {\n    if (strcmp(argv[i], \"-h\") == 0 || strcmp(argv[i], \"--help\") == 0) {\n        printf(\"Usage: %s [options]\\n\", argv[0]);\n        return 0;\n    } else if (strcmp(argv[i], \"-o\") == 0 && i + 1 < argc) {\n        const char *out_path = argv[++i];\n        (void)out_path;\n    }\n}",
        cursor_back: 0,
        required_header: Some("<string.h>"),
    },
    CSnippet {
        trigger: "csvparse",
        detail: "CSV Line Tokenizer - Split a CSV line into comma-separated fields",
        body: "char line[1024];\nwhile (fgets(line, sizeof(line), fp)) {\n    line[strcspn(line, \"\\r\\n\")] = '\\0';\n    char *tok = strtok(line, \",\");\n    while (tok) {\n        printf(\"[%s] \", tok);\n        tok = strtok(NULL, \",\");\n    }\n    putchar('\\n');\n}",
        cursor_back: 0,
        required_header: Some("<string.h>"),
    },
    CSnippet {
        trigger: "fnv1a",
        detail: "FNV-1a 64-bit Hash - Fast non-cryptographic 64-bit string hash",
        body: "uint64_t fnv1a_64(const char *s) {\n    uint64_t h = 14695981039346656037ULL;\n    for (; *s; s++) {\n        h ^= (unsigned char)*s;\n        h *= 1099511628211ULL;\n    }\n    return h;\n}",
        cursor_back: 0,
        required_header: Some("<stdint.h>"),
    },
    CSnippet {
        trigger: "sdl2loop",
        detail: "SDL2 Window & Event Loop - Minimal SDL2 window, renderer, and 60fps loop",
        body: "SDL_Init(SDL_INIT_VIDEO);\nSDL_Window *win = SDL_CreateWindow(\"App\", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED, 800, 600, 0);\nSDL_Renderer *ren = SDL_CreateRenderer(win, -1, SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC);\nbool running = true;\nSDL_Event ev;\nwhile (running) {\n    while (SDL_PollEvent(&ev)) {\n        if (ev.type == SDL_QUIT) running = false;\n    }\n    SDL_SetRenderDrawColor(ren, 20, 24, 32, 255);\n    SDL_RenderClear(ren);\n    SDL_RenderPresent(ren);\n}\nSDL_DestroyRenderer(ren);\nSDL_DestroyWindow(win);\nSDL_Quit();",
        cursor_back: 0,
        required_header: Some("<SDL2/SDL.h>"),
    },
    CSnippet {
        trigger: "raylib2d",
        detail: "Raylib 2D Main Loop - Minimal Raylib 2D window and frame loop",
        body: "InitWindow(800, 600, \"Raylib C App\");\nSetTargetFPS(60);\nwhile (!WindowShouldClose()) {\n    BeginDrawing();\n    ClearBackground(RAYWHITE);\n    DrawText(\"Hello Raylib!\", 20, 20, 24, DARKGRAY);\n    EndDrawing();\n}\nCloseWindow();",
        cursor_back: 0,
        required_header: Some("<raylib.h>"),
    },
    CSnippet {
        trigger: "sqlitequery",
        detail: "SQLite3 Prepared Query - Open DB, run parameterized SELECT, and finalize",
        body: "sqlite3 *db = NULL;\nif (sqlite3_open(\"app.db\", &db) == SQLITE_OK) {\n    sqlite3_stmt *stmt = NULL;\n    if (sqlite3_prepare_v2(db, \"SELECT id, name FROM items WHERE id = ?;\", -1, &stmt, NULL) == SQLITE_OK) {\n        sqlite3_bind_int(stmt, 1, 1);\n        while (sqlite3_step(stmt) == SQLITE_ROW) {\n            int id = sqlite3_column_int(stmt, 0);\n            const unsigned char *name = sqlite3_column_text(stmt, 1);\n            printf(\"%d: %s\\n\", id, name ? (const char *)name : \"\");\n        }\n        sqlite3_finalize(stmt);\n    }\n    sqlite3_close(db);\n}",
        cursor_back: 0,
        required_header: Some("<sqlite3.h>"),
    },
    CSnippet {
        trigger: "curlget",
        detail: "libcurl HTTP GET - Simple libcurl HTTP GET request",
        body: "CURL *curl = curl_easy_init();\nif (curl) {\n    curl_easy_setopt(curl, CURLOPT_URL, \"https://example.com\");\n    curl_easy_setopt(curl, CURLOPT_FOLLOWLOCATION, 1L);\n    CURLcode res = curl_easy_perform(curl);\n    if (res != CURLE_OK) fprintf(stderr, \"curl: %s\\n\", curl_easy_strerror(res));\n    curl_easy_cleanup(curl);\n}",
        cursor_back: 0,
        required_header: Some("<curl/curl.h>"),
    },
    CSnippet {
        trigger: "wincolor",
        detail: "Win32 Console UTF-8 & ANSI - Enable UTF-8 and ANSI colors in Windows console",
        body: "SetConsoleOutputCP(CP_UTF8);\nHANDLE hOut = GetStdHandle(STD_OUTPUT_HANDLE);\nDWORD mode = 0;\nif (GetConsoleMode(hOut, &mode)) {\n    SetConsoleMode(hOut, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);\n}",
        cursor_back: 0,
        required_header: Some("<windows.h>"),
    },
    CSnippet {
        trigger: "sha256",
        detail: "OpenSSL EVP SHA-256 - Hash a byte buffer using OpenSSL EVP SHA-256",
        body: "unsigned char digest[32];\nunsigned int dlen = 0;\nEVP_MD_CTX *ctx = EVP_MD_CTX_new();\nEVP_DigestInit_ex(ctx, EVP_sha256(), NULL);\nEVP_DigestUpdate(ctx, data, len);\nEVP_DigestFinal_ex(ctx, digest, &dlen);\nEVP_MD_CTX_free(ctx);",
        cursor_back: 0,
        required_header: Some("<openssl/evp.h>"),
    },
    CSnippet {
        trigger: "epollserver",
        detail: "Linux epoll Event Loop - Non-blocking Linux epoll_wait loop skeleton",
        body: "int epfd = epoll_create1(0);\nstruct epoll_event ev = { .events = EPOLLIN, .data.fd = listen_fd };\nepoll_ctl(epfd, EPOLL_CTL_ADD, listen_fd, &ev);\nstruct epoll_event events[64];\nfor (;;) {\n    int n = epoll_wait(epfd, events, 64, -1);\n    for (int i = 0; i < n; i++) {\n        int fd = events[i].data.fd;\n        (void)fd;\n    }\n}",
        cursor_back: 0,
        required_header: Some("<sys/epoll.h>"),
    },
    CSnippet {
        trigger: "mergesort_c",
        detail: "Merge Sort (C) - Stable O(n log n) recursive merge sort",
        body: "void merge_sort(int *a, int *tmp, int l, int r) {\n    if (r - l <= 1) return;\n    int m = l + (r - l) / 2;\n    merge_sort(a, tmp, l, m);\n    merge_sort(a, tmp, m, r);\n    int i = l, j = m, k = l;\n    while (i < m && j < r) tmp[k++] = (a[i] <= a[j]) ? a[i++] : a[j++];\n    while (i < m) tmp[k++] = a[i++];\n    while (j < r) tmp[k++] = a[j++];\n    memcpy(a + l, tmp + l, (size_t)(r - l) * sizeof(int));\n}",
        cursor_back: 0,
        required_header: Some("<string.h>"),
    },
];


// ============================================================================
// 6. C KEYWORDS, PREPROCESSOR DIRECTIVES, HEADERS & FORMAT SPECIFIERS
// ============================================================================

#[derive(Clone, Copy, Debug)]
pub struct CKeyword {
    pub name: &'static str,
    pub insert: &'static str,
    pub detail: &'static str,
    pub cursor_back: usize,
    pub is_type: bool,
}

pub const C_KEYWORDS: &[CKeyword] = &[
    CKeyword { name: "int", insert: "int ", detail: "Signed integer type", cursor_back: 0, is_type: true },
    CKeyword { name: "char", insert: "char ", detail: "Character / 1-byte integer type", cursor_back: 0, is_type: true },
    CKeyword { name: "float", insert: "float ", detail: "Single-precision floating-point", cursor_back: 0, is_type: true },
    CKeyword { name: "double", insert: "double ", detail: "Double-precision floating-point", cursor_back: 0, is_type: true },
    CKeyword { name: "void", insert: "void ", detail: "Empty / generic pointer type", cursor_back: 0, is_type: true },
    CKeyword { name: "short", insert: "short ", detail: "Short integer type", cursor_back: 0, is_type: true },
    CKeyword { name: "long", insert: "long ", detail: "Long integer type", cursor_back: 0, is_type: true },
    CKeyword { name: "signed", insert: "signed ", detail: "Signed integer modifier", cursor_back: 0, is_type: true },
    CKeyword { name: "unsigned", insert: "unsigned ", detail: "Unsigned integer modifier", cursor_back: 0, is_type: true },
    CKeyword { name: "const", insert: "const ", detail: "Read-only type qualifier", cursor_back: 0, is_type: true },
    CKeyword { name: "volatile", insert: "volatile ", detail: "Prevent compiler caching/reordering", cursor_back: 0, is_type: true },
    CKeyword { name: "restrict", insert: "restrict ", detail: "Non-aliasing pointer qualifier (C99)", cursor_back: 0, is_type: true },
    CKeyword { name: "static", insert: "static ", detail: "Internal linkage or static storage", cursor_back: 0, is_type: false },
    CKeyword { name: "extern", insert: "extern ", detail: "External linkage declaration", cursor_back: 0, is_type: false },
    CKeyword { name: "inline", insert: "inline ", detail: "Inline function hint (C99)", cursor_back: 0, is_type: false },
    CKeyword { name: "register", insert: "register ", detail: "CPU register storage hint", cursor_back: 0, is_type: false },
    CKeyword { name: "auto", insert: "auto ", detail: "Automatic storage / C23 type inference", cursor_back: 0, is_type: false },
    CKeyword { name: "typedef", insert: "typedef ", detail: "Define a type alias", cursor_back: 0, is_type: false },
    CKeyword { name: "struct", insert: "struct ", detail: "Composite record type", cursor_back: 0, is_type: true },
    CKeyword { name: "union", insert: "union ", detail: "Overlapping-storage composite type", cursor_back: 0, is_type: true },
    CKeyword { name: "enum", insert: "enum ", detail: "Enumerated integer constants", cursor_back: 0, is_type: true },
    CKeyword { name: "if", insert: "if () {\n    \n}", detail: "Conditional branch", cursor_back: 9, is_type: false },
    CKeyword { name: "else", insert: "else {\n    \n}", detail: "Alternative branch", cursor_back: 2, is_type: false },
    CKeyword { name: "for", insert: "for (int i = 0; i < n; i++) {\n    \n}", detail: "Counted loop", cursor_back: 2, is_type: false },
    CKeyword { name: "while", insert: "while () {\n    \n}", detail: "Pre-test loop", cursor_back: 9, is_type: false },
    CKeyword { name: "do", insert: "do {\n    \n} while ();", detail: "Post-test loop", cursor_back: 2, is_type: false },
    CKeyword { name: "switch", insert: "switch () {\n    case :\n        break;\n    default:\n        break;\n}", detail: "Multi-way branch", cursor_back: 57, is_type: false },
    CKeyword { name: "case", insert: "case :\n    break;", detail: "Switch case label", cursor_back: 12, is_type: false },
    CKeyword { name: "default", insert: "default:\n    break;", detail: "Default switch branch", cursor_back: 0, is_type: false },
    CKeyword { name: "break", insert: "break;", detail: "Exit innermost loop or switch", cursor_back: 0, is_type: false },
    CKeyword { name: "continue", insert: "continue;", detail: "Skip to next loop iteration", cursor_back: 0, is_type: false },
    CKeyword { name: "return", insert: "return ;", detail: "Return from current function", cursor_back: 1, is_type: false },
    CKeyword { name: "goto", insert: "goto ;", detail: "Jump to local label", cursor_back: 1, is_type: false },
    CKeyword { name: "sizeof", insert: "sizeof()", detail: "Size in bytes of type or expression", cursor_back: 1, is_type: false },
    CKeyword { name: "alignof", insert: "alignof()", detail: "Alignment requirement in bytes (C11/C23)", cursor_back: 1, is_type: false },
    CKeyword { name: "alignas", insert: "alignas()", detail: "Specify alignment (C11/C23)", cursor_back: 1, is_type: false },
    CKeyword { name: "constexpr", insert: "constexpr ", detail: "Compile-time constant object (C23)", cursor_back: 0, is_type: false },
    CKeyword { name: "nullptr", insert: "nullptr", detail: "Type-safe null pointer literal (C23)", cursor_back: 0, is_type: false },
    CKeyword { name: "typeof", insert: "typeof()", detail: "Type of expression (C23/GCC)", cursor_back: 1, is_type: true },
    CKeyword { name: "thread_local", insert: "thread_local ", detail: "Thread-local storage duration", cursor_back: 0, is_type: false },
    CKeyword { name: "_Generic", insert: "_Generic(, default: )", detail: "Type-generic selection (C11)", cursor_back: 12, is_type: false },
];

#[derive(Clone, Copy, Debug)]
pub struct CPreprocessorItem {
    pub name: &'static str,
    pub insert: &'static str,
    pub detail: &'static str,
    pub cursor_back: usize,
}

pub const C_PREPROCESSOR_DIRECTIVES: &[CPreprocessorItem] = &[
    CPreprocessorItem { name: "include", insert: "include <>", detail: "Include system header", cursor_back: 1 },
    CPreprocessorItem { name: "include \"\"", insert: "include \"\"", detail: "Include local project header", cursor_back: 1 },
    CPreprocessorItem { name: "define", insert: "define ", detail: "Define object or function macro", cursor_back: 0 },
    CPreprocessorItem { name: "undef", insert: "undef ", detail: "Undefine a macro", cursor_back: 0 },
    CPreprocessorItem { name: "ifdef", insert: "ifdef \n\n#endif", detail: "Compile if macro is defined", cursor_back: 8 },
    CPreprocessorItem { name: "ifndef", insert: "ifndef \n#define \n\n#endif", detail: "Include guard / if not defined", cursor_back: 17 },
    CPreprocessorItem { name: "if", insert: "if \n\n#endif", detail: "Conditional compilation", cursor_back: 8 },
    CPreprocessorItem { name: "elif", insert: "elif ", detail: "Else-if preprocessor branch", cursor_back: 0 },
    CPreprocessorItem { name: "else", insert: "else", detail: "Else preprocessor branch", cursor_back: 0 },
    CPreprocessorItem { name: "endif", insert: "endif", detail: "Close conditional block", cursor_back: 0 },
    CPreprocessorItem { name: "pragma once", insert: "pragma once", detail: "Ensure header is included once", cursor_back: 0 },
    CPreprocessorItem { name: "pragma", insert: "pragma ", detail: "Compiler-specific directive", cursor_back: 0 },
    CPreprocessorItem { name: "error", insert: "error \"\"", detail: "Emit compile-time error", cursor_back: 1 },
    CPreprocessorItem { name: "warning", insert: "warning \"\"", detail: "Emit compile-time warning", cursor_back: 1 },
];

pub const C_PREDEFINED_MACROS: &[(&str, &str)] = &[
    ("__FILE__", "Current source filename string"),
    ("__LINE__", "Current source line number (int)"),
    ("__func__", "Current enclosing function name (C99)"),
    ("__DATE__", "Compilation date string (Mmm dd yyyy)"),
    ("__TIME__", "Compilation time string (hh:mm:ss)"),
    ("__STDC__", "1 if conforming ISO C compiler"),
    ("__STDC_VERSION__", "ISO C standard version (e.g. 201710L, 202311L)"),
    ("_WIN32", "Defined on Windows targets"),
    ("__linux__", "Defined on Linux targets"),
    ("__GNUC__", "GCC major version number"),
    ("__clang__", "Defined when compiling with Clang"),
];

pub const C_HEADERS: &[(&str, &str)] = &[
    ("stdio.h", "Standard Input/Output (printf, scanf, FILE)"),
    ("stdlib.h", "Memory, conversions, rand, qsort, exit"),
    ("string.h", "Strings & memory (strlen, strcpy, memcpy)"),
    ("math.h", "Math functions (sqrt, pow, sin, cos, fabs)"),
    ("ctype.h", "Character classification (isalpha, isdigit)"),
    ("stdbool.h", "Boolean type & literals (bool, true, false)"),
    ("stdint.h", "Fixed-width integers (int32_t, uint64_t)"),
    ("stddef.h", "size_t, ptrdiff_t, NULL, offsetof"),
    ("limits.h", "Integer limits (INT_MAX, INT_MIN, CHAR_BIT)"),
    ("float.h", "Floating-point limits (DBL_MAX, FLT_EPSILON)"),
    ("time.h", "Date, time & clocks (time, clock, strftime)"),
    ("assert.h", "Runtime & static assertions (assert)"),
    ("errno.h", "Error codes & errno"),
    ("signal.h", "Signal handling (SIGINT, signal, raise)"),
    ("stdarg.h", "Variadic functions (va_list, va_start)"),
    ("inttypes.h", "Format macros for stdint types (PRId64)"),
    ("setjmp.h", "Non-local jumps (setjmp, longjmp)"),
    ("locale.h", "Locale & formatting settings"),
    ("wchar.h", "Wide character & string I/O"),
    ("wctype.h", "Wide character classification"),
    ("fenv.h", "Floating-point environment"),
    ("complex.h", "Complex number arithmetic (C99)"),
    ("stdatomic.h", "Atomic operations (C11)"),
    ("threads.h", "ISO C11 threads & mutexes"),
    ("stdbit.h", "ISO C23 bit manipulation utilities"),
    ("stdckdint.h", "ISO C23 checked integer arithmetic"),
    ("stdalign.h", "Alignment macros (alignas, alignof)"),
    ("unistd.h", "POSIX OS API (read, write, sleep, getcwd)"),
    ("fcntl.h", "POSIX file control options"),
    ("pthread.h", "POSIX threads & mutexes"),
    ("semaphore.h", "POSIX semaphores"),
    ("dlfcn.h", "Dynamic library loading (dlopen, dlsym)"),
    ("termios.h", "POSIX raw terminal control"),
    ("regex.h", "POSIX regular expressions"),
    ("poll.h", "POSIX I/O multiplexing"),
    ("sys/types.h", "POSIX system data types"),
    ("sys/stat.h", "File status & mkdir"),
    ("sys/wait.h", "Process wait utilities"),
    ("sys/mman.h", "Memory mapping (mmap, munmap)"),
    ("sys/socket.h", "BSD/POSIX sockets"),
    ("netinet/in.h", "Internet address family (sockaddr_in)"),
    ("arpa/inet.h", "IP address conversion (htons, inet_pton)"),
    ("netdb.h", "DNS resolution (getaddrinfo)"),
    ("dirent.h", "Directory traversal (opendir, readdir)"),
    ("windows.h", "Windows Win32 API (Sleep, GetTickCount64)"),
    ("winsock2.h", "Windows Sockets 2 API"),
    ("conio.h", "Console I/O on Windows (getch, kbhit)"),
    ("sqlite3.h", "SQLite3 embedded SQL database C API"),
    ("SDL2/SDL.h", "SDL2 cross-platform graphics & input"),
];

pub const C_FORMAT_SPECIFIERS: &[(&str, &str, &str)] = &[
    ("%d", "d", "Signed decimal int"),
    ("%i", "i", "Signed integer (auto base in scanf)"),
    ("%u", "u", "Unsigned decimal int"),
    ("%ld", "ld", "Signed long"),
    ("%lu", "lu", "Unsigned long"),
    ("%lld", "lld", "Signed long long"),
    ("%llu", "llu", "Unsigned long long"),
    ("%zu", "zu", "size_t (unsigned size)"),
    ("%zd", "zd", "ssize_t / signed size"),
    ("%td", "td", "ptrdiff_t (pointer difference)"),
    ("%f", "f", "Floating-point (float/double)"),
    ("%.2f", ".2f", "Floating-point with 2 decimals"),
    ("%.6f", ".6f", "Floating-point with 6 decimals"),
    ("%lf", "lf", "double (required in scanf)"),
    ("%Lf", "Lf", "long double"),
    ("%e", "e", "Scientific notation (1.23e+04)"),
    ("%g", "g", "Shortest of %f or %e"),
    ("%c", "c", "Single character"),
    ("%s", "s", "Null-terminated string"),
    ("%p", "p", "Pointer address (hex)"),
    ("%x", "x", "Unsigned hex (lowercase)"),
    ("%X", "X", "Unsigned hex (uppercase)"),
    ("%08x", "08x", "8-digit zero-padded hex"),
    ("%o", "o", "Unsigned octal"),
    ("%%", "%", "Literal percent sign"),
];

pub const C_ESCAPE_SEQUENCES: &[(&str, &str, &str)] = &[
    ("\\n", "n", "Newline (LF)"),
    ("\\t", "t", "Horizontal tab"),
    ("\\r", "r", "Carriage return (CR)"),
    ("\\\\", "\\", "Literal backslash"),
    ("\\\"", "\"", "Literal double quote"),
    ("\\'", "'", "Literal single quote"),
    ("\\0", "0", "Null terminator byte"),
];

// ============================================================================
// 7. ZERO-DEPENDENCY C LEXER & COMMENT/STRING-AWARE SCANNER
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Ident,
    Number,
    StringLit,
    CharLit,
    Preprocessor,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Comma,
    Dot,
    Arrow,
    Star,
    Amp,
    Colon,
    Assign,
    Slash,
    OtherOp,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

#[inline]
pub fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

#[inline]
pub fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn char_idx_to_byte(src: &str, char_idx: usize) -> usize {
    src.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(src.len())
}

pub fn tokenize_c(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut at_line_start = true;
    let mut out = Vec::with_capacity(src.len() / 5);

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            at_line_start = true;
            i += 1;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                    at_line_start = true;
                }
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if b == b'#' && at_line_start {
            let start = i;
            let start_line = line;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1] == b'\n' {
                    line += 1;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'\\' && i + 2 < len && bytes[i + 1] == b'\r' && bytes[i + 2] == b'\n' {
                    line += 1;
                    i += 3;
                    continue;
                }
                if bytes[i] == b'\n' {
                    break;
                }
                i += 1;
            }
            out.push(Token {
                kind: TokenKind::Preprocessor,
                text: src[start..i].to_string(),
                start,
                end: i,
                line: start_line,
            });
            at_line_start = false;
            continue;
        }

        at_line_start = false;

        if b == b'"' {
            let start = i;
            let start_line = line;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    if bytes[i + 1] == b'\n' {
                        line += 1;
                    }
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    line += 1;
                    break;
                }
                i += 1;
            }
            out.push(Token {
                kind: TokenKind::StringLit,
                text: src[start..i].to_string(),
                start,
                end: i,
                line: start_line,
            });
            continue;
        }

        if b == b'\'' {
            let start = i;
            let start_line = line;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'\'' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    line += 1;
                    break;
                }
                i += 1;
            }
            out.push(Token {
                kind: TokenKind::CharLit,
                text: src[start..i].to_string(),
                start,
                end: i,
                line: start_line,
            });
            continue;
        }

        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont(bytes[i]) {
                i += 1;
            }
            out.push(Token {
                kind: TokenKind::Ident,
                text: src[start..i].to_string(),
                start,
                end: i,
                line,
            });
            continue;
        }

        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push(Token {
                kind: TokenKind::Number,
                text: src[start..i].to_string(),
                start,
                end: i,
                line,
            });
            continue;
        }

        if b == b'-' && i + 1 < len && bytes[i + 1] == b'>' {
            out.push(Token {
                kind: TokenKind::Arrow,
                text: "->".to_string(),
                start: i,
                end: i + 2,
                line,
            });
            i += 2;
            continue;
        }

        let start = i;
        let kind = match b {
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b';' => TokenKind::Semicolon,
            b',' => TokenKind::Comma,
            b'.' => TokenKind::Dot,
            b'*' => TokenKind::Star,
            b'&' => TokenKind::Amp,
            b':' => TokenKind::Colon,
            b'/' => TokenKind::Slash,
            b'=' => {
                if i + 1 < len && bytes[i + 1] == b'=' {
                    i += 1;
                    TokenKind::OtherOp
                } else {
                    TokenKind::Assign
                }
            }
            _ => TokenKind::OtherOp,
        };
        i += 1;
        out.push(Token {
            kind,
            text: src[start..i].to_string(),
            start,
            end: i,
            line,
        });
    }

    out
}

// ============================================================================
// 8. SCOPE-AWARE SYMBOL INDEXER, WORKSPACE HEADER LOADER & TYPE RESOLVER
// ============================================================================

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub ty: String,
    pub pointer_depth: usize,
    pub is_array: bool,
    pub doc: Option<String>,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: String,
    pub is_union: bool,
    pub fields: Vec<FieldDef>,
    pub line: usize,
    pub byte_start: usize,
}

#[derive(Clone, Debug)]
pub struct EnumDef {
    pub name: String,
    pub members: Vec<String>,
    pub line: usize,
    pub byte_start: usize,
}

#[derive(Clone, Debug)]
pub struct ParamDef {
    pub name: String,
    pub ty: String,
    pub pointer_depth: usize,
}

#[derive(Clone, Debug)]
pub struct FuncDef {
    pub name: String,
    pub return_type: String,
    pub params: Vec<ParamDef>,
    pub signature: String,
    pub line: usize,
    pub byte_start: usize,
    pub body_start: Option<usize>,
    pub body_end: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct VarDef {
    pub name: String,
    pub ty: String,
    pub pointer_depth: usize,
    pub is_array: bool,
    pub is_param: bool,
    pub scope_start: usize,
    pub scope_end: usize,
    pub decl_byte: usize,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct MacroDef {
    pub name: String,
    pub params: Option<String>,
    pub body: String,
    pub line: usize,
    pub byte_start: usize,
}

#[derive(Clone, Debug)]
pub struct TypedefDef {
    pub alias: String,
    pub target: String,
    pub pointer_depth: usize,
    pub line: usize,
    pub byte_start: usize,
}

#[derive(Clone, Debug, Default)]
pub struct CIndex {
    pub includes: HashSet<String>,
    pub local_includes: Vec<String>,
    pub structs: HashMap<String, StructDef>,
    pub enums: HashMap<String, EnumDef>,
    pub enum_members: Vec<(String, String)>,
    pub typedefs: HashMap<String, TypedefDef>,
    pub macros: Vec<MacroDef>,
    pub functions: Vec<FuncDef>,
    pub variables: Vec<VarDef>,
}

fn is_c_non_decl_keyword(s: &str) -> bool {
    matches!(
        s,
        "if" | "else" | "for" | "while" | "do" | "switch" | "case" | "default"
            | "return" | "break" | "continue" | "goto" | "sizeof" | "alignof"
    )
}

fn is_c_type_qualifier_or_storage(s: &str) -> bool {
    matches!(
        s,
        "const" | "volatile" | "restrict" | "static" | "extern" | "inline"
            | "register" | "auto" | "signed" | "unsigned" | "short" | "long"
            | "thread_local" | "_Thread_local" | "constexpr"
    )
}

fn is_c_builtin_type(s: &str) -> bool {
    matches!(
        s,
        "void" | "char" | "short" | "int" | "long" | "float" | "double" | "bool" | "_Bool"
            | "size_t" | "ssize_t" | "ptrdiff_t" | "int8_t" | "int16_t" | "int32_t" | "int64_t"
            | "uint8_t" | "uint16_t" | "uint32_t" | "uint64_t" | "intptr_t" | "uintptr_t"
            | "FILE" | "time_t" | "clock_t" | "va_list" | "pthread_t" | "pthread_mutex_t"
            | "wchar_t" | "DWORD" | "WORD" | "HANDLE" | "BOOL" | "SYSTEMTIME" | "RECT" | "POINT"
            | "COORD" | "SDL_Rect" | "SDL_Event" | "SDL_Window" | "SDL_Renderer"
    )
}

fn find_matching_delim(tokens: &[Token], open_idx: usize, open: TokenKind, close: TokenKind) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        if tok.kind == open {
            depth += 1;
        } else if tok.kind == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn parse_struct_fields(tokens: &[Token], lbrace: usize, rbrace: usize) -> Vec<FieldDef> {
    let mut fields = Vec::new();
    let mut i = lbrace + 1;
    while i < rbrace {
        let mut stmt_end = i;
        let mut brace_depth = 0usize;
        while stmt_end < rbrace {
            match tokens[stmt_end].kind {
                TokenKind::LBrace => brace_depth += 1,
                TokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
                TokenKind::Semicolon if brace_depth == 0 => break,
                _ => {}
            }
            stmt_end += 1;
        }
        if stmt_end > i && brace_depth == 0 {
            let slice = &tokens[i..stmt_end];
            let mut base_type_parts = Vec::new();
            let mut k = 0usize;
            while k < slice.len() {
                let t = &slice[k];
                if t.kind == TokenKind::Ident
                    && (is_c_type_qualifier_or_storage(&t.text)
                        || is_c_builtin_type(&t.text)
                        || t.text == "struct"
                        || t.text == "union"
                        || t.text == "enum")
                {
                    base_type_parts.push(t.text.clone());
                    k += 1;
                    if (t.text == "struct" || t.text == "union" || t.text == "enum")
                        && k < slice.len()
                        && slice[k].kind == TokenKind::Ident
                    {
                        base_type_parts.push(slice[k].text.clone());
                        k += 1;
                    }
                } else if base_type_parts.is_empty() && t.kind == TokenKind::Ident {
                    base_type_parts.push(t.text.clone());
                    k += 1;
                } else {
                    break;
                }
            }
            let base_ty = base_type_parts.join(" ");
            if !base_ty.is_empty() && k < slice.len() {
                let mut d = k;
                while d < slice.len() {
                    let mut ptr_depth = 0usize;
                    while d < slice.len() && slice[d].kind == TokenKind::Star {
                        ptr_depth += 1;
                        d += 1;
                    }
                    if d < slice.len() && slice[d].kind == TokenKind::Ident {
                        let fname = slice[d].text.clone();
                        d += 1;
                        let mut is_array = false;
                        while d < slice.len() && slice[d].kind != TokenKind::Comma {
                            if slice[d].kind == TokenKind::LBracket {
                                is_array = true;
                            }
                            d += 1;
                        }
                        fields.push(FieldDef {
                            name: fname,
                            ty: base_ty.clone(),
                            pointer_depth: ptr_depth,
                            is_array,
                            doc: None,
                        });
                    }
                    if d < slice.len() && slice[d].kind == TokenKind::Comma {
                        d += 1;
                    } else {
                        break;
                    }
                }
            }
        }
        i = stmt_end + 1;
    }
    fields
}

fn parse_enum_members(tokens: &[Token], lbrace: usize, rbrace: usize) -> Vec<String> {
    let mut members = Vec::new();
    let mut i = lbrace + 1;
    let mut expect_ident = true;
    while i < rbrace {
        match tokens[i].kind {
            TokenKind::Ident if expect_ident => {
                members.push(tokens[i].text.clone());
                expect_ident = false;
            }
            TokenKind::Comma => expect_ident = true,
            _ => {}
        }
        i += 1;
    }
    members
}

fn parse_param_list(tokens: &[Token], lparen: usize, rparen: usize) -> Vec<ParamDef> {
    let mut params = Vec::new();
    let mut start = lparen + 1;
    let mut paren_d = 0usize;
    let mut idx = lparen + 1;
    while idx <= rparen {
        let is_sep = idx == rparen || (tokens[idx].kind == TokenKind::Comma && paren_d == 0);
        if idx < rparen {
            if tokens[idx].kind == TokenKind::LParen {
                paren_d += 1;
            } else if tokens[idx].kind == TokenKind::RParen {
                paren_d = paren_d.saturating_sub(1);
            }
        }
        if is_sep {
            let seg = &tokens[start..idx];
            if !seg.is_empty() && !(seg.len() == 1 && seg[0].text == "void") {
                let mut name_pos = None;
                let mut ptr_depth = 0usize;
                for (p_i, t) in seg.iter().enumerate() {
                    if t.kind == TokenKind::LBracket {
                        break;
                    }
                    if t.kind == TokenKind::Star {
                        ptr_depth += 1;
                    } else if t.kind == TokenKind::Ident {
                        name_pos = Some(p_i);
                    }
                }
                if let Some(np) = name_pos {
                    let pname = seg[np].text.clone();
                    if !is_c_builtin_type(&pname) && !is_c_type_qualifier_or_storage(&pname) {
                        let ty = seg[..np]
                            .iter()
                            .filter(|t| t.kind == TokenKind::Ident)
                            .map(|t| t.text.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !ty.is_empty() {
                            params.push(ParamDef {
                                name: pname,
                                ty,
                                pointer_depth: ptr_depth,
                            });
                        }
                    }
                }
            }
            start = idx + 1;
        }
        idx += 1;
    }
    params
}

fn index_preprocessor_line(line_text: &str, line_num: usize, byte_start: usize, index: &mut CIndex) {
    let t = line_text.trim_start_matches('#').trim();
    if let Some(rest) = t.strip_prefix("include") {
        let r = rest.trim();
        if let Some(hdr) = r.strip_prefix('<').and_then(|s| s.split('>').next()) {
            index.includes.insert(format!("<{}>", hdr.trim()));
        } else if let Some(hdr) = r.strip_prefix('"').and_then(|s| s.split('"').next()) {
            let clean = hdr.trim().to_string();
            index.includes.insert(format!("\"{clean}\""));
            index.local_includes.push(clean);
        }
        return;
    }
    if let Some(rest) = t.strip_prefix("define") {
        let r = rest.trim();
        let bytes = r.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && is_ident_cont(bytes[i]) {
            i += 1;
        }
        if i == 0 {
            return;
        }
        let name = r[..i].to_string();
        let after = &r[i..];
        let (params, body) = if after.starts_with('(') {
            if let Some(close) = after.find(')') {
                (
                    Some(after[..=close].to_string()),
                    after[close + 1..].trim().to_string(),
                )
            } else {
                (None, after.trim().to_string())
            }
        } else {
            (None, after.trim().to_string())
        };
        index.macros.push(MacroDef {
            name,
            params,
            body,
            line: line_num,
            byte_start,
        });
    }
}

/// Build a full, scope-aware symbol table (`CIndex`) from C source code.
pub fn index_c_source(src: &str) -> CIndex {
    let tokens = tokenize_c(src);
    let mut index = CIndex::default();

    let mut brace_stack: Vec<usize> = Vec::new();
    let mut scope_spans: Vec<(usize, usize)> = vec![(0, src.len()); tokens.len()];
    let mut open_to_close: HashMap<usize, usize> = HashMap::new();
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::LBrace => brace_stack.push(idx),
            TokenKind::RBrace => {
                if let Some(open_idx) = brace_stack.pop() {
                    open_to_close.insert(open_idx, idx);
                    let start_b = tokens[open_idx].start;
                    let end_b = tok.end;
                    for s in scope_spans.iter_mut().take(idx + 1).skip(open_idx) {
                        if end_b - start_b < s.1 - s.0 {
                            *s = (start_b, end_b);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind == TokenKind::Preprocessor {
            index_preprocessor_line(&tok.text, tok.line, tok.start, &mut index);
            i += 1;
            continue;
        }

        if tok.kind == TokenKind::Ident && tok.text == "typedef" {
            let start_line = tok.line;
            let start_b = tok.start;
            if i + 1 < tokens.len()
                && tokens[i + 1].kind == TokenKind::Ident
                && (tokens[i + 1].text == "struct" || tokens[i + 1].text == "union")
            {
                let is_union = tokens[i + 1].text == "union";
                let mut cursor = i + 2;
                let mut tag_name = None;
                if cursor < tokens.len() && tokens[cursor].kind == TokenKind::Ident {
                    tag_name = Some(tokens[cursor].text.clone());
                    cursor += 1;
                }
                if cursor < tokens.len() && tokens[cursor].kind == TokenKind::LBrace {
                    if let Some(rbrace) =
                        find_matching_delim(&tokens, cursor, TokenKind::LBrace, TokenKind::RBrace)
                    {
                        let fields = parse_struct_fields(&tokens, cursor, rbrace);
                        let mut alias_idx = rbrace + 1;
                        let mut ptr_d = 0usize;
                        while alias_idx < tokens.len() && tokens[alias_idx].kind == TokenKind::Star {
                            ptr_d += 1;
                            alias_idx += 1;
                        }
                        if alias_idx < tokens.len() && tokens[alias_idx].kind == TokenKind::Ident {
                            let alias = tokens[alias_idx].text.clone();
                            let canonical = tag_name.clone().unwrap_or_else(|| alias.clone());
                            index.structs.insert(
                                canonical.clone(),
                                StructDef {
                                    name: canonical.clone(),
                                    is_union,
                                    fields: fields.clone(),
                                    line: start_line,
                                    byte_start: start_b,
                                },
                            );
                            index.structs.insert(
                                alias.clone(),
                                StructDef {
                                    name: alias.clone(),
                                    is_union,
                                    fields,
                                    line: start_line,
                                    byte_start: start_b,
                                },
                            );
                            index.typedefs.insert(
                                alias.clone(),
                                TypedefDef {
                                    alias,
                                    target: canonical,
                                    pointer_depth: ptr_d,
                                    line: start_line,
                                    byte_start: start_b,
                                },
                            );
                            i = alias_idx + 1;
                            continue;
                        }
                    }
                }
            } else if i + 1 < tokens.len()
                && tokens[i + 1].kind == TokenKind::Ident
                && tokens[i + 1].text == "enum"
            {
                let mut cursor = i + 2;
                let mut tag_name = None;
                if cursor < tokens.len() && tokens[cursor].kind == TokenKind::Ident {
                    tag_name = Some(tokens[cursor].text.clone());
                    cursor += 1;
                }
                if cursor < tokens.len() && tokens[cursor].kind == TokenKind::LBrace {
                    if let Some(rbrace) =
                        find_matching_delim(&tokens, cursor, TokenKind::LBrace, TokenKind::RBrace)
                    {
                        let members = parse_enum_members(&tokens, cursor, rbrace);
                        let alias = if rbrace + 1 < tokens.len()
                            && tokens[rbrace + 1].kind == TokenKind::Ident
                        {
                            Some(tokens[rbrace + 1].text.clone())
                        } else {
                            None
                        };
                        let ename = alias.or(tag_name).unwrap_or_else(|| "enum".to_string());
                        for m in &members {
                            index.enum_members.push((m.clone(), ename.clone()));
                        }
                        index.enums.insert(
                            ename.clone(),
                            EnumDef {
                                name: ename,
                                members,
                                line: start_line,
                                byte_start: start_b,
                            },
                        );
                        i = rbrace + 1;
                        continue;
                    }
                }
            } else {
                let mut semi = i + 1;
                while semi < tokens.len() && tokens[semi].kind != TokenKind::Semicolon {
                    semi += 1;
                }
                if semi > i + 2 && semi < tokens.len() && tokens[semi - 1].kind == TokenKind::Ident {
                    let alias = tokens[semi - 1].text.clone();
                    let mut ptr_d = 0usize;
                    let mut target_parts = Vec::new();
                    for t in &tokens[i + 1..semi - 1] {
                        if t.kind == TokenKind::Star {
                            ptr_d += 1;
                        } else if t.kind == TokenKind::Ident && t.text != "struct" && t.text != "union" {
                            target_parts.push(t.text.clone());
                        }
                    }
                    let target = target_parts.join(" ");
                    if !target.is_empty() {
                        index.typedefs.insert(
                            alias.clone(),
                            TypedefDef {
                                alias,
                                target,
                                pointer_depth: ptr_d,
                                line: start_line,
                                byte_start: start_b,
                            },
                        );
                    }
                }
                i = semi + 1;
                continue;
            }
        }

        if tok.kind == TokenKind::Ident && (tok.text == "struct" || tok.text == "union") {
            let is_union = tok.text == "union";
            if i + 2 < tokens.len()
                && tokens[i + 1].kind == TokenKind::Ident
                && tokens[i + 2].kind == TokenKind::LBrace
            {
                let name = tokens[i + 1].text.clone();
                if let Some(rbrace) =
                    find_matching_delim(&tokens, i + 2, TokenKind::LBrace, TokenKind::RBrace)
                {
                    let fields = parse_struct_fields(&tokens, i + 2, rbrace);
                    index.structs.insert(
                        name.clone(),
                        StructDef {
                            name,
                            is_union,
                            fields,
                            line: tok.line,
                            byte_start: tok.start,
                        },
                    );
                    i = rbrace + 1;
                    continue;
                }
            }
        }

        if tok.kind == TokenKind::Ident && tok.text == "enum" {
            let mut cursor = i + 1;
            let mut ename = "enum".to_string();
            if cursor < tokens.len() && tokens[cursor].kind == TokenKind::Ident {
                ename = tokens[cursor].text.clone();
                cursor += 1;
            }
            if cursor < tokens.len() && tokens[cursor].kind == TokenKind::LBrace {
                if let Some(rbrace) =
                    find_matching_delim(&tokens, cursor, TokenKind::LBrace, TokenKind::RBrace)
                {
                    let members = parse_enum_members(&tokens, cursor, rbrace);
                    for m in &members {
                        index.enum_members.push((m.clone(), ename.clone()));
                    }
                    index.enums.insert(
                        ename.clone(),
                        EnumDef {
                            name: ename,
                            members,
                            line: tok.line,
                            byte_start: tok.start,
                        },
                    );
                    i = rbrace + 1;
                    continue;
                }
            }
        }

        if scope_spans[i] == (0, src.len())
            && tok.kind == TokenKind::Ident
            && !is_c_non_decl_keyword(&tok.text)
            && i + 1 < tokens.len()
            && tokens[i + 1].kind == TokenKind::LParen
        {
            if let Some(rparen) =
                find_matching_delim(&tokens, i + 1, TokenKind::LParen, TokenKind::RParen)
            {
                let next_kind = tokens.get(rparen + 1).map(|t| t.kind);
                if matches!(next_kind, Some(TokenKind::LBrace) | Some(TokenKind::Semicolon)) {
                    let mut rt_start = i;
                    while rt_start > 0 {
                        let prev = &tokens[rt_start - 1];
                        if matches!(prev.kind, TokenKind::Ident | TokenKind::Star)
                            && prev.line + 1 >= tok.line
                            && !is_c_non_decl_keyword(&prev.text)
                        {
                            rt_start -= 1;
                        } else {
                            break;
                        }
                    }
                    if rt_start < i {
                        let ret_ty = tokens[rt_start..i]
                            .iter()
                            .map(|t| t.text.as_str())
                            .collect::<Vec<_>>()
                            .join(" ")
                            .replace(" *", "*");
                        let params = parse_param_list(&tokens, i + 1, rparen);
                        let raw_sig = src[tokens[rt_start].start..tokens[rparen].end]
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let (body_start, body_end) = if next_kind == Some(TokenKind::LBrace) {
                            let lb = rparen + 1;
                            let rb = open_to_close.get(&lb).copied();
                            (Some(tokens[lb].start), rb.map(|r| tokens[r].end))
                        } else {
                            (None, None)
                        };

                        if let (Some(bs), Some(be)) = (body_start, body_end) {
                            for p in &params {
                                index.variables.push(VarDef {
                                    name: p.name.clone(),
                                    ty: p.ty.clone(),
                                    pointer_depth: p.pointer_depth,
                                    is_array: false,
                                    is_param: true,
                                    scope_start: bs,
                                    scope_end: be,
                                    decl_byte: tokens[i].start,
                                    line: tok.line,
                                });
                            }
                        }

                        index.functions.push(FuncDef {
                            name: tok.text.clone(),
                            return_type: ret_ty,
                            params,
                            signature: raw_sig,
                            line: tok.line,
                            byte_start: tok.start,
                            body_start,
                            body_end,
                        });
                    }
                }
            }
        }

        i += 1;
    }

    // Pass 2: Local & global variable declarations
    let mut k = 0usize;
    while k < tokens.len() {
        let tok = &tokens[k];
        let starts_type = tok.kind == TokenKind::Ident
            && (is_c_builtin_type(&tok.text)
                || is_c_type_qualifier_or_storage(&tok.text)
                || tok.text == "struct"
                || tok.text == "union"
                || tok.text == "enum"
                || index.structs.contains_key(&tok.text)
                || index.enums.contains_key(&tok.text)
                || index.typedefs.contains_key(&tok.text));

        let prev_ok = k == 0
            || tokens[k - 1].line < tok.line
            || matches!(
                tokens[k - 1].kind,
                TokenKind::Semicolon
                    | TokenKind::LBrace
                    | TokenKind::RBrace
                    | TokenKind::LParen
                    | TokenKind::Preprocessor
            );

        if starts_type && prev_ok && tok.text != "typedef" {
            let mut cursor = k;
            let mut base_parts = Vec::new();
            while cursor < tokens.len() {
                let t = &tokens[cursor];
                if t.kind == TokenKind::Ident
                    && (is_c_type_qualifier_or_storage(&t.text)
                        || is_c_builtin_type(&t.text)
                        || t.text == "struct"
                        || t.text == "union"
                        || t.text == "enum")
                {
                    if !is_c_type_qualifier_or_storage(&t.text)
                        && t.text != "struct"
                        && t.text != "union"
                        && t.text != "enum"
                    {
                        base_parts.push(t.text.clone());
                    }
                    let is_tag_kw = t.text == "struct" || t.text == "union" || t.text == "enum";
                    cursor += 1;
                    if is_tag_kw && cursor < tokens.len() && tokens[cursor].kind == TokenKind::Ident {
                        base_parts.push(tokens[cursor].text.clone());
                        cursor += 1;
                    }
                } else if base_parts.is_empty()
                    && t.kind == TokenKind::Ident
                    && (index.structs.contains_key(&t.text)
                        || index.enums.contains_key(&t.text)
                        || index.typedefs.contains_key(&t.text))
                {
                    base_parts.push(t.text.clone());
                    cursor += 1;
                } else {
                    break;
                }
            }

            let base_ty = if base_parts.is_empty() {
                "int".to_string()
            } else {
                base_parts.join(" ")
            };

            let mut paren_depth = 0usize;
            while cursor < tokens.len() && tokens[cursor].kind != TokenKind::Semicolon {
                let mut ptr_d = 0usize;
                while cursor < tokens.len() && tokens[cursor].kind == TokenKind::Star {
                    ptr_d += 1;
                    cursor += 1;
                }
                if cursor < tokens.len() && tokens[cursor].kind == TokenKind::Ident {
                    let vname = tokens[cursor].text.clone();
                    let vstart = tokens[cursor].start;
                    let vline = tokens[cursor].line;
                    let (sc_start, sc_end) = scope_spans[cursor];
                    let next_is_lparen = tokens
                        .get(cursor + 1)
                        .map(|t| t.kind == TokenKind::LParen)
                        .unwrap_or(false);
                    if next_is_lparen {
                        break;
                    }
                    if !is_c_non_decl_keyword(&vname) {
                        let is_arr = tokens
                            .get(cursor + 1)
                            .map(|t| t.kind == TokenKind::LBracket)
                            .unwrap_or(false);
                        index.variables.push(VarDef {
                            name: vname,
                            ty: base_ty.clone(),
                            pointer_depth: ptr_d,
                            is_array: is_arr,
                            is_param: false,
                            scope_start: sc_start,
                            scope_end: sc_end,
                            decl_byte: vstart,
                            line: vline,
                        });
                    }
                    cursor += 1;
                }
                let mut brace_d = 0usize;
                while cursor < tokens.len() {
                    match tokens[cursor].kind {
                        TokenKind::LParen => paren_depth += 1,
                        TokenKind::RParen => {
                            if paren_depth == 0 {
                                break;
                            }
                            paren_depth -= 1;
                        }
                        TokenKind::LBrace => brace_d += 1,
                        TokenKind::RBrace => brace_d = brace_d.saturating_sub(1),
                        TokenKind::Comma if paren_depth == 0 && brace_d == 0 => {
                            cursor += 1;
                            break;
                        }
                        TokenKind::Semicolon if paren_depth == 0 && brace_d == 0 => break,
                        _ => {}
                    }
                    cursor += 1;
                }
                if cursor < tokens.len() && tokens[cursor].kind == TokenKind::RParen {
                    break;
                }
            }
            k = cursor;
        }
        k += 1;
    }

    index
}

/// Recursively indexes the active C file AND any local `#include "header.h"` files
/// found relative to `current_dir` (up to depth 3) so multi-file C projects get full
/// struct, typedef, macro, and function autocomplete offline.
pub fn index_c_with_workspace(src: &str, current_dir: Option<&Path>) -> CIndex {
    let mut main_idx = index_c_source(src);
    let Some(dir) = current_dir else {
        return main_idx;
    };
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: Vec<(String, usize)> = main_idx
        .local_includes
        .iter()
        .map(|h| (h.clone(), 0))
        .collect();

    while let Some((hdr_rel, depth)) = queue.pop() {
        if depth >= 3 || !visited.insert(hdr_rel.clone()) {
            continue;
        }
        let full_path = dir.join(&hdr_rel);
        if let Ok(content) = std::fs::read_to_string(&full_path) {
            let sub = index_c_source(&content);
            for (k, v) in sub.structs {
                main_idx.structs.entry(k).or_insert(v);
            }
            for (k, v) in sub.enums {
                main_idx.enums.entry(k).or_insert(v);
            }
            for (k, v) in sub.typedefs {
                main_idx.typedefs.entry(k).or_insert(v);
            }
            main_idx.enum_members.extend(sub.enum_members);
            main_idx.macros.extend(sub.macros);
            main_idx.functions.extend(sub.functions);
            for inc in sub.local_includes {
                queue.push((inc, depth + 1));
            }
        }
    }
    main_idx
}

impl CIndex {
    pub fn resolve_typedef(&self, ty: &str, initial_ptr_depth: usize) -> (String, usize) {
        let mut cur = ty
            .trim()
            .trim_start_matches("struct ")
            .trim_start_matches("union ")
            .trim_start_matches("const ")
            .trim()
            .to_string();
        let mut ptrs = initial_ptr_depth;
        for _ in 0..8 {
            if let Some(td) = self.typedefs.get(&cur) {
                ptrs += td.pointer_depth;
                if td.target == cur {
                    break;
                }
                cur = td.target.clone();
            } else {
                break;
            }
        }
        (cur, ptrs)
    }

    pub fn find_visible_var(&self, name: &str, cursor_byte: usize) -> Option<&VarDef> {
        self.variables
            .iter()
            .filter(|v| {
                v.name == name
                    && v.decl_byte <= cursor_byte
                    && cursor_byte >= v.scope_start
                    && cursor_byte <= v.scope_end
            })
            .min_by_key(|v| v.scope_end.saturating_sub(v.scope_start))
    }

    /// Resolve a struct's fields from either user-defined structs OR `BUILTIN_STRUCTS`
    /// (`struct tm`, `struct stat`, `sockaddr_in`, `SYSTEMTIME`, `SDL_Rect`, etc.).
    pub fn lookup_struct_fields(&self, struct_name: &str) -> Option<Vec<FieldDef>> {
        let clean = struct_name
            .trim()
            .trim_start_matches("struct ")
            .trim_start_matches("union ")
            .trim();
        if let Some(s) = self.structs.get(clean) {
            return Some(s.fields.clone());
        }
        if let Some(b) = BUILTIN_STRUCTS.iter().find(|bs| bs.name == clean) {
            return Some(
                b.fields
                    .iter()
                    .map(|f| FieldDef {
                        name: f.name.to_string(),
                        ty: f.ty.to_string(),
                        pointer_depth: f.pointer_depth,
                        is_array: false,
                        doc: Some(f.doc.to_string()),
                    })
                    .collect(),
            );
        }
        None
    }

    /// Resolve chained expressions like `head->next->val`, `arr[i].node->x`, `get_node()->next`,
    /// `(*p).x`, or `tm_ptr->tm_year` to `(struct_name, fields)`.
    pub fn resolve_member_fields(
        &self,
        base_expr: &str,
        is_arrow: bool,
        cursor_byte: usize,
    ) -> Option<(String, Vec<FieldDef>)> {
        let cleaned = base_expr
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim_start_matches('*')
            .trim_start_matches('&')
            .trim();
        if cleaned.is_empty() {
            return None;
        }

        let mut segments: Vec<(String, bool)> = Vec::new();
        let mut cur = String::new();
        let mut chars = cleaned.chars().peekable();
        let mut bracket_d = 0usize;
        let mut paren_d = 0usize;
        while let Some(c) = chars.next() {
            match c {
                '[' => { bracket_d += 1; continue; }
                ']' => { bracket_d = bracket_d.saturating_sub(1); continue; }
                '(' => { paren_d += 1; continue; }
                ')' => { paren_d = paren_d.saturating_sub(1); continue; }
                _ if bracket_d > 0 || paren_d > 0 => continue,
                '.' => {
                    let s = cur.trim().to_string();
                    if !s.is_empty() { segments.push((s, false)); }
                    cur.clear();
                }
                '-' if chars.peek() == Some(&'>') => {
                    chars.next();
                    let s = cur.trim().to_string();
                    if !s.is_empty() { segments.push((s, true)); }
                    cur.clear();
                }
                _ if c.is_ascii_alphanumeric() || c == '_' => cur.push(c),
                _ => {}
            }
        }
        let tail = cur.trim().to_string();
        if !tail.is_empty() {
            segments.push((tail, is_arrow));
        }
        if segments.is_empty() {
            return None;
        }

        let first = &segments[0].0;
        let (mut cur_ty, _) = if let Some(var) = self.find_visible_var(first, cursor_byte) {
            self.resolve_typedef(&var.ty, var.pointer_depth)
        } else if let Some(func) = self.functions.iter().find(|f| f.name == *first) {
            let ret_clean = func.return_type.trim_end_matches('*').trim();
            self.resolve_typedef(ret_clean, func.return_type.matches('*').count())
        } else {
            return None;
        };

        for seg in segments.iter().skip(1) {
            let fields = self.lookup_struct_fields(&cur_ty)?;
            let field = fields.iter().find(|f| f.name == seg.0)?;
            let (resolved_ty, _) = self.resolve_typedef(&field.ty, field.pointer_depth);
            cur_ty = resolved_ty;
        }

        let fields = self.lookup_struct_fields(&cur_ty)?;
        Some((cur_ty, fields))
    }

    pub fn enclosing_function(&self, cursor_byte: usize) -> Option<&FuncDef> {
        self.functions.iter().find(|f| {
            matches!((f.body_start, f.body_end), (Some(s), Some(e)) if cursor_byte >= s && cursor_byte <= e)
        })
    }
}

// ============================================================================
// 9. CURSOR CONTEXT CLASSIFIER
// ============================================================================

fn is_format_function(name: &str) -> bool {
    matches!(
        name,
        "printf" | "fprintf" | "sprintf" | "snprintf" | "scanf" | "fscanf" | "sscanf"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LexState {
    Code,
    LineComment,
    BlockComment,
    StringLit(usize),
    CharLit,
}

fn scan_lexical_state_to_cursor(src: &str, cursor_byte: usize) -> (LexState, usize) {
    let bytes = src.as_bytes();
    let limit = cursor_byte.min(bytes.len());
    let mut i = 0usize;
    let mut state = LexState::Code;
    let mut brace_depth = 0usize;

    while i < limit {
        match state {
            LexState::Code => {
                if bytes[i] == b'/' && i + 1 < limit && bytes[i + 1] == b'/' {
                    state = LexState::LineComment;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'/' && i + 1 < limit && bytes[i + 1] == b'*' {
                    state = LexState::BlockComment;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    state = LexState::StringLit(i);
                    i += 1;
                    continue;
                }
                if bytes[i] == b'\'' {
                    state = LexState::CharLit;
                    i += 1;
                    continue;
                }
                if bytes[i] == b'{' {
                    brace_depth += 1;
                } else if bytes[i] == b'}' {
                    brace_depth = brace_depth.saturating_sub(1);
                }
                i += 1;
            }
            LexState::LineComment => {
                if bytes[i] == b'\n' { state = LexState::Code; }
                i += 1;
            }
            LexState::BlockComment => {
                if bytes[i] == b'*' && i + 1 < limit && bytes[i + 1] == b'/' {
                    state = LexState::Code;
                    i += 2;
                    continue;
                }
                i += 1;
            }
            LexState::StringLit(_) => {
                if bytes[i] == b'\\' && i + 1 < limit { i += 2; continue; }
                if bytes[i] == b'"' { state = LexState::Code; }
                i += 1;
            }
            LexState::CharLit => {
                if bytes[i] == b'\\' && i + 1 < limit { i += 2; continue; }
                if bytes[i] == b'\'' { state = LexState::Code; }
                i += 1;
            }
        }
    }
    (state, brace_depth)
}

fn find_enclosing_call(src: &str, cursor_byte: usize) -> Option<(String, usize)> {
    let bytes = src.as_bytes();
    let mut i = cursor_byte.min(bytes.len());
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut commas = 0usize;
    let mut in_str = false;
    let mut in_chr = false;

    while i > 0 {
        i -= 1;
        let b = bytes[i];
        if b == b'"' && !in_chr && (i == 0 || bytes[i - 1] != b'\\') {
            in_str = !in_str;
            continue;
        }
        if b == b'\'' && !in_str && (i == 0 || bytes[i - 1] != b'\\') {
            in_chr = !in_chr;
            continue;
        }
        if in_str || in_chr {
            continue;
        }
        match b {
            b')' => paren_depth += 1,
            b']' => bracket_depth += 1,
            b'[' => bracket_depth = bracket_depth.saturating_sub(1),
            b',' if paren_depth == 0 && bracket_depth == 0 => commas += 1,
            b';' | b'{' | b'}' if paren_depth == 0 => return None,
            b'(' => {
                if paren_depth == 0 {
                    let mut end = i;
                    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
                        end -= 1;
                    }
                    let mut start = end;
                    while start > 0 && is_ident_cont(bytes[start - 1]) {
                        start -= 1;
                    }
                    if start < end {
                        let name = &src[start..end];
                        if !is_c_non_decl_keyword(name) {
                            return Some((name.to_string(), commas));
                        }
                    }
                    return None;
                } else {
                    paren_depth -= 1;
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_expr_tail(s: &str) -> String {
    let trimmed = s.trim_end();
    let bytes = trimmed.as_bytes();
    let mut i = bytes.len();
    let mut bracket_d = 0usize;
    let mut paren_d = 0usize;
    while i > 0 {
        let b = bytes[i - 1];
        match b {
            b']' => { bracket_d += 1; i -= 1; }
            b'[' => {
                if bracket_d == 0 { break; }
                bracket_d -= 1;
                i -= 1;
            }
            b')' => { paren_d += 1; i -= 1; }
            b'(' => {
                if paren_d == 0 { break; }
                paren_d -= 1;
                i -= 1;
            }
            _ if bracket_d > 0 || paren_d > 0 => { i -= 1; }
            b'.' | b'>' | b'-' => {
                if b == b'-' && (i >= bytes.len() || bytes[i] != b'>') {
                    break;
                }
                i -= 1;
            }
            _ if is_ident_cont(b) => { i -= 1; }
            _ => break,
        }
    }
    trimmed[i..].trim().to_string()
}

pub fn classify_cursor_context(src: &str, cursor_char: usize) -> CursorContext {
    let cursor_byte = char_idx_to_byte(src, cursor_char);
    let (lex_state, brace_depth) = scan_lexical_state_to_cursor(src, cursor_byte);
    let in_function = brace_depth > 0;

    match lex_state {
        LexState::LineComment | LexState::BlockComment => return CursorContext::InsideComment,
        LexState::CharLit => return CursorContext::InsideCharLiteral,
        LexState::StringLit(open_quote) => {
            let inside = &src[open_quote + 1..cursor_byte];
            let line_start = src[..open_quote].rfind('\n').map(|p| p + 1).unwrap_or(0);
            let line_prefix = src[line_start..open_quote].trim();
            if line_prefix.starts_with('#') && line_prefix.contains("include") {
                return CursorContext::IncludeHeader {
                    is_system: false,
                    prefix: inside.to_string(),
                };
            }
            let in_fmt = find_enclosing_call(src, open_quote)
                .map(|(f, _)| is_format_function(&f))
                .unwrap_or(false);
            let after_backslash = inside.ends_with('\\');
            let (after_percent, fmt_prefix) = if in_fmt {
                if let Some(pidx) = inside.rfind('%') {
                    let tail = &inside[pidx + 1..];
                    if tail.len() <= 4
                        && tail.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                    {
                        (true, tail.to_string())
                    } else {
                        (false, String::new())
                    }
                } else {
                    (false, String::new())
                }
            } else {
                (false, String::new())
            };
            return CursorContext::InsideString {
                in_format_fn: in_fmt,
                after_percent,
                after_backslash,
                prefix: fmt_prefix,
            };
        }
        LexState::Code => {}
    }

    let line_start = src[..cursor_byte].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let line_end = src[cursor_byte..]
        .find('\n')
        .map(|p| cursor_byte + p)
        .unwrap_or(src.len());
    let before_cursor = &src[line_start..cursor_byte];
    let after_cursor = &src[cursor_byte..line_end];
    let line_tail_empty = after_cursor.trim().is_empty()
        || after_cursor.trim() == ";"
        || after_cursor.trim() == ")";

    let trimmed_before = before_cursor.trim_start();
    if trimmed_before.starts_with('#') {
        if let Some(after_inc) = trimmed_before
            .trim_start_matches('#')
            .trim_start()
            .strip_prefix("include")
        {
            let rest = after_inc.trim_start();
            if let Some(hdr) = rest.strip_prefix('<') {
                if !hdr.contains('>') {
                    return CursorContext::IncludeHeader {
                        is_system: true,
                        prefix: hdr.to_string(),
                    };
                }
            }
        }
        let after_hash = trimmed_before.trim_start_matches('#').trim_start();
        if !after_hash.contains(' ') && !after_hash.contains('\t') {
            return CursorContext::PreprocessorDirective {
                prefix: after_hash.to_string(),
            };
        }
    }

    let bytes = before_cursor.as_bytes();
    let mut pref_start = bytes.len();
    while pref_start > 0 && is_ident_cont(bytes[pref_start - 1]) {
        pref_start -= 1;
    }
    let prefix = before_cursor[pref_start..].to_string();
    let before_pref = before_cursor[..pref_start].trim_end();

    if let Some(base) = before_pref.strip_suffix("->") {
        let base_expr = extract_expr_tail(base);
        if !base_expr.is_empty() {
            return CursorContext::MemberAccess {
                base_expr,
                is_arrow: true,
                prefix,
            };
        }
    } else if let Some(base) = before_pref.strip_suffix('.') {
        let prev_char = base.chars().last();
        if !prev_char.map(|c| c.is_ascii_digit()).unwrap_or(false) {
            let base_expr = extract_expr_tail(base);
            if !base_expr.is_empty() {
                return CursorContext::MemberAccess {
                    base_expr,
                    is_arrow: false,
                    prefix,
                };
            }
        }
    }

    let last_word = before_pref
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next_back()
        .unwrap_or("");
    if matches!(last_word, "struct" | "union" | "enum")
        && before_cursor[..pref_start].ends_with(|c: char| c.is_ascii_whitespace())
    {
        let tag_kind = match last_word {
            "struct" => TagKind::Struct,
            "union" => TagKind::Union,
            _ => TagKind::Enum,
        };
        return CursorContext::TagPosition {
            tag_kind,
            prefix,
            in_function,
        };
    }

    if let Some((fn_name, arg_index)) = find_enclosing_call(src, cursor_byte) {
        return CursorContext::CallArgument {
            fn_name,
            arg_index,
            prefix,
            in_function,
        };
    }

    CursorContext::Normal {
        prefix,
        in_function,
        line_tail_empty,
        after_return: last_word == "return",
    }
}

// ============================================================================
// 10. VS CODE FUZZY MATCHER, COMPLETION ENGINE, GHOST TEXT & NAVIGATION
// ============================================================================

pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(10);
    }
    if candidate.eq_ignore_ascii_case(query) {
        return None;
    }
    let q_low = query.to_ascii_lowercase();
    let c_low = candidate.to_ascii_lowercase();

    if c_low.starts_with(&q_low) {
        let mut score = 500 - (candidate.len().saturating_sub(query.len()) as i32).min(60);
        if candidate.starts_with(query) {
            score += 40;
        }
        return Some(score);
    }

    if q_low.len() >= 2 {
        if let Some(pos) = c_low.find(&q_low) {
            let boundary_bonus = if pos > 0 && matches!(candidate.as_bytes()[pos - 1], b'_' | b'-') {
                60
            } else {
                0
            };
            return Some(320 + boundary_bonus - (pos as i32 * 4));
        }
    }

    let q_bytes = q_low.as_bytes();
    let c_bytes = c_low.as_bytes();
    let c_orig = candidate.as_bytes();
    let mut qi = 0usize;
    let mut score = 140i32;
    let mut prev_match: Option<usize> = None;

    for (ci, &cb) in c_bytes.iter().enumerate() {
        if qi < q_bytes.len() && cb == q_bytes[qi] {
            if ci == 0 {
                score += 45;
            } else if prev_match == Some(ci - 1) {
                score += 25;
            } else if c_orig[ci - 1] == b'_' || c_orig[ci].is_ascii_uppercase() {
                score += 35;
            } else {
                score -= 4;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }
    if qi == q_bytes.len() {
        Some(score - (candidate.len() as i32).min(40))
    } else {
        None
    }
}

pub fn indent_snippet_for_line(snippet: &str, base_indent: &str) -> String {
    indent_snippet_with_cursor(snippet, 0, base_indent).0
}

pub fn indent_snippet_with_cursor(
    snippet: &str,
    cursor_back: usize,
    base_indent: &str,
) -> (String, usize) {
    if !snippet.contains('\n') || base_indent.is_empty() {
        return (snippet.to_string(), cursor_back);
    }
    let total_chars = snippet.chars().count();
    let split_char = total_chars.saturating_sub(cursor_back);
    let split_byte = char_idx_to_byte(snippet, split_char);
    let nl_rep = format!("\n{base_indent}");
    let before = snippet[..split_byte].replace('\n', &nl_rep);
    let after = snippet[split_byte..].replace('\n', &nl_rep);
    let new_back = after.chars().count();
    (format!("{before}{after}"), new_back)
}

pub struct CompletionEngine {
    pub config: CompletionConfig,
}

impl Default for CompletionEngine {
    fn default() -> Self {
        Self::new(CompletionConfig::default())
    }
}


/// Ranks C keywords from basic control flow & types down to advanced C11/C23 keywords.
fn c_keyword_tier_bonus(name: &str) -> (u8, i32) {
    match name {
        // Tier 1: Basic control flow (typing 'f' -> `for` first, 'i' -> `if`, 'w' -> `while`, etc.)
        "for" | "if" | "else" | "while" | "do" | "switch" | "return" | "break" | "continue"
        | "case" | "default" => (1, 430),
        // Tier 1b: Basic everyday types & qualifiers
        "int" | "float" | "double" | "char" | "void" | "long" | "short" | "unsigned" | "const"
        | "struct" | "enum" | "typedef" | "sizeof" | "static" => (1, 390),
        // Tier 2: Intermediate C keywords
        "signed" | "union" | "extern" | "inline" | "volatile" | "goto" | "auto" | "register"
        | "restrict" => (2, 165),
        // Tier 3: Advanced C11/C23 keywords
        _ => (3, 70),
    }
}

/// Ranks C standard library symbols from basic (Tier 1) to intermediate (Tier 2) to advanced (Tier 3).
fn c_std_tier_bonus(name: &str, included: bool) -> (u8, i32) {
    match name {
        // Tier 1: Core beginner & everyday C standard library functions/constants
        "printf" | "scanf" | "puts" | "putchar" | "getchar" | "fgets" | "fputs" | "fopen"
        | "fclose" | "fprintf" | "fscanf" | "strlen" | "strcpy" | "strncpy" | "strcmp"
        | "strncmp" | "strcat" | "strncat" | "strchr" | "strstr" | "malloc" | "calloc"
        | "realloc" | "free" | "abs" | "fabs" | "sqrt" | "pow" | "sin" | "cos" | "tan"
        | "floor" | "ceil" | "round" | "rand" | "srand" | "time" | "atoi" | "atof" | "atol"
        | "exit" | "memset" | "memcpy" | "memmove" | "memcmp" | "qsort" | "isalpha"
        | "isdigit" | "isalnum" | "isspace" | "isupper" | "islower" | "toupper" | "tolower"
        | "NULL" | "EOF" | "true" | "false" | "FILE" | "size_t" => {
            (1, if included { 285 } else { 220 })
        }
        // Tier 2: Intermediate C standard library
        "sprintf" | "snprintf" | "sscanf" | "fread" | "fwrite" | "fseek" | "ftell" | "rewind"
        | "fgetc" | "fputc" | "feof" | "ferror" | "perror" | "strtok" | "strtol" | "strtod"
        | "bsearch" | "assert" | "clock" | "difftime" | "log" | "log10" | "exp" | "fmod"
        | "fmax" | "fmin" | "fflush" | "remove" | "rename" | "system" | "getenv" | "abort"
        | "atexit" | "INT_MAX" | "INT_MIN" | "UINT_MAX" | "LONG_MAX" | "DBL_MAX" | "FLT_MAX"
        | "CHAR_BIT" | "bool" | "int8_t" | "int16_t" | "int32_t" | "int64_t" | "uint8_t"
        | "uint16_t" | "uint32_t" | "uint64_t" => (2, if included { 170 } else { 110 }),
        // Tier 3: Advanced / POSIX / low-level / niche APIs
        _ => (3, if included { 65 } else { 20 }),
    }
}


/// Ranks C snippets from basic everyday constructs to intermediate & advanced idioms.
fn c_snippet_tier_bonus(trigger: &str) -> (u8, i32) {
    match trigger {
        "fori" | "forj" | "forr" | "ifelse" | "dowhile" | "pf" | "sf" | "swap" | "fn"
        | "main" | "maina" => (1, 345),
        "malloc_arr" | "fopen_r" | "node" | "qcmp" => (2, 235),
        _ => (3, 125),
    }
}


fn c_fmt_spec_for_var(var: &VarDef) -> &'static str {
    let ty = var.ty.trim();
    if ty.contains("char") {
        if var.pointer_depth > 0 || var.is_array {
            "%s"
        } else {
            "%c"
        }
    } else if ty.contains("double") {
        "%lf"
    } else if ty.contains("float") {
        "%f"
    } else if ty.contains("size_t") {
        "%zu"
    } else if ty.contains("long long") {
        "%lld"
    } else if ty.contains("long") {
        "%ld"
    } else if ty.contains("unsigned") {
        "%u"
    } else {
        "%d"
    }
}

fn infer_smart_for_loop(in_scope_vars: &[&VarDef]) -> String {
    let loop_var = ["i", "j", "k", "m"]
        .iter()
        .copied()
        .find(|cand| !in_scope_vars.iter().any(|v| v.name == *cand))
        .unwrap_or("i");

    let bound = ["n", "len", "size", "count", "length", "N", "num", "rows"]
        .iter()
        .copied()
        .find(|cand| in_scope_vars.iter().any(|v| v.name == *cand))
        .map(|s| s.to_string())
        .or_else(|| {
            in_scope_vars
                .iter()
                .rev()
                .find(|v| v.is_array)
                .map(|arr| format!("sizeof({}) / sizeof({}[0])", arr.name, arr.name))
        })
        .unwrap_or_else(|| "n".to_string());

    format!("for (int {loop_var} = 0; {loop_var} < {bound}; {loop_var}++) {{\n    \n}}")
}

fn infer_smart_return(enclosing_fn: Option<&FuncDef>, in_scope_vars: &[&VarDef]) -> (String, usize) {
    if let Some(f) = enclosing_fn {
        let rt = f.return_type.trim();
        if rt == "void" {
            return ("return;".to_string(), 0);
        }
        if f.name == "main" {
            return ("return 0;".to_string(), 0);
        }
        if let Some(v) = in_scope_vars
            .iter()
            .rev()
            .find(|v| !v.is_array && v.ty.trim() == rt)
        {
            return (format!("return {};", v.name), 0);
        }
    }
    ("return ;".to_string(), 1)
}

impl CompletionEngine {
    pub fn new(config: CompletionConfig) -> Self {
        Self { config }
    }

    pub fn complete(&self, src: &str, cursor_char: usize) -> Vec<CompletionCandidate> {
        self.complete_with_dir(src, cursor_char, None)
    }

    pub fn complete_with_dir(
        &self,
        src: &str,
        cursor_char: usize,
        current_dir: Option<&Path>,
    ) -> Vec<CompletionCandidate> {
        let ctx = classify_cursor_context(src, cursor_char);
        let cursor_byte = char_idx_to_byte(src, cursor_char);
        let index = index_c_with_workspace(src, current_dir);
        let mut results: Vec<CompletionCandidate> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        let line_start = src[..cursor_byte].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let base_indent: String = src[line_start..cursor_byte]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();

        match ctx {
            CursorContext::InsideComment | CursorContext::InsideCharLiteral => return results,
            CursorContext::InsideString {
                in_format_fn,
                after_percent,
                after_backslash,
                prefix,
            } => {
                if after_percent && in_format_fn {
                    for &(label, insert_tail, desc) in C_FORMAT_SPECIFIERS {
                        if insert_tail.starts_with(&prefix) {
                            results.push(CompletionCandidate {
                                label: label.to_string(),
                                insert_text: insert_tail[prefix.len()..].to_string(),
                                detail: desc.to_string(),
                                documentation: None,
                                kind: CSymbolKind::FormatSpec,
                                required_header: None,
                                cursor_back: 0,
                                score: 800,
                            });
                        }
                    }
                } else if after_backslash {
                    for &(label, tail, desc) in C_ESCAPE_SEQUENCES {
                        results.push(CompletionCandidate {
                            label: label.to_string(),
                            insert_text: tail.to_string(),
                            detail: desc.to_string(),
                            documentation: None,
                            kind: CSymbolKind::FormatSpec,
                            required_header: None,
                            cursor_back: 0,
                            score: 780,
                        });
                    }
                }
                return results;
            }
            CursorContext::PreprocessorDirective { prefix } => {
                for dir in C_PREPROCESSOR_DIRECTIVES {
                    if let Some(sc) = fuzzy_score(&prefix, dir.name) {
                        results.push(CompletionCandidate {
                            label: format!("#{}", dir.name),
                            insert_text: format!("#{}", dir.insert),
                            detail: dir.detail.to_string(),
                            documentation: None,
                            kind: CSymbolKind::Preprocessor,
                            required_header: None,
                            cursor_back: dir.cursor_back,
                            score: sc + 300,
                        });
                    }
                }
                results.sort_by(|a, b| b.score.cmp(&a.score));
                results.truncate(self.config.max_results);
                return results;
            }
            CursorContext::IncludeHeader { is_system, prefix } => {
                let close_ch = if is_system { '>' } else { '"' };
                let has_close = src[cursor_byte..].starts_with(close_ch);
                let close = if has_close { "" } else if is_system { ">" } else { "\"" };
                for &(hdr, desc) in C_HEADERS {
                    if let Some(sc) = fuzzy_score(&prefix, hdr) {
                        results.push(CompletionCandidate {
                            label: hdr.to_string(),
                            insert_text: format!("{hdr}{close}"),
                            detail: desc.to_string(),
                            documentation: None,
                            kind: CSymbolKind::Header,
                            required_header: None,
                            cursor_back: 0,
                            score: sc + 400,
                        });
                    }
                }
                results.sort_by(|a, b| b.score.cmp(&a.score));
                results.truncate(self.config.max_results);
                return results;
            }
            CursorContext::MemberAccess {
                base_expr,
                is_arrow,
                prefix,
            } => {
                if let Some((sname, fields)) =
                    index.resolve_member_fields(&base_expr, is_arrow, cursor_byte)
                {
                    for field in fields {
                        let sc = if prefix.is_empty() {
                            Some(900)
                        } else {
                            fuzzy_score(&prefix, &field.name).map(|s| s + 500)
                        };
                        if let Some(score) = sc {
                            let ptrs = "*".repeat(field.pointer_depth);
                            let arr = if field.is_array { "[]" } else { "" };
                            results.push(CompletionCandidate {
                                label: field.name.clone(),
                                insert_text: field.name,
                                detail: format!("{} {}{}", field.ty, ptrs, arr).trim().to_string(),
                                documentation: field.doc.or_else(|| Some(format!("Member of `{sname}`"))),
                                kind: CSymbolKind::Field,
                                required_header: None,
                                cursor_back: 0,
                                score,
                            });
                        }
                    }
                }
                results.sort_by(|a, b| b.score.cmp(&a.score));
                results.truncate(self.config.max_results);
                return results;
            }
            CursorContext::TagPosition {
                tag_kind,
                prefix,
                in_function,
            } => {
                match tag_kind {
                    TagKind::Struct | TagKind::Union => {
                        let want_union = tag_kind == TagKind::Union;
                        for sdef in index.structs.values() {
                            if sdef.is_union != want_union { continue; }
                            let sc = if prefix.is_empty() { Some(850) } else { fuzzy_score(&prefix, &sdef.name).map(|s| s + 450) };
                            if let Some(score) = sc {
                                if seen.insert(sdef.name.clone()) {
                                    let (ins, back) = if in_function {
                                        (format!("{} ;", sdef.name), 1)
                                    } else {
                                        (format!("{} ", sdef.name), 0)
                                    };
                                    results.push(CompletionCandidate {
                                        label: sdef.name.clone(),
                                        insert_text: ins,
                                        detail: if want_union { "union".into() } else { "struct".into() },
                                        documentation: None,
                                        kind: if want_union { CSymbolKind::Union } else { CSymbolKind::Struct },
                                        required_header: None,
                                        cursor_back: back,
                                        score,
                                    });
                                }
                            }
                        }
                        if !want_union {
                            for bs in BUILTIN_STRUCTS {
                                let sc = if prefix.is_empty() { Some(700) } else { fuzzy_score(&prefix, bs.name).map(|s| s + 350) };
                                if let Some(score) = sc {
                                    if seen.insert(bs.name.to_string()) {
                                        let (ins, back) = if in_function {
                                            (format!("{} ;", bs.name), 1)
                                        } else {
                                            (format!("{} ", bs.name), 0)
                                        };
                                        results.push(CompletionCandidate {
                                            label: bs.name.to_string(),
                                            insert_text: ins,
                                            detail: format!("struct ({})", bs.header),
                                            documentation: None,
                                            kind: CSymbolKind::Struct,
                                            required_header: Some(bs.header),
                                            cursor_back: back,
                                            score,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    TagKind::Enum => {
                        for edef in index.enums.values() {
                            let sc = if prefix.is_empty() { Some(850) } else { fuzzy_score(&prefix, &edef.name).map(|s| s + 450) };
                            if let Some(score) = sc {
                                if seen.insert(edef.name.clone()) {
                                    results.push(CompletionCandidate {
                                        label: edef.name.clone(),
                                        insert_text: format!("{} ", edef.name),
                                        detail: "enum".to_string(),
                                        documentation: None,
                                        kind: CSymbolKind::Enum,
                                        required_header: None,
                                        cursor_back: 0,
                                        score,
                                    });
                                }
                            }
                        }
                    }
                }
                results.sort_by(|a, b| b.score.cmp(&a.score));
                results.truncate(self.config.max_results);
                return results;
            }
            CursorContext::CallArgument { prefix, in_function, .. }
            | CursorContext::Normal { prefix, in_function, .. } => {
                if prefix.is_empty() {
                    return results;
                }
                let enclosing_fn = index.enclosing_function(cursor_byte);
                let enclosing_ret = enclosing_fn.map(|f| f.return_type.as_str());
                let in_scope_vars: Vec<&VarDef> = index
                    .variables
                    .iter()
                    .filter(|var| {
                        var.decl_byte <= cursor_byte
                            && cursor_byte >= var.scope_start
                            && cursor_byte <= var.scope_end
                    })
                    .collect();

                for var in &in_scope_vars {
                    {
                        if let Some(mut sc) = fuzzy_score(&prefix, &var.name) {
                            if seen.insert(var.name.clone()) {
                                sc += if prefix.len() >= 2 {
                                    if var.is_param { 470 } else { 455 }
                                } else if var.is_param {
                                    370
                                } else {
                                    355
                                };
                                if enclosing_ret == Some(var.ty.as_str()) {
                                    sc += 35;
                                }
                                let ptrs = "*".repeat(var.pointer_depth);
                                results.push(CompletionCandidate {
                                    label: var.name.clone(),
                                    insert_text: var.name.clone(),
                                    detail: format!("{}{}", var.ty, ptrs),
                                    documentation: None,
                                    kind: if var.is_param { CSymbolKind::Parameter } else { CSymbolKind::Variable },
                                    required_header: None,
                                    cursor_back: 0,
                                    score: sc,
                                });
                            }
                        }
                    }
                }

                for func in &index.functions {
                    if let Some(sc) = fuzzy_score(&prefix, &func.name) {
                        if seen.insert(func.name.clone()) {
                            let (ins, back) = if func.params.is_empty() {
                                (format!("{}()", func.name), 0)
                            } else {
                                (format!("{}()", func.name), 1)
                            };
                            results.push(CompletionCandidate {
                                label: func.name.clone(),
                                insert_text: ins,
                                detail: func.signature.clone(),
                                documentation: None,
                                kind: CSymbolKind::Function,
                                required_header: None,
                                cursor_back: back,
                                score: sc + if prefix.len() >= 2 { 440 } else { 330 },
                            });
                        }
                    }
                }

                for sdef in index.structs.values() {
                    if let Some(sc) = fuzzy_score(&prefix, &sdef.name) {
                        if seen.insert(sdef.name.clone()) {
                            results.push(CompletionCandidate {
                                label: sdef.name.clone(),
                                insert_text: format!("{} ", sdef.name),
                                detail: if sdef.is_union { "union".into() } else { "struct".into() },
                                documentation: None,
                                kind: if sdef.is_union { CSymbolKind::Union } else { CSymbolKind::Struct },
                                required_header: None,
                                cursor_back: 0,
                                score: sc + 260,
                            });
                        }
                    }
                }

                for (mname, ename) in &index.enum_members {
                    if let Some(sc) = fuzzy_score(&prefix, mname) {
                        if seen.insert(mname.clone()) {
                            results.push(CompletionCandidate {
                                label: mname.clone(),
                                insert_text: mname.clone(),
                                detail: format!("enum {ename}"),
                                documentation: None,
                                kind: CSymbolKind::EnumMember,
                                required_header: None,
                                cursor_back: 0,
                                score: sc + 250,
                            });
                        }
                    }
                }

                for mac in &index.macros {
                    if let Some(sc) = fuzzy_score(&prefix, &mac.name) {
                        if seen.insert(mac.name.clone()) {
                            let (ins, back) = if mac.params.is_some() {
                                (format!("{}()", mac.name), 1)
                            } else {
                                (mac.name.clone(), 0)
                            };
                            results.push(CompletionCandidate {
                                label: mac.name.clone(),
                                insert_text: ins,
                                detail: format!("#define {}", mac.name),
                                documentation: if mac.body.is_empty() { None } else { Some(mac.body.clone()) },
                                kind: CSymbolKind::Macro,
                                required_header: None,
                                cursor_back: back,
                                score: sc + 240,
                            });
                        }
                    }
                }

                for sym in C_STD_CATALOG {
                    if !self.config.include_posix
                        && matches!(sym.header, "<unistd.h>" | "<pthread.h>" | "<fcntl.h>" | "<sys/socket.h>" | "<sys/stat.h>" | "<sys/mman.h>" | "<semaphore.h>" | "<dlfcn.h>" | "<termios.h>")
                    {
                        continue;
                    }
                    if !self.config.include_win32
                        && matches!(sym.header, "<windows.h>" | "<winsock2.h>" | "<conio.h>")
                    {
                        continue;
                    }
                    if !self.config.include_ecosystem
                        && matches!(sym.header, "<sqlite3.h>" | "<SDL2/SDL.h>")
                    {
                        continue;
                    }
                    let included = index.includes.contains(sym.header);
                    let (tier, tier_bonus) = c_std_tier_bonus(sym.name, included);
                    // Avoid flooding single-character prefixes (e.g. 'f') with advanced/POSIX APIs
                    if prefix.len() == 1 && tier >= 3 {
                        continue;
                    }
                    if let Some(mut sc) = fuzzy_score(&prefix, sym.name) {
                        if seen.insert(sym.name.to_string()) {
                            sc += tier_bonus;
                            results.push(CompletionCandidate {
                                label: sym.name.to_string(),
                                insert_text: sym.insert.to_string(),
                                detail: sym.signature.to_string(),
                                documentation: None,
                                kind: if sym.is_fn { CSymbolKind::Function } else { CSymbolKind::Constant },
                                required_header: Some(sym.header),
                                cursor_back: sym.cursor_back,
                                score: sc,
                            });
                        }
                    }
                }

                if self.config.include_keywords {
                    for kw in C_KEYWORDS {
                        let (tier, tier_bonus) = c_keyword_tier_bonus(kw.name);
                        if prefix.len() == 1 && tier >= 3 {
                            continue;
                        }
                        if let Some(sc) = fuzzy_score(&prefix, kw.name) {
                            if seen.insert(kw.name.to_string()) {
                                let (raw_ins, raw_cb, detail_txt) = if kw.name == "for" && in_function {
                                    (
                                        infer_smart_for_loop(&in_scope_vars),
                                        2usize,
                                        "Smart loop (from your code)".to_string(),
                                    )
                                } else if kw.name == "return" && in_function {
                                    let (r_ins, r_cb) = infer_smart_return(enclosing_fn, &in_scope_vars);
                                    (r_ins, r_cb, "Smart return".to_string())
                                } else {
                                    (kw.insert.to_string(), kw.cursor_back, kw.detail.to_string())
                                };
                                let (ins, cb) = indent_snippet_with_cursor(&raw_ins, raw_cb, &base_indent);
                                results.push(CompletionCandidate {
                                    label: kw.name.to_string(),
                                    insert_text: ins,
                                    detail: detail_txt,
                                    documentation: None,
                                    kind: CSymbolKind::Keyword,
                                    required_header: None,
                                    cursor_back: cb,
                                    score: sc + tier_bonus,
                                });
                            }
                        }
                    }
                    if prefix.len() >= 2 {
                        for &(mname, desc) in C_PREDEFINED_MACROS {
                            if let Some(sc) = fuzzy_score(&prefix, mname) {
                                if seen.insert(mname.to_string()) {
                                    results.push(CompletionCandidate {
                                        label: mname.to_string(),
                                        insert_text: mname.to_string(),
                                        detail: desc.to_string(),
                                        documentation: None,
                                        kind: CSymbolKind::Macro,
                                        required_header: None,
                                        cursor_back: 0,
                                        score: sc + 85,
                                    });
                                }
                            }
                        }
                    }
                }

                // Code-aware printf / scanf suggestions tailored to local variables in scope
                if in_function && prefix.len() >= 2 {
                    if let Some(last_var) = in_scope_vars
                        .iter()
                        .rev()
                        .find(|v| !v.is_array || v.ty.contains("char"))
                    {
                        let spec = c_fmt_spec_for_var(last_var);
                        let low = prefix.to_ascii_lowercase();
                        if ("printf".starts_with(&low) || "pf".starts_with(&low))
                            && seen.insert(format!("smart_pf:{}", last_var.name))
                        {
                            let ins = format!("printf(\"{spec}\\n\", {});", last_var.name);
                            results.push(CompletionCandidate {
                                label: format!("printf({})", last_var.name),
                                insert_text: ins,
                                detail: format!("Print {} ({})", last_var.name, last_var.ty),
                                documentation: None,
                                kind: CSymbolKind::Snippet,
                                required_header: Some("<stdio.h>"),
                                cursor_back: 0,
                                score: 520,
                            });
                        }
                        if ("scanf".starts_with(&low) || "sf".starts_with(&low))
                            && seen.insert(format!("smart_sf:{}", last_var.name))
                        {
                            let arg = if last_var.pointer_depth > 0 || last_var.is_array {
                                last_var.name.clone()
                            } else {
                                format!("&{}", last_var.name)
                            };
                            let ins = format!("scanf(\"{spec}\", {arg});");
                            results.push(CompletionCandidate {
                                label: format!("scanf({})", last_var.name),
                                insert_text: ins,
                                detail: format!("Read {} ({})", last_var.name, last_var.ty),
                                documentation: None,
                                kind: CSymbolKind::Snippet,
                                required_header: Some("<stdio.h>"),
                                cursor_back: 0,
                                score: 520,
                            });
                        }
                    }
                }

                if self.config.include_snippets {
                    for sn in C_SNIPPETS {
                        if in_function && (sn.trigger == "main" || sn.trigger == "maina") {
                            continue;
                        }
                        let (tier, tier_bonus) = c_snippet_tier_bonus(sn.trigger);
                        if prefix.len() == 1 && tier >= 3 {
                            continue;
                        }
                        if let Some(sc) = fuzzy_score(&prefix, sn.trigger) {
                            if seen.insert(format!("snip:{}", sn.trigger)) {
                                let (ins, cb) = indent_snippet_with_cursor(sn.body, sn.cursor_back, &base_indent);
                                results.push(CompletionCandidate {
                                    label: sn.trigger.to_string(),
                                    insert_text: ins,
                                    detail: sn.detail.to_string(),
                                    documentation: Some(sn.body.to_string()),
                                    kind: CSymbolKind::Snippet,
                                    required_header: sn.required_header,
                                    cursor_back: cb,
                                    score: sc + tier_bonus,
                                });
                            }
                        }
                    }
                }
            }
        }

        results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
        results.truncate(self.config.max_results);
        results
    }

    pub fn suggest_ghost_text(&self, src: &str, cursor_char: usize) -> Option<String> {
        if !self.config.ghost_text_enabled {
            return None;
        }
        let ctx = classify_cursor_context(src, cursor_char);
        let prefix = match &ctx {
            CursorContext::Normal { prefix, line_tail_empty: true, .. } if !prefix.is_empty() => prefix.as_str(),
            CursorContext::MemberAccess { prefix, .. } if !prefix.is_empty() => prefix.as_str(),
            _ => return None,
        };
        let top = self.complete(src, cursor_char).into_iter().next()?;
        let first_line = top.insert_text.lines().next().unwrap_or(&top.insert_text);
        if first_line.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase())
            && first_line.len() > prefix.len()
            && first_line.is_char_boundary(prefix.len())
        {
            Some(first_line[prefix.len()..].to_string())
        } else {
            None
        }
    }

    pub fn find_definition(&self, src: &str, cursor_char: usize) -> Option<SourceLocation> {
        let word = extract_word_at(src, cursor_char)?;
        let cursor_byte = char_idx_to_byte(src, cursor_char);
        let index = index_c_source(src);
        let line_preview = |ln: usize| -> String {
            src.lines().nth(ln.saturating_sub(1)).unwrap_or("").trim().to_string()
        };

        if let Some(v) = index.find_visible_var(&word, cursor_byte) {
            return Some(SourceLocation {
                line: v.line,
                col: 1,
                byte_start: v.decl_byte,
                byte_end: v.decl_byte + v.name.len(),
                preview: line_preview(v.line),
            });
        }
        if let Some(f) = index.functions.iter().find(|f| f.name == word) {
            return Some(SourceLocation {
                line: f.line,
                col: 1,
                byte_start: f.byte_start,
                byte_end: f.byte_start + f.name.len(),
                preview: line_preview(f.line),
            });
        }
        if let Some(s) = index.structs.get(&word) {
            return Some(SourceLocation {
                line: s.line,
                col: 1,
                byte_start: s.byte_start,
                byte_end: s.byte_start + s.name.len(),
                preview: line_preview(s.line),
            });
        }
        if let Some(m) = index.macros.iter().find(|m| m.name == word) {
            return Some(SourceLocation {
                line: m.line,
                col: 1,
                byte_start: m.byte_start,
                byte_end: m.byte_start + m.name.len(),
                preview: line_preview(m.line),
            });
        }
        None
    }

    /// Find all token references to the identifier under `cursor_char`.
    pub fn find_references(&self, src: &str, cursor_char: usize) -> Vec<SourceLocation> {
        let Some(word) = extract_word_at(src, cursor_char) else {
            return Vec::new();
        };
        let tokens = tokenize_c(src);
        let lines: Vec<&str> = src.lines().collect();
        tokens
            .into_iter()
            .filter(|t| t.kind == TokenKind::Ident && t.text == word)
            .map(|t| SourceLocation {
                line: t.line,
                col: 1,
                byte_start: t.start,
                byte_end: t.end,
                preview: lines.get(t.line.saturating_sub(1)).copied().unwrap_or("").trim().to_string(),
            })
            .collect()
    }

    /// Compute text edits to rename the symbol under `cursor_char` to `new_name`.
    pub fn rename_symbol(&self, src: &str, cursor_char: usize, new_name: &str) -> Vec<TextEdit> {
        if new_name.is_empty() || !is_ident_start(new_name.as_bytes()[0]) {
            return Vec::new();
        }
        self.find_references(src, cursor_char)
            .into_iter()
            .map(|loc| TextEdit {
                byte_start: loc.byte_start,
                byte_end: loc.byte_end,
                replacement: new_name.to_string(),
            })
            .collect()
    }

    /// Extract a VS Code-style Document Outline (functions, structs, enums, macros).
    pub fn document_symbols(&self, src: &str) -> Vec<DocumentSymbol> {
        let index = index_c_source(src);
        let mut out = Vec::new();
        for f in index.functions {
            out.push(DocumentSymbol {
                name: f.name,
                kind: CSymbolKind::Function,
                detail: f.signature,
                line: f.line,
            });
        }
        let mut seen_s = HashSet::new();
        for s in index.structs.values() {
            if seen_s.insert((s.line, s.name.clone())) {
                out.push(DocumentSymbol {
                    name: s.name.clone(),
                    kind: if s.is_union { CSymbolKind::Union } else { CSymbolKind::Struct },
                    detail: format!("{} fields", s.fields.len()),
                    line: s.line,
                });
            }
        }
        for e in index.enums.values() {
            out.push(DocumentSymbol {
                name: e.name.clone(),
                kind: CSymbolKind::Enum,
                detail: format!("{} values", e.members.len()),
                line: e.line,
            });
        }
        for m in index.macros {
            out.push(DocumentSymbol {
                name: m.name,
                kind: CSymbolKind::Macro,
                detail: m.body,
                line: m.line,
            });
        }
        out.sort_by_key(|s| s.line);
        out
    }

    /// Compute an auto-import `#include <header>` insertion edit if not already present.
    pub fn compute_auto_include_edit(&self, src: &str, header: &str) -> Option<TextEdit> {
        let index = index_c_source(src);
        if index.includes.contains(header) {
            return None;
        }
        let mut insert_byte = 0usize;
        let mut offset = 0usize;
        for line in src.split_inclusive('\n') {
            if line.trim_start().starts_with("#include") {
                insert_byte = offset + line.len();
            }
            offset += line.len();
        }
        Some(TextEdit {
            byte_start: insert_byte,
            byte_end: insert_byte,
            replacement: format!("#include {header}\n"),
        })
    }

    /// Compute VS Code-style parameter name inlay hints for user-defined function calls.
    pub fn inlay_hints(&self, src: &str) -> Vec<InlayHint> {
        let tokens = tokenize_c(src);
        let index = index_c_source(src);
        let fn_map: HashMap<&str, &FuncDef> = index.functions.iter().map(|f| (f.name.as_str(), f)).collect();
        let mut hints = Vec::new();

        for (i, tok) in tokens.iter().enumerate() {
            if tok.kind == TokenKind::Ident
                && tokens.get(i + 1).map(|t| t.kind == TokenKind::LParen).unwrap_or(false)
            {
                if let Some(fdef) = fn_map.get(tok.text.as_str()) {
                    if fdef.line == tok.line || fdef.params.is_empty() {
                        continue;
                    }
                    if let Some(rp) = find_matching_delim(&tokens, i + 1, TokenKind::LParen, TokenKind::RParen) {
                        let mut arg_idx = 0usize;
                        let mut arg_start = i + 2;
                        let mut depth = 0usize;
                        for k in (i + 2)..=rp {
                            let is_end = k == rp || (tokens[k].kind == TokenKind::Comma && depth == 0);
                            if k < rp {
                                if tokens[k].kind == TokenKind::LParen { depth += 1; }
                                else if tokens[k].kind == TokenKind::RParen { depth = depth.saturating_sub(1); }
                            }
                            if is_end && arg_start < k {
                                if let Some(param) = fdef.params.get(arg_idx) {
                                    if tokens[arg_start].text != param.name {
                                        hints.push(InlayHint {
                                            byte_offset: tokens[arg_start].start,
                                            line: tokens[arg_start].line,
                                            label: format!("{}:", param.name),
                                        });
                                    }
                                }
                                arg_idx += 1;
                                arg_start = k + 1;
                            }
                        }
                    }
                }
            }
        }
        hints
    }
}

fn extract_word_at(src: &str, cursor_char: usize) -> Option<String> {
    let cursor_byte = char_idx_to_byte(src, cursor_char);
    let bytes = src.as_bytes();
    let mut s = cursor_byte.min(bytes.len());
    let mut e = s;
    while s > 0 && is_ident_cont(bytes[s - 1]) {
        s -= 1;
    }
    while e < bytes.len() && is_ident_cont(bytes[e]) {
        e += 1;
    }
    if s < e {
        Some(src[s..e].to_string())
    } else {
        None
    }
}

fn count_printf_specifiers(fmt_lit: &str) -> usize {
    let inner = fmt_lit.trim_matches('"');
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    let mut count = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'%' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'%' {
                i += 2;
                continue;
            }
            i += 1;
            while i < bytes.len() && matches!(bytes[i], b'-' | b'+' | b' ' | b'#' | b'0') {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'*' {
                count += 1;
                i += 1;
            } else {
                while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
            }
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
                if i < bytes.len() && bytes[i] == b'*' {
                    count += 1;
                    i += 1;
                } else {
                    while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
                }
            }
            while i < bytes.len() && matches!(bytes[i], b'h' | b'l' | b'j' | b'z' | b't' | b'L') {
                i += 1;
            }
            if i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                count += 1;
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    count
}

// ============================================================================
// 11. OFFLINE SEMANTIC DIAGNOSTICS & BACKWARD-COMPATIBLE HELPERS
// ============================================================================

/// Fast offline C static semantic linter with quick-fix hints.
pub fn analyze_diagnostics(src: &str) -> Vec<DiagnosticHint> {
    let tokens = tokenize_c(src);
    let index = index_c_source(src);
    let mut hints = Vec::new();
    let mut warned_headers: HashSet<&'static str> = HashSet::new();
    let mut saw_malloc = false;
    let mut saw_free = false;
    let mut saw_fopen = false;
    let mut saw_fclose = false;
    let mut first_malloc_line = 0usize;
    let mut first_fopen_line = 0usize;

    for (idx, tok) in tokens.iter().enumerate() {
        // Division by literal 0
        if tok.kind == TokenKind::Slash
            && tokens.get(idx + 1).map(|t| t.kind == TokenKind::Number && (t.text == "0" || t.text == "0.0")).unwrap_or(false)
        {
            hints.push(DiagnosticHint {
                line: tok.line,
                col: 1,
                severity: DiagnosticSeverity::Error,
                code: "C006",
                message: "Division by literal zero causes undefined behavior / SIGFPE.".into(),
                quick_fix: None,
            });
        }

        if tok.kind == TokenKind::Ident
            && tokens.get(idx + 1).map(|t| t.kind == TokenKind::LParen).unwrap_or(false)
        {
            match tok.text.as_str() {
                "gets" => {
                    hints.push(DiagnosticHint {
                        line: tok.line,
                        col: 1,
                        severity: DiagnosticSeverity::Error,
                        code: "C001",
                        message: "`gets()` was removed in C11 due to buffer-overflow vulnerability.".into(),
                        quick_fix: Some("Use `fgets(buf, sizeof(buf), stdin)` instead.".into()),
                    });
                    continue;
                }
                "malloc" | "calloc" => {
                    if !saw_malloc { first_malloc_line = tok.line; }
                    saw_malloc = true;
                }
                "free" => saw_free = true,
                "fopen" => {
                    if !saw_fopen { first_fopen_line = tok.line; }
                    saw_fopen = true;
                }
                "fclose" => saw_fclose = true,
                "printf" | "scanf" => {
                    if let Some(rp) = find_matching_delim(&tokens, idx + 1, TokenKind::LParen, TokenKind::RParen) {
                        if let Some(fmt_tok) = tokens.get(idx + 2) {
                            if fmt_tok.kind == TokenKind::StringLit {
                                let expected = count_printf_specifiers(&fmt_tok.text);
                                let mut actual = 0usize;
                                let mut depth = 0usize;
                                for t in &tokens[idx + 3..rp] {
                                    match t.kind {
                                        TokenKind::LParen => depth += 1,
                                        TokenKind::RParen => depth = depth.saturating_sub(1),
                                        TokenKind::Comma if depth == 0 => actual += 1,
                                        _ => {}
                                    }
                                }
                                if expected != actual {
                                    hints.push(DiagnosticHint {
                                        line: tok.line,
                                        col: 1,
                                        severity: DiagnosticSeverity::Warning,
                                        code: "C007",
                                        message: format!(
                                            "`{}()` format expects {} argument(s), but {} provided.",
                                            tok.text, expected, actual
                                        ),
                                        quick_fix: None,
                                    });
                                }
                            }
                        }
                    }
                }
                _ => {}
            }

            if let Some(sym) = C_STD_CATALOG.iter().find(|s| s.is_fn && s.name == tok.text) {
                if sym.header != "<builtin>"
                    && !index.includes.contains(sym.header)
                    && warned_headers.insert(sym.header)
                {
                    hints.push(DiagnosticHint {
                        line: tok.line,
                        col: 1,
                        severity: DiagnosticSeverity::Warning,
                        code: "C002",
                        message: format!("`{}()` requires `#include {}`.", sym.name, sym.header),
                        quick_fix: Some(format!("#include {}", sym.header)),
                    });
                }
            }
        }

        // Assignment `=` directly inside `if (a = b)` / `while (a = b)`
        if tok.kind == TokenKind::Ident && (tok.text == "if" || tok.text == "while") {
            if tokens.get(idx + 1).map(|t| t.kind == TokenKind::LParen).unwrap_or(false) {
                if let Some(rp) = find_matching_delim(&tokens, idx + 1, TokenKind::LParen, TokenKind::RParen) {
                    let mut depth = 0usize;
                    for t in &tokens[idx + 2..rp] {
                        match t.kind {
                            TokenKind::LParen => depth += 1,
                            TokenKind::RParen => depth = depth.saturating_sub(1),
                            TokenKind::Assign if depth == 0 => {
                                hints.push(DiagnosticHint {
                                    line: t.line,
                                    col: 1,
                                    severity: DiagnosticSeverity::Warning,
                                    code: "C003",
                                    message: format!("Assignment `=` inside `{}` condition — did you mean `==`?", tok.text),
                                    quick_fix: Some("Replace `=` with `==`.".into()),
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    if saw_malloc && !saw_free {
        hints.push(DiagnosticHint {
            line: first_malloc_line,
            col: 1,
            severity: DiagnosticSeverity::Hint,
            code: "C008",
            message: "Heap allocation (`malloc`/`calloc`) detected without a matching `free()`.".into(),
            quick_fix: Some("Call `free(ptr);` before returning.".into()),
        });
    }
    if saw_fopen && !saw_fclose {
        hints.push(DiagnosticHint {
            line: first_fopen_line,
            col: 1,
            severity: DiagnosticSeverity::Hint,
            code: "C009",
            message: "`fopen()` detected without a matching `fclose()`.".into(),
            quick_fix: Some("Call `fclose(fp);` when finished with the stream.".into()),
        });
    }

    let mut brace_stack: Vec<usize> = Vec::new();
    for tok in &tokens {
        match tok.kind {
            TokenKind::LBrace => brace_stack.push(tok.line),
            TokenKind::RBrace => {
                if brace_stack.pop().is_none() {
                    hints.push(DiagnosticHint {
                        line: tok.line,
                        col: 1,
                        severity: DiagnosticSeverity::Error,
                        code: "C004",
                        message: "Unexpected closing brace `}` with no matching `{`.".into(),
                        quick_fix: None,
                    });
                }
            }
            _ => {}
        }
    }
    if let Some(&open_line) = brace_stack.last() {
        hints.push(DiagnosticHint {
            line: open_line,
            col: 1,
            severity: DiagnosticSeverity::Error,
            code: "C005",
            message: format!("Unclosed `{{` opened on line {open_line}."),
            quick_fix: Some("Add a matching `}`.".into()),
        });
    }

    hints
}

/// Lookup a signature hint from the C stdlib catalog.
/// Preserved verbatim for 100% drop-in compatibility with existing IDE call sites.
pub fn lookup_c_std_signature(fn_name: &str) -> Option<&'static str> {
    C_STD_CATALOG
        .iter()
        .find(|s| s.is_fn && s.name == fn_name)
        .map(|s| s.signature)
}

/// Extract a user-defined function's signature directly from the active C source file.
/// Preserved verbatim for 100% drop-in compatibility with existing IDE call sites.
pub fn lookup_user_fn_signature(src: &str, fn_name: &str) -> Option<String> {
    let needle = format!("{fn_name}(");
    for line in src.lines() {
        let t = line.trim();
        if t.starts_with("//") || t.starts_with('*') || t.starts_with('#') {
            continue;
        }
        if let Some(pos) = t.find(&needle) {
            let before = t[..pos].trim();
            if before.is_empty()
                || before.ends_with('=')
                || before.ends_with('(')
                || before.ends_with(',')
                || before.ends_with(';')
                || before == "return"
            {
                continue;
            }
            if let Some(end_paren) = t[pos..].find(')') {
                let sig = t[..pos + end_paren + 1].trim().to_string();
                if sig.len() <= 110 {
                    return Some(sig);
                }
            }
        }
    }
    None
}

// ============================================================================
// 12. UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chained_user_and_builtin_struct_completion() {
        let src = r#"
#include <time.h>
typedef struct Node { int value; struct Node *next; } Node;
int main(void) {
    Node *head = NULL;
    head->next->v
    struct tm *t = localtime(NULL);
    t->tm_y
}
"#;
        let engine = CompletionEngine::default();
        let c1 = src.find("head->next->v").unwrap() + "head->next->v".len();
        assert!(engine.complete(src, c1).iter().any(|i| i.label == "value"));

        let c2 = src.find("t->tm_y").unwrap() + "t->tm_y".len();
        assert!(engine.complete(src, c2).iter().any(|i| i.label == "tm_year"));
    }

    #[test]
    fn test_printf_format_mismatch_and_div_zero_diagnostics() {
        let src = "#include <stdio.h>\nint main(void) { int x = 10 / 0; printf(\"%d %s\", x); return 0; }";
        let diags = analyze_diagnostics(src);
        assert!(diags.iter().any(|d| d.code == "C006"));
        assert!(diags.iter().any(|d| d.code == "C007"));
    }

    #[test]
    fn test_go_to_def_and_auto_include() {
        let src = "int helper(int a) { return a; }\nint main(void) { return helper(5); }\n";
        let engine = CompletionEngine::default();
        let pos = src.rfind("helper").unwrap() + 2;
        let def = engine.find_definition(src, pos).expect("def");
        assert_eq!(def.line, 1);

        let edit = engine.compute_auto_include_edit(src, "<stdio.h>").expect("edit");
        assert_eq!(edit.replacement, "#include <stdio.h>\n");
    }
}
