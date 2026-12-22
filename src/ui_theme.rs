// ───────────────────────────── Shared UI Theme & VS Code Modal Components ─────────────────────────────

/// Shared visual palette for Settings, AI Settings, and GitHub modal cards and typography.
struct SettingsPalette {
    sidebar_bg: Color32,
    pane_bg: Color32,
    card_bg: Color32,
    border_col: Color32,
    muted_col: Color32,
    text_col: Color32,
    accent_col: Color32,
    is_dark: bool,
}

impl SettingsPalette {
    fn new(is_dark: bool, accent_col: Color32) -> Self {
        if is_dark {
            Self {
                sidebar_bg: Color32::from_rgb(17, 21, 29),
                pane_bg: Color32::from_rgb(21, 25, 35),
                card_bg: Color32::from_rgb(27, 33, 45),
                border_col: Color32::from_rgb(46, 54, 70),
                muted_col: Color32::from_rgb(148, 160, 178),
                text_col: Color32::from_rgb(232, 238, 247),
                accent_col,
                is_dark,
            }
        } else {
            Self {
                sidebar_bg: Color32::from_rgb(242, 245, 250),
                pane_bg: Color32::from_rgb(247, 249, 252),
                card_bg: Color32::from_rgb(255, 255, 255),
                border_col: Color32::from_rgb(207, 216, 230),
                muted_col: Color32::from_rgb(84, 96, 116),
                text_col: Color32::from_rgb(20, 28, 42),
                accent_col,
                is_dark,
            }
        }
    }
}

/// Multi-word token search matcher (all whitespace-separated tokens must match).
fn search_matches(query: &str, haystack: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = haystack.to_lowercase();
    q.split_whitespace().all(|tok| hay.contains(tok))
}

/// Renders a polished VS Code-style modal search bar with magnifying-glass icon,
/// accent focus border, live match count badge, and inline Clear button.
fn draw_modal_search_bar(
    ui: &mut egui::Ui,
    pal: &SettingsPalette,
    query: &mut String,
    hint: &str,
    total_w: f32,
    match_count: Option<usize>,
) {
    let active = !query.trim().is_empty();
    let frame_fill = if pal.is_dark {
        Color32::from_rgb(15, 19, 26)
    } else {
        Color32::WHITE
    };
    let frame_stroke = if active {
        Stroke::new(1.2_f32, pal.accent_col)
    } else {
        Stroke::new(1.0_f32, pal.border_col)
    };
    egui::Frame::none()
        .fill(frame_fill)
        .stroke(frame_stroke)
        .rounding(7.0)
        .inner_margin(Margin::symmetric(10.0, 5.0))
        .show(ui, |ui| {
            ui.set_width((total_w - 22.0).max(240.0));
            ui.horizontal(|ui| {
                // Crisp painted magnifying-glass icon
                let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                let p = ui.painter();
                let icon_col = if active { pal.accent_col } else { pal.muted_col };
                let center = Pos2::new(icon_rect.min.x + 5.5, icon_rect.center().y - 1.0);
                p.circle_stroke(center, 4.2, Stroke::new(1.5_f32, icon_col));
                p.line_segment(
                    [
                        Pos2::new(center.x + 3.1, center.y + 3.1),
                        Pos2::new(center.x + 6.4, center.y + 6.4),
                    ],
                    Stroke::new(1.6_f32, icon_col),
                );

                let right_reserve = if active { 118.0 } else { 24.0 };
                ui.add(
                    egui::TextEdit::singleline(query)
                        .frame(false)
                        .hint_text(hint)
                        .desired_width((total_w - right_reserve - 42.0).max(160.0)),
                );

                if active {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Clear").size(11.2).color(pal.text_col),
                                )
                                .rounding(4.0)
                                .min_size(vec2(0.0, 20.0)),
                            )
                            .clicked()
                        {
                            query.clear();
                        }
                        if let Some(n) = match_count {
                            let badge_txt = if n == 1 {
                                "1 match".to_string()
                            } else {
                                format!("{n} matches")
                            };
                            let badge_bg = Color32::from_rgba_unmultiplied(
                                pal.accent_col.r(),
                                pal.accent_col.g(),
                                pal.accent_col.b(),
                                if pal.is_dark { 42 } else { 26 },
                            );
                            egui::Frame::none()
                                .fill(badge_bg)
                                .rounding(4.0)
                                .inner_margin(Margin::symmetric(6.0, 1.5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(badge_txt)
                                            .size(11.0)
                                            .strong()
                                            .color(pal.accent_col),
                                    );
                                });
                        }
                    });
                }
            });
        });
}

/// Clean empty-search feedback shown when no cards match the current modal query.
fn draw_empty_search_state(ui: &mut egui::Ui, pal: &SettingsPalette, noun: &str, query: &str) {
    ui.add_space(32.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(format!("No {noun} matching \"{}\"", query.trim()))
                .size(13.5)
                .strong()
                .color(pal.text_col),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Try a shorter keyword or click Clear to browse all sections.")
                .size(11.8)
                .color(pal.muted_col),
        );
    });
}

