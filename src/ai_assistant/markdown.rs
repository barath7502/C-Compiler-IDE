//! Rich Markdown renderer & C code block extractor for the AI Assistant chat stream.

use super::chat_ui::{mark_copied_now, was_recently_copied, AiChatPalette};
use super::AiUiAction;
use eframe::egui::{self, text::LayoutJob, vec2, Color32, FontId, Margin, RichText, Stroke, TextFormat};

// ───────────────────────────── Rich Markdown Renderer ─────────────────────────────

/// Parses a numbered list line such as `1. text` or `12) text`, returning `(number, rest)`.
fn parse_numbered_list_item(trimmed: &str) -> Option<(&str, &str)> {
    let bytes = trimmed.as_bytes();
    let mut digits_end = 0;
    while digits_end < bytes.len() && bytes[digits_end].is_ascii_digit() {
        digits_end += 1;
    }
    if digits_end == 0 || digits_end > 3 || digits_end + 1 >= bytes.len() {
        return None;
    }
    let sep = bytes[digits_end];
    if (sep == b'.' || sep == b')') && bytes[digits_end + 1] == b' ' {
        Some((&trimmed[..digits_end], trimmed[digits_end + 2..].trim_start()))
    } else {
        None
    }
}

/// Checks if a line is a Markdown table separator row like `| --- | :---: |`.
fn is_md_table_sep(line: &str) -> bool {
    let t = line.trim();
    if !t.contains('|') || !t.contains('-') {
        return false;
    }
    t.chars()
        .all(|c| c == '|' || c == '-' || c == ':' || c.is_whitespace())
}

fn split_md_table_row(line: &str) -> Vec<String> {
    let mut t = line.trim();
    if let Some(s) = t.strip_prefix('|') {
        t = s;
    }
    if let Some(s) = t.strip_suffix('|') {
        t = s;
    }
    t.split('|').map(|c| c.trim().to_string()).collect()
}

