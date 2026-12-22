//! Styled AI Chatbox UI panel (header, model bar, message stream, welcome hero, composer).

use super::markdown::render_rich_markdown;
use super::{
    paint_animated_border, AiResponseKind, AiState, AiUiAction, BorderConfig, ChatRole,
};
use eframe::egui::{self, vec2, Color32, FontId, Key, Margin, RichText, Stroke};
use std::time::Duration;

// ───────────────────────────── Styled AI Chatbox UI ─────────────────────────────

pub(super) struct AiChatPalette {
    pub(super) canvas_bg: Color32,
    pub(super) toolbar_bg: Color32,
    pub(super) card_bg: Color32,
    pub(super) card_border: Color32,
    pub(super) user_bg: Color32,
    pub(super) user_border: Color32,
    pub(super) user_fg: Color32,
    pub(super) err_bg: Color32,
    pub(super) err_border: Color32,
    pub(super) code_bg: Color32,
    pub(super) code_header_bg: Color32,
    pub(super) code_border: Color32,
    pub(super) code_gutter_fg: Color32,
    pub(super) text_primary: Color32,
    pub(super) text_muted: Color32,
    pub(super) accent: Color32,
    pub(super) accent_soft: Color32,
    pub(super) accent_text: Color32,
    pub(super) ok_dot: Color32,
    pub(super) warn_dot: Color32,
    pub(super) err_dot: Color32,
    pub(super) composer_bg: Color32,
    pub(super) composer_border: Color32,
    pub(super) chip_bg: Color32,
    pub(super) chip_border: Color32,
    pub(super) pill_bg: Color32,
    pub(super) hairline: Color32,
}

impl AiChatPalette {
    fn for_theme(is_dark: bool) -> Self {
        if is_dark {
            Self {
                canvas_bg: Color32::from_rgb(15, 18, 25),
                toolbar_bg: Color32::from_rgb(20, 24, 33),
                card_bg: Color32::from_rgb(22, 27, 37),
                card_border: Color32::from_rgb(42, 50, 66),
                user_bg: Color32::from_rgb(24, 68, 134),
                user_border: Color32::from_rgb(58, 118, 206),
                user_fg: Color32::from_rgb(244, 248, 255),
                err_bg: Color32::from_rgb(48, 22, 27),
                err_border: Color32::from_rgb(185, 68, 74),
                code_bg: Color32::from_rgb(12, 15, 22),
                code_header_bg: Color32::from_rgb(26, 32, 45),
                code_border: Color32::from_rgb(46, 55, 73),
                code_gutter_fg: Color32::from_rgb(92, 104, 126),
                text_primary: Color32::from_rgb(230, 235, 244),
                text_muted: Color32::from_rgb(142, 154, 174),
                accent: Color32::from_rgb(76, 144, 255),
                accent_soft: Color32::from_rgb(27, 45, 74),
                accent_text: Color32::from_rgb(138, 196, 255),
                ok_dot: Color32::from_rgb(52, 211, 153),
                warn_dot: Color32::from_rgb(245, 184, 65),
                err_dot: Color32::from_rgb(244, 92, 92),
                composer_bg: Color32::from_rgb(19, 23, 32),
                composer_border: Color32::from_rgb(52, 62, 80),
                chip_bg: Color32::from_rgb(26, 32, 44),
                chip_border: Color32::from_rgb(50, 60, 78),
                pill_bg: Color32::from_rgb(30, 36, 50),
                hairline: Color32::from_rgb(36, 43, 58),
            }
        } else {
            Self {
                canvas_bg: Color32::from_rgb(247, 249, 253),
                toolbar_bg: Color32::from_rgb(239, 243, 250),
                card_bg: Color32::from_rgb(255, 255, 255),
                card_border: Color32::from_rgb(214, 222, 234),
                user_bg: Color32::from_rgb(231, 241, 255),
                user_border: Color32::from_rgb(176, 206, 248),
                user_fg: Color32::from_rgb(16, 40, 78),
                err_bg: Color32::from_rgb(254, 242, 242),
                err_border: Color32::from_rgb(228, 128, 128),
                code_bg: Color32::from_rgb(247, 249, 252),
                code_header_bg: Color32::from_rgb(234, 239, 247),
                code_border: Color32::from_rgb(206, 215, 228),
                code_gutter_fg: Color32::from_rgb(138, 149, 168),
                text_primary: Color32::from_rgb(26, 32, 44),
                text_muted: Color32::from_rgb(96, 108, 128),
                accent: Color32::from_rgb(37, 99, 235),
                accent_soft: Color32::from_rgb(225, 236, 254),
                accent_text: Color32::from_rgb(24, 82, 196),
                ok_dot: Color32::from_rgb(22, 163, 74),
                warn_dot: Color32::from_rgb(217, 134, 18),
                err_dot: Color32::from_rgb(220, 38, 38),
                composer_bg: Color32::WHITE,
                composer_border: Color32::from_rgb(196, 207, 224),
                chip_bg: Color32::from_rgb(241, 245, 251),
                chip_border: Color32::from_rgb(204, 214, 228),
                pill_bg: Color32::from_rgb(233, 238, 248),
                hairline: Color32::from_rgb(220, 226, 236),
            }
        }
    }
}

