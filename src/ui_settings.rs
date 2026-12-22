// ───────────────────────────── Settings & AI Settings Modals ─────────────────────────────

impl App {
    /// Applies System, Dark, or Light theme cleanly, clearing stale custom panel overrides.
    fn apply_theme_preset(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        self.theme = mode;
        if mode == ThemeMode::System {
            self.system_is_dark = detect_system_dark_mode();
        }
        self.custom_bg = None;
        self.custom_topbar_bg = None;
        self.custom_tabbar_bg = None;
        self.custom_statusbar_bg = None;
        self.custom_explorer_bg = None;
        self.custom_editor_bg = None;
        self.custom_out_bg = None;
        self.custom_ai_bg = None;
        self.custom_editor_fg = None;
        self.custom_output_fg = None;
        self.custom_input_fg = None;
        self.apply_current_theme(ctx);
    }

    /// Clean, VS Code-inspired Settings window with live search, vertical left sidebar,
    /// two-theme Dark/Light selector, and card-based setting groups (AI Settings lives in its own modal).
    fn draw_settings_modal(
        &mut self,
        ctx: &egui::Context,
        is_dark: bool,
        accent_col: Color32,
        compiler_missing: bool,
    ) {
        if !self.settings_open || compiler_missing {
            return;
        }
        let screen_rect = ctx.screen_rect();
        let win_w = (screen_rect.width() - 80.0).clamp(620.0, 840.0);
        let content_h = (screen_rect.height() * 0.62).clamp(340.0, 500.0);
        let sidebar_w = 168.0_f32;
        let pane_w = (win_w - sidebar_w - 36.0).max(380.0);
        let pal = SettingsPalette::new(is_dark, accent_col);

        let mut open = self.settings_open;
        let mut close_clicked = false;
        let mut changed = false;

        show_modal_backdrop(ctx, "settings_modal_backdrop", if is_dark { 145 } else { 85 });

        egui::Window::new(RichText::new("Settings").size(15.5).strong())
            .open(&mut open)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2(win_w, content_h + 112.0))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(win_w);

                    // ── Top Search Bar (shared polished VS Code-style search) ──
                    let set_q_snap = self.settings_search.clone();
                    let set_searching_pre = !set_q_snap.trim().is_empty();
                    let set_card_keywords = [
                        "theme system dark light mode appearance auto os",
                        "density compact comfortable corner radius rounding spacing ui",
                        "accent button color highlight primary blue indigo emerald purple amber rose teal",
                        "surface background explorer pinned editor output ai panel window color",
                        "border animation glow blinking circling effect",
                        "editor line numbers highlight current line auto close brackets quotes tab width indent",
                        "code formatting formatter built-in clang-format format on save style",
                        "autocomplete suggestions ghost text intellisense snippets",
                        "editor font size family text color typography",
                        "output cursor blinking newline execution end",
                        "output console font size family text input color typography",
                        "autosave save files automatically workspace",
                        "build cache windows defender performance compile folder",
                    ];
                    let set_match_count = if set_searching_pre {
                        Some(
                            set_card_keywords
                                .iter()
                                .filter(|kw| search_matches(&set_q_snap, kw))
                                .count(),
                        )
                    } else {
                        None
                    };
                    draw_modal_search_bar(
                        ui,
                        &pal,
                        &mut self.settings_search,
                        "Search settings (theme, light, dark, line numbers, tab size, font, cursor, autosave)...",
                        win_w,
                        set_match_count,
                    );
                    ui.add_space(8.0);

                    let q_text = self.settings_search.clone();
                    let searching = !q_text.trim().is_empty();
                    let matches_q = |keywords: &str| -> bool {
                        search_matches(&q_text, keywords)
                    };

                    // ── Two-Column Body: Vertical Sidebar + Vertical Content Pane ──
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        // Left Navigation Sidebar (shared VS Code-style component)
                        draw_sidebar_nav(
                            ui,
                            &pal,
                            sidebar_w,
                            content_h,
                            &[
                                (SettingsTab::Appearance, "Appearance"),
                                (SettingsTab::Editor, "Editor"),
                                (SettingsTab::Output, "Output Console"),
                                (SettingsTab::Workspace, "Workspace & Build"),
                            ],
                            &mut self.settings_tab,
                            searching,
                            &mut self.settings_search,
                        );