fn lang_badge_color(lang: &str, is_dark: bool) -> Color32 {
    match lang.to_ascii_lowercase().as_str() {
        "c" | "h" => {
            if is_dark {
                Color32::from_rgb(96, 165, 250)
            } else {
                Color32::from_rgb(37, 99, 235)
            }
        }
        "cpp" | "c++" | "cxx" => Color32::from_rgb(168, 130, 255),
        "bash" | "sh" | "shell" | "cmd" | "powershell" => Color32::from_rgb(52, 211, 153),
        "json" | "yaml" | "toml" => Color32::from_rgb(245, 184, 65),
        _ => {
            if is_dark {
                Color32::from_rgb(148, 163, 184)
            } else {
                Color32::from_rgb(100, 116, 139)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_rich_markdown(
    ui: &mut egui::Ui,
    text: &str,
    msg_idx: usize,
    is_dark: bool,
    pal: &AiChatPalette,
    code_font: &FontId,
    has_active_file: bool,
) -> Option<AiUiAction> {
    let mut action: Option<AiUiAction> = None;
    let body_col = pal.text_primary;
    let head_col = pal.accent_text;
    let quote_col = if is_dark {
        Color32::from_rgb(184, 196, 214)
    } else {
        Color32::from_rgb(72, 84, 102)
    };

    let prev_spacing_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 6.0;

    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut block_num = 0usize;
    let mut table_num = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        // ── 1. Fenced code block ```lang ... ``` ──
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
            let line_count = code_lines.len().max(1);
            let cur_block = block_num;
            block_num += 1;

            ui.add_space(2.0);
            egui::Frame::none()
                .fill(pal.code_bg)
                .stroke(Stroke::new(1.0_f32, pal.code_border))
                .rounding(9.0)
                .inner_margin(Margin::same(0.0))
                .show(ui, |ui| {
                    // Top elevated code toolbar strip
                    egui::Frame::none()
                        .fill(pal.code_header_bg)
                        .rounding(egui::Rounding {
                            nw: 8.5,
                            ne: 8.5,
                            sw: 0.0,
                            se: 0.0,
                        })
                        .inner_margin(Margin::symmetric(10.0, 6.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let lang_lbl = if lang.is_empty() { "code" } else { lang };
                                let (dot_r, _) = ui.allocate_exact_size(
                                    vec2(7.0, 7.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(
                                    dot_r.center(),
                                    3.2,
                                    lang_badge_color(lang_lbl, is_dark),
                                );
                                ui.label(
                                    RichText::new(lang_lbl.to_uppercase())
                                        .size(11.0)
                                        .strong()
                                        .color(pal.text_primary),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "· {} {}",
                                        line_count,
                                        if line_count == 1 { "line" } else { "lines" }
                                    ))
                                    .size(10.5)
                                    .color(pal.text_muted),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        let copy_id = ui.make_persistent_id((
                                            "ai_code_copied",
                                            msg_idx,
                                            cur_block,
                                        ));
                                        let copied = was_recently_copied(ui.ctx(), copy_id);
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(if copied {
                                                        "Copied"
                                                    } else {
                                                        "Copy"
                                                    })
                                                    .size(11.0)
                                                    .color(if copied {
                                                        pal.ok_dot
                                                    } else {
                                                        pal.text_primary
                                                    }),
                                                )
                                                .fill(pal.pill_bg)
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if copied {
                                                        pal.ok_dot
                                                    } else {
                                                        pal.code_border
                                                    },
                                                ))
                                                .rounding(5.0),
                                            )
                                            .on_hover_text("Copy code to clipboard")
                                            .clicked()
                                        {
                                            ui.ctx().copy_text(code_str.clone());
                                            mark_copied_now(ui.ctx(), copy_id);
                                        }

                                        if has_active_file {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Apply to File")
                                                            .size(11.0)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(pal.accent)
                                                    .rounding(5.0),
                                                )
                                                .on_hover_text(
                                                    "Fill the active C file with this code and auto-format",
                                                )
                                                .clicked()
                                            {
                                                action = Some(AiUiAction::ApplyCodeToActiveFile(
                                                    code_str.clone(),
                                                ));
                                            }
                                        }
                                    },
                                );
                            });
                        });

                    // Hairline between code header and code body
                    let w = ui.available_width().max(40.0);
                    let (sep_r, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(sep_r, 0.0, pal.code_border);

                    // Code body with line numbers gutter + syntax highlighting
                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(8.0, 8.0))
                        .show(ui, |ui| {
                            let small_mono = FontId::new(
                                (code_font.size - 1.5).clamp(11.5, 13.5),
                                code_font.family.clone(),
                            );
                            let mut gutter_txt = String::new();
                            let num_w = line_count.to_string().len().max(2);
                            for ln in 1..=line_count {
                                if ln > 1 {
                                    gutter_txt.push('\n');
                                }
                                gutter_txt.push_str(&format!("{:>width$}", ln, width = num_w));
                            }
                            let job = highlight_c_snippet(&code_str, &small_mono, is_dark);

                            egui::ScrollArea::horizontal()
                                .id_salt(("ai_code_blk", msg_idx, cur_block))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&gutter_txt)
                                                    .font(small_mono.clone())
                                                    .color(pal.code_gutter_fg),
                                            )
                                            .selectable(false),
                                        );
                                        ui.add(egui::Label::new(job).selectable(true));
                                    });
                                });
                        });
                });
            ui.add_space(4.0);
            continue;
        }

        // ── 2. Blank line spacing ──
        if trimmed.is_empty() {
            ui.add_space(2.0);
            i += 1;
            continue;
        }

        // ── 3. Markdown Table (| col | col | followed by | --- | --- |) ──
        if trimmed.contains('|') && i + 1 < lines.len() && is_md_table_sep(lines[i + 1]) {
            let headers = split_md_table_row(trimmed);
            i += 2;
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() && lines[i].trim().contains('|') && !lines[i].trim().is_empty() {
                rows.push(split_md_table_row(lines[i]));
                i += 1;
            }
            let cur_tbl = table_num;
            table_num += 1;

            egui::Frame::none()
                .fill(pal.toolbar_bg)
                .stroke(Stroke::new(1.0_f32, pal.card_border))
                .rounding(8.0)
                .inner_margin(Margin::same(6.0))
                .show(ui, |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt(("ai_md_tbl", msg_idx, cur_tbl))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            egui::Grid::new(("ai_md_grid", msg_idx, cur_tbl))
                                .striped(true)
                                .spacing(vec2(14.0, 5.0))
                                .show(ui, |ui| {
                                    for h in &headers {
                                        let job = layout_inline_markdown_sized(
                                            h, head_col, 12.6, true, is_dark,
                                        );
                                        ui.add(egui::Label::new(job).selectable(true));
                                    }
                                    ui.end_row();
                                    for r in &rows {
                                        for col_idx in 0..headers.len() {
                                            let cell =
                                                r.get(col_idx).map(|s| s.as_str()).unwrap_or("");
                                            let job = layout_inline_markdown_sized(
                                                cell, body_col, 12.5, false, is_dark,
                                            );
                                            ui.add(egui::Label::new(job).selectable(true));
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                });
            ui.add_space(3.0);
            continue;
        }

        // ── 4. Headings (#, ##, ###, ####) with full inline markdown support ──
        if let Some(rest) = trimmed.strip_prefix("#### ") {
            ui.add_space(3.0);
            let job = layout_inline_markdown_sized(rest, head_col, 13.6, true, is_dark);
            ui.add(egui::Label::new(job).wrap().selectable(true));
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            ui.add_space(5.0);
            let job = layout_inline_markdown_sized(rest, head_col, 14.4, true, is_dark);
            ui.add(egui::Label::new(job).wrap().selectable(true));
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            ui.add_space(6.0);
            let job = layout_inline_markdown_sized(rest, head_col, 15.2, true, is_dark);
            ui.add(egui::Label::new(job).wrap().selectable(true));
            let w = ui.available_width().max(40.0);
            let (sep_r, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(sep_r, 0.0, pal.hairline);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            ui.add_space(6.0);
            let job = layout_inline_markdown_sized(rest, head_col, 16.4, true, is_dark);
            ui.add(egui::Label::new(job).wrap().selectable(true));
            let w = ui.available_width().max(40.0);
            let (sep_r, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(sep_r, 0.0, pal.card_border);
            i += 1;
            continue;
        }

        // ── 5. Horizontal Rule ──
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            ui.add_space(3.0);
            let w = ui.available_width().max(40.0);
            let (sep_r, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
            ui.painter().rect_filled(sep_r, 0.0, pal.card_border);
            ui.add_space(3.0);
            i += 1;
            continue;
        }

        // ── 6. Blockquote (`> ...`) with painted left accent bar ──
        if let Some(rest) = trimmed.strip_prefix("> ") {
            let quote_resp = egui::Frame::none()
                .fill(pal.toolbar_bg)
                .rounding(egui::Rounding {
                    nw: 2.0,
                    ne: 7.0,
                    sw: 2.0,
                    se: 7.0,
                })
                .inner_margin(Margin {
                    left: 12.0,
                    right: 10.0,
                    top: 6.0,
                    bottom: 6.0,
                })
                .show(ui, |ui| {
                    let job = layout_inline_markdown(rest, quote_col, is_dark);
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                });
            let r = quote_resp.response.rect;
            let bar = egui::Rect::from_min_max(r.min, egui::pos2(r.left() + 3.0, r.bottom()));
            ui.painter().rect_filled(bar, 1.5, pal.accent);
            i += 1;
            continue;
        }

        // ── 7. Structured Numbered List (`1. `, `2. `, ...) with crisp number pill ──
        if let Some((num_str, rest)) = parse_numbered_list_item(trimmed) {
            let indent_spaces = line.chars().take_while(|c| *c == ' ').count();
            let extra_indent = ((indent_spaces / 2).min(3) as f32) * 14.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                if extra_indent > 0.0 {
                    ui.add_space(extra_indent);
                }
                let (badge_rect, _) =
                    ui.allocate_exact_size(vec2(20.0, 19.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(badge_rect, 6.0, pal.accent_soft);
                ui.painter().text(
                    badge_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    num_str,
                    FontId::proportional(11.0),
                    pal.accent_text,
                );
                let job = layout_inline_markdown(rest, body_col, is_dark);
                ui.add(egui::Label::new(job).wrap().selectable(true));
            });
            i += 1;
            continue;
        }

        // ── 8. Nested Bullet List (`- `, `* `, `+ `) with painted geometric bullets ──
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            let indent_spaces = line.chars().take_while(|c| *c == ' ').count();
            let depth = (indent_spaces / 2).min(3);
            let left_pad = 6.0 + depth as f32 * 14.0;

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                ui.add_space(left_pad);
                let (dot_rect, _) =
                    ui.allocate_exact_size(vec2(8.0, 18.0), egui::Sense::hover());
                let center = egui::pos2(dot_rect.center().x, dot_rect.top() + 9.5);
                if depth == 0 {
                    ui.painter().circle_filled(center, 2.7, pal.accent);
                } else if depth == 1 {
                    ui.painter()
                        .circle_stroke(center, 2.5, Stroke::new(1.2_f32, pal.accent_text));
                } else {
                    let sq = egui::Rect::from_center_size(center, vec2(4.0, 4.0));
                    ui.painter().rect_filled(sq, 1.0, pal.text_muted);
                }
                let job = layout_inline_markdown(rest, body_col, is_dark);
                ui.add(egui::Label::new(job).wrap().selectable(true));
            });
            i += 1;
            continue;
        }

        // ── 9. Standard Paragraph Line ──
        let job = layout_inline_markdown(trimmed, body_col, is_dark);
        ui.add(egui::Label::new(job).wrap().selectable(true));
        i += 1;
    }

    ui.spacing_mut().item_spacing.y = prev_spacing_y;
    action
}