pub(super) fn was_recently_copied(ctx: &egui::Context, id: egui::Id) -> bool {
    let now = ctx.input(|i| i.time);
    let last: Option<f64> = ctx.data(|d| d.get_temp(id));
    if let Some(ts) = last {
        if now - ts < 1.8 {
            ctx.request_repaint_after(Duration::from_millis(120));
            return true;
        }
    }
    false
}

pub(super) fn mark_copied_now(ctx: &egui::Context, id: egui::Id) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(id, now));
    ctx.request_repaint();
}

fn paint_ai_orb(ui: &mut egui::Ui, size: f32, accent: Color32, halo: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let c = rect.center();
    let r = size * 0.5;
    let p = ui.painter();
    p.circle_filled(c, r, halo);
    p.circle_stroke(c, r - 0.5, Stroke::new(1.0_f32, accent));
    p.circle_filled(c, r * 0.44, accent);
}

fn compact_model_label(model: &str, max_chars: usize) -> String {
    let clean = model.rsplit('/').next().unwrap_or(model);
    if clean.chars().count() <= max_chars {
        clean.to_string()
    } else {
        let mut s: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn draw_pill_chip(
    ui: &mut egui::Ui,
    label: &str,
    dot_col: Color32,
    fill: Color32,
    hover_fill: Color32,
    border: Color32,
    fg: Color32,
    hover: &str,
) -> bool {
    let enabled = ui.is_enabled();
    let frame_resp = egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(12.0)
        .inner_margin(Margin::symmetric(9.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot_r, _) = ui.allocate_exact_size(vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_r.center(), 2.6, dot_col);
                ui.label(RichText::new(label).size(11.5).color(fg));
            });
        });
    let resp = ui
        .interact(
            frame_resp.response.rect,
            ui.id().with(("ai_chip", label)),
            if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        )
        .on_hover_text(hover);
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_stroke(
            frame_resp.response.rect,
            12.0,
            Stroke::new(1.1_f32, dot_col),
        );
        ui.painter().rect_filled(
            frame_resp.response.rect,
            12.0,
            Color32::from_rgba_unmultiplied(hover_fill.r(), hover_fill.g(), hover_fill.b(), 28),
        );
    }
    enabled && resp.clicked()
}

