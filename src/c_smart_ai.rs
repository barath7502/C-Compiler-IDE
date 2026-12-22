// ───────────────────────────── Smart Local AI C Autocompletion Engine ─────────────────────────────
// High-speed, zero-latency context-aware C code intelligence engine.
// Uses a 4-tier priority hierarchy so everyday Basic C essentials ALWAYS appear first:
//   1. TIER_BASIC    (400) — Core C syntax (printf, scanf, for, forr, if, else, while, do, switch,
//                            func, struct, union, enum, main, return, typedef, stdlib basics)
//   2. TIER_LOCAL    (280) — Live variables, arrays, functions, structs & macros in the active file
//   3. TIER_SMART    (170) — Context-aware smart variants tailored to live variables (e.g. printf("%d\n", n),
//                            for2d, forstr, fgets+strip, prarr, scarr, safe malloc/fopen)
//   4. TIER_ADVANCED ( 30) — DSA, algorithms & data structures (shown below basic, or #1 on exact trigger)

const TIER_BASIC: i32 = 400;
const TIER_LOCAL: i32 = 280;
const TIER_SMART: i32 = 170;
const TIER_ADVANCED: i32 = 30;

#[derive(Clone)]
struct SmartVar {
    name: String,
    ty: String,
    is_array: bool,
    is_2d: bool,
    is_ptr: bool,
    arr_len: Option<String>,
}

#[derive(Clone)]
struct SmartFunc {
    name: String,
    ret_ty: String,
    params: String,
}

#[derive(Clone)]
struct SmartStruct {
    name: String,
    fields: Vec<(String, String)>,
}

struct SmartCodeContext {
    vars: Vec<SmartVar>,
    funcs: Vec<SmartFunc>,
    structs: Vec<SmartStruct>,
    macros: Vec<String>,
    cur_indent: String,
    in_loop: bool,
    enclosing_ret: String,
    has_main: bool,
    active_loop_vars: Vec<String>,
}

impl SmartCodeContext {
    fn analyze(text: &str, cursor_char: usize) -> Self {
        let byte_pos = char_to_byte(text, cursor_char);
        let before = &text[..byte_pos.min(text.len())];

        let cur_line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let cur_indent: String = before[cur_line_start..]
            .chars()
            .take_while(|&c| c == ' ' || c == '\t')
            .collect();

        let mut vars: Vec<SmartVar> = Vec::new();
        let mut seen_vars: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut funcs: Vec<SmartFunc> = Vec::new();
        let mut seen_funcs: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut structs: Vec<SmartStruct> = Vec::new();
        let mut macros: Vec<String> = Vec::new();
        let mut active_loop_vars: Vec<String> = Vec::new();

        let mut enclosing_ret = "int".to_string();
        let has_main = text.contains("main(") || text.contains("main (");

        let c_types = [
            "unsigned long long",
            "unsigned long",
            "unsigned int",
            "unsigned char",
            "long long",
            "long double",
            "const char",
            "FILE",
            "size_t",
            "ssize_t",
            "int64_t",
            "uint64_t",
            "int32_t",
            "uint32_t",
            "double",
            "float",
            "char",
            "long",
            "short",
            "bool",
            "int",
        ];

        let mut cur_struct_name: Option<String> = None;
        let mut cur_struct_fields: Vec<(String, String)> = Vec::new();
        let mut brace_depth: i32 = 0;
        let mut loop_brace_depths: Vec<(i32, String)> = Vec::new();

        for raw_line in before.lines() {
            let t = raw_line.trim();
            if t.is_empty() || t.starts_with("//") || t.starts_with("/*") {
                continue;
            }

            if let Some(rest) = t.strip_prefix("#define") {
                let mname = rest
                    .trim_start()
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                if !mname.is_empty() && !macros.iter().any(|m| m == mname) {
                    macros.push(mname.to_string());
                }
                continue;
            }
            if t.starts_with('#') {
                continue;
            }

            // Detect struct / union definitions
            if (t.starts_with("struct ")
                || t.starts_with("typedef struct ")
                || t.starts_with("union ")
                || t.starts_with("typedef union "))
                && t.contains('{')
            {
                let cleaned = t
                    .trim_start_matches("typedef ")
                    .trim_start_matches("struct ")
                    .trim_start_matches("union ")
                    .split('{')
                    .next()
                    .unwrap_or("")
                    .trim();
                cur_struct_name = Some(cleaned.to_string());
                cur_struct_fields.clear();
            } else if cur_struct_name.is_some() {
                if t.starts_with('}') {
                    let alias = t
                        .trim_start_matches('}')
                        .trim_end_matches(';')
                        .trim()
                        .to_string();
                    let sname = if !alias.is_empty() {
                        alias
                    } else {
                        cur_struct_name.clone().unwrap_or_default()
                    };
                    if !sname.is_empty() && !structs.iter().any(|st| st.name == sname) {
                        structs.push(SmartStruct {
                            name: sname,
                            fields: cur_struct_fields.clone(),
                        });
                    }
                    cur_struct_name = None;
                    cur_struct_fields.clear();
                } else if t.ends_with(';') {
                    let no_semi = t.trim_end_matches(';').trim();
                    if let Some((ft, fnm)) = no_semi.rsplit_once(' ') {
                        let clean_fnm = fnm
                            .trim_start_matches('*')
                            .split('[')
                            .next()
                            .unwrap_or("")
                            .trim();
                        if !clean_fnm.is_empty() {
                            cur_struct_fields.push((clean_fnm.to_string(), ft.trim().to_string()));
                        }
                    }
                }
            }

            // Track active loops & loop counters
            if t.starts_with("for ") || t.starts_with("for(") {
                let mut lv = String::new();
                if let Some(after_p) = t.split_once('(').map(|(_, r)| r) {
                    let init = after_p.split(';').next().unwrap_or("").trim();
                    for &ty in &["int", "size_t", "long", "long long", "unsigned int"] {
                        if let Some(rest) = init.strip_prefix(ty) {
                            if rest.starts_with(' ') {
                                let name = rest.trim().split('=').next().unwrap_or("").trim();
                                if is_valid_c_ident(name) {
                                    lv = name.to_string();
                                }
                                break;
                            }
                        }
                    }
                    if lv.is_empty() {
                        let name = init.split('=').next().unwrap_or("").trim();
                        if is_valid_c_ident(name) {
                            lv = name.to_string();
                        }
                    }
                }
                loop_brace_depths.push((brace_depth, lv));
            } else if t.starts_with("while ") || t.starts_with("while(") {
                loop_brace_depths.push((brace_depth, String::new()));
            }

            // Detect user-defined functions
            if t.contains('(')
                && !t.starts_with("if")
                && !t.starts_with("for")
                && !t.starts_with("while")
                && !t.starts_with("switch")
                && !t.starts_with("return")
                && !t.contains('=')
            {
                if let Some((before_paren, after_paren)) = t.split_once('(') {
                    let before_paren = before_paren.trim();
                    if let Some((ret_part, fname_raw)) = before_paren.rsplit_once(' ') {
                        let fname = fname_raw.trim_start_matches('*').trim();
                        if is_valid_c_ident(fname) && !is_c_keyword_simple(fname) {
                            let params = after_paren.split(')').next().unwrap_or("").trim();
                            let ret_ty = ret_part.trim().to_string();
                            if !t.ends_with(';') && brace_depth == 0 {
                                enclosing_ret = ret_ty.clone();
                                if params != "void" && !params.is_empty() {
                                    for p in params.split(',') {
                                        extract_param_var(
                                            p.trim(),
                                            &c_types,
                                            &mut vars,
                                            &mut seen_vars,
                                        );
                                    }
                                }
                            }
                            if fname != "main" && seen_funcs.insert(fname.to_string()) {
                                funcs.push(SmartFunc {
                                    name: fname.to_string(),
                                    ret_ty,
                                    params: params.to_string(),
                                });
                            }
                        }
                    }
                }
            }

            // Extract local variables
            let scan_seg = if let Some(rest) = t.strip_prefix("for") {
                rest.trim_start().strip_prefix('(').unwrap_or(t)
            } else {
                t
            };
            extract_decl_vars(scan_seg, &c_types, &structs, &mut vars, &mut seen_vars);

            let opens = t.chars().filter(|&c| c == '{').count() as i32;
            let closes = t.chars().filter(|&c| c == '}').count() as i32;
            brace_depth = (brace_depth + opens - closes).max(0);
            loop_brace_depths.retain(|(d, _)| *d < brace_depth);
        }

        let in_loop = !loop_brace_depths.is_empty();
        for (_, lv) in &loop_brace_depths {
            if !lv.is_empty() && !active_loop_vars.contains(lv) {
                active_loop_vars.push(lv.clone());
            }
        }

        Self {
            vars,
            funcs,
            structs,
            macros,
            cur_indent,
            in_loop,
            enclosing_ret,
            has_main,
            active_loop_vars,
        }
    }

    fn has_var(&self, name: &str) -> bool {
        self.vars.iter().any(|v| v.name == name)
    }