/// Renders inline Markdown (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, `[label](url)`)
/// including nested combinations like `` **`int main()`** `` with non-breaking code pills.
fn layout_inline_markdown(line: &str, base_col: Color32, is_dark: bool) -> LayoutJob {
    layout_inline_markdown_sized(line, base_col, 13.4, false, is_dark)
}

fn layout_inline_markdown_sized(
    line: &str,
    base_col: Color32,
    base_size: f32,
    default_bold: bool,
    is_dark: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    append_inline_md(
        &mut job,
        line,
        base_col,
        base_size,
        default_bold,
        false,
        false,
        is_dark,
    );
    job
}

#[allow(clippy::too_many_arguments)]
fn append_inline_md(
    job: &mut LayoutJob,
    text: &str,
    base_col: Color32,
    base_size: f32,
    is_bold: bool,
    is_italic: bool,
    is_strike: bool,
    is_dark: bool,
) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0;

    let body_font = FontId::proportional(if is_bold { base_size + 0.3 } else { base_size });
    let mono_font = FontId::monospace((base_size - 1.0).max(11.5));
    let bold_col = if is_dark {
        Color32::from_rgb(248, 250, 255)
    } else {
        Color32::from_rgb(12, 18, 28)
    };
    let text_col = if is_bold { bold_col } else { base_col };
    let code_col = if is_dark {
        Color32::from_rgb(252, 198, 118)
    } else {
        Color32::from_rgb(182, 36, 66)
    };
    let code_bg = if is_dark {
        Color32::from_rgb(38, 45, 60)
    } else {
        Color32::from_rgb(235, 240, 248)
    };
    let link_col = if is_dark {
        Color32::from_rgb(112, 178, 255)
    } else {
        Color32::from_rgb(29, 78, 216)
    };
    let strike_stroke = if is_strike {
        Stroke::new(1.0_f32, text_col)
    } else {
        Stroke::NONE
    };

    let mut buf = String::new();
    let flush_buf = |job: &mut LayoutJob, buf: &mut String| {
        if !buf.is_empty() {
            job.append(
                buf,
                0.0,
                TextFormat {
                    font_id: body_font.clone(),
                    color: text_col,
                    italics: is_italic,
                    strikethrough: strike_stroke,
                    ..Default::default()
                },
            );
            buf.clear();
        }
    };

    while i < n {
        // Inline code: `code` (uses non-breaking space \u{00A0} so pills NEVER orphan a space on line wrap)
        if chars[i] == '`' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '`') {
                flush_buf(job, &mut buf);
                let raw_code: String = chars[i + 1..end].iter().collect();
                let safe_code = if raw_code.chars().count() <= 24 {
                    raw_code.replace(' ', "\u{00A0}")
                } else {
                    raw_code
                };
                job.append(
                    &format!("\u{00A0}{safe_code}\u{00A0}"),
                    0.0,
                    TextFormat {
                        font_id: mono_font.clone(),
                        color: code_col,
                        background: code_bg,
                        italics: is_italic,
                        strikethrough: strike_stroke,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }

        // Bold + Italic: ***text***
        if i + 2 < n && chars[i] == '*' && chars[i + 1] == '*' && chars[i + 2] == '*' {
            if let Some(end) = (i + 3..n.saturating_sub(2))
                .find(|&j| chars[j] == '*' && chars[j + 1] == '*' && chars[j + 2] == '*')
            {
                flush_buf(job, &mut buf);
                let inner: String = chars[i + 3..end].iter().collect();
                append_inline_md(job, &inner, base_col, base_size, true, true, is_strike, is_dark);
                i = end + 3;
                continue;
            }
        }

        // Bold: **text** (recursively parses nested `code` inside **...**!)
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..n.saturating_sub(1))
                .find(|&j| chars[j] == '*' && chars[j + 1] == '*')
            {
                flush_buf(job, &mut buf);
                let inner: String = chars[i + 2..end].iter().collect();
                append_inline_md(
                    job,
                    &inner,
                    base_col,
                    base_size,
                    true,
                    is_italic,
                    is_strike,
                    is_dark,
                );
                i = end + 2;
                continue;
            }
        }

        // Strikethrough: ~~text~~
        if i + 1 < n && chars[i] == '~' && chars[i + 1] == '~' {
            if let Some(end) = (i + 2..n.saturating_sub(1))
                .find(|&j| chars[j] == '~' && chars[j + 1] == '~')
            {
                flush_buf(job, &mut buf);
                let inner: String = chars[i + 2..end].iter().collect();
                append_inline_md(
                    job,
                    &inner,
                    base_col,
                    base_size,
                    is_bold,
                    is_italic,
                    true,
                    is_dark,
                );
                i = end + 2;
                continue;
            }
        }

        // Markdown link: [label](url) -> renders clean underlined accent label
        if chars[i] == '[' {
            if let Some(close_br) = (i + 1..n).find(|&j| chars[j] == ']') {
                if close_br + 1 < n && chars[close_br + 1] == '(' {
                    if let Some(close_par) = (close_br + 2..n).find(|&j| chars[j] == ')') {
                        flush_buf(job, &mut buf);
                        let label: String = chars[i + 1..close_br].iter().collect();
                        job.append(
                            &label,
                            0.0,
                            TextFormat {
                                font_id: body_font.clone(),
                                color: link_col,
                                underline: Stroke::new(1.0_f32, link_col),
                                italics: is_italic,
                                ..Default::default()
                            },
                        );
                        i = close_par + 1;
                        continue;
                    }
                }
            }
        }

        // Italic: *text*
        if chars[i] == '*' && (i + 1 < n && chars[i + 1] != ' ' && chars[i + 1] != '*') {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '*' && chars[j - 1] != ' ') {
                flush_buf(job, &mut buf);
                let inner: String = chars[i + 1..end].iter().collect();
                append_inline_md(
                    job,
                    &inner,
                    base_col,
                    base_size,
                    is_bold,
                    true,
                    is_strike,
                    is_dark,
                );
                i = end + 1;
                continue;
            }
        }

        buf.push(chars[i]);
        i += 1;
    }
    flush_buf(job, &mut buf);
}