fn draw_mini_toggle(ui: &mut egui::Ui, on: &mut bool, accent: Color32, is_dark: bool) -> bool {
    let desired = vec2(28.0, 15.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let track_col = if *on {
        accent
    } else if is_dark {
        Color32::from_rgb(44, 52, 68)
    } else {
        Color32::from_rgb(198, 207, 222)
    };
    let thumb_col = Color32::WHITE;
    let p = ui.painter();
    p.rect_filled(rect, 7.5, track_col);
    let cx = if *on {
        rect.right() - 7.5
    } else {
        rect.left() + 7.5
    };
    p.circle_filled(egui::pos2(cx, rect.center().y), 5.3, thumb_col);
    resp.changed()
}

fn draw_ghost_btn(
    ui: &mut egui::Ui,
    label: &str,
    fg: Color32,
    hover_bg: Color32,
    hover_fg: Color32,
    tooltip: &str,
) -> bool {
    let frame_resp = egui::Frame::none()
        .fill(Color32::TRANSPARENT)
        .rounding(6.0)
        .inner_margin(Margin::symmetric(7.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(11.3).color(fg));
        });
    let resp = ui
        .interact(
            frame_resp.response.rect,
            ui.id().with(("ai_ghost_btn", label)),
            egui::Sense::click(),
        )
        .on_hover_text(tooltip);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(frame_resp.response.rect, 6.0, hover_bg);
        ui.painter().text(
            frame_resp.response.rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.3),
            hover_fg,
        );
    }
    resp.clicked()
}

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
    let pal = AiChatPalette::for_theme(is_dark);
    // Capture a stable inner width once so child frames/inputs NEVER push SidePanel wider on mouse move
    let stable_w = (ui.available_width() - 4.0).max(180.0);
    let is_ready = ai.is_ready();

    // ── Row 1: Ultra-Clean Header (Orb + Title + Status Pill + Ghost Actions) ──
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        paint_ai_orb(ui, 16.0, pal.accent, pal.accent_soft);
        ui.label(
            RichText::new("AI Assistant")
                .size(13.5)
                .strong()
                .color(pal.text_primary),
        );

        let (badge_txt, dot_col, badge_bg, badge_border, badge_fg) =
            match ai.config.effective_provider() {
                Some(p) if is_ready => (
                    p.short_label().to_string(),
                    pal.ok_dot,
                    if is_dark {
                        Color32::from_rgb(18, 42, 36)
                    } else {
                        Color32::from_rgb(232, 250, 240)
                    },
                    if is_dark {
                        Color32::from_rgb(32, 88, 70)
                    } else {
                        Color32::from_rgb(167, 232, 198)
                    },
                    if is_dark {
                        Color32::from_rgb(110, 231, 183)
                    } else {
                        Color32::from_rgb(21, 128, 61)
                    },
                ),
                Some(p) if p.is_local() => (
                    format!("{} Offline", p.short_label()),
                    pal.err_dot,
                    pal.err_bg,
                    pal.err_border,
                    pal.err_dot,
                ),
                _ => (
                    "Setup".to_string(),
                    pal.warn_dot,
                    pal.pill_bg,
                    pal.card_border,
                    pal.warn_dot,
                ),
            };
        egui::Frame::none()
            .fill(badge_bg)
            .stroke(Stroke::new(1.0_f32, badge_border))
            .rounding(10.0)
            .inner_margin(Margin::symmetric(7.0, 2.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.5;
                    let (d_rect, _) = ui.allocate_exact_size(vec2(6.0, 6.0), egui::Sense::hover());
                    ui.painter().circle_filled(d_rect.center(), 2.6, dot_col);
                    ui.label(
                        RichText::new(badge_txt)
                            .size(10.5)
                            .strong()
                            .color(badge_fg),
                    );
                });
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if draw_ghost_btn(
                ui,
                "×",
                pal.text_muted,
                pal.pill_bg,
                pal.text_primary,
                "Close AI Chat",
            ) {
                ai.panel_open = false;
            }
            if draw_ghost_btn(
                ui,
                "Settings",
                pal.text_muted,
                pal.pill_bg,
                pal.text_primary,
                "Configure AI Provider, API Key & Models",
            ) {
                action = Some(AiUiAction::OpenSettings);
            }
            if draw_ghost_btn(
                ui,
                "Clear",
                pal.text_muted,
                pal.pill_bg,
                pal.text_primary,
                "Clear chat messages",
            ) {
                action = Some(AiUiAction::ClearChat);
            }
            if draw_ghost_btn(
                ui,
                "+ New",
                pal.text_muted,
                pal.pill_bg,
                pal.text_primary,
                "Start a fresh conversation",
            ) {
                ai.input.clear();
                action = Some(AiUiAction::ClearChat);
            }
        });
    });

    // ── Row 2: Full-Width Edge-to-Edge Model Selector + Sync ──
    if let Some(prov) = ai.config.effective_provider() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let cur_model = ai.config.effective_model();
            let presets = prov.preset_models();
            let sync_w = 50.0_f32;
            let combo_w = (stable_w - sync_w - 14.0).max(120.0);
            egui::ComboBox::from_id_salt("ai_chat_inline_model")
                .selected_text(
                    RichText::new(compact_model_label(&cur_model, 34))
                        .size(11.8)
                        .color(pal.text_primary),
                )
                .width(combo_w)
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
                .add_enabled(
                    !ai.fetching_models,
                    egui::Button::new(
                        RichText::new(if ai.fetching_models { "..." } else { "Sync" })
                            .size(11.2)
                            .color(pal.text_muted),
                    )
                    .fill(pal.toolbar_bg)
                    .stroke(Stroke::new(1.0_f32, pal.card_border))
                    .rounding(6.0)
                    .min_size(vec2(sync_w, 22.0)),
                )
                .on_hover_text("Fetch live models from provider")
                .clicked()
            {
                action = Some(AiUiAction::FetchModels);
            }
        });
    }

    // ── Row 3: Sleek Context Bar (File Badge Left · Auto-fill Switch Right) ──
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let has_f = active_file_name.is_some();
        egui::Frame::none()
            .fill(if has_f { pal.accent_soft } else { pal.toolbar_bg })
            .stroke(Stroke::new(
                1.0_f32,
                if has_f { pal.accent } else { pal.hairline },
            ))
            .rounding(7.0)
            .inner_margin(Margin::symmetric(8.0, 2.5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (r, _) = ui.allocate_exact_size(vec2(5.0, 5.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        r.center(),
                        2.3,
                        if has_f { pal.accent } else { pal.text_muted },
                    );
                    ui.label(
                        RichText::new(active_file_name.unwrap_or("No file open"))
                            .size(11.2)
                            .strong()
                            .color(if has_f {
                                pal.accent_text
                            } else {
                                pal.text_muted
                            }),
                    );
                });
            });

        if ai.last_backup_code.is_some() {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Undo").size(11.0).color(pal.accent_text),
                    )
                    .fill(pal.accent_soft)
                    .stroke(Stroke::new(1.0_f32, pal.accent))
                    .rounding(7.0),
                )
                .on_hover_text("Restore file to before last AI edit")
                .clicked()
            {
                action = Some(AiUiAction::UndoLastAutoFill);
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if draw_mini_toggle(ui, &mut ai.config.auto_fill, pal.accent, is_dark) {
                action = Some(AiUiAction::ModelChanged);
            }
            ui.label(
                RichText::new("Auto-fill")
                    .size(11.3)
                    .color(if ai.config.auto_fill {
                        pal.text_primary
                    } else {
                        pal.text_muted
                    }),
            )
            .on_hover_text("Automatically apply AI C code fixes to the active editor");
        });
    });

    ui.add_space(6.0);

    // Reserve generous bottom space so quick chips + full composer + Send button NEVER clip
    let has_chips = has_recent_error || has_active_file;
    let bottom_h = if has_chips { 154.0 } else { 120.0 };
    let scroll_h = (ui.available_height() - bottom_h).max(110.0);
    let show_custom_chat_border = border_cfg.apply_chatbox && border_cfg.is_active_for(ai.busy);
    let chat_inner_w = (stable_w - 22.0).max(150.0);
    let has_conversation = ai
        .messages
        .iter()
        .any(|m| matches!(m.role, ChatRole::User | ChatRole::Assistant));
    let cur_model_short = compact_model_label(&ai.config.effective_model(), 22);

    // ── Messages Canvas (Single Clean Frame, Zero Nested Border Clutter) ──
    let chat_box_resp = egui::Frame::none()
        .fill(pal.canvas_bg)
        .stroke(if show_custom_chat_border {
            Stroke::NONE
        } else {
            Stroke::new(1.0_f32, pal.hairline)
        })
        .rounding(10.0)
        .inner_margin(Margin::symmetric(6.0, 6.0))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ai_chat_messages_scroll")
                .max_height((scroll_h - 12.0).max(100.0))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;

                    // Onboarding / Offline setup callout inside canvas when not ready
                    if !is_ready {
                        let (title, body) = match ai.config.effective_provider() {
                            Some(p) if p.is_local() => (
                                format!("{} is not running locally", p.short_label()),
                                format!(
                                    "No local AI server responded on localhost:{}. Start {} or switch to a cloud provider in AI Settings.",
                                    p.local_port().unwrap_or(11434),
                                    p.short_label()
                                ),
                            ),
                            _ => (
                                "Connect an AI Provider".to_string(),
                                "Choose Gemini, OpenAI, Claude, NVIDIA NIM, Groq, DeepSeek, OpenRouter, or Local AI in AI Settings to start coding with AI."
                                    .to_string(),
                            ),
                        };
                        egui::Frame::none()
                            .fill(if is_dark {
                                Color32::from_rgb(38, 31, 20)
                            } else {
                                Color32::from_rgb(255, 248, 230)
                            })
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(208, 152, 48)))
                            .rounding(10.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.set_width((chat_inner_w - 24.0).max(120.0));
                                ui.label(
                                    RichText::new(title)
                                        .size(13.0)
                                        .strong()
                                        .color(pal.text_primary),
                                );
                                ui.add_space(3.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(body).size(12.0).color(pal.text_muted),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Open AI Settings")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(pal.accent)
                                            .rounding(7.0),
                                        )
                                        .clicked()
                                    {
                                        action = Some(AiUiAction::OpenSettings);
                                    }
                                    if ai
                                        .config
                                        .effective_provider()
                                        .map(|p| p.is_local())
                                        .unwrap_or(false)
                                    {
                                        if ui
                                            .add_enabled(
                                                !ai.fetching_models,
                                                egui::Button::new(
                                                    RichText::new("Retry Local Check").size(12.0),
                                                )
                                                .rounding(7.0),
                                            )
                                            .clicked()
                                        {
                                            action = Some(AiUiAction::FetchModels);
                                        }
                                    }
                                });
                            });
                    }

                    // Gorgeous Welcome Hero when no conversation has started yet
                    if !has_conversation {
                        let hero_w = (ui.available_width() - 4.0).max(140.0);
                        egui::Frame::none()
                            .fill(pal.card_bg)
                            .stroke(Stroke::new(1.0_f32, pal.card_border))
                            .rounding(12.0)
                            .inner_margin(Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.set_width((hero_w - 28.0).max(110.0));
                                ui.horizontal(|ui| {
                                    paint_ai_orb(ui, 26.0, pal.accent, pal.accent_soft);
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new("C Coding Copilot")
                                                .size(14.5)
                                                .strong()
                                                .color(pal.text_primary),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    "Debug errors, explain pointers & memory, or generate clean C code.",
                                                )
                                                .size(11.8)
                                                .color(pal.text_muted),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });

                                if is_ready {
                                    ui.add_space(12.0);
                                    ui.spacing_mut().item_spacing.y = 7.0;
                                    let starters: &[(&str, &str, AiResponseKind, bool, Color32)] = &[
                                        (
                                            "Explain my current C file line-by-line",
                                            "Explain my current C file clearly step-by-step with concise line-by-line descriptions.",
                                            AiResponseKind::ExplainError,
                                            true,
                                            pal.accent,
                                        ),
                                        (
                                            "Find bugs, warnings & memory leaks",
                                            "Check my current C file for any syntax errors, logic bugs, memory leaks, or undefined behavior. Explain any issues found and provide the corrected complete C code.",
                                            AiResponseKind::Normal,
                                            true,
                                            pal.warn_dot,
                                        ),
                                        (
                                            "Optimize & clean up my code",
                                            "Optimize and clean up my current C file while keeping the exact same behavior. Be concise and provide the complete improved C code.",
                                            AiResponseKind::Normal,
                                            true,
                                            pal.ok_dot,
                                        ),
                                        (
                                            "Write a C program with clean input/output",
                                            "Write a clean, well-commented C starter template with safe input handling and modular functions.",
                                            AiResponseKind::Normal,
                                            false,
                                            pal.accent_text,
                                        ),
                                    ];
                                    let item_w = (ui.available_width() - 2.0).max(110.0);
                                    for (idx, (title, prompt, kind, needs_file, dot_col)) in
                                        starters.iter().enumerate()
                                    {
                                        if *needs_file && !has_active_file {
                                            continue;
                                        }
                                        let card_resp = egui::Frame::none()
                                            .fill(pal.toolbar_bg)
                                            .stroke(Stroke::new(1.0_f32, pal.card_border))
                                            .rounding(8.0)
                                            .inner_margin(Margin::symmetric(10.0, 8.0))
                                            .show(ui, |ui| {
                                                ui.set_width((item_w - 20.0).max(90.0));
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                    let (dot_r, _) = ui.allocate_exact_size(
                                                        vec2(7.0, 7.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        dot_r.center(),
                                                        2.8,
                                                        *dot_col,
                                                    );
                                                    ui.label(
                                                        RichText::new(*title)
                                                            .size(12.2)
                                                            .color(pal.text_primary),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new("→")
                                                                    .size(12.0)
                                                                    .color(pal.text_muted),
                                                            );
                                                        },
                                                    );
                                                });
                                            });
                                        let resp = ui.interact(
                                            card_resp.response.rect,
                                            ui.id().with(("ai_starter_card", idx)),
                                            egui::Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            ui.painter().rect_stroke(
                                                card_resp.response.rect,
                                                8.0,
                                                Stroke::new(1.1_f32, *dot_col),
                                            );
                                            ui.painter().rect_filled(
                                                card_resp.response.rect,
                                                8.0,
                                                Color32::from_rgba_unmultiplied(
                                                    pal.accent.r(),
                                                    pal.accent.g(),
                                                    pal.accent.b(),
                                                    18,
                                                ),
                                            );
                                        }
                                        if resp.clicked() {
                                            let k = match kind {
                                                AiResponseKind::Normal => AiResponseKind::Normal,
                                                AiResponseKind::AutoFixError => {
                                                    AiResponseKind::AutoFixError
                                                }
                                                AiResponseKind::ExplainError => {
                                                    AiResponseKind::ExplainError
                                                }
                                            };
                                            action = Some(AiUiAction::SendPrompt(
                                                (*prompt).to_string(),
                                                k,
                                            ));
                                        }
                                    }
                                }
                            });
                    }

                    for (msg_idx, msg) in ai.messages.iter().enumerate() {
                        match msg.role {
                            ChatRole::User => {
                                let max_chars = msg
                                    .text
                                    .lines()
                                    .map(|l| l.chars().count())
                                    .max()
                                    .unwrap_or(1);
                                let max_user_w = (chat_inner_w * 0.84).max(120.0);
                                let bubble_w =
                                    (max_chars as f32 * 7.8 + 30.0).clamp(64.0, max_user_w);
                                let left_indent = (chat_inner_w - bubble_w).max(20.0);

                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.add_space(left_indent);
                                    egui::Frame::none()
                                        .fill(pal.user_bg)
                                        .stroke(Stroke::new(1.0_f32, pal.user_border))
                                        .rounding(egui::Rounding {
                                            nw: 14.0,
                                            ne: 4.0,
                                            sw: 14.0,
                                            se: 14.0,
                                        })
                                        .inner_margin(Margin::symmetric(13.0, 9.0))
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width((bubble_w - 26.0).max(38.0));
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&msg.text)
                                                            .size(13.2)
                                                            .color(pal.user_fg),
                                                    )
                                                    .wrap()
                                                    .selectable(true),
                                                );
                                            });
                                        });
                                });
                            }
                            ChatRole::Assistant => {
                                let (bg, border, title, title_col) = if msg.is_error {
                                    (
                                        pal.err_bg,
                                        pal.err_border,
                                        "AI Error",
                                        pal.err_dot,
                                    )
                                } else {
                                    (
                                        pal.card_bg,
                                        pal.card_border,
                                        "AI Assistant",
                                        pal.text_primary,
                                    )
                                };
                                let asst_w = (ui.available_width() - 4.0).max(140.0);

                                egui::Frame::none()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .rounding(12.0)
                                    .inner_margin(Margin::symmetric(13.0, 11.0))
                                    .show(ui, |ui| {
                                        ui.set_width((asst_w - 26.0).max(114.0));

                                        // Assistant message header row
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            if msg.is_error {
                                                let (r, _) = ui.allocate_exact_size(
                                                    vec2(14.0, 14.0),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().circle_filled(
                                                    r.center(),
                                                    5.0,
                                                    pal.err_dot,
                                                );
                                            } else {
                                                paint_ai_orb(ui, 15.0, pal.accent, pal.accent_soft);
                                            }
                                            ui.label(
                                                RichText::new(title)
                                                    .size(11.8)
                                                    .strong()
                                                    .color(title_col),
                                            );
                                            if !msg.is_error && !cur_model_short.is_empty() {
                                                ui.label(
                                                    RichText::new(&cur_model_short)
                                                        .size(10.5)
                                                        .color(pal.text_muted),
                                                );
                                            }

                                            if !msg.is_error {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        let copy_id = ui.make_persistent_id((
                                                            "ai_msg_copied",
                                                            msg_idx,
                                                        ));
                                                        let copied =
                                                            was_recently_copied(ui.ctx(), copy_id);
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(if copied {
                                                                        "Copied"
                                                                    } else {
                                                                        "Copy"
                                                                    })
                                                                    .size(10.8)
                                                                    .color(if copied {
                                                                        pal.ok_dot
                                                                    } else {
                                                                        pal.text_muted
                                                                    }),
                                                                )
                                                                .fill(pal.pill_bg)
                                                                .stroke(Stroke::new(
                                                                    1.0_f32,
                                                                    if copied {
                                                                        pal.ok_dot
                                                                    } else {
                                                                        pal.hairline
                                                                    },
                                                                ))
                                                                .rounding(6.0),
                                                            )
                                                            .on_hover_text("Copy entire reply")
                                                            .clicked()
                                                        {
                                                            ui.ctx().copy_text(msg.text.clone());
                                                            mark_copied_now(ui.ctx(), copy_id);
                                                        }
                                                    },
                                                );
                                            }
                                        });

                                        // Subtle hairline separator under header
                                        ui.add_space(4.0);
                                        let sep_w = ui.available_width().max(40.0);
                                        let (sep_rect, _) = ui.allocate_exact_size(
                                            vec2(sep_w, 1.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(sep_rect, 0.0, pal.hairline);
                                        ui.add_space(6.0);

                                        if let Some(code_act) = render_rich_markdown(
                                            ui,
                                            &msg.text,
                                            msg_idx,
                                            is_dark,
                                            &pal,
                                            code_font,
                                            has_active_file,
                                        ) {
                                            action = Some(code_act);
                                        }
                                    });
                            }
                            ChatRole::System => {
                                // Only show system notes once conversation has started (initial welcome is the Hero above)
                                if has_conversation {
                                    egui::Frame::none()
                                        .fill(pal.toolbar_bg)
                                        .stroke(Stroke::new(1.0_f32, pal.hairline))
                                        .rounding(9.0)
                                        .inner_margin(Margin::symmetric(11.0, 8.0))
                                        .show(ui, |ui| {
                                            ui.set_width((chat_inner_w - 26.0).max(110.0));
                                            if let Some(code_act) = render_rich_markdown(
                                                ui,
                                                &msg.text,
                                                msg_idx,
                                                is_dark,
                                                &pal,
                                                code_font,
                                                has_active_file,
                                            ) {
                                                action = Some(code_act);
                                            }
                                        });
                                }
                            }
                        }
                    }

                    // Animated 3-dot wave thinking indicator
                    if ai.busy {
                        let t = ui.ctx().input(|i| i.time);
                        ui.ctx().request_repaint_after(Duration::from_millis(45));
                        egui::Frame::none()
                            .fill(pal.card_bg)
                            .stroke(Stroke::new(1.0_f32, pal.card_border))
                            .rounding(12.0)
                            .inner_margin(Margin::symmetric(13.0, 10.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 7.0;
                                    paint_ai_orb(ui, 15.0, pal.accent, pal.accent_soft);
                                    let (dots_rect, _) = ui.allocate_exact_size(
                                        vec2(30.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    let p = ui.painter();
                                    for idx in 0..3 {
                                        let phase = (t * 5.2 - idx as f64 * 0.85).sin() as f32;
                                        let y_off = -phase.max(0.0) * 3.4;
                                        let alpha = (130.0 + phase.max(0.0) * 125.0) as u8;
                                        let col = Color32::from_rgba_unmultiplied(
                                            pal.accent.r(),
                                            pal.accent.g(),
                                            pal.accent.b(),
                                            alpha,
                                        );
                                        let x = dots_rect.left() + 5.0 + idx as f32 * 10.0;
                                        let y = dots_rect.center().y + 1.0 + y_off;
                                        p.circle_filled(egui::pos2(x, y), 2.8, col);
                                    }
                                    ui.label(
                                        RichText::new("Thinking...")
                                            .size(12.0)
                                            .color(pal.accent_text),
                                    );
                                });
                            });
                    }
                });
        });
    if show_custom_chat_border {
        paint_animated_border(ui, chat_box_resp.response.rect, 10.0, border_cfg);
    }

    // ── Quick Action Pill Strip ──
    if has_chips {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
            ui.add_enabled_ui(!ai.busy && is_ready, |ui| {
                if has_recent_error {
                    if draw_pill_chip(
                        ui,
                        "Fix Error",
                        pal.err_dot,
                        pal.chip_bg,
                        pal.err_dot,
                        pal.err_border,
                        pal.text_primary,
                        "Explain the error and provide corrected C code",
                    ) {
                        action = Some(AiUiAction::SendPrompt(
                            "Explain why the error in the output occurred, how to resolve it, and provide the complete corrected C code.".into(),
                            AiResponseKind::AutoFixError,
                        ));
                    }
                    if draw_pill_chip(
                        ui,
                        "Explain Error",
                        pal.warn_dot,
                        pal.chip_bg,
                        pal.warn_dot,
                        pal.chip_border,
                        pal.text_primary,
                        "Explain why the error happened without overwriting the file",
                    ) {
                        action = Some(AiUiAction::SendPrompt(
                            "Explain clearly why this error occurred in my C program and how I can fix it step by step.".into(),
                            AiResponseKind::ExplainError,
                        ));
                    }
                }
                if has_active_file {
                    if draw_pill_chip(
                        ui,
                        "Check Bugs",
                        pal.accent,
                        pal.chip_bg,
                        pal.accent,
                        pal.chip_border,
                        pal.text_primary,
                        "Audit the active C file for bugs, warnings, and edge cases",
                    ) {
                        action = Some(AiUiAction::SendPrompt(
                            "Check my current C file for any syntax errors, logic bugs, memory leaks, or undefined behavior. Explain any issues found and provide the corrected complete C code.".into(),
                            AiResponseKind::Normal,
                        ));
                    }
                    if draw_pill_chip(
                        ui,
                        "Optimize",
                        pal.ok_dot,
                        pal.chip_bg,
                        pal.ok_dot,
                        pal.chip_border,
                        pal.text_primary,
                        "Improve readability and performance of the active C file",
                    ) {
                        action = Some(AiUiAction::SendPrompt(
                            "Optimize and clean up my current C file while keeping the exact same behavior. Be concise and provide the complete improved C code.".into(),
                            AiResponseKind::Normal,
                        ));
                    }
                    if draw_pill_chip(
                        ui,
                        "Line-by-Line",
                        pal.accent_text,
                        pal.chip_bg,
                        pal.accent_text,
                        pal.chip_border,
                        pal.text_primary,
                        "Explain the active C file step-by-step and line-by-line",
                    ) {
                        action = Some(AiUiAction::SendPrompt(
                            "Explain my current C file clearly step-by-step with concise line-by-line descriptions.".into(),
                            AiResponseKind::ExplainError,
                        ));
                    }
                }
            });
        });
    }

    ui.add_space(6.0);

    // ── Elevated Multi-Line Chat Composer ──
    let mut send_now = false;
    let input_h = 46.0_f32;
    let box_inner_w = (stable_w - 22.0).max(140.0);

    let input_id = ui.make_persistent_id("ai_chat_input_box");
    let input_focused = ui.ctx().memory(|m| m.has_focus(input_id));

    egui::Frame::none()
        .fill(pal.composer_bg)
        .stroke(Stroke::new(
            if input_focused { 1.5_f32 } else { 1.0_f32 },
            if input_focused {
                pal.accent
            } else {
                pal.composer_border
            },
        ))
        .rounding(12.0)
        .inner_margin(Margin {
            left: 11.0,
            right: 9.0,
            top: 7.0,
            bottom: 7.0,
        })
        .show(ui, |ui| {
            ui.set_width(box_inner_w);
            let input_resp = egui::ScrollArea::vertical()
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
                            .font(FontId::proportional(13.2))
                            .hint_text("Ask AI to write, debug, or explain C code...")
                            .desired_rows(2)
                            .desired_width((box_inner_w - 6.0).max(80.0)),
                    )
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

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Enter send · Shift+Enter newline")
                        .size(10.5)
                        .color(pal.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ai.busy {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Stop")
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(208, 56, 62))
                                .rounding(8.0)
                                .min_size(vec2(62.0, 26.0)),
                            )
                            .on_hover_text("Stop generating AI answer")
                            .clicked()
                        {
                            action = Some(AiUiAction::StopGeneration);
                        }
                    } else {
                        let can_send = !ai.input.trim().is_empty() && is_ready;
                        let send_fill = if can_send {
                            pal.accent
                        } else {
                            pal.pill_bg
                        };
                        let send_fg = if can_send {
                            Color32::WHITE
                        } else {
                            pal.text_muted
                        };
                        if ui
                            .add_enabled(
                                can_send,
                                egui::Button::new(
                                    RichText::new("Send")
                                        .size(12.0)
                                        .strong()
                                        .color(send_fg),
                                )
                                .fill(send_fill)
                                .rounding(8.0)
                                .min_size(vec2(62.0, 26.0)),
                            )
                            .clicked()
                        {
                            send_now = true;
                        }
                    }
                });
            });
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