    fn next_loop_var(&self) -> &'static str {
        let in_use = |nm: &str| {
            self.active_loop_vars.iter().any(|v| v == nm) || self.has_var(nm)
        };
        if !in_use("i") {
            "i"
        } else if !in_use("j") {
            "j"
        } else if !in_use("k") {
            "k"
        } else {
            "idx"
        }
    }

    fn last_int(&self) -> Option<&SmartVar> {
        self.vars.iter().rev().find(|v| {
            matches!(
                v.ty.as_str(),
                "int"
                    | "long"
                    | "long long"
                    | "size_t"
                    | "unsigned int"
                    | "unsigned long"
                    | "unsigned long long"
                    | "int32_t"
                    | "int64_t"
            ) && !v.is_array
                && !v.is_ptr
        })
    }

    fn two_ints(&self) -> Option<(&SmartVar, &SmartVar)> {
        let ints: Vec<&SmartVar> = self
            .vars
            .iter()
            .filter(|v| {
                matches!(v.ty.as_str(), "int" | "long" | "long long" | "size_t")
                    && !v.is_array
                    && !v.is_ptr
            })
            .collect();
        if ints.len() >= 2 {
            Some((ints[ints.len() - 2], ints[ints.len() - 1]))
        } else {
            None
        }
    }

    fn last_float(&self) -> Option<&SmartVar> {
        self.vars.iter().rev().find(|v| {
            matches!(v.ty.as_str(), "float" | "double" | "long double")
                && !v.is_array
                && !v.is_ptr
        })
    }

    fn last_str(&self) -> Option<&SmartVar> {
        self.vars.iter().rev().find(|v| {
            (v.ty == "char" || v.ty == "const char") && (v.is_array || v.is_ptr)
        })
    }

    fn last_char(&self) -> Option<&SmartVar> {
        self.vars
            .iter()
            .rev()
            .find(|v| v.ty == "char" && !v.is_array && !v.is_ptr)
    }

    fn last_array(&self) -> Option<&SmartVar> {
        self.vars
            .iter()
            .rev()
            .find(|v| v.is_array && v.ty != "char" && !v.is_2d)
    }

    fn last_2d_array(&self) -> Option<&SmartVar> {
        self.vars.iter().rev().find(|v| v.is_2d)
    }

    fn last_file_ptr(&self) -> Option<&SmartVar> {
        self.vars.iter().rev().find(|v| v.ty == "FILE" && v.is_ptr)
    }

    fn last_heap_ptr(&self) -> Option<&SmartVar> {
        self.vars
            .iter()
            .rev()
            .find(|v| v.is_ptr && v.ty != "FILE" && v.ty != "const char")
    }

    fn smart_bound(&self, loop_var: &str) -> String {
        if loop_var == "j" && self.has_var("m") {
            return "m".to_string();
        }
        if loop_var == "j" && self.has_var("cols") {
            return "cols".to_string();
        }
        if let Some(arr) = self.last_array() {
            if let Some(len) = &arr.arr_len {
                if !len.is_empty() {
                    if self.has_var("n") {
                        return "n".to_string();
                    }
                    return len.clone();
                }
            }
        }
        for pref in ["n", "len", "size", "count", "rows", "m", "N"] {
            if self.has_var(pref) || self.macros.iter().any(|m| m == pref) {
                return pref.to_string();
            }
        }
        if let Some(v) = self.last_int() {
            return v.name.clone();
        }
        "n".to_string()
    }
}

fn is_valid_c_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_c_keyword_simple(s: &str) -> bool {
    matches!(
        s,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "default"
            | "return"
            | "break"
            | "continue"
            | "goto"
            | "sizeof"
            | "typedef"
            | "struct"
            | "enum"
            | "union"
            | "int"
            | "char"
            | "float"
            | "double"
            | "void"
            | "long"
            | "short"
            | "unsigned"
            | "signed"
            | "const"
            | "static"
            | "extern"
            | "volatile"
            | "inline"
            | "bool"
    )
}

fn extract_param_var(
    param: &str,
    c_types: &[&str],
    vars: &mut Vec<SmartVar>,
    seen: &mut std::collections::HashSet<String>,
) {
    for &ty in c_types {
        if let Some(rest) = param.strip_prefix(ty) {
            if !rest.starts_with(' ') && !rest.starts_with('*') {
                continue;
            }
            let rhs = rest.trim();
            let is_ptr = rhs.starts_with('*');
            let clean = rhs.trim_start_matches('*').trim();
            let is_2d = clean.matches('[').count() >= 2;
            let is_array = clean.contains('[');
            let name = clean.split('[').next().unwrap_or("").trim();
            if is_valid_c_ident(name) && seen.insert(name.to_string()) {
                vars.push(SmartVar {
                    name: name.to_string(),
                    ty: ty.to_string(),
                    is_array,
                    is_2d,
                    is_ptr,
                    arr_len: None,
                });
            }
            return;
        }
    }
}

fn extract_decl_vars(
    scan_seg: &str,
    c_types: &[&str],
    structs: &[SmartStruct],
    vars: &mut Vec<SmartVar>,
    seen: &mut std::collections::HashSet<String>,
) {
    let mut matched_ty: Option<(String, &str)> = None;
    for &ty in c_types {
        if let Some(after_ty) = scan_seg.strip_prefix(ty) {
            if after_ty.starts_with(' ') || after_ty.starts_with('*') {
                matched_ty = Some((ty.to_string(), after_ty));
                break;
            }
        }
    }
    if matched_ty.is_none() {
        let s_seg = scan_seg
            .strip_prefix("struct ")
            .or_else(|| scan_seg.strip_prefix("union "))
            .unwrap_or(scan_seg);
        for st in structs {
            if let Some(after_ty) = s_seg.strip_prefix(&st.name) {
                if after_ty.starts_with(' ') || after_ty.starts_with('*') {
                    matched_ty = Some((st.name.clone(), after_ty));
                    break;
                }
            }
        }
    }
    let Some((ty, after_ty)) = matched_ty else {
        return;
    };
    let decl_part = after_ty.split(';').next().unwrap_or(after_ty);
    let decl_part = decl_part.split(')').next().unwrap_or(decl_part);
    if decl_part.contains('(') && !decl_part.contains('=') {
        return;
    }
    for item in decl_part.split(',') {
        let lhs = item.split('=').next().unwrap_or("").trim();
        let is_ptr = lhs.starts_with('*');
        let clean = lhs.trim_start_matches('*').trim();
        let is_2d = clean.matches('[').count() >= 2;
        let is_array = clean.contains('[');
        let arr_len = if is_array {
            clean
                .split_once('[')
                .and_then(|(_, r)| r.split_once(']'))
                .map(|(inside, _)| inside.trim().to_string())
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        let name = clean.split('[').next().unwrap_or("").trim();
        if is_valid_c_ident(name) && !is_c_keyword_simple(name) && seen.insert(name.to_string()) {
            vars.push(SmartVar {
                name: name.to_string(),
                ty: ty.clone(),
                is_array,
                is_2d,
                is_ptr,
                arr_len,
            });
        }
    }
}

fn c_fmt_spec(v: &SmartVar) -> &'static str {
    if (v.ty == "char" || v.ty == "const char") && (v.is_array || v.is_ptr) {
        "%s"
    } else if v.ty == "char" {
        "%c"
    } else if v.ty == "double" {
        "%lf"
    } else if v.ty == "long double" {
        "%Lf"
    } else if v.ty == "float" {
        "%f"
    } else if v.ty == "long long" {
        "%lld"
    } else if v.ty == "unsigned long long" {
        "%llu"
    } else if v.ty == "long" {
        "%ld"
    } else if v.ty == "unsigned long" {
        "%lu"
    } else if v.ty == "unsigned int" {
        "%u"
    } else if v.ty == "size_t" {
        "%zu"
    } else if v.is_ptr {
        "%p"
    } else {
        "%d"
    }
}

/// Scores how well `query` matches `trigger` (higher is better; 0 means no match).
/// Exact match (1000) > Prefix match (805..850) > Substring (400, len>=3) > Subsequence (200, len>=3).
fn smart_match_score(query: &str, trigger: &str) -> i32 {
    if query.is_empty() {
        return 0;
    }
    if trigger == query {
        return 1000;
    }
    if trigger.starts_with(query) {
        let diff = (trigger.len() as i32 - query.len() as i32).min(45);
        return 800 + (50 - diff).max(5);
    }
    if query.len() >= 3 && trigger.contains(query) {
        return 400;
    }
    if query.len() >= 3 {
        let mut qi = query.chars().peekable();
        for ch in trigger.chars() {
            if qi.peek() == Some(&ch) {
                qi.next();
            }
        }
        if qi.peek().is_none() {
            return 200;
        }
    }
    0
}

struct RankedSmartItem {
    score: i32,
    item: CompletionItem,
}