/// Renders a tidy VS Code-style settings card with a vertical layout inside.
fn settings_card(
    ui: &mut egui::Ui,
    pal: &SettingsPalette,
    title: &str,
    description: &str,
    add_body: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::none()
        .fill(pal.card_bg)
        .stroke(Stroke::new(1.0_f32, pal.border_col))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).size(13.8).strong().color(pal.text_col));
                ui.add_space(2.0);
                ui.label(RichText::new(description).size(11.8).color(pal.muted_col));
                ui.add_space(8.0);
                add_body(ui);
            });
        });
    ui.add_space(10.0);
}

/// Shared VS Code-style vertical navigation sidebar used by Settings, AI Settings, and GitHub modals.
fn draw_sidebar_nav<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    pal: &SettingsPalette,
    sidebar_w: f32,
    content_h: f32,
    items: &[(T, &str)],
    current: &mut T,
    searching: bool,
    search_text: &mut String,
) {
    egui::Frame::none()
        .fill(pal.sidebar_bg)
        .stroke(Stroke::new(1.0_f32, pal.border_col))
        .rounding(8.0)
        .inner_margin(Margin::symmetric(8.0, 10.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(sidebar_w - 16.0);
                ui.set_min_height(content_h - 20.0);

                if searching {
                    ui.label(
                        RichText::new("SEARCHING ALL")
                            .size(10.2)
                            .strong()
                            .color(pal.accent_col),
                    );
                    ui.add_space(6.0);
                }

                for &(tab_id, label) in items {
                    let active = !searching && *current == tab_id;
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(sidebar_w - 16.0, 34.0),
                        Sense::click(),
                    );
                    if resp.hovered() || active {
                        let bg = if active {
                            Color32::from_rgba_unmultiplied(
                                pal.accent_col.r(),
                                pal.accent_col.g(),
                                pal.accent_col.b(),
                                if pal.is_dark { 42 } else { 26 },
                            )
                        } else if pal.is_dark {
                            Color32::from_rgb(30, 36, 48)
                        } else {
                            Color32::from_rgb(228, 234, 245)
                        };
                        ui.painter().rect_filled(rect, 6.0, bg);
                    }
                    if active {
                        let bar = egui::Rect::from_min_size(
                            Pos2::new(rect.min.x + 2.0, rect.min.y + 7.0),
                            vec2(3.0, rect.height() - 14.0),
                        );
                        ui.painter().rect_filled(bar, 1.5, pal.accent_col);
                    }
                    ui.painter().text(
                        Pos2::new(rect.min.x + 14.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(13.0),
                        if active { pal.accent_col } else { pal.text_col },
                    );
                    if resp.clicked() {
                        *current = tab_id;
                        search_text.clear();
                    }
                    ui.add_space(4.0);
                }
            });
        });
}

/// Reusable color picker row with fixed-width label and optional Reset button.
fn color_setting_row(
    ui: &mut egui::Ui,
    label: &str,
    opt: &mut Option<[u8; 3]>,
    default_rgb: [u8; 3],
    label_w: f32,
) -> bool {
    let mut row_changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(label_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(label_w);
                ui.label(RichText::new(label).size(12.5));
            },
        );
        let mut rgb = opt.unwrap_or(default_rgb);
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            *opt = Some(rgb);
            row_changed = true;
        }
        if opt.is_some() && ui.small_button("Reset").clicked() {
            *opt = None;
            row_changed = true;
        }
    });
    row_changed
}

/// Compact, perfectly aligned color picker cell for multi-column Appearance grids.
fn color_grid_cell(
    ui: &mut egui::Ui,
    label: &str,
    opt: &mut Option<[u8; 3]>,
    default_rgb: [u8; 3],
    label_w: f32,
) -> bool {
    let mut cell_changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.allocate_ui_with_layout(
            vec2(label_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(label_w);
                ui.label(RichText::new(label).size(12.2));
            },
        );
        let mut rgb = opt.unwrap_or(default_rgb);
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            *opt = Some(rgb);
            cell_changed = true;
        }
        if opt.is_some() {
            if ui
                .small_button("×")
                .on_hover_text("Reset to theme default")
                .clicked()
            {
                *opt = None;
                cell_changed = true;
            }
        } else {
            ui.add_space(18.0);
        }
    });
    cell_changed
}

/// Reusable font size + font family rows shared by Editor and Output Console.
fn font_controls_rows(
    ui: &mut egui::Ui,
    combo_id: &str,
    font_size: &mut f32,
    font_style: &mut FontStyle,
    label_w: f32,
) -> bool {
    let mut row_changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(label_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(RichText::new("Font Size").size(12.5));
            },
        );
        if ui
            .add(
                egui::Slider::new(font_size, 11.0..=28.0)
                    .step_by(1.0)
                    .suffix(" px"),
            )
            .changed()
        {
            row_changed = true;
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(label_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(RichText::new("Font Family").size(12.5));
            },
        );
        egui::ComboBox::from_id_salt(combo_id)
            .selected_text(font_style.label())
            .width(190.0)
            .show_ui(ui, |ui| {
                for fs in FontStyle::ALL {
                    if ui.selectable_value(font_style, fs, fs.label()).changed() {
                        row_changed = true;
                    }
                }
            });
    });
    row_changed
}