/// Syntax highlighter for C code cards inside the AI chatbox (keywords, types, functions, macros, strings, comments).
fn highlight_c_snippet(code: &str, font: &FontId, is_dark: bool) -> LayoutJob {
    const KWS: &[&str] = &[
        "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern",
        "for", "goto", "if", "inline", "register", "return", "sizeof", "static", "struct",
        "switch", "typedef", "union", "volatile", "while", "NULL", "true", "false",
    ];
    const TYS: &[&str] = &[
        "int", "char", "float", "double", "long", "short", "signed", "unsigned", "void", "bool",
        "size_t", "ssize_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "int32_t", "int64_t",
        "FILE", "time_t",
    ];

    let (comment, string, preproc, number, keyword, ty, func_col, default) = if is_dark {
        (
            Color32::from_rgb(106, 153, 85),
            Color32::from_rgb(206, 145, 120),
            Color32::from_rgb(197, 134, 192),
            Color32::from_rgb(181, 206, 168),
            Color32::from_rgb(86, 156, 214),
            Color32::from_rgb(78, 201, 176),
            Color32::from_rgb(220, 220, 170),
            Color32::from_rgb(218, 224, 234),
        )
    } else {
        (
            Color32::from_rgb(0, 128, 0),
            Color32::from_rgb(163, 21, 21),
            Color32::from_rgb(155, 45, 160),
            Color32::from_rgb(9, 134, 88),
            Color32::from_rgb(0, 0, 215),
            Color32::from_rgb(38, 127, 153),
            Color32::from_rgb(121, 94, 38),
            Color32::from_rgb(30, 34, 42),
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
            let mut look = i;
            while look < len && chars[look] == ' ' {
                look += 1;
            }
            let is_call = chars.get(look) == Some(&'(');
            color = if KWS.contains(&w.as_str()) {
                keyword
            } else if TYS.contains(&w.as_str()) {
                ty
            } else if is_call {
                func_col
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_c_fenced_block() {
        let reply = "Here is the fix:\n```c\n#include <stdio.h>\nint main() { return 0; }\n```\nDone.";
        let code = extract_c_code_block(reply).expect("should extract C block");
        assert!(code.contains("#include <stdio.h>"));
        assert!(code.contains("return 0;"));
    }

    #[test]
    fn extracts_unlabeled_c_looking_block() {
        let reply = "Try this:\n```\n#include <stdlib.h>\nint main(void) { return 0; }\n```";
        let code = extract_c_code_block(reply).expect("should detect C code");
        assert!(code.contains("#include <stdlib.h>"));
    }

    #[test]
    fn ignores_non_c_block_without_c_markers() {
        let reply = "```python\nprint('hello')\n```";
        assert!(extract_c_code_block(reply).is_none());
    }
}