/// Generates tiered, context-aware C suggestions:
/// Basic everyday C essentials ALWAYS rank first, followed by live locals,
/// smart context-aware snippets, and advanced DSA/algorithm templates.
fn smart_ai_c_completions(text: &str, cursor_char: usize, prefix: &str) -> Vec<CompletionItem> {
    let q = prefix.trim().to_lowercase();
    if q.is_empty() || q.starts_with('#') {
        return Vec::new();
    }

    let ctx = SmartCodeContext::analyze(text, cursor_char);
    let mut ranked: Vec<RankedSmartItem> = Vec::new();

    let mut push = |tier: i32,
                    triggers: &[&str],
                    sub_priority: i32,
                    label: String,
                    raw_insert: String,
                    detail: String,
                    kind: CompKind,
                    header: Option<&'static str>,
                    cursor_back_raw: usize| {
        // Keep single-letter popups clean and focused on Basic essentials & Locals only
        if q.len() == 1 && tier <= TIER_ADVANCED {
            return;
        }
        let best = triggers
            .iter()
            .map(|t| smart_match_score(&q, t))
            .max()
            .unwrap_or(0);
        if best > 0 {
            // For 1-char queries on TIER_SMART, require exact or strong prefix match
            if q.len() == 1 && tier == TIER_SMART && best < 800 {
                return;
            }
            let (final_insert, adjusted_back) = if raw_insert.contains('\n') {
                c_intellisense::indent_snippet_with_cursor(
                    &raw_insert,
                    cursor_back_raw,
                    &ctx.cur_indent,
                )
            } else {
                (raw_insert, cursor_back_raw)
            };
            ranked.push(RankedSmartItem {
                score: best + tier + sub_priority,
                item: CompletionItem {
                    label,
                    insert: final_insert,
                    detail,
                    kind,
                    header,
                    cursor_back: adjusted_back,
                },
            });
        }
    };

    let lv = ctx.next_loop_var();
    let bound = ctx.smart_bound(lv);
    let arr_name = ctx
        .last_array()
        .map(|a| a.name.clone())
        .unwrap_or_else(|| "arr".to_string());
    let str_name = ctx
        .last_str()
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "str".to_string());

    // ══════════════════════════════════════════════════════════════════════════════
    // TIER 1: BASIC C ESSENTIALS (ALWAYS FIRST!)
    // Everyday C statements, loops, functions, structs, unions, enums, I/O & types
    // ══════════════════════════════════════════════════════════════════════════════

    // --- Basic I/O (`p` -> printf("%", ); | `sc` -> scanf("%", &); | `puts`, `getchar`, etc.) ---
    push(
        TIER_BASIC,
        &["p", "pr", "pri", "print", "printf", "pf"],
        45,
        "printf(\"%\", );".to_string(),
        "printf(\"%\", );".to_string(),
        "Basic formatted print".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        5, // Caret right after `%` inside `"%"`
    );
    push(
        TIER_BASIC,
        &["pln", "prln", "prnl", "println", "printf", "pr"],
        22,
        "printf(\"\\n\");".to_string(),
        "printf(\"\\n\");".to_string(),
        "Print text with newline".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        5, // Caret before `\n`
    );
    push(
        TIER_BASIC,
        &["sc", "sca", "scan", "scanf", "sf"],
        45,
        "scanf(\"%\", &);".to_string(),
        "scanf(\"%\", &);".to_string(),
        "Basic formatted input".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        5, // Caret right after `%` inside `"%"`
    );
    push(
        TIER_BASIC,
        &["puts", "pu"],
        20,
        "puts(\"\");".to_string(),
        "puts(\"\");".to_string(),
        "Print string + newline".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        3,
    );
    push(
        TIER_BASIC,
        &["putchar", "put", "pc"],
        15,
        "putchar('');".to_string(),
        "putchar('');".to_string(),
        "Print single character".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        3,
    );
    push(
        TIER_BASIC,
        &["getchar", "getc", "gc"],
        25,
        "getchar();".to_string(),
        "getchar();".to_string(),
        "Read single character".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_BASIC,
        &["fprintf", "fpr"],
        25,
        "fprintf(fp, \"%\\n\", );".to_string(),
        "fprintf(fp, \"%\\n\", );".to_string(),
        "Formatted file print".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        7,
    );
    push(
        TIER_BASIC,
        &["fscanf", "fsc"],
        25,
        "fscanf(fp, \"%\", &);".to_string(),
        "fscanf(fp, \"%\", &);".to_string(),
        "Formatted file input".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        5,
    );
    push(
        TIER_BASIC,
        &["sprintf", "spr"],
        20,
        "sprintf(buf, \"%\", );".to_string(),
        "sprintf(buf, \"%\", );".to_string(),
        "Format into string".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        5,
    );
    push(
        TIER_BASIC,
        &["snprintf", "snpr"],
        20,
        "snprintf(buf, sizeof(buf), \"%\", );".to_string(),
        "snprintf(buf, sizeof(buf), \"%\", );".to_string(),
        "Safe format into string".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        5,
    );

    // --- Basic Loops (`for` -> forward loop, `forr` -> reverse loop, `while`, `do`) ---
    push(
        TIER_BASIC,
        &["for", "fori", "for0", "forloop"],
        45,
        format!("for (int {lv} = 0; {lv} < {bound}; {lv}++)"),
        format!("for (int {lv} = 0; {lv} < {bound}; {lv}++) {{\n    \n}}"),
        "Basic for loop (0-based)".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["for1", "fori1", "for"],
        20,
        format!("for (int {lv} = 1; {lv} <= {bound}; {lv}++)"),
        format!("for (int {lv} = 1; {lv} <= {bound}; {lv}++) {{\n    \n}}"),
        "Basic for loop (1-based)".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["forr", "forrev", "rfor", "revfor"],
        45,
        format!("forr (int {lv} = {bound} - 1; {lv} >= 0; {lv}--)"),
        format!("for (int {lv} = {bound} - 1; {lv} >= 0; {lv}--) {{\n    \n}}"),
        "Reverse for loop (0-based)".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["forr1", "forr"],
        20,
        format!("forr1 (int {lv} = {bound}; {lv} >= 1; {lv}--)"),
        format!("for (int {lv} = {bound}; {lv} >= 1; {lv}--) {{\n    \n}}"),
        "Reverse for loop (1-based)".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["while", "wh"],
        40,
        "while () { ... }".to_string(),
        "while () {\n    \n}".to_string(),
        "Basic while loop".to_string(),
        CompKind::Snippet,
        None,
        9, // Caret inside `while (|)`
    );
    push(
        TIER_BASIC,
        &["do", "dowhile", "dowh"],
        40,
        "do { ... } while ();".to_string(),
        "do {\n    \n} while ();".to_string(),
        "Basic do-while loop".to_string(),
        CompKind::Snippet,
        None,
        12, // Caret inside `do { | }`
    );

    // --- Basic Conditionals & Control Flow (`if`, `ife`, `elif`, `else`, `switch`, `case`, `return`, `break`, `continue`) ---
    push(
        TIER_BASIC,
        &["if", "ifb"],
        45,
        "if () { ... }".to_string(),
        "if () {\n    \n}".to_string(),
        "Basic if statement".to_string(),
        CompKind::Snippet,
        None,
        9, // Caret inside `if (|)`
    );
    push(
        TIER_BASIC,
        &["ife", "ifelse", "ifels"],
        42,
        "if () { ... } else { ... }".to_string(),
        "if () {\n    \n} else {\n    \n}".to_string(),
        "Basic if / else block".to_string(),
        CompKind::Snippet,
        None,
        24, // Caret inside `if (|)`
    );
    push(
        TIER_BASIC,
        &["elif", "elseif"],
        40,
        "else if () { ... }".to_string(),
        "else if () {\n    \n}".to_string(),
        "Else-if branch".to_string(),
        CompKind::Snippet,
        None,
        9,
    );
    push(
        TIER_BASIC,
        &["else", "el"],
        40,
        "else { ... }".to_string(),
        "else {\n    \n}".to_string(),
        "Else block".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["switch", "sw"],
        42,
        "switch () { case ... }".to_string(),
        "switch () {\n    case 1:\n        \n        break;\n    default:\n        break;\n}"
            .to_string(),
        "Basic switch-case block".to_string(),
        CompKind::Snippet,
        None,
        66, // Caret inside `switch (|)`
    );
    push(
        TIER_BASIC,
        &["case", "ca"],
        35,
        "case 1: ... break;".to_string(),
        "case 1:\n    \n    break;".to_string(),
        "Switch case branch".to_string(),
        CompKind::Snippet,
        None,
        11,
    );
    push(
        TIER_BASIC,
        &["default", "defa"],
        35,
        "default: ... break;".to_string(),
        "default:\n    \n    break;".to_string(),
        "Switch default branch".to_string(),
        CompKind::Snippet,
        None,
        11,
    );
    let ret_stmt = if ctx.enclosing_ret == "void" {
        "return;".to_string()
    } else if ctx.enclosing_ret.contains('*') {
        "return NULL;".to_string()
    } else {
        "return 0;".to_string()
    };
    push(
        TIER_BASIC,
        &["return", "ret", "ret0"],
        42,
        ret_stmt.clone(),
        ret_stmt,
        format!("Return ({})", ctx.enclosing_ret),
        CompKind::Keyword,
        None,
        0,
    );
    let loop_boost = if ctx.in_loop { 48 } else { 35 };
    push(
        TIER_BASIC,
        &["break", "br"],
        loop_boost,
        "break;".to_string(),
        "break;".to_string(),
        "Exit loop or switch".to_string(),
        CompKind::Keyword,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["continue", "cont"],
        loop_boost,
        "continue;".to_string(),
        "continue;".to_string(),
        "Next loop iteration".to_string(),
        CompKind::Keyword,
        None,
        0,
    );

    // --- Basic Definitions (`func`, `struct`, `union`, `enum`, `typedef`, `main`) ---
    push(
        TIER_BASIC,
        &["func", "fn", "function"],
        45,
        "int func_name(int a, int b) { ... }".to_string(),
        "int func_name(int a, int b) {\n    \n    return 0;\n}".to_string(),
        "Basic function definition".to_string(),
        CompKind::Snippet,
        None,
        16, // Caret inside function body
    );
    push(
        TIER_BASIC,
        &["funcv", "vfunc", "voidfn", "func", "fn"],
        28,
        "void func_name(void) { ... }".to_string(),
        "void func_name(void) {\n    \n}".to_string(),
        "Void function definition".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["struct", "st"],
        45,
        "struct Name { ... };".to_string(),
        "struct Name {\n    int id;\n};".to_string(),
        "Basic struct definition".to_string(),
        CompKind::Snippet,
        None,
        3,
    );
    push(
        TIER_BASIC,
        &["tstruct", "typedefstruct", "struct"],
        28,
        "typedef struct Name { ... } Name;".to_string(),
        "typedef struct Name {\n    int id;\n} Name;".to_string(),
        "Typedef struct definition".to_string(),
        CompKind::Snippet,
        None,
        8,
    );
    push(
        TIER_BASIC,
        &["union", "uni", "un"],
        45,
        "union Name { ... };".to_string(),
        "union Name {\n    int i;\n    float f;\n};".to_string(),
        "Basic union definition".to_string(),
        CompKind::Snippet,
        None,
        3,
    );
    push(
        TIER_BASIC,
        &["tunion", "typedefunion", "union"],
        28,
        "typedef union Name { ... } Name;".to_string(),
        "typedef union Name {\n    int i;\n    float f;\n} Name;".to_string(),
        "Typedef union definition".to_string(),
        CompKind::Snippet,
        None,
        8,
    );
    push(
        TIER_BASIC,
        &["enum", "en"],
        45,
        "enum Name { ... };".to_string(),
        "enum Name {\n    ITEM_A,\n    ITEM_B\n};".to_string(),
        "Basic enum definition".to_string(),
        CompKind::Snippet,
        None,
        3,
    );
    push(
        TIER_BASIC,
        &["tenum", "typedefenum", "enum"],
        28,
        "typedef enum { ... } State;".to_string(),
        "typedef enum {\n    STATE_IDLE,\n    STATE_ACTIVE\n} State;".to_string(),
        "Typedef enum definition".to_string(),
        CompKind::Snippet,
        None,
        9,
    );
    push(
        TIER_BASIC,
        &["typedef", "td"],
        35,
        "typedef int MyType;".to_string(),
        "typedef int MyType;".to_string(),
        "Type alias declaration".to_string(),
        CompKind::Keyword,
        None,
        1,
    );
    if !ctx.has_main {
        push(
            TIER_BASIC,
            &["main", "cmain", "start"],
            48,
            "int main(void) { ... return 0; }".to_string(),
            "int main(void) {\n    \n    return 0;\n}".to_string(),
            "Program entry point".to_string(),
            CompKind::Snippet,
            Some("<stdio.h>"),
            16,
        );
        push(
            TIER_BASIC,
            &["maina", "mainargs", "argc"],
            30,
            "int main(int argc, char *argv[])".to_string(),
            "int main(int argc, char *argv[]) {\n    \n    return 0;\n}".to_string(),
            "Entry point with CLI args".to_string(),
            CompKind::Snippet,
            Some("<stdio.h>"),
            16,
        );
    }

    // --- Basic Declarations, Preprocessor & Core Stdlib Calls ---
    push(
        TIER_BASIC,
        &["arr", "array"],
        30,
        "int arr[100];".to_string(),
        "int arr[100];".to_string(),
        "Basic integer array".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["mat", "matrix"],
        25,
        "int mat[10][10];".to_string(),
        "int mat[10][10];".to_string(),
        "Basic 2D matrix array".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["str", "string", "chararr"],
        25,
        "char str[256];".to_string(),
        "char str[256];".to_string(),
        "Basic character string buffer".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_BASIC,
        &["ptr", "pointer"],
        25,
        "int *ptr = NULL;".to_string(),
        "int *ptr = NULL;".to_string(),
        "Basic pointer declaration".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["sizeof", "sz"],
        35,
        "sizeof()".to_string(),
        "sizeof()".to_string(),
        "Size of type or variable".to_string(),
        CompKind::Keyword,
        None,
        1,
    );
    push(
        TIER_BASIC,
        &["inc", "include"],
        40,
        "#include <stdio.h>".to_string(),
        "#include <stdio.h>".to_string(),
        "Include standard I/O header".to_string(),
        CompKind::Header,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["inc", "include", "incstd"],
        30,
        "#include <stdlib.h>".to_string(),
        "#include <stdlib.h>".to_string(),
        "Include standard library header".to_string(),
        CompKind::Header,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["inc", "include", "incstr"],
        25,
        "#include <string.h>".to_string(),
        "#include <string.h>".to_string(),
        "Include string header".to_string(),
        CompKind::Header,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["inc", "include", "incmath"],
        20,
        "#include <math.h>".to_string(),
        "#include <math.h>".to_string(),
        "Include math header".to_string(),
        CompKind::Header,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["def", "define"],
        38,
        "#define MAX 100".to_string(),
        "#define MAX 100".to_string(),
        "Preprocessor constant macro".to_string(),
        CompKind::Macro,
        None,
        0,
    );
    push(
        TIER_BASIC,
        &["strlen"],
        35,
        "strlen()".to_string(),
        "strlen()".to_string(),
        "Length of C string".to_string(),
        CompKind::Function,
        Some("<string.h>"),
        1,
    );
    push(
        TIER_BASIC,
        &["strcpy"],
        35,
        "strcpy(dst, src);".to_string(),
        "strcpy(dst, src);".to_string(),
        "Copy C string".to_string(),
        CompKind::Function,
        Some("<string.h>"),
        2,
    );
    push(
        TIER_BASIC,
        &["strcmp"],
        35,
        "strcmp(a, b) == 0".to_string(),
        "strcmp(a, b) == 0".to_string(),
        "Compare two C strings".to_string(),
        CompKind::Function,
        Some("<string.h>"),
        6,
    );
    push(
        TIER_BASIC,
        &["strcat"],
        32,
        "strcat(dst, src);".to_string(),
        "strcat(dst, src);".to_string(),
        "Concatenate C strings".to_string(),
        CompKind::Function,
        Some("<string.h>"),
        2,
    );
    push(
        TIER_BASIC,
        &["malloc", "mal"],
        38,
        format!("(int *)malloc({bound} * sizeof(int));"),
        format!("(int *)malloc((size_t){bound} * sizeof(int));"),
        "Basic heap allocation".to_string(),
        CompKind::Function,
        Some("<stdlib.h>"),
        0,
    );
    push(
        TIER_BASIC,
        &["calloc", "cal"],
        35,
        format!("(int *)calloc({bound}, sizeof(int));"),
        format!("(int *)calloc((size_t){bound}, sizeof(int));"),
        "Basic zero-init allocation".to_string(),
        CompKind::Function,
        Some("<stdlib.h>"),
        0,
    );
    push(
        TIER_BASIC,
        &["free", "fre"],
        38,
        "free(ptr);".to_string(),
        "free(ptr);".to_string(),
        "Free heap memory".to_string(),
        CompKind::Function,
        Some("<stdlib.h>"),
        2,
    );
    push(
        TIER_BASIC,
        &["fopen", "fop"],
        35,
        "FILE *fp = fopen(\"file.txt\", \"r\");".to_string(),
        "FILE *fp = fopen(\"file.txt\", \"r\");".to_string(),
        "Basic file open".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_BASIC,
        &["fclose", "fcl"],
        35,
        "fclose(fp);".to_string(),
        "fclose(fp);".to_string(),
        "Close file stream".to_string(),
        CompKind::Function,
        Some("<stdio.h>"),
        2,
    );
    push(
        TIER_BASIC,
        &["sqrt"],
        32,
        "sqrt()".to_string(),
        "sqrt()".to_string(),
        "Square root".to_string(),
        CompKind::Function,
        Some("<math.h>"),
        1,
    );
    push(
        TIER_BASIC,
        &["pow"],
        32,
        "pow(base, exp)".to_string(),
        "pow(base, exp)".to_string(),
        "Power base^exp".to_string(),
        CompKind::Function,
        Some("<math.h>"),
        1,
    );

    // ══════════════════════════════════════════════════════════════════════════════
    // TIER 3: SMART CONTEXT-AWARE SUGGESTIONS (TAILORED TO YOUR LIVE CODE)
    // Shown right below Basic essentials — or #1 when explicitly triggered!
    // ══════════════════════════════════════════════════════════════════════════════
    let rows_b = if ctx.has_var("rows") {
        "rows"
    } else if ctx.has_var("n") {
        "n"
    } else {
        "n"
    };
    let cols_b = if ctx.has_var("cols") {
        "cols"
    } else if ctx.has_var("m") {
        "m"
    } else {
        rows_b
    };

    // Smart nested 2D, string & step loops
    push(
        TIER_SMART,
        &["for2", "for2d", "forij", "nestedfor", "matrixloop"],
        35,
        format!("for2d (i < {rows_b}, j < {cols_b})"),
        format!(
            "for (int i = 0; i < {rows_b}; i++) {{\n    for (int j = 0; j < {cols_b}; j++) {{\n        \n    }}\n}}"
        ),
        "Smart 2D nested loop".to_string(),
        CompKind::Snippet,
        None,
        8,
    );
    push(
        TIER_SMART,
        &["fors", "forstr", "forchar"],
        30,
        format!("forstr ({str_name}[{lv}] != '\\0')"),
        format!("for (int {lv} = 0; {str_name}[{lv}] != '\\0'; {lv}++) {{\n    \n}}"),
        format!("Smart string loop ({str_name})"),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_SMART,
        &["forstep", "forinc", "foreven"],
        20,
        format!("forstep ({lv} = 0; {lv} < {bound}; {lv} += 2)"),
        format!("for (int {lv} = 0; {lv} < {bound}; {lv} += 2) {{\n    \n}}"),
        "For loop with step +2".to_string(),
        CompKind::Snippet,
        None,
        2,
    );
    push(
        TIER_SMART,
        &["whilet", "while1", "inf", "forever"],
        25,
        "while (1) { ... }".to_string(),
        "while (1) {\n    \n}".to_string(),
        "Infinite loop".to_string(),
        CompKind::Snippet,
        None,
        2,
    );

    // Smart function variants (array param, prototype)
    push(
        TIER_SMART,
        &["funca", "arrfn", "func"],
        20,
        "int func_name(int arr[], int n) { ... }".to_string(),
        "int func_name(int arr[], int n) {\n    \n    return 0;\n}".to_string(),
        "Array-processing function".to_string(),
        CompKind::Snippet,
        None,
        16,
    );
    push(
        TIER_SMART,
        &["proto", "fproto", "func"],
        10,
        "int func_name(int a, int b);".to_string(),
        "int func_name(int a, int b);".to_string(),
        "Function prototype declaration".to_string(),
        CompKind::Snippet,
        None,
        0,
    );

    // Smart variable-aware printf / scanf / debug / fgets
    if let Some(v) = ctx.last_int() {
        let fmt = c_fmt_spec(v);
        push(
            TIER_SMART,
            &["printf", "pr", "prd"],
            35,
            format!("printf(\"{fmt}\\n\", {});", v.name),
            format!("printf(\"{fmt}\\n\", {});", v.name),
            format!("Smart print {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
        push(
            TIER_SMART,
            &["dbg", "debug", "prdbg"],
            35,
            format!("printf(\"{} = {fmt}\\n\", {});", v.name, v.name),
            format!("printf(\"{} = {fmt}\\n\", {});", v.name, v.name),
            format!("Debug print {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
        push(
            TIER_SMART,
            &["scanf", "sc", "scd"],
            35,
            format!("scanf(\"{fmt}\", &{});", v.name),
            format!("scanf(\"{fmt}\", &{});", v.name),
            format!("Smart read {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
    }
    if let Some((v1, v2)) = ctx.two_ints() {
        let f1 = c_fmt_spec(v1);
        let f2 = c_fmt_spec(v2);
        push(
            TIER_SMART,
            &["scanf2", "sc2", "scanf", "sc"],
            25,
            format!("scanf(\"{f1} {f2}\", &{}, &{});", v1.name, v2.name),
            format!("scanf(\"{f1} {f2}\", &{}, &{});", v1.name, v2.name),
            format!("Smart read {} and {}", v1.name, v2.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
    }
    if let Some(v) = ctx.last_str() {
        push(
            TIER_SMART,
            &["printf", "pr", "prs"],
            30,
            format!("printf(\"%s\\n\", {});", v.name),
            format!("printf(\"%s\\n\", {});", v.name),
            format!("Smart print string {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
        push(
            TIER_SMART,
            &["scanf", "sc", "scs"],
            30,
            format!("scanf(\"%s\", {});", v.name),
            format!("scanf(\"%s\", {});", v.name),
            format!("Smart read string {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
        push(
            TIER_SMART,
            &["fgets", "fget", "readline", "getline"],
            35,
            format!("fgets({}, sizeof({}), stdin) + strip \\n", v.name, v.name),
            format!(
                "fgets({}, sizeof({}), stdin);\n{}[strcspn({}, \"\\n\")] = '\\0';",
                v.name, v.name, v.name, v.name
            ),
            "Safe line input".to_string(),
            CompKind::Snippet,
            Some("<string.h>"),
            0,
        );
    }
    if let Some(v) = ctx.last_float() {
        let fmt = c_fmt_spec(v);
        push(
            TIER_SMART,
            &["printf", "pr", "prf"],
            28,
            format!("printf(\"%.2f\\n\", {});", v.name),
            format!("printf(\"%.2f\\n\", {});", v.name),
            format!("Smart print float {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
        push(
            TIER_SMART,
            &["scanf", "sc", "scf"],
            28,
            format!("scanf(\"{fmt}\", &{});", v.name),
            format!("scanf(\"{fmt}\", &{});", v.name),
            format!("Smart read float {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
    }
    if let Some(v) = ctx.last_char() {
        push(
            TIER_SMART,
            &["scanf", "sc", "scc"],
            25,
            format!("scanf(\" %c\", &{});", v.name),
            format!("scanf(\" %c\", &{});", v.name),
            format!("Smart read char {}", v.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
    }

    // Smart array I/O helpers (`prarr`, `scarr`, `prmat`)
    push(
        TIER_SMART,
        &["prarr", "printarr", "printarray", "parr"],
        35,
        format!("prarr (print {arr_name}[0..{bound}-1])"),
        format!(
            "for (int {lv} = 0; {lv} < {bound}; {lv}++) {{\n    printf(\"%d%c\", {arr_name}[{lv}], {lv} + 1 == {bound} ? '\\n' : ' ');\n}}"
        ),
        format!("Print array {arr_name}"),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_SMART,
        &["scarr", "scanarr", "readarr", "inputarr"],
        35,
        format!("scarr (read {arr_name}[0..{bound}-1])"),
        format!(
            "for (int {lv} = 0; {lv} < {bound}; {lv}++) {{\n    scanf(\"%d\", &{arr_name}[{lv}]);\n}}"
        ),
        format!("Read array {arr_name}"),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    if let Some(mat) = ctx.last_2d_array() {
        push(
            TIER_SMART,
            &["prmat", "printmat", "printmatrix"],
            35,
            format!("prmat (print {}[{rows_b}][{cols_b}])", mat.name),
            format!(
                "for (int i = 0; i < {rows_b}; i++) {{\n    for (int j = 0; j < {cols_b}; j++) {{\n        printf(\"%d \", {}[i][j]);\n    }}\n    printf(\"\\n\");\n}}",
                mat.name
            ),
            format!("Print 2D matrix {}", mat.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
    }

    // Smart memory & file safety blocks (ranked right after basic 1-liners)
    push(
        TIER_SMART,
        &["malloc", "dynarr", "alloc"],
        25,
        format!("int *arr = malloc({bound} * sizeof(int)) + NULL check"),
        format!(
            "int *arr = (int *)malloc((size_t){bound} * sizeof(int));\nif (!arr) {{\n    perror(\"malloc\");\n    return 1;\n}}"
        ),
        "Safe dynamic int array".to_string(),
        CompKind::Snippet,
        Some("<stdlib.h>"),
        0,
    );
    if let Some(st) = ctx.structs.last() {
        let sn = &st.name;
        let field_count = st.fields.len();
        push(
            TIER_SMART,
            &["malloc", "new", "alloc"],
            30,
            format!("{sn} *node = malloc(sizeof({sn}))"),
            format!("{sn} *node = ({sn} *)malloc(sizeof({sn}));\nif (!node) return NULL;"),
            format!("Allocate struct {sn} ({field_count} fields)"),
            CompKind::Snippet,
            Some("<stdlib.h>"),
            0,
        );
        if !st.fields.is_empty() {
            let init_fields: String = st
                .fields
                .iter()
                .map(|(fname, _)| format!(".{fname} = 0"))
                .collect::<Vec<_>>()
                .join(", ");
            let sn_low = sn.to_lowercase();
            push(
                TIER_SMART,
                &[sn_low.as_str(), "init", "structinit"],
                25,
                format!("{sn} item = {{ {init_fields} }};"),
                format!("{sn} item = {{ {init_fields} }};"),
                format!("Initialize {sn}"),
                CompKind::Snippet,
                None,
                0,
            );
        }
    }
    push(
        TIER_SMART,
        &["calloc", "zalloc"],
        25,
        format!("int *arr = calloc({bound}, sizeof(int)) + check"),
        format!("int *arr = (int *)calloc((size_t){bound}, sizeof(int));\nif (!arr) return 1;"),
        "Safe zero-init array".to_string(),
        CompKind::Snippet,
        Some("<stdlib.h>"),
        0,
    );
    push(
        TIER_SMART,
        &["realloc", "real"],
        25,
        "realloc with safe temp pointer".to_string(),
        "int *tmp = (int *)realloc(arr, new_cap * sizeof(int));\nif (tmp) arr = tmp;".to_string(),
        "Safe realloc pattern".to_string(),
        CompKind::Snippet,
        Some("<stdlib.h>"),
        0,
    );
    if let Some(ptr) = ctx.last_heap_ptr() {
        push(
            TIER_SMART,
            &["free", "fre"],
            30,
            format!("free({}); {} = NULL;", ptr.name, ptr.name),
            format!("free({});\n{} = NULL;", ptr.name, ptr.name),
            format!("Safe free {}", ptr.name),
            CompKind::Snippet,
            Some("<stdlib.h>"),
            0,
        );
    }
    push(
        TIER_SMART,
        &["arrlen", "sizeofarr"],
        30,
        format!("sizeof({arr_name}) / sizeof({arr_name}[0])"),
        format!("size_t len = sizeof({arr_name}) / sizeof({arr_name}[0]);"),
        format!("Length of {arr_name}"),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_SMART,
        &["memset", "memz", "zero"],
        25,
        format!("memset({arr_name}, 0, sizeof({arr_name}));"),
        format!("memset({arr_name}, 0, sizeof({arr_name}));"),
        format!("Zero-fill {arr_name}"),
        CompKind::Snippet,
        Some("<string.h>"),
        0,
    );
    push(
        TIER_SMART,
        &["fopen", "fileopen", "readfile"],
        25,
        "FILE *fp = fopen(..., \"r\") + NULL check".to_string(),
        "FILE *fp = fopen(\"input.txt\", \"r\");\nif (!fp) {\n    perror(\"fopen\");\n    return 1;\n}\n\nfclose(fp);"
            .to_string(),
        "Safe file open & close".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        12,
    );
    push(
        TIER_SMART,
        &["fwrite", "filewrite", "fopw"],
        25,
        "FILE *fp = fopen(..., \"w\") + NULL check".to_string(),
        "FILE *fp = fopen(\"output.txt\", \"w\");\nif (!fp) {\n    perror(\"fopen\");\n    return 1;\n}\nfprintf(fp, \"\\n\");\nfclose(fp);"
            .to_string(),
        "Safe file write".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    if let Some(fp) = ctx.last_file_ptr() {
        push(
            TIER_SMART,
            &["freadline", "fgets", "fread", "floop"],
            30,
            format!("while (fgets(line, sizeof(line), {}))", fp.name),
            format!(
                "char line[256];\nwhile (fgets(line, sizeof(line), {})) {{\n    \n}}",
                fp.name
            ),
            format!("Read lines from {}", fp.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            2,
        );
        push(
            TIER_SMART,
            &["fclose", "fcl"],
            30,
            format!("fclose({});", fp.name),
            format!("fclose({});", fp.name),
            format!("Close {}", fp.name),
            CompKind::Snippet,
            Some("<stdio.h>"),
            0,
        );
    }

    // ══════════════════════════════════════════════════════════════════════════════
    // TIER 4: ADVANCED DSA, ALGORITHMS & DATA STRUCTURES
    // Ranked below Basic & Smart — jumps to #1 when explicitly typed (e.g. `bsearch`, `gcd`, `llnode`)
    // ══════════════════════════════════════════════════════════════════════════════
    if let Some((v1, v2)) = ctx.two_ints() {
        push(
            TIER_ADVANCED,
            &["swap", "swp"],
            30,
            format!("swap({}, {})  [Advanced]", v1.name, v2.name),
            format!(
                "int tmp = {};\n{} = {};\n{} = tmp;",
                v1.name, v1.name, v2.name, v2.name
            ),
            format!("Swap {} and {}", v1.name, v2.name),
            CompKind::Snippet,
            None,
            0,
        );
    }
    push(
        TIER_ADVANCED,
        &["swapfn", "swap"],
        20,
        "void swap(int *a, int *b)  [Advanced]".to_string(),
        "void swap(int *a, int *b) {\n    int tmp = *a;\n    *a = *b;\n    *b = tmp;\n}"
            .to_string(),
        "Swap helper function".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["bsearch", "binsearch", "binarysearch"],
        35,
        format!("Binary Search on {arr_name}[0..{bound}-1]"),
        format!(
            "int lo = 0, hi = {bound} - 1, found = -1;\nwhile (lo <= hi) {{\n    int mid = lo + (hi - lo) / 2;\n    if ({arr_name}[mid] == target) {{\n        found = mid;\n        break;\n    }} else if ({arr_name}[mid] < target) {{\n        lo = mid + 1;\n    }} else {{\n        hi = mid - 1;\n    }}\n}}"
        ),
        "O(log n) Binary Search".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["qsort", "sort"],
        30,
        format!("qsort({arr_name}, {bound}, sizeof(int), cmp_int)"),
        format!("qsort({arr_name}, (size_t){bound}, sizeof({arr_name}[0]), cmp_int);"),
        "Standard library quicksort".to_string(),
        CompKind::Snippet,
        Some("<stdlib.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["cmpint", "comparator", "qsortcmp"],
        30,
        "int cmp_int(const void *a, const void *b)".to_string(),
        "int cmp_int(const void *a, const void *b) {\n    int x = *(const int *)a, y = *(const int *)b;\n    return (x > y) - (x < y);\n}"
            .to_string(),
        "qsort int comparator".to_string(),
        CompKind::Snippet,
        Some("<stdlib.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["bsort", "bubblesort"],
        25,
        format!("Bubble Sort on {arr_name}"),
        format!(
            "for (int i = 0; i < {bound} - 1; i++) {{\n    for (int j = 0; j < {bound} - 1 - i; j++) {{\n        if ({arr_name}[j] > {arr_name}[j + 1]) {{\n            int tmp = {arr_name}[j];\n            {arr_name}[j] = {arr_name}[j + 1];\n            {arr_name}[j + 1] = tmp;\n        }}\n    }}\n}}"
        ),
        "Bubble Sort O(n^2)".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["isort", "insertionsort"],
        25,
        format!("Insertion Sort on {arr_name}"),
        format!(
            "for (int i = 1; i < {bound}; i++) {{\n    int key = {arr_name}[i], j = i - 1;\n    while (j >= 0 && {arr_name}[j] > key) {{\n        {arr_name}[j + 1] = {arr_name}[j];\n        j--;\n    }}\n    {arr_name}[j + 1] = key;\n}}"
        ),
        "Insertion Sort".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["revarr", "reversearr"],
        30,
        format!("Reverse {arr_name}[0..{bound}-1] in-place"),
        format!(
            "for (int l = 0, r = {bound} - 1; l < r; l++, r--) {{\n    int tmp = {arr_name}[l];\n    {arr_name}[l] = {arr_name}[r];\n    {arr_name}[r] = tmp;\n}}"
        ),
        "In-place array reverse".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["sumarr", "arrsum"],
        25,
        format!("Sum elements of {arr_name}"),
        format!(
            "long long sum = 0;\nfor (int {lv} = 0; {lv} < {bound}; {lv}++) {{\n    sum += {arr_name}[{lv}];\n}}"
        ),
        "Array sum loop".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["maxarr", "arrmax"],
        25,
        format!("Find max element in {arr_name}"),
        format!(
            "int mx = {arr_name}[0];\nfor (int {lv} = 1; {lv} < {bound}; {lv}++) {{\n    if ({arr_name}[{lv}] > mx) mx = {arr_name}[{lv}];\n}}"
        ),
        "Array maximum".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["minarr", "arrmin"],
        25,
        format!("Find min element in {arr_name}"),
        format!(
            "int mn = {arr_name}[0];\nfor (int {lv} = 1; {lv} < {bound}; {lv}++) {{\n    if ({arr_name}[{lv}] < mn) mn = {arr_name}[{lv}];\n}}"
        ),
        "Array minimum".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["strrev", "reversestr"],
        30,
        format!("Reverse string {str_name} in-place"),
        format!(
            "for (size_t l = 0, r = strlen({str_name}); l + 1 < r; l++, r--) {{\n    char tmp = {str_name}[l];\n    {str_name}[l] = {str_name}[r - 1];\n    {str_name}[r - 1] = tmp;\n}}"
        ),
        "In-place string reverse".to_string(),
        CompKind::Snippet,
        Some("<string.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["gcd", "hcf"],
        35,
        "int gcd(int a, int b)  // Euclidean".to_string(),
        "int gcd(int a, int b) {\n    while (b != 0) {\n        int t = a % b;\n        a = b;\n        b = t;\n    }\n    return a;\n}"
            .to_string(),
        "Euclidean GCD".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["lcm"],
        30,
        "long long lcm(long long a, long long b)".to_string(),
        "long long lcm(long long a, long long b) {\n    return (a / gcd((int)a, (int)b)) * b;\n}"
            .to_string(),
        "Least Common Multiple".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["isprime", "prime"],
        35,
        "bool is_prime(int n)".to_string(),
        "bool is_prime(int n) {\n    if (n < 2) return false;\n    for (int i = 2; i * i <= n; i++) {\n        if (n % i == 0) return false;\n    }\n    return true;\n}"
            .to_string(),
        "O(sqrt(n)) primality test".to_string(),
        CompKind::Snippet,
        Some("<stdbool.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["fastpow", "modpow", "binpow"],
        30,
        "long long fast_pow(long long base, long long exp)".to_string(),
        "long long fast_pow(long long base, long long exp) {\n    long long res = 1;\n    while (exp > 0) {\n        if (exp & 1) res *= base;\n        base *= base;\n        exp >>= 1;\n    }\n    return res;\n}"
            .to_string(),
        "Binary exponentiation".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["fib", "fibonacci"],
        25,
        "long long fib(int n)  // iterative".to_string(),
        "long long fib(int n) {\n    if (n <= 1) return n;\n    long long a = 0, b = 1;\n    for (int i = 2; i <= n; i++) {\n        long long c = a + b;\n        a = b;\n        b = c;\n    }\n    return b;\n}"
            .to_string(),
        "Iterative Fibonacci".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["fact", "factorial"],
        25,
        "long long factorial(int n)".to_string(),
        "long long factorial(int n) {\n    long long res = 1;\n    for (int i = 2; i <= n; i++) res *= i;\n    return res;\n}"
            .to_string(),
        "Iterative factorial".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["llnode", "linkedlist", "listnode"],
        30,
        "typedef struct Node { int data; Node *next; }".to_string(),
        "typedef struct Node {\n    int data;\n    struct Node *next;\n} Node;\n\nNode *create_node(int data) {\n    Node *n = (Node *)malloc(sizeof(Node));\n    if (n) { n->data = data; n->next = NULL; }\n    return n;\n}"
            .to_string(),
        "Singly Linked List node".to_string(),
        CompKind::Snippet,
        Some("<stdlib.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["bstnode", "treenode", "btree"],
        30,
        "typedef struct TreeNode { int val; left, right }".to_string(),
        "typedef struct TreeNode {\n    int val;\n    struct TreeNode *left;\n    struct TreeNode *right;\n} TreeNode;"
            .to_string(),
        "Binary Tree / BST node".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["stack", "intstack"],
        25,
        "typedef struct { int data[1024]; int top; } Stack;".to_string(),
        "typedef struct {\n    int data[1024];\n    int top;\n} Stack;\n\nvoid push(Stack *s, int x) { s->data[s->top++] = x; }\nint pop(Stack *s) { return s->data[--s->top]; }"
            .to_string(),
        "Array-based Stack".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["queue", "intqueue"],
        25,
        "typedef struct { int data[1024]; int front, rear; } Queue;".to_string(),
        "typedef struct {\n    int data[1024];\n    int front, rear;\n} Queue;"
            .to_string(),
        "Array-based Queue".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["ispow2", "pow2"],
        25,
        "(n > 0) && ((n & (n - 1)) == 0)".to_string(),
        format!("({bound} > 0 && ({bound} & ({bound} - 1)) == 0)"),
        "Check power of 2".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["rand", "srand", "random"],
        25,
        "srand((unsigned)time(NULL));".to_string(),
        "srand((unsigned)time(NULL));\nint r = rand() % 100;".to_string(),
        "Seeded random number".to_string(),
        CompKind::Snippet,
        Some("<time.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["guard", "ifndef"],
        25,
        "#ifndef HEADER_H ... #endif".to_string(),
        "#ifndef HEADER_H\n#define HEADER_H\n\n\n#endif".to_string(),
        "Header include guard".to_string(),
        CompKind::Snippet,
        None,
        7,
    );


    // ── MATRIX 1D / 2D / 3D (INITIALIZE + USER INPUT + PRINT + OPERATIONS) ──
    push(
        TIER_ADVANCED,
        &["matrix1d", "mat1d", "arr1d", "array1d", "arrfull"],
        38,
        "matrix1d (init + input + print 1D array)".to_string(),
        "int n;\nprintf(\"Enter size: \");\nscanf(\"%d\", &n);\nint arr[n];\nprintf(\"Enter %d elements: \", n);\nfor (int i = 0; i < n; i++) {\n    scanf(\"%d\", &arr[i]);\n}\nprintf(\"Array: \");\nfor (int i = 0; i < n; i++) {\n    printf(\"%d \", arr[i]);\n}\nprintf(\"\\n\");".to_string(),
        "1D array: init, input & print".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["matrix2d", "mat2d", "arr2d", "array2d", "matfull"],
        40,
        "matrix2d (init + input + print 2D matrix)".to_string(),
        "int rows, cols;\nprintf(\"Enter rows and cols: \");\nscanf(\"%d %d\", &rows, &cols);\nint mat[rows][cols];\nprintf(\"Enter matrix elements:\\n\");\nfor (int i = 0; i < rows; i++) {\n    for (int j = 0; j < cols; j++) {\n        scanf(\"%d\", &mat[i][j]);\n    }\n}\nprintf(\"Matrix:\\n\");\nfor (int i = 0; i < rows; i++) {\n    for (int j = 0; j < cols; j++) {\n        printf(\"%d \", mat[i][j]);\n    }\n    printf(\"\\n\");\n}".to_string(),
        "2D matrix: init, input & print".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["matrix3d", "mat3d", "arr3d", "array3d"],
        38,
        "matrix3d (init + input + print 3D matrix)".to_string(),
        "int d, r, c;\nprintf(\"Enter depth, rows, cols: \");\nscanf(\"%d %d %d\", &d, &r, &c);\nint mat[d][r][c];\nfor (int k = 0; k < d; k++) {\n    for (int i = 0; i < r; i++) {\n        for (int j = 0; j < c; j++) {\n            scanf(\"%d\", &mat[k][i][j]);\n        }\n    }\n}\nfor (int k = 0; k < d; k++) {\n    printf(\"Layer %d:\\n\", k);\n    for (int i = 0; i < r; i++) {\n        for (int j = 0; j < c; j++) {\n            printf(\"%d \", mat[k][i][j]);\n        }\n        printf(\"\\n\");\n    }\n}".to_string(),
        "3D matrix: init, input & print".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["matadd", "matrixadd", "addmat"],
        30,
        "matadd (add two 2D matrices A + B)".to_string(),
        "for (int i = 0; i < rows; i++) {\n    for (int j = 0; j < cols; j++) {\n        C[i][j] = A[i][j] + B[i][j];\n    }\n}".to_string(),
        "2D matrix addition".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["matmul", "matrixmul", "mulmat"],
        32,
        "matmul (multiply 2D matrices A x B)".to_string(),
        "for (int i = 0; i < r1; i++) {\n    for (int j = 0; j < c2; j++) {\n        C[i][j] = 0;\n        for (int k = 0; k < c1; k++) {\n            C[i][j] += A[i][k] * B[k][j];\n        }\n    }\n}".to_string(),
        "2D matrix multiplication".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["mattrans", "transpose", "matrixtrans"],
        30,
        "mattrans (transpose 2D matrix)".to_string(),
        "for (int i = 0; i < rows; i++) {\n    for (int j = 0; j < cols; j++) {\n        T[j][i] = mat[i][j];\n    }\n}".to_string(),
        "Transpose 2D matrix".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["matdiag", "diagsum", "matrixdiag"],
        28,
        "matdiag (primary & secondary diagonal sums)".to_string(),
        "int main_diag = 0, sec_diag = 0;\nfor (int i = 0; i < n; i++) {\n    main_diag += mat[i][i];\n    sec_diag += mat[i][n - 1 - i];\n}\nprintf(\"Main = %d, Secondary = %d\\n\", main_diag, sec_diag);".to_string(),
        "Square matrix diagonal sums".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );

    // ── FIND DUPLICATES (STRING, STRING ARRAY, NUMBER ARRAY) ──
    push(
        TIER_ADVANCED,
        &["dupstr", "finddupstr", "strdupfind", "dupchar"],
        38,
        format!("dupstr (find duplicate chars in {str_name})"),
        format!(
            "int freq[256] = {{0}};\nfor (int i = 0; {str_name}[i] != '\\0'; i++) {{\n    freq[(unsigned char){str_name}[i]]++;\n}}\nprintf(\"Duplicate chars: \");\nfor (int i = 0; i < 256; i++) {{\n    if (freq[i] > 1) printf(\"%c(%d) \", (char)i, freq[i]);\n}}\nprintf(\"\\n\");"
        ),
        "Find duplicate characters in string".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["dupstrarr", "finddupstrarr", "dupwords", "finddupwords"],
        38,
        "dupstrarr (find duplicate strings in string array)".to_string(),
        "int seen[n];\nfor (int i = 0; i < n; i++) seen[i] = 0;\nprintf(\"Duplicate strings:\\n\");\nfor (int i = 0; i < n; i++) {\n    if (seen[i]) continue;\n    int count = 1;\n    for (int j = i + 1; j < n; j++) {\n        if (strcmp(words[i], words[j]) == 0) {\n            seen[j] = 1;\n            count++;\n        }\n    }\n    if (count > 1) printf(\"%s (%d times)\\n\", words[i], count);\n}".to_string(),
        "Find duplicate strings in array".to_string(),
        CompKind::Snippet,
        Some("<string.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["duparr", "findduparr", "dupnum", "finddup", "finddupnum"],
        40,
        format!("duparr (find duplicate numbers in {arr_name})"),
        format!(
            "int visited[{bound}];\nfor (int i = 0; i < {bound}; i++) visited[i] = 0;\nprintf(\"Duplicates: \");\nfor (int i = 0; i < {bound}; i++) {{\n    if (visited[i]) continue;\n    int count = 1;\n    for (int j = i + 1; j < {bound}; j++) {{\n        if ({arr_name}[i] == {arr_name}[j]) {{\n            visited[j] = 1;\n            count++;\n        }}\n    }}\n    if (count > 1) printf(\"%d \", {arr_name}[i]);\n}}\nprintf(\"\\n\");"
        ),
        "Find duplicate numbers in array".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );

    // ── REMOVE DUPLICATES (STRING, STRING ARRAY, NUMBER ARRAY) ──
    push(
        TIER_ADVANCED,
        &["remdupstr", "rmdupstr", "dedupstr", "removedupstr"],
        38,
        format!("remdupstr (remove duplicate chars in {str_name})"),
        format!(
            "int seen[256] = {{0}}, w = 0;\nfor (int i = 0; {str_name}[i] != '\\0'; i++) {{\n    unsigned char ch = (unsigned char){str_name}[i];\n    if (!seen[ch]) {{\n        seen[ch] = 1;\n        {str_name}[w++] = {str_name}[i];\n    }}\n}}\n{str_name}[w] = '\\0';"
        ),
        "Remove duplicate chars from string".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["remdupstrarr", "rmdupstrarr", "dedupstrarr", "removedupstrarr"],
        38,
        "remdupstrarr (remove duplicate strings in array)".to_string(),
        "int new_n = 0;\nfor (int i = 0; i < n; i++) {\n    int dup = 0;\n    for (int j = 0; j < new_n; j++) {\n        if (strcmp(words[i], words[j]) == 0) {\n            dup = 1;\n            break;\n        }\n    }\n    if (!dup) {\n        if (new_n != i) strcpy(words[new_n], words[i]);\n        new_n++;\n    }\n}\nn = new_n;".to_string(),
        "Remove duplicate strings in-place".to_string(),
        CompKind::Snippet,
        Some("<string.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["remduparr", "rmduparr", "remdupnum", "deduparr", "remdup", "removedup"],
        40,
        format!("remduparr (remove duplicate numbers in {arr_name})"),
        format!(
            "int new_n = 0;\nfor (int i = 0; i < {bound}; i++) {{\n    int dup = 0;\n    for (int j = 0; j < new_n; j++) {{\n        if ({arr_name}[i] == {arr_name}[j]) {{\n            dup = 1;\n            break;\n        }}\n    }}\n    if (!dup) {{\n        {arr_name}[new_n++] = {arr_name}[i];\n    }}\n}}\n{bound} = new_n;"
        ),
        "Remove duplicate numbers in-place".to_string(),
        CompKind::Snippet,
        None,
        0,
    );

    // ── PRIME & NUMBER THEORY SUITE ──
    push(
        TIER_ADVANCED,
        &["primerange", "primes", "printprimes", "allprimes"],
        34,
        format!("primerange (print all primes 2..{bound})"),
        format!(
            "for (int num = 2; num <= {bound}; num++) {{\n    int prime = 1;\n    for (int d = 2; d * d <= num; d++) {{\n        if (num % d == 0) {{ prime = 0; break; }}\n    }}\n    if (prime) printf(\"%d \", num);\n}}\nprintf(\"\\n\");"
        ),
        "Print all prime numbers up to n".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["sieve", "primesieve", "eratosthenes"],
        34,
        format!("sieve (Sieve of Eratosthenes up to {bound})"),
        format!(
            "bool is_p[{bound} + 1];\nfor (int i = 0; i <= {bound}; i++) is_p[i] = true;\nis_p[0] = is_p[1] = false;\nfor (int p = 2; p * p <= {bound}; p++) {{\n    if (is_p[p]) {{\n        for (int m = p * p; m <= {bound}; m += p) is_p[m] = false;\n    }}\n}}\nfor (int i = 2; i <= {bound}; i++) if (is_p[i]) printf(\"%d \", i);\nprintf(\"\\n\");"
        ),
        "Sieve of Eratosthenes".to_string(),
        CompKind::Snippet,
        Some("<stdbool.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["primefactors", "pfact", "factorize"],
        30,
        "primefactors (print prime factorization)".to_string(),
        "int temp = n;\nfor (int d = 2; d * d <= temp; d++) {\n    while (temp % d == 0) {\n        printf(\"%d \", d);\n        temp /= d;\n    }\n}\nif (temp > 1) printf(\"%d\", temp);\nprintf(\"\\n\");".to_string(),
        "Prime factorization of n".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["revnum", "reversenum", "numrev"],
        30,
        "revnum (reverse digits of integer)".to_string(),
        "int rev = 0, temp = n;\nwhile (temp != 0) {\n    rev = rev * 10 + (temp % 10);\n    temp /= 10;\n}".to_string(),
        "Reverse integer digits".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["palnum", "numpal", "ispalnum"],
        30,
        "palnum (check palindrome number)".to_string(),
        "int orig = n, rev = 0, temp = n;\nwhile (temp > 0) {\n    rev = rev * 10 + (temp % 10);\n    temp /= 10;\n}\nbool is_pal = (orig == rev);".to_string(),
        "Palindrome number check".to_string(),
        CompKind::Snippet,
        Some("<stdbool.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["armstrong", "isarmstrong"],
        30,
        "armstrong (check Armstrong number)".to_string(),
        "int orig = n, temp = n, digits = 0, sum = 0;\nwhile (temp > 0) { digits++; temp /= 10; }\ntemp = n;\nwhile (temp > 0) {\n    int d = temp % 10, p = 1;\n    for (int k = 0; k < digits; k++) p *= d;\n    sum += p;\n    temp /= 10;\n}\nbool is_arm = (sum == orig);".to_string(),
        "Armstrong number check".to_string(),
        CompKind::Snippet,
        Some("<stdbool.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["sumdigits", "digitssum"],
        28,
        "sumdigits (sum of digits of n)".to_string(),
        "int sum = 0, temp = n < 0 ? -n : n;\nwhile (temp > 0) {\n    sum += temp % 10;\n    temp /= 10;\n}".to_string(),
        "Sum of digits".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["dec2bin", "tobinary", "binconv"],
        28,
        "dec2bin (convert decimal to binary)".to_string(),
        "int bits[32], len = 0, temp = n;\nif (temp == 0) bits[len++] = 0;\nwhile (temp > 0) {\n    bits[len++] = temp % 2;\n    temp /= 2;\n}\nfor (int i = len - 1; i >= 0; i--) printf(\"%d\", bits[i]);\nprintf(\"\\n\");".to_string(),
        "Decimal to binary conversion".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );

    // ── STRING PROCESSING PATTERNS ──
    push(
        TIER_ADVANCED,
        &["palstr", "strpal", "ispalstr", "palindrome"],
        32,
        format!("palstr (check if {str_name} is palindrome)"),
        format!(
            "int l = 0, r = (int)strlen({str_name}) - 1, is_pal = 1;\nwhile (l < r) {{\n    if ({str_name}[l++] != {str_name}[r--]) {{ is_pal = 0; break; }}\n}}"
        ),
        "String palindrome check".to_string(),
        CompKind::Snippet,
        Some("<string.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["anagram", "isanagram"],
        30,
        "anagram (check if two strings are anagrams)".to_string(),
        "int freq[256] = {0}, is_ana = 1;\nfor (int i = 0; s1[i]; i++) freq[(unsigned char)s1[i]]++;\nfor (int i = 0; s2[i]; i++) freq[(unsigned char)s2[i]]--;\nfor (int i = 0; i < 256; i++) if (freq[i] != 0) { is_ana = 0; break; }".to_string(),
        "Check string anagrams".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["charfreq", "strfreq", "freqstr"],
        30,
        format!("charfreq (frequency of chars in {str_name})"),
        format!(
            "int freq[256] = {{0}};\nfor (int i = 0; {str_name}[i] != '\\0'; i++) freq[(unsigned char){str_name}[i]]++;\nfor (int i = 0; i < 256; i++) {{\n    if (freq[i] > 0) printf(\"%c : %d\\n\", (char)i, freq[i]);\n}}"
        ),
        "Character frequency counter".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["vowels", "countvowels"],
        28,
        format!("vowels (count vowels & consonants in {str_name})"),
        format!(
            "int vowels = 0, consonants = 0;\nfor (int i = 0; {str_name}[i] != '\\0'; i++) {{\n    char c = (char)tolower((unsigned char){str_name}[i]);\n    if (c == 'a' || c == 'e' || c == 'i' || c == 'o' || c == 'u') vowels++;\n    else if (c >= 'a' && c <= 'z') consonants++;\n}}"
        ),
        "Count vowels & consonants".to_string(),
        CompKind::Snippet,
        Some("<ctype.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["countwords", "wordcount"],
        28,
        format!("countwords (count words in {str_name})"),
        format!(
            "int words = 0, in_word = 0;\nfor (int i = 0; {str_name}[i] != '\\0'; i++) {{\n    if (isspace((unsigned char){str_name}[i])) in_word = 0;\n    else if (!in_word) {{ in_word = 1; words++; }}\n}}"
        ),
        "Count words in string".to_string(),
        CompKind::Snippet,
        Some("<ctype.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["strupper", "toupperstr"],
        26,
        format!("strupper (convert {str_name} to UPPERCASE)"),
        format!(
            "for (int i = 0; {str_name}[i] != '\\0'; i++) {str_name}[i] = (char)toupper((unsigned char){str_name}[i]);"
        ),
        "Convert string to uppercase".to_string(),
        CompKind::Snippet,
        Some("<ctype.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["strlower", "tolowerstr"],
        26,
        format!("strlower (convert {str_name} to lowercase)"),
        format!(
            "for (int i = 0; {str_name}[i] != '\\0'; i++) {str_name}[i] = (char)tolower((unsigned char){str_name}[i]);"
        ),
        "Convert string to lowercase".to_string(),
        CompKind::Snippet,
        Some("<ctype.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["splitstr", "strtoksplit"],
        28,
        format!("splitstr (split {str_name} by delimiter)"),
        format!(
            "char *tok = strtok({str_name}, \" ,\\t\\n\");\nwhile (tok != NULL) {{\n    printf(\"%s\\n\", tok);\n    tok = strtok(NULL, \" ,\\t\\n\");\n}}"
        ),
        "Tokenize string with strtok".to_string(),
        CompKind::Snippet,
        Some("<string.h>"),
        0,
    );

    // ── EVERYDAY ARRAY & ALGORITHM PATTERNS ──
    push(
        TIER_ADVANCED,
        &["freqarr", "arrfreq"],
        30,
        format!("freqarr (frequency of elements in {arr_name})"),
        format!(
            "int vis[{bound}];\nfor (int i = 0; i < {bound}; i++) vis[i] = 0;\nfor (int i = 0; i < {bound}; i++) {{\n    if (vis[i]) continue;\n    int cnt = 1;\n    for (int j = i + 1; j < {bound}; j++) {{\n        if ({arr_name}[i] == {arr_name}[j]) {{ vis[j] = 1; cnt++; }}\n    }}\n    printf(\"%d -> %d times\\n\", {arr_name}[i], cnt);\n}}"
        ),
        "Count frequency in array".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["secondmax", "secmax", "secondlargest"],
        30,
        format!("secondmax (2nd largest element in {arr_name})"),
        format!(
            "int first = INT_MIN, second = INT_MIN;\nfor (int i = 0; i < {bound}; i++) {{\n    if ({arr_name}[i] > first) {{\n        second = first;\n        first = {arr_name}[i];\n    }} else if ({arr_name}[i] > second && {arr_name}[i] != first) {{\n        second = {arr_name}[i];\n    }}\n}}"
        ),
        "O(n) second largest element".to_string(),
        CompKind::Snippet,
        Some("<limits.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["kadane", "maxsubarr"],
        30,
        format!("kadane (max subarray sum in {arr_name})"),
        format!(
            "int cur_sum = {arr_name}[0], best_sum = {arr_name}[0];\nfor (int i = 1; i < {bound}; i++) {{\n    cur_sum = ({arr_name}[i] > cur_sum + {arr_name}[i]) ? {arr_name}[i] : (cur_sum + {arr_name}[i]);\n    if (cur_sum > best_sum) best_sum = cur_sum;\n}}"
        ),
        "Kadane's max subarray O(n)".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["linsearch", "lsearch", "linearsearch"],
        28,
        format!("linsearch (linear search in {arr_name})"),
        format!(
            "int found = -1;\nfor (int i = 0; i < {bound}; i++) {{\n    if ({arr_name}[i] == target) {{ found = i; break; }}\n}}"
        ),
        "Linear search O(n)".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["ssort", "selectionsort"],
        28,
        format!("Selection Sort on {arr_name}"),
        format!(
            "for (int i = 0; i < {bound} - 1; i++) {{\n    int min_idx = i;\n    for (int j = i + 1; j < {bound}; j++) {{\n        if ({arr_name}[j] < {arr_name}[min_idx]) min_idx = j;\n    }}\n    int tmp = {arr_name}[i];\n    {arr_name}[i] = {arr_name}[min_idx];\n    {arr_name}[min_idx] = tmp;\n}}"
        ),
        "Selection Sort O(n^2)".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["prefixsum", "psum"],
        28,
        format!("prefixsum (prefix sum array of {arr_name})"),
        format!(
            "long long pref[{bound} + 1];\npref[0] = 0;\nfor (int i = 0; i < {bound}; i++) {{\n    pref[i + 1] = pref[i] + {arr_name}[i];\n}}"
        ),
        "Build prefix sum array".to_string(),
        CompKind::Snippet,
        None,
        0,
    );
    push(
        TIER_ADVANCED,
        &["twosum", "pairsum"],
        28,
        format!("twosum (find pair in {arr_name} == target)"),
        format!(
            "for (int i = 0; i < {bound}; i++) {{\n    for (int j = i + 1; j < {bound}; j++) {{\n        if ({arr_name}[i] + {arr_name}[j] == target) {{\n            printf(\"Pair: (%d, %d)\\n\", i, j);\n        }}\n    }}\n}}"
        ),
        "Two-sum pair search".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );
    push(
        TIER_ADVANCED,
        &["pyramid", "starpyramid", "pattern"],
        26,
        format!("pyramid (star pyramid of height {bound})"),
        format!(
            "for (int i = 1; i <= {bound}; i++) {{\n    for (int s = 0; s < {bound} - i; s++) printf(\" \");\n    for (int k = 0; k < 2 * i - 1; k++) printf(\"*\");\n    printf(\"\\n\");\n}}"
        ),
        "Star pyramid pattern".to_string(),
        CompKind::Snippet,
        Some("<stdio.h>"),
        0,
    );

    // ══════════════════════════════════════════════════════════════════════════════
    // TIER 2: LIVE LOCAL VARIABLES, ARRAYS, FUNCTIONS & MACROS IN CURRENT FILE
    // ══════════════════════════════════════════════════════════════════════════════
    for v in ctx.vars.iter().rev() {
        let v_low = v.name.to_lowercase();
        let sc = smart_match_score(&q, &v_low);
        if sc > 0 && v_low != q {
            let ty_lbl = if v.is_2d {
                format!("{}[][] (local)", v.ty)
            } else if v.is_array {
                format!("{}[] (local)", v.ty)
            } else if v.is_ptr {
                format!("{}* (local)", v.ty)
            } else {
                format!("{} (local)", v.ty)
            };
            ranked.push(RankedSmartItem {
                score: sc + TIER_LOCAL + 20,
                item: CompletionItem {
                    label: v.name.clone(),
                    insert: v.name.clone(),
                    detail: ty_lbl,
                    kind: CompKind::Local,
                    header: None,
                    cursor_back: 0,
                },
            });
            if v.is_array && !v.is_2d {
                let idx_v = if ctx.has_var("i") { "i" } else { "0" };
                ranked.push(RankedSmartItem {
                    score: sc + TIER_LOCAL,
                    item: CompletionItem {
                        label: format!("{}[{idx_v}]", v.name),
                        insert: format!("{}[{idx_v}]", v.name),
                        detail: format!("{} element", v.ty),
                        kind: CompKind::Local,
                        header: None,
                        cursor_back: 0,
                    },
                });
            }
        }
    }

    for f in &ctx.funcs {
        let f_low = f.name.to_lowercase();
        let sc = smart_match_score(&q, &f_low);
        if sc > 0 && f_low != q {
            let has_params = !f.params.is_empty() && f.params != "void";
            ranked.push(RankedSmartItem {
                score: sc + TIER_LOCAL + 25,
                item: CompletionItem {
                    label: format!("{}({})", f.name, f.params),
                    insert: format!("{}()", f.name),
                    detail: format!("-> {} (fn)", f.ret_ty),
                    kind: CompKind::Function,
                    header: None,
                    cursor_back: if has_params { 1 } else { 0 },
                },
            });
        }
    }

    for m in &ctx.macros {
        let m_low = m.to_lowercase();
        let sc = smart_match_score(&q, &m_low);
        if sc > 0 && m_low != q {
            ranked.push(RankedSmartItem {
                score: sc + TIER_LOCAL,
                item: CompletionItem {
                    label: m.clone(),
                    insert: m.clone(),
                    detail: "#define macro".to_string(),
                    kind: CompKind::Macro,
                    header: None,
                    cursor_back: 0,
                },
            });
        }
    }

    // Sort highest score first and deduplicate by label
    ranked.sort_by(|a, b| b.score.cmp(&a.score));
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for r in ranked {
        if seen.insert(r.item.label.clone()) {
            out.push(r.item);
            if out.len() >= 12 {
                break;
            }
        }
    }
    out
}