                        // Right Settings Content Pane (explicit vertical layout!)
                        egui::Frame::none()
                            .fill(pal.pane_bg)
                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                            .rounding(8.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(pane_w - 24.0);
                                    ui.set_min_height(content_h - 24.0);

                                    egui::ScrollArea::vertical()
                                        .id_salt("vscode_settings_scroll")
                                        .max_height(content_h - 24.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width((pane_w - 36.0).max(320.0));
                                                let show_appearance = searching
                                                    || self.settings_tab == SettingsTab::Appearance;
                                                let show_editor = searching
                                                    || self.settings_tab == SettingsTab::Editor;
                                                let show_output = searching
                                                    || self.settings_tab == SettingsTab::Output;
                                                let show_workspace = searching
                                                    || self.settings_tab == SettingsTab::Workspace;
                                                let mut any_shown = false;

                                                // ══════════════════ APPEARANCE ══════════════════
                                                if show_appearance {
                                                    if matches_q("theme system dark light mode appearance auto os") {
                                                        any_shown = true;
                                                        let sys_hint = if self.system_is_dark {
                                                            "System (Dark)"
                                                        } else {
                                                            "System (Light)"
                                                        };
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Color Theme",
                                                            "Match your computer's OS theme automatically, or choose Dark or Light mode.",
                                                            |ui| {
                                                                let sys_sel = matches!(self.theme, ThemeMode::System);
                                                                let dark_sel = matches!(self.theme, ThemeMode::Dark);
                                                                let light_sel = matches!(self.theme, ThemeMode::Light);
                                                                ui.horizontal_wrapped(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                                    for (mode, label, sel) in [
                                                                        (ThemeMode::System, sys_hint, sys_sel),
                                                                        (ThemeMode::Dark, "Dark", dark_sel),
                                                                        (ThemeMode::Light, "Light", light_sel),
                                                                    ] {
                                                                        let btn = egui::Button::new(
                                                                            RichText::new(label)
                                                                                .size(12.8)
                                                                                .strong()
                                                                                .color(if sel {
                                                                                    Color32::WHITE
                                                                                } else {
                                                                                    pal.text_col
                                                                                }),
                                                                        )
                                                                        .fill(if sel {
                                                                            pal.accent_col
                                                                        } else if pal.is_dark {
                                                                            Color32::from_rgb(35, 41, 55)
                                                                        } else {
                                                                            Color32::from_rgb(245, 248, 252)
                                                                        })
                                                                        .stroke(Stroke::new(
                                                                            1.0_f32,
                                                                            if sel {
                                                                                pal.accent_col
                                                                            } else {
                                                                                pal.border_col
                                                                            },
                                                                        ))
                                                                        .rounding(6.0)
                                                                        .min_size(vec2(114.0, 32.0));
                                                                        if ui.add(btn).clicked() {
                                                                            self.apply_theme_preset(ctx, mode);
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    }

                                                    if matches_q("density compact comfortable corner radius rounding spacing ui") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Interface Density & Corners",
                                                            "Adjust spacing compactness and corner roundness across buttons, inputs, and panels.",
                                                            |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(125.0, 22.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.label(RichText::new("Layout Density").size(12.5));
                                                                        },
                                                                    );
                                                                    for (compact, lbl) in [
                                                                        (false, "Comfortable"),
                                                                        (true, "Compact"),
                                                                    ] {
                                                                        if ui
                                                                            .selectable_value(&mut self.ui_compact, compact, lbl)
                                                                            .changed()
                                                                        {
                                                                            self.apply_current_theme(ctx);
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                });
                                                                ui.add_space(6.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(125.0, 22.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.label(RichText::new("Corner Radius").size(12.5));
                                                                        },
                                                                    );
                                                                    if ui
                                                                        .add(
                                                                            egui::Slider::new(&mut self.ui_rounding, 2.0..=12.0)
                                                                                .step_by(1.0)
                                                                                .suffix(" px"),
                                                                        )
                                                                        .changed()
                                                                    {
                                                                        self.apply_current_theme(ctx);
                                                                        changed = true;
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    }

                                                    if matches_q("accent button color highlight primary blue indigo emerald purple amber rose teal") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Accent Color",
                                                            "Highlight color for active tabs, focus borders, and primary actions.",
                                                            |ui| {
                                                                ui.horizontal_wrapped(|ui| {
                                                                    let mut rgb = self.custom_btn.unwrap_or([37, 99, 235]);
                                                                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                                        self.custom_btn = Some(rgb);
                                                                        self.apply_current_theme(ctx);
                                                                        changed = true;
                                                                    }
                                                                    let presets: &[(&str, [u8; 3])] = &[
                                                                        ("Blue", [37, 99, 235]),
                                                                        ("Indigo", [79, 70, 229]),
                                                                        ("Emerald", [16, 152, 98]),
                                                                        ("Teal", [13, 148, 136]),
                                                                        ("Purple", [124, 58, 237]),
                                                                        ("Amber", [217, 119, 6]),
                                                                        ("Rose", [225, 29, 72]),
                                                                    ];
                                                                    for &(name, col) in presets {
                                                                        let is_sel = self.custom_btn == Some(col);
                                                                        let swatch = Color32::from_rgb(col[0], col[1], col[2]);
                                                                        let btn = egui::Button::new(
                                                                            RichText::new(name)
                                                                                .size(12.0)
                                                                                .color(if is_sel { Color32::WHITE } else { pal.text_col }),
                                                                        )
                                                                        .fill(if is_sel {
                                                                            swatch
                                                                        } else if pal.is_dark {
                                                                            Color32::from_rgb(33, 39, 53)
                                                                        } else {
                                                                            Color32::from_rgb(245, 248, 252)
                                                                        })
                                                                        .stroke(Stroke::new(
                                                                            1.0_f32,
                                                                            if is_sel { swatch } else { pal.border_col },
                                                                        ))
                                                                        .rounding(5.0);
                                                                        if ui.add(btn).clicked() {
                                                                            self.custom_btn = Some(col);
                                                                            self.apply_current_theme(ctx);
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                    if self.custom_btn.is_some() && ui.small_button("Reset").clicked() {
                                                                        self.custom_btn = None;
                                                                        self.apply_current_theme(ctx);
                                                                        changed = true;
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    }

                                                    if matches_q("surface background toolbar tabbar statusbar explorer pinned editor output ai panel window text input color") {
                                                        any_shown = true;
                                                        let dark_now = is_dark;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Panel & Surface Colors",
                                                            "Customize backgrounds, toolbars, text, and highlights across the IDE.",
                                                            |ui| {
                                                                let col_lbl_w = 132.0_f32;
                                                                ui.label(
                                                                    RichText::new("PANELS & BARS")
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(pal.muted_col),
                                                                );
                                                                ui.add_space(4.0);
                                                                egui::Grid::new("appearance_surfaces_grid")
                                                                    .num_columns(2)
                                                                    .spacing(vec2(18.0, 6.0))
                                                                    .show(ui, |ui| {
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Window Background",
                                                                            &mut self.custom_bg,
                                                                            if dark_now { [18, 21, 28] } else { [244, 246, 250] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            self.apply_current_theme(ctx);
                                                                            changed = true;
                                                                        }
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Top Toolbar",
                                                                            &mut self.custom_topbar_bg,
                                                                            if dark_now { [22, 26, 35] } else { [243, 245, 249] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        ui.end_row();

                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Tab Bar Strip",
                                                                            &mut self.custom_tabbar_bg,
                                                                            if dark_now { [18, 21, 28] } else { [236, 240, 247] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Status Bar",
                                                                            &mut self.custom_statusbar_bg,
                                                                            if dark_now { [20, 24, 33] } else { [241, 245, 249] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        ui.end_row();

                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "File Explorer",
                                                                            &mut self.custom_explorer_bg,
                                                                            if dark_now { [22, 26, 35] } else { [236, 240, 247] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Code Editor",
                                                                            &mut self.custom_editor_bg,
                                                                            if dark_now { [13, 17, 23] } else { [255, 255, 255] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        ui.end_row();

                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Output Console",
                                                                            &mut self.custom_out_bg,
                                                                            if dark_now { [13, 16, 22] } else { [248, 250, 253] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "AI Chat Panel",
                                                                            &mut self.custom_ai_bg,
                                                                            if dark_now { [20, 24, 34] } else { [242, 245, 251] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        ui.end_row();
                                                                    });

                                                                ui.add_space(10.0);
                                                                ui.label(
                                                                    RichText::new("TEXT & HIGHLIGHTS")
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(pal.muted_col),
                                                                );
                                                                ui.add_space(4.0);
                                                                egui::Grid::new("appearance_text_colors_grid")
                                                                    .num_columns(2)
                                                                    .spacing(vec2(18.0, 6.0))
                                                                    .show(ui, |ui| {
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Pinned Highlight",
                                                                            &mut self.custom_pinned_bg,
                                                                            if dark_now { [245, 195, 75] } else { [235, 175, 52] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Editor Text",
                                                                            &mut self.custom_editor_fg,
                                                                            if dark_now { [226, 232, 244] } else { [24, 32, 46] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        ui.end_row();

                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Output Text",
                                                                            &mut self.custom_output_fg,
                                                                            if dark_now { [218, 226, 238] } else { [24, 32, 46] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        if color_grid_cell(
                                                                            ui,
                                                                            "Input (stdin) Text",
                                                                            &mut self.custom_input_fg,
                                                                            if dark_now { [102, 230, 175] } else { [15, 128, 86] },
                                                                            col_lbl_w,
                                                                        ) {
                                                                            changed = true;
                                                                        }
                                                                        ui.end_row();
                                                                    });

                                                                let any_custom_col = self.custom_bg.is_some()
                                                                    || self.custom_topbar_bg.is_some()
                                                                    || self.custom_tabbar_bg.is_some()
                                                                    || self.custom_statusbar_bg.is_some()
                                                                    || self.custom_explorer_bg.is_some()
                                                                    || self.custom_editor_bg.is_some()
                                                                    || self.custom_out_bg.is_some()
                                                                    || self.custom_ai_bg.is_some()
                                                                    || self.custom_pinned_bg.is_some()
                                                                    || self.custom_editor_fg.is_some()
                                                                    || self.custom_output_fg.is_some()
                                                                    || self.custom_input_fg.is_some();
                                                                if any_custom_col {
                                                                    ui.add_space(8.0);
                                                                    if ui
                                                                        .add(
                                                                            egui::Button::new(
                                                                                RichText::new("Reset All Surface Colors")
                                                                                    .size(11.6)
                                                                                    .color(pal.text_col),
                                                                            )
                                                                            .rounding(5.0),
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        self.custom_bg = None;
                                                                        self.custom_topbar_bg = None;
                                                                        self.custom_tabbar_bg = None;
                                                                        self.custom_statusbar_bg = None;
                                                                        self.custom_explorer_bg = None;
                                                                        self.custom_editor_bg = None;
                                                                        self.custom_out_bg = None;
                                                                        self.custom_ai_bg = None;
                                                                        self.custom_pinned_bg = None;
                                                                        self.custom_editor_fg = None;
                                                                        self.custom_output_fg = None;
                                                                        self.custom_input_fg = None;
                                                                        self.apply_current_theme(ctx);
                                                                        changed = true;
                                                                    }
                                                                }
                                                            },
                                                        );
                                                    }

                                                    if matches_q("border animation glow blinking circling orbit neon scanner preset effect color") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Panel Border Effects",
                                                            "Animated borders, presets, and up to 5 gradient colors for Output and AI Chat panels.",
                                                            |ui| {
                                                                let row_lbl_w = 68.0_f32;

                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(row_lbl_w, 24.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.set_min_width(row_lbl_w);
                                                                            ui.label(RichText::new("Style").size(12.3).color(pal.muted_col));
                                                                        },
                                                                    );
                                                                    ui.horizontal_wrapped(|ui| {
                                                                        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                                                                        for m in BorderEffectMode::ALL {
                                                                            if ui
                                                                                .selectable_value(&mut self.border_cfg.mode, m, m.label())
                                                                                .changed()
                                                                            {
                                                                                changed = true;
                                                                            }
                                                                        }
                                                                    });
                                                                });

                                                                ui.add_space(6.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(row_lbl_w, 22.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.set_min_width(row_lbl_w);
                                                                            ui.label(RichText::new("Active").size(12.3).color(pal.muted_col));
                                                                        },
                                                                    );
                                                                    for (tr, lbl) in [
                                                                        (BorderTrigger::AlwaysOn, "Always On"),
                                                                        (BorderTrigger::Running, "While Running / Answering"),
                                                                    ] {
                                                                        if ui
                                                                            .selectable_value(&mut self.border_cfg.trigger, tr, lbl)
                                                                            .changed()
                                                                        {
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                });

                                                                ui.add_space(6.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(row_lbl_w, 22.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.set_min_width(row_lbl_w);
                                                                            ui.label(RichText::new("Panels").size(12.3).color(pal.muted_col));
                                                                        },
                                                                    );
                                                                    if ui.checkbox(&mut self.border_cfg.apply_output, "Output Panel").changed() {
                                                                        changed = true;
                                                                    }
                                                                    ui.add_space(6.0);
                                                                    if ui.checkbox(&mut self.border_cfg.apply_chatbox, "AI Chat Panel").changed() {
                                                                        changed = true;
                                                                    }
                                                                });

                                                                ui.add_space(8.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(row_lbl_w, 24.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.set_min_width(row_lbl_w);
                                                                            ui.label(RichText::new("Presets").size(12.3).color(pal.muted_col));
                                                                        },
                                                                    );
                                                                    ui.horizontal_wrapped(|ui| {
                                                                        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                                                                        type BorderPreset = (
                                                                            &'static str,
                                                                            [u8; 3],
                                                                            Option<[u8; 3]>,
                                                                            Option<[u8; 3]>,
                                                                            Option<[u8; 3]>,
                                                                            Option<[u8; 3]>,
                                                                        );
                                                                        let border_presets: &[BorderPreset] = &[
                                                                            ("Cyber Blue", [56, 130, 246], Some([34, 211, 238]), Some([99, 102, 241]), None, None),
                                                                            ("Neon Sunset", [244, 63, 94], Some([251, 146, 60]), Some([250, 204, 21]), Some([168, 85, 247]), None),
                                                                            ("Matrix", [34, 197, 94], Some([16, 185, 129]), Some([132, 204, 22]), None, None),
                                                                            ("Aurora", [56, 189, 248], Some([52, 211, 153]), Some([167, 139, 250]), Some([244, 114, 182]), None),
                                                                            ("Blood Moon", [239, 68, 68], Some([249, 115, 22]), Some([153, 27, 27]), None, None),
                                                                            ("RGB Prism", [239, 68, 68], Some([245, 158, 11]), Some([16, 185, 129]), Some([59, 130, 246]), Some([168, 85, 247])),
                                                                        ];
                                                                        for &(pname, c1, c2, c3, c4, c5) in border_presets {
                                                                            let is_sel = self.border_cfg.color1 == c1
                                                                                && self.border_cfg.color2 == c2
                                                                                && self.border_cfg.color3 == c3
                                                                                && self.border_cfg.color4 == c4
                                                                                && self.border_cfg.color5 == c5;
                                                                            let sw = Color32::from_rgb(c1[0], c1[1], c1[2]);
                                                                            let btn = egui::Button::new(
                                                                                RichText::new(pname)
                                                                                    .size(11.6)
                                                                                    .color(if is_sel { Color32::WHITE } else { pal.text_col }),
                                                                            )
                                                                            .fill(if is_sel {
                                                                                sw
                                                                            } else if pal.is_dark {
                                                                                Color32::from_rgb(33, 39, 53)
                                                                            } else {
                                                                                Color32::from_rgb(245, 248, 252)
                                                                            })
                                                                            .stroke(Stroke::new(
                                                                                1.0_f32,
                                                                                if is_sel { sw } else { pal.border_col },
                                                                            ))
                                                                            .rounding(5.0);
                                                                            if ui.add(btn).clicked() {
                                                                                self.border_cfg.color1 = c1;
                                                                                self.border_cfg.color2 = c2;
                                                                                self.border_cfg.color3 = c3;
                                                                                self.border_cfg.color4 = c4;
                                                                                self.border_cfg.color5 = c5;
                                                                                changed = true;
                                                                            }
                                                                        }
                                                                    });
                                                                });

                                                                ui.add_space(8.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(row_lbl_w, 22.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.set_min_width(row_lbl_w);
                                                                            ui.label(RichText::new("Colors").size(12.3).color(pal.muted_col));
                                                                        },
                                                                    );
                                                                    ui.horizontal_wrapped(|ui| {
                                                                        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                                            ui.label(RichText::new("1").size(12.0).strong());
                                                                            if ui.color_edit_button_srgb(&mut self.border_cfg.color1).changed() {
                                                                                changed = true;
                                                                            }
                                                                        });
                                                                        let mut use_c2 = self.border_cfg.color2.is_some();
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                                            if ui.checkbox(&mut use_c2, "2").changed() {
                                                                                self.border_cfg.color2 = if use_c2 { Some([145, 70, 255]) } else { None };
                                                                                changed = true;
                                                                            }
                                                                            if let Some(ref mut c2) = self.border_cfg.color2 {
                                                                                if ui.color_edit_button_srgb(c2).changed() {
                                                                                    changed = true;
                                                                                }
                                                                            }
                                                                        });
                                                                        let mut use_c3 = self.border_cfg.color3.is_some();
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                                            if ui.checkbox(&mut use_c3, "3").changed() {
                                                                                self.border_cfg.color3 = if use_c3 { Some([35, 220, 175]) } else { None };
                                                                                changed = true;
                                                                            }
                                                                            if let Some(ref mut c3) = self.border_cfg.color3 {
                                                                                if ui.color_edit_button_srgb(c3).changed() {
                                                                                    changed = true;
                                                                                }
                                                                            }
                                                                        });
                                                                        let mut use_c4 = self.border_cfg.color4.is_some();
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                                            if ui.checkbox(&mut use_c4, "4").changed() {
                                                                                self.border_cfg.color4 = if use_c4 { Some([250, 175, 45]) } else { None };
                                                                                changed = true;
                                                                            }
                                                                            if let Some(ref mut c4) = self.border_cfg.color4 {
                                                                                if ui.color_edit_button_srgb(c4).changed() {
                                                                                    changed = true;
                                                                                }
                                                                            }
                                                                        });
                                                                        let mut use_c5 = self.border_cfg.color5.is_some();
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                                            if ui.checkbox(&mut use_c5, "5").changed() {
                                                                                self.border_cfg.color5 = if use_c5 { Some([244, 63, 94]) } else { None };
                                                                                changed = true;
                                                                            }
                                                                            if let Some(ref mut c5) = self.border_cfg.color5 {
                                                                                if ui.color_edit_button_srgb(c5).changed() {
                                                                                    changed = true;
                                                                                }
                                                                            }
                                                                        });
                                                                    });
                                                                });
                                                            },
                                                        );
                                                    }
                                                }

                                                // ══════════════════ EDITOR ══════════════════
                                                if show_editor {
                                                    if matches_q("code formatting formatter built-in clang-format format on save style") {
                                                        any_shown = true;
                                                        let cf_installed = self.clang_format_path.is_some();
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Code Formatting",
                                                            "Choose between the built-in C formatter and clang-format (clang-format is enabled only when installed).",
                                                            |ui| {
                                                                ui.horizontal_wrapped(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                                    let bi_sel = self.formatter_mode == FormatterMode::BuiltIn;
                                                                    let cf_sel = cf_installed && self.formatter_mode == FormatterMode::ClangFormat;

                                                                    let bi_btn = egui::Button::new(
                                                                        RichText::new("Built-in Formatter")
                                                                            .size(12.6)
                                                                            .strong()
                                                                            .color(if bi_sel { Color32::WHITE } else { pal.text_col }),
                                                                    )
                                                                    .fill(if bi_sel {
                                                                        pal.accent_col
                                                                    } else if pal.is_dark {
                                                                        Color32::from_rgb(35, 41, 55)
                                                                    } else {
                                                                        Color32::from_rgb(245, 248, 252)
                                                                    })
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        if bi_sel { pal.accent_col } else { pal.border_col },
                                                                    ))
                                                                    .rounding(6.0)
                                                                    .min_size(vec2(142.0, 30.0));
                                                                    if ui.add(bi_btn).clicked() {
                                                                        self.formatter_mode = FormatterMode::BuiltIn;
                                                                        changed = true;
                                                                    }

                                                                    let cf_btn = egui::Button::new(
                                                                        RichText::new("clang-format")
                                                                            .size(12.6)
                                                                            .strong()
                                                                            .color(if !cf_installed {
                                                                                pal.muted_col
                                                                            } else if cf_sel {
                                                                                Color32::WHITE
                                                                            } else {
                                                                                pal.text_col
                                                                            }),
                                                                    )
                                                                    .fill(if cf_sel {
                                                                        pal.accent_col
                                                                    } else if pal.is_dark {
                                                                        Color32::from_rgb(35, 41, 55)
                                                                    } else {
                                                                        Color32::from_rgb(245, 248, 252)
                                                                    })
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        if cf_sel { pal.accent_col } else { pal.border_col },
                                                                    ))
                                                                    .rounding(6.0)
                                                                    .min_size(vec2(126.0, 30.0));
                                                                    if ui
                                                                        .add_enabled(cf_installed, cf_btn)
                                                                        .on_disabled_hover_text("Install clang-format via Toolchain Setup to enable")
                                                                        .clicked()
                                                                    {
                                                                        self.formatter_mode = FormatterMode::ClangFormat;
                                                                        changed = true;
                                                                    }

                                                                    if cf_installed {
                                                                        let ok_c = if pal.is_dark {
                                                                            Color32::from_rgb(115, 215, 155)
                                                                        } else {
                                                                            Color32::from_rgb(22, 130, 62)
                                                                        };
                                                                        ui.label(RichText::new("clang-format installed").size(11.6).color(ok_c));
                                                                    } else if ui
                                                                        .add(
                                                                            egui::Button::new(RichText::new("Install clang-format").size(11.8))
                                                                                .rounding(5.0)
                                                                                .min_size(vec2(0.0, 26.0)),
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        self.toolchain_setup_open = true;
                                                                        close_clicked = true;
                                                                    }
                                                                });
                                                                ui.add_space(6.0);
                                                                if ui.checkbox(&mut self.format_on_save, "Format C/H files automatically on Save (Ctrl+S)").changed() {
                                                                    changed = true;
                                                                }
                                                            },
                                                        );
                                                    }

                                                    if matches_q("editor line numbers highlight current line auto close brackets quotes tab width indent") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Editor Display & Behavior",
                                                            "Customize editor gutter, active-line highlight, auto-closing pairs, and indentation.",
                                                            |ui| {
                                                                if ui.checkbox(&mut self.show_line_numbers, "Show line numbers in editor gutter").changed() {
                                                                    changed = true;
                                                                }
                                                                if ui.checkbox(&mut self.highlight_current_line, "Highlight the active cursor line").changed() {
                                                                    changed = true;
                                                                }
                                                                if ui.checkbox(&mut self.auto_close_pairs, "Auto-close brackets, braces, and quotes").changed() {
                                                                    changed = true;
                                                                }
                                                                ui.add_space(6.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(120.0, 22.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.label(RichText::new("Tab Width").size(12.5));
                                                                        },
                                                                    );
                                                                    for spaces in [2_u8, 4_u8, 8_u8] {
                                                                        if ui
                                                                            .selectable_value(
                                                                                &mut self.tab_size,
                                                                                spaces,
                                                                                format!("{spaces} spaces"),
                                                                            )
                                                                            .changed()
                                                                        {
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    }
                                                    if matches_q("autocomplete auto suggestion suggestions ghost text intellisense snippets tiny ai on off") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Auto-Suggestions (Smart C Assist)",
                                                            "Enable code-aware C suggestions (accept with Tab, Enter, or mouse click; positioned clear of your cursor).",
                                                            |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.allocate_ui_with_layout(
                                                                        vec2(125.0, 26.0),
                                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                                        |ui| {
                                                                            ui.label(RichText::new("Auto-Suggestions").size(12.5).strong());
                                                                        },
                                                                    );
                                                                    for (val, lbl) in [(true, "On"), (false, "Off")] {
                                                                        let sel = self.ac_enabled == val;
                                                                        let btn = egui::Button::new(
                                                                            RichText::new(lbl)
                                                                                .size(12.4)
                                                                                .strong()
                                                                                .color(if sel { Color32::WHITE } else { pal.text_col }),
                                                                        )
                                                                        .fill(if sel {
                                                                            pal.accent_col
                                                                        } else if pal.is_dark {
                                                                            Color32::from_rgb(35, 41, 55)
                                                                        } else {
                                                                            Color32::from_rgb(245, 248, 252)
                                                                        })
                                                                        .stroke(Stroke::new(
                                                                            1.0_f32,
                                                                            if sel { pal.accent_col } else { pal.border_col },
                                                                        ))
                                                                        .rounding(5.0)
                                                                        .min_size(vec2(64.0, 26.0));
                                                                        if ui.add(btn).clicked() {
                                                                            self.ac_enabled = val;
                                                                            if !self.ac_enabled {
                                                                                self.ac.open = false;
                                                                                self.ac.show_popup = false;
                                                                            }
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                });
                                                                ui.add_space(6.0);
                                                                ui.add_enabled_ui(self.ac_enabled, |ui| {
                                                                    if ui.checkbox(&mut self.ac_smart_context, "Code-aware smart suggestions (reads your variables, loops, and types)").changed() {
                                                                        changed = true;
                                                                    }
                                                                    if ui.checkbox(&mut self.ac_ghost_text, "Show inline ghost preview while typing").changed() {
                                                                        changed = true;
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    }

                                                    if matches_q("editor font size family text color typography") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Editor Typography",
                                                            "Adjust code editor font size, typeface, and default text color.",
                                                            |ui| {
                                                                if font_controls_rows(
                                                                    ui,
                                                                    "editor_font_style_combo",
                                                                    &mut self.editor_font_size,
                                                                    &mut self.editor_font_style,
                                                                    120.0,
                                                                ) {
                                                                    changed = true;
                                                                }
                                                                ui.add_space(4.0);
                                                                if color_setting_row(
                                                                    ui,
                                                                    "Text Color",
                                                                    &mut self.custom_editor_fg,
                                                                    if is_dark { [224, 230, 240] } else { [28, 34, 44] },
                                                                    120.0,
                                                                ) {
                                                                    changed = true;
                                                                }
                                                            },
                                                        );
                                                    }
                                                }

                                                // ══════════════════ OUTPUT CONSOLE ══════════════════
                                                if show_output {
                                                    if matches_q("output cursor blinking newline execution end") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Execution Cursor",
                                                            "Blink a cursor at the exact end of C program output after execution so trailing \\n is clearly visible.",
                                                            |ui| {
                                                                if ui
                                                                    .checkbox(
                                                                        &mut self.output_blink_cursor,
                                                                        "Show blinking cursor at end of program output after execution",
                                                                    )
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                            },
                                                        );
                                                    }

                                                    if matches_q("output console font size family text input color typography") {
                                                        any_shown = true;
                                                        let dark_now = is_dark;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Console Typography & Text Colors",
                                                            "Customize Output Console font and text colors (panel background is in Appearance).",
                                                            |ui| {
                                                                if font_controls_rows(
                                                                    ui,
                                                                    "output_font_style_combo",
                                                                    &mut self.output_font_size,
                                                                    &mut self.output_font_style,
                                                                    130.0,
                                                                ) {
                                                                    changed = true;
                                                                }
                                                                ui.add_space(4.0);
                                                                if color_setting_row(
                                                                    ui,
                                                                    "Output Text Color",
                                                                    &mut self.custom_output_fg,
                                                                    if dark_now { [220, 226, 236] } else { [28, 34, 44] },
                                                                    130.0,
                                                                ) {
                                                                    changed = true;
                                                                }
                                                                if color_setting_row(
                                                                    ui,
                                                                    "Input Text Color",
                                                                    &mut self.custom_input_fg,
                                                                    if dark_now { [110, 231, 183] } else { [15, 118, 110] },
                                                                    130.0,
                                                                ) {
                                                                    changed = true;
                                                                }
                                                            },
                                                        );
                                                    }
                                                }

                                                // ══════════════════ WORKSPACE & BUILD ══════════════════
                                                if show_workspace {
                                                    if matches_q("autosave save files automatically workspace") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            "Files & Autosave",
                                                            "Automatically save open files shortly after you stop typing.",
                                                            |ui| {
                                                                if ui
                                                                    .checkbox(
                                                                        &mut self.autosave,
                                                                        "Automatically save files while typing",
                                                                    )
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                            },
                                                        );
                                                    }

                                                    if matches_q("build cache windows defender performance compile folder") {
                                                        any_shown = true;
                                                        settings_card(
                                                            ui,
                                                            &pal,
                                                            if cfg!(windows) {
                                                                "Build Cache & Windows Defender"
                                                            } else {
                                                                "Build Cache"
                                                            },
                                                            if cfg!(windows) {
                                                                "Excluding the build folder prevents 3–8s Defender scans on newly compiled C binaries."
                                                            } else {
                                                                "Automatically retains the 10 most recent compiled binaries."
                                                            },
                                                            |ui| {
                                                                let build_dir_str = c_build_dir().to_string_lossy().to_string();
                                                                ui.label(
                                                                    RichText::new(format!("Folder: {build_dir_str}"))
                                                                        .size(11.5)
                                                                        .monospace()
                                                                        .color(pal.muted_col),
                                                                );
                                                                ui.add_space(6.0);
                                                                ui.horizontal_wrapped(|ui| {
                                                                    #[cfg(windows)]
                                                                    if ui
                                                                        .add(
                                                                            egui::Button::new(
                                                                                RichText::new("Add Defender Exclusion")
                                                                                    .strong()
                                                                                    .color(Color32::WHITE),
                                                                            )
                                                                            .fill(pal.accent_col)
                                                                            .rounding(6.0)
                                                                            .min_size(vec2(0.0, 28.0)),
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        let c_dir = self
                                                                            .compilers
                                                                            .c
                                                                            .as_ref()
                                                                            .and_then(|t| t.dir.clone());
                                                                        add_defender_build_exclusion(c_dir);
                                                                        self.status = "Approve the Windows admin prompt to exclude the build folder.".into();
                                                                    }
                                                                    if ui
                                                                        .add(
                                                                            egui::Button::new(
                                                                                RichText::new("Clear Build Cache").size(12.2),
                                                                            )
                                                                            .rounding(6.0)
                                                                            .min_size(vec2(0.0, 28.0)),
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        let n = clear_build_cache();
                                                                        self.status = if n == 0 {
                                                                            "Build cache is already empty.".into()
                                                                        } else {
                                                                            format!("Cleared {n} cached build file(s).")
                                                                        };
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    }
                                                }

                                                if !any_shown {
                                                    draw_empty_search_state(
                                                        ui,
                                                        &pal,
                                                        "settings",
                                                        &self.settings_search,
                                                    );
                                                }
                                            });
                                        });
                                });
                            });
                    });

                    // ── Footer Action Bar ──
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new("Reset to Defaults")
                                    .rounding(5.0)
                                    .min_size(vec2(0.0, 28.0)),
                            )
                            .clicked()
                        {
                            self.theme = ThemeMode::System;
                            self.system_is_dark = detect_system_dark_mode();
                            self.ui_compact = false;
                            self.ui_rounding = 6.0;
                            self.custom_bg = None;
                            self.custom_btn = None;
                            self.custom_topbar_bg = None;
                            self.custom_tabbar_bg = None;
                            self.custom_statusbar_bg = None;
                            self.custom_out_bg = None;
                            self.custom_explorer_bg = None;
                            self.custom_pinned_bg = None;
                            self.custom_editor_bg = None;
                            self.custom_ai_bg = None;
                            self.custom_editor_fg = None;
                            self.custom_output_fg = None;
                            self.custom_input_fg = None;
                            self.output_blink_cursor = false;
                            self.ac_enabled = true;
                            self.ac_ghost_text = true;
                            self.ac_smart_context = true;
                            self.show_line_numbers = true;
                            self.highlight_current_line = true;
                            self.auto_close_pairs = true;
                            self.format_on_save = false;
                            self.formatter_mode = if self.clang_format_path.is_some() { FormatterMode::ClangFormat } else { FormatterMode::BuiltIn };
                            self.tab_size = 4;
                            self.editor_font_size = 15.0;
                            self.output_font_size = 14.0;
                            self.editor_font_style = FontStyle::DefaultMono;
                            self.output_font_style = FontStyle::DefaultMono;
                            self.border_cfg = BorderConfig::default();
                            self.apply_current_theme(ctx);
                            changed = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Done").strong().color(Color32::WHITE),
                                    )
                                    .fill(pal.accent_col)
                                    .rounding(5.0)
                                    .min_size(vec2(76.0, 28.0)),
                                )
                                .clicked()
                            {
                                close_clicked = true;
                            }
                        });
                    });
                });
            });

        if close_clicked {
            open = false;
        }
        self.settings_open = open;
        if changed {
            self.save_config();
        }
    }

    /// Dedicated VS Code-style AI Settings modal with search bar, vertical sidebar,
    /// and card-based sections matching the main Settings window.
    fn draw_ai_settings_modal(
        &mut self,
        ctx: &egui::Context,
        is_dark: bool,
        accent_col: Color32,
        compiler_missing: bool,
        do_ai_fetch_models: &mut bool,
        do_ai_test_conn: &mut bool,
    ) {
        if !self.ai_settings_open || compiler_missing {
            return;
        }
        let screen_rect = ctx.screen_rect();
        let win_w = (screen_rect.width() - 80.0).clamp(620.0, 840.0);
        let content_h = (screen_rect.height() * 0.62).clamp(340.0, 500.0);
        let sidebar_w = 168.0_f32;
        let pane_w = (win_w - sidebar_w - 36.0).max(380.0);
        let pal = SettingsPalette::new(is_dark, accent_col);

        let mut open = self.ai_settings_open;
        let mut close_clicked = false;
        let mut changed = false;

        show_modal_backdrop(ctx, "ai_settings_modal_backdrop", if is_dark { 145 } else { 85 });

        egui::Window::new(RichText::new("AI Settings").size(15.5).strong())
            .open(&mut open)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2(win_w, content_h + 112.0))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(win_w);

                    // ── Top Search Bar (shared polished VS Code-style search) ──
                    let ai_q_snap = self.ai_settings_search.clone();
                    let ai_searching_pre = !ai_q_snap.trim().is_empty();
                    let ai_sec_keywords = [
                        "provider api key gemini openai claude groq nvidia deepseek openrouter ollama lm studio custom url test connection refresh",
                        "model selection search live saved recommended custom id flash coder claude llama",
                        "automation auto fill explain errors fix rectify code",
                    ];
                    let ai_match_count = if ai_searching_pre {
                        Some(
                            ai_sec_keywords
                                .iter()
                                .filter(|kw| search_matches(&ai_q_snap, kw))
                                .count(),
                        )
                    } else {
                        None
                    };
                    draw_modal_search_bar(
                        ui,
                        &pal,
                        &mut self.ai_settings_search,
                        "Search AI settings (provider, api key, model, refresh, auto-fill, explain)...",
                        win_w,
                        ai_match_count,
                    );
                    ui.add_space(8.0);

                    let q_text = self.ai_settings_search.clone();
                    let searching = !q_text.trim().is_empty();
                    let matches_q = |keywords: &str| -> bool {
                        search_matches(&q_text, keywords)
                    };

                    // ── Two-Column Body: Vertical Sidebar + Vertical Content Pane ──
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        draw_sidebar_nav(
                            ui,
                            &pal,
                            sidebar_w,
                            content_h,
                            &[
                                (AiSettingsTab::Provider, "Provider & Key"),
                                (AiSettingsTab::Models, "Model Selection"),
                                (AiSettingsTab::Automation, "Automation"),
                            ],
                            &mut self.ai_settings_tab,
                            searching,
                            &mut self.ai_settings_search,
                        );

                        egui::Frame::none()
                            .fill(pal.pane_bg)
                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                            .rounding(8.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(pane_w - 24.0);
                                    ui.set_min_height(content_h - 24.0);

                                    egui::ScrollArea::vertical()
                                        .id_salt("ai_settings_modal_scroll")
                                        .max_height(content_h - 24.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width((pane_w - 36.0).max(320.0));
                                                let show_provider = if searching {
                                                    matches_q("provider api key gemini openai claude groq nvidia deepseek openrouter ollama lm studio custom url test connection refresh")
                                                } else {
                                                    self.ai_settings_tab == AiSettingsTab::Provider
                                                };
                                                let show_models = if searching {
                                                    matches_q("model selection search live saved recommended custom id flash coder claude llama")
                                                } else {
                                                    self.ai_settings_tab == AiSettingsTab::Models
                                                };
                                                let show_automation = if searching {
                                                    matches_q("automation auto fill explain errors fix rectify code")
                                                } else {
                                                    self.ai_settings_tab == AiSettingsTab::Automation
                                                };

                                                if show_provider || show_models || show_automation {
                                                    let ai_out = ai_assistant::draw_ai_settings_ui(
                                                        ui,
                                                        &mut self.ai,
                                                        is_dark,
                                                        show_provider,
                                                        show_models,
                                                        show_automation,
                                                    );
                                                    if ai_out.changed {
                                                        changed = true;
                                                    }
                                                    if ai_out.fetch_models {
                                                        *do_ai_fetch_models = true;
                                                    }
                                                    if ai_out.test_connection {
                                                        *do_ai_test_conn = true;
                                                    }
                                                } else {
                                                    draw_empty_search_state(
                                                        ui,
                                                        &pal,
                                                        "AI settings",
                                                        &self.ai_settings_search,
                                                    );
                                                }
                                            });
                                        });
                                });
                            });
                    });

                    // ── Footer Action Bar ──
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new("Open AI Chat")
                                    .rounding(5.0)
                                    .min_size(vec2(0.0, 28.0)),
                            )
                            .clicked()
                        {
                            self.ai.panel_open = true;
                            close_clicked = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Done").strong().color(Color32::WHITE),
                                    )
                                    .fill(pal.accent_col)
                                    .rounding(5.0)
                                    .min_size(vec2(76.0, 28.0)),
                                )
                                .clicked()
                            {
                                close_clicked = true;
                            }
                        });
                    });
                });
            });

        if close_clicked {
            open = false;
        }
        self.ai_settings_open = open;
        if changed {
            self.save_config();
        }
    }
}
