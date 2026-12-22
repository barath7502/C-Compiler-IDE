// ───────────────────────────── Tree-sitter C Syntax Highlighting & Structure ─────────────────────────────

fn new_c_parser() -> Option<tree_sitter::Parser> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_c::LANGUAGE.into()).ok()?;
    Some(parser)
}

fn ts_token_color(
    node: tree_sitter::Node<'_>,
    text: &str,
    is_dark: bool,
    normal: Color32,
) -> Option<Color32> {
    let keyword = if is_dark {
        Color32::from_rgb(198, 120, 221)
    } else {
        Color32::from_rgb(166, 0, 204)
    };
    let preproc = if is_dark {
        Color32::from_rgb(240, 113, 120)
    } else {
        Color32::from_rgb(207, 34, 46)
    };
    let ty = if is_dark {
        Color32::from_rgb(86, 194, 214)
    } else {
        Color32::from_rgb(14, 116, 144)
    };
    let func_col = if is_dark {
        Color32::from_rgb(108, 182, 255)
    } else {
        Color32::from_rgb(29, 78, 216)
    };
    let string_col = if is_dark {
        Color32::from_rgb(152, 205, 125)
    } else {
        Color32::from_rgb(17, 99, 41)
    };
    let comment_col = if is_dark {
        Color32::from_rgb(118, 131, 144)
    } else {
        Color32::from_rgb(100, 116, 139)
    };
    let number_col = if is_dark {
        Color32::from_rgb(224, 165, 104)
    } else {
        Color32::from_rgb(180, 83, 9)
    };

    match node.kind() {
        "comment" => Some(comment_col),
        "string_literal" | "char_literal" | "system_lib_string" | "escape_sequence" => {
            Some(string_col)
        }
        "number_literal" | "true" | "false" | "null" => Some(number_col),
        "primitive_type" | "sized_type_specifier" | "type_identifier" => Some(ty),
        "#include" | "#define" | "#ifdef" | "#ifndef" | "#endif" | "#if" | "#else" | "#elif"
        | "#pragma" | "#undef" => Some(preproc),
        "return" | "if" | "else" | "for" | "while" | "do" | "switch" | "case" | "default"
        | "break" | "continue" | "goto" | "struct" | "enum" | "union" | "typedef" | "const"
        | "static" | "extern" | "volatile" | "register" | "inline" | "sizeof" | "signed"
        | "unsigned" | "long" | "short" | "auto" => Some(keyword),
        "identifier" => {
            if let Some(parent) = node.parent() {
                if parent.kind() == "call_expression"
                    && parent
                        .child_by_field_name("function")
                        .map(|f| f.id() == node.id())
                        .unwrap_or(false)
                {
                    return Some(func_col);
                }
                if parent.kind() == "function_declarator" {
                    return Some(func_col);
                }
                if matches!(parent.kind(), "preproc_def" | "preproc_function_def") {
                    return Some(preproc);
                }
            }
            let slice = &text[node.byte_range()];
            if matches!(
                slice,
                "NULL" | "EOF" | "stdin" | "stdout" | "stderr" | "FILE" | "size_t" | "bool"
            ) {
                Some(ty)
            } else {
                Some(normal)
            }
        }
        "field_identifier" => Some(if is_dark {
            Color32::from_rgb(229, 192, 123)
        } else {
            Color32::from_rgb(148, 98, 18)
        }),
        _ => None,
    }
}

fn collect_ts_spans(
    node: tree_sitter::Node<'_>,
    text: &str,
    is_dark: bool,
    normal: Color32,
    spans: &mut Vec<(usize, usize, Color32, bool)>,
) {
    // Do not paint aggressive red error underlines over tree-sitter recovery spans
    // (avoids false red underlines on valid lines like `return 0;` while typing above).
    if node.is_error() {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect_ts_spans(child, text, is_dark, normal, spans);
        }
        return;
    }
    if matches!(
        node.kind(),
        "comment" | "string_literal" | "char_literal" | "system_lib_string"
    ) {
        if let Some(col) = ts_token_color(node, text, is_dark, normal) {
            let r = node.byte_range();
            if r.start < r.end {
                spans.push((r.start, r.end, col, false));
            }
        }
        return;
    }
    if node.child_count() == 0 {
        let r = node.byte_range();
        if r.start < r.end {
            let col = ts_token_color(node, text, is_dark, normal).unwrap_or(normal);
            spans.push((r.start, r.end, col, false));
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_ts_spans(child, text, is_dark, normal, spans);
    }
}

fn append_with_search(
    job: &mut LayoutJob,
    segment: &str,
    font: &FontId,
    color: Color32,
    underline_err: bool,
    search: Option<&Search<'_>>,
) {
    if segment.is_empty() {
        return;
    }
    let mut fmt = TextFormat {
        font_id: font.clone(),
        color,
        underline: if underline_err {
            Stroke::new(1.5_f32, Color32::from_rgb(235, 85, 85))
        } else {
            Stroke::NONE
        },
        ..Default::default()
    };
    if let Some(s) = search {
        if !s.q.is_empty() {
            let hay = if s.case {
                segment.to_string()
            } else {
                segment.to_lowercase()
            };
            let needle = if s.case {
                s.q.to_string()
            } else {
                s.q.to_lowercase()
            };
            if hay.contains(&needle) {
                fmt.background = Color32::from_rgb(105, 83, 25);
                fmt.color = Color32::WHITE;
            }
        }
    }
    job.append(segment, 0.0, fmt);
}

fn highlight(
    text: &str,
    search: Option<&Search<'_>>,
    font: &FontId,
    is_dark: bool,
    custom_fg: Option<[u8; 3]>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let normal = if let Some([r, g, b]) = custom_fg {
        Color32::from_rgb(r, g, b)
    } else if is_dark {
        Color32::from_rgb(210, 215, 225)
    } else {
        Color32::from_rgb(45, 50, 60)
    };

    // Use tree-sitter-c AST highlighting for C source (caps at 200 KB for instant typing)
    if text.len() <= 200_000 {
        if let Some(mut parser) = new_c_parser() {
            if let Some(tree) = parser.parse(text, None) {
                let mut spans: Vec<(usize, usize, Color32, bool)> = Vec::new();
                collect_ts_spans(tree.root_node(), text, is_dark, normal, &mut spans);
                spans.sort_by_key(|s| (s.0, s.1));
                let mut pos = 0usize;
                for (start, end, col, is_err) in spans {
                    let s = start.max(pos).min(text.len());
                    let e = end.max(s).min(text.len());
                    if pos < s && text.is_char_boundary(pos) && text.is_char_boundary(s) {
                        append_with_search(&mut job, &text[pos..s], font, normal, false, search);
                    }
                    if s < e && text.is_char_boundary(s) && text.is_char_boundary(e) {
                        append_with_search(&mut job, &text[s..e], font, col, is_err, search);
                        pos = e;
                    }
                }
                if pos < text.len() && text.is_char_boundary(pos) {
                    append_with_search(&mut job, &text[pos..], font, normal, false, search);
                }
                return job;
            }
        }
    }

    // Fast fallback lexer
    let keyword = Color32::from_rgb(198, 120, 221);
    let ty = Color32::from_rgb(86, 182, 194);
    let string = Color32::from_rgb(152, 195, 121);
    let comment = Color32::from_rgb(120, 135, 125);
    let number = Color32::from_rgb(209, 154, 102);
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        let start = i;
        let color;
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            color = comment;
        } else if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                let done = bytes[i] == quote;
                i += 1;
                if done {
                    break;
                }
            }
            color = string;
        } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &text[start..i];
            color = if [
                "int", "char", "void", "float", "double", "long", "short", "unsigned", "signed",
                "const", "static", "struct", "enum", "typedef", "return", "if", "else", "for",
                "while", "do", "switch", "case", "break", "continue", "sizeof", "include", "define",
            ]
            .contains(&word)
            {
                keyword
            } else if ["printf", "scanf", "malloc", "free", "NULL", "FILE", "size_t"]
                .contains(&word)
            {
                ty
            } else {
                normal
            };
        } else if bytes[i].is_ascii_digit() {
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || b".xX_".contains(&bytes[i]))
            {
                i += 1;
            }
            color = number;
        } else {
            i += text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            color = normal;
        }
        append_with_search(&mut job, &text[start..i], font, color, false, search);
    }
    job
}

