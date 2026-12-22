impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.tick(ctx);

        // Automatically explain & rectify compiler/runtime errors after Run completes
        if self.auto_fix_pending && !self.ai.busy {
            self.auto_fix_pending = false;
            let (prompt, kind) = if self.ai.config.auto_fix_errors {
                (
                    "My C program failed with the error in the output. Explain why the error occurred, how to resolve it, and provide the complete fixed C code.".to_string(),
                    AiResponseKind::AutoFixError,
                )
            } else {
                (
                    "My C program failed with the error in the output. Explain why this error occurred and how to resolve it.".to_string(),
                    AiResponseKind::ExplainError,
                )
            };
            self.trigger_ai_chat(prompt, kind, ctx);
        }

        let compiler_missing = self.compilers.c.is_none();
        let show_toolchain_modal = compiler_missing || self.toolchain_setup_open;
        let modal_open = show_toolchain_modal
            || self.open_picker_open
            || self.settings_open
            || self.github_open
            || self.select_publish_open
            || self.git_prompt
            || self.git_identity_prompt
            || self.dialog.is_some();
        let is_dark = self.effective_is_dark();
        if ctx.style().visuals.dark_mode != is_dark {
            self.apply_current_theme(ctx);
        }
        let accent_col = accent_rgb(self.custom_btn);
        let accent_fg = contrast_fg(accent_col);

        if !modal_open {
            self.handle_console_keys(ctx);

            // Global shortcuts
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
                if let Some(dir) = self.target_dir() {
                    self.dialog = Some(Dialog::NewFile {
                        dir,
                        name: String::new(),
                    });
                    self.dialog_focus = true;
                } else {
                    self.dialog = Some(Dialog::FolderRequired);
                }
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::O)) {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.set_root(p);
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
                self.open_picker_open = true;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
                self.save_active();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
                let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
                self.run(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::F)) {
                self.format_active_code();
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
                self.finder.open = true;
                self.finder.focus = true;
                self.console_focused = false;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W)) {
                let a = self.active;
                self.close_tab(a);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Slash)) {
                self.toggle_comment_active_line(ctx);
            }
            if ctx.input_mut(|i| {
                i.consume_key(Modifiers::COMMAND, Key::Plus)
                    || i.consume_key(Modifiers::COMMAND, Key::Equals)
            }) {
                self.editor_font_size = (self.editor_font_size + 1.0).min(28.0);
                self.save_config();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Minus)) {
                self.editor_font_size = (self.editor_font_size - 1.0).max(11.0);
                self.save_config();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Num0)) {
                self.editor_font_size = 15.0;
                self.save_config();
            }
            if self.finder.open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.finder.open = false;
            }
        }

        let editor_font = self.editor_font_style.font_id(self.editor_font_size);
        let output_font = self.output_font_style.font_id(self.output_font_size);
        let row_h = ctx.fonts(|f| f.row_height(&editor_font));
        let _char_w = ctx.fonts(|f| f.glyph_width(&editor_font, 'M'));

        let mut ops: Vec<FileOp> = vec![];
        let (mut run, mut stop, mut save, mut open_folder, mut open_single_file, mut do_format) =
            (false, false, false, false, false, false);
        let (mut do_auth, mut do_refresh_repos, mut do_publish, mut do_select_publish) =
            (false, false, false, false);
        let mut do_publish_selected: Option<Vec<PathBuf>> = None;
        let mut do_publish_single: Option<PathBuf> = None;
        let (mut do_install_compiler, mut do_install_git, mut do_install_git_portable, mut do_browser_auth_now) =
            (false, false, false, false);
        let (mut do_ai_fetch_models, mut do_ai_test_conn, mut do_gh_disconnect) =
            (false, false, false);
        let mut browse_dest = false;
        let mut select_detected_repo: Option<PathBuf> = None;
        let mut clone_remote_url: Option<String> = None;
        let mut fact: Option<FindAct> = None;
        let mut jump_to_line: Option<usize> = None;

        // Silent one-time GitHub session restore (strictly requires Git)
        if !self.gh_startup_checked {
            self.gh_startup_checked = true;
            if self.git_installed {
                self.refresh_github_repos_silent(ctx, false);
            }
        }

        // Lightweight periodic internet connectivity check (every 12s)
        let should_check_net = self
            .last_net_check
            .map(|t| t.elapsed() >= Duration::from_secs(12))
            .unwrap_or(true);
        if should_check_net {
            self.last_net_check = Some(Instant::now());
            let tx = self.tx.clone();
            let ctx_c = ctx.clone();
            thread::spawn(move || {
                let online = check_internet_available();
                let _ = tx.send(Msg::InternetStatus(online));
                let sys_dark = detect_system_dark_mode();
                let _ = tx.send(Msg::SystemTheme(sys_dark));
                ctx_c.request_repaint();
            });
        }

        // Responsive screen dimensions for adaptive Windows resolution scaling
        let screen_rect = ctx.screen_rect();
        let screen_w = screen_rect.width().max(640.0);
        let compact_ui = screen_w < 1050.0;

        // ── top bar (Modernized IDE Toolbar) ──
        let top_bg = self
            .custom_topbar_bg
            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
            .unwrap_or_else(|| {
                if is_dark {
                    Color32::from_rgb(22, 26, 35)
                } else {
                    Color32::from_rgb(243, 245, 249)
                }
            });
        let top_border = if is_dark {
            Color32::from_rgb(42, 49, 64)
        } else {
            Color32::from_rgb(210, 218, 230)
        };
        let top_frame = egui::Frame::none()
            .fill(top_bg)
            .stroke(Stroke::new(1.0_f32, top_border))
            .inner_margin(Margin::symmetric(12.0, 7.0));
        egui::TopBottomPanel::top("topbar")
            .frame(top_frame)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        draw_c_logo(ui, 24.0);
                        ui.label(RichText::new(APP_NAME).strong().size(15.5));
                        let pill_bg = if is_dark {
                            Color32::from_rgb(30, 36, 48)
                        } else {
                            Color32::from_rgb(232, 238, 248)
                        };
                        egui::Frame::none()
                            .fill(pill_bg)
                            .stroke(Stroke::new(1.0_f32, top_border))
                            .rounding(6.0)
                            .inner_margin(Margin::symmetric(8.0, 2.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("IDE")
                                        .small()
                                        .strong()
                                        .color(if is_dark {
                                            Color32::from_rgb(185, 200, 225)
                                        } else {
                                            Color32::from_rgb(55, 68, 92)
                                        }),
                                );
                            });
                        ui.separator();
                        let tb_btn = |lbl: &str| {
                            egui::Button::new(RichText::new(lbl).size(12.5))
                                .rounding(6.0)
                        };
                        if ui
                            .add(tb_btn("New"))
                            .on_hover_text("Create new file (Ctrl+N)")
                            .clicked()
                        {
                            if let Some(dir) = self.target_dir() {
                                self.dialog = Some(Dialog::NewFile {
                                    dir,
                                    name: String::new(),
                                });
                                self.dialog_focus = true;
                            } else {
                                self.dialog = Some(Dialog::FolderRequired);
                            }
                        }
                        if ui
                            .add(tb_btn("Open"))
                            .on_hover_text("Open File or Folder (Ctrl+O / Ctrl+Shift+O)")
                            .clicked()
                        {
                            self.open_picker_open = true;
                        }
                        if ui
                            .add(tb_btn("Save"))
                            .on_hover_text("Save active file (Ctrl+S)")
                            .clicked()
                        {
                            save = true;
                        }
                        let fmt_tip = if self.clang_format_path.is_some() {
                            "Format C code with clang-format (Ctrl+Shift+F)"
                        } else {
                            "Format C code with built-in formatter (Ctrl+Shift+F) — install clang-format in Toolchain Setup"
                        };
                        if ui
                            .add(tb_btn("Format"))
                            .on_hover_text(fmt_tip)
                            .clicked()
                        {
                            do_format = true;
                        }
                        if ui
                            .add(tb_btn("Find"))
                            .on_hover_text("Find & Replace (Ctrl+F)")
                            .clicked()
                        {
                            self.finder.open = true;
                            self.finder.focus = true;
                            self.console_focused = false;
                        }
                        if ui.checkbox(&mut self.autosave, "Autosave").changed() {
                            self.save_config();
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            if ui
                                .button("Settings")
                                .on_hover_text("Appearance, Editor, Output & Workspace Settings")
                                .clicked()
                            {
                                self.settings_open = !self.settings_open;
                            }

                            let ai_btn = egui::Button::new(
                                RichText::new("AI Settings").color(if self.ai_settings_open {
                                    accent_fg
                                } else if is_dark {
                                    Color32::from_rgb(152, 212, 255)
                                } else {
                                    Color32::from_rgb(24, 92, 190)
                                }),
                            )
                            .fill(if self.ai_settings_open {
                                accent_col
                            } else if is_dark {
                                Color32::from_rgb(28, 36, 52)
                            } else {
                                Color32::from_rgb(232, 240, 252)
                            })
                            .rounding(6.0);
                            if ui
                                .add(ai_btn)
                                .on_hover_text(
                                    "Configure AI Provider, API Key, and Searchable Models",
                                )
                                .clicked()
                            {
                                self.ai_settings_open = !self.ai_settings_open;
                            }

                            ui.separator();
                            if self.running {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Stop").strong().color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(200, 52, 52))
                                        .rounding(6.0),
                                    )
                                    .clicked()
                                {
                                    stop = true;
                                }
                            } else if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Run (F5)").strong().color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(34, 139, 64))
                                    .rounding(6.0),
                                )
                                .clicked()
                            {
                                run = true;
                            }
                        });
                    });
                });
            });

        // ── status bar ──
        let status_frame = egui::Frame::none()
            .fill(
                self.custom_statusbar_bg
                    .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                    .unwrap_or_else(|| {
                        if is_dark {
                            Color32::from_rgb(20, 24, 33)
                        } else {
                            Color32::from_rgb(241, 245, 249)
                        }
                    }),
            )
            .stroke(Stroke::new(
                1.0_f32,
                if is_dark {
                    Color32::from_rgb(42, 49, 64)
                } else {
                    Color32::from_rgb(210, 218, 230)
                },
            ))
            .inner_margin(Margin::symmetric(12.0, 4.0));
        egui::TopBottomPanel::bottom("statusbar")
            .frame(status_frame)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.status).small());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(t) = &self.compilers.c {
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(format!("GCC: {}", t.version)).small().weak(),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text("Click to open Toolchain Setup (GCC, clang-format, C IntelliSense, tree-sitter-c)")
                                .clicked()
                            {
                                self.toolchain_setup_open = true;
                            }
                        } else if ui
                            .add(
                                egui::Label::new(
                                    RichText::new("Compiler: Setup Required")
                                        .small()
                                        .color(Color32::from_rgb(240, 120, 100)),
                                )
                                .sense(Sense::click()),
                            )
                            .clicked()
                        {
                            self.toolchain_setup_open = true;
                        }
                        ui.separator();
                        let ai_pill = if self.ai.is_ready() {
                            format!(
                                "AI: {}",
                                self.ai
                                    .config
                                    .effective_provider()
                                    .map(|p| p.short_label())
                                    .unwrap_or("AI"),
                            )
                        } else {
                            "AI: Setup".to_string()
                        };
                        let ai_pill_col = if self.ai.is_ready() {
                            if is_dark {
                                Color32::from_rgb(130, 215, 165)
                            } else {
                                Color32::from_rgb(20, 128, 58)
                            }
                        } else if is_dark {
                            Color32::from_rgb(235, 185, 85)
                        } else {
                            Color32::from_rgb(165, 100, 12)
                        };
                        if ui
                            .add(
                                egui::Label::new(RichText::new(ai_pill).small().color(ai_pill_col))
                                    .sense(Sense::click()),
                            )
                            .on_hover_text("Click to configure AI provider & models")
                            .clicked()
                        {
                            self.ai_settings_open = true;
                        }
                        if let Some(t) = self.tabs.get(self.active) {
                            let is_c = is_c_header_or_source(&t.path);
                            let diags: &[c_intellisense::DiagnosticHint] = if is_c {
                                let h = fnv1a_64(t.text.as_bytes());
                                let needs_refresh = !matches!(
                                    self.diag_cache,
                                    Some((cid, ch, _)) if cid == t.id && ch == h
                                );
                                if needs_refresh {
                                    self.diag_cache = Some((
                                        t.id,
                                        h,
                                        c_intellisense::analyze_diagnostics(&t.text),
                                    ));
                                }
                                match &self.diag_cache {
                                    Some((_, _, v)) => v.as_slice(),
                                    None => &[],
                                }
                            } else {
                                &[]
                            };
                            let err_diags: Vec<&c_intellisense::DiagnosticHint> = diags
                                .iter()
                                .filter(|d| matches!(d.severity, c_intellisense::DiagnosticSeverity::Error))
                                .collect();
                            if !err_diags.is_empty() {
                                let diag_txt = format!("{} Err", err_diags.len());
                                let diag_col = if is_dark {
                                    Color32::from_rgb(245, 115, 115)
                                } else {
                                    Color32::from_rgb(195, 42, 42)
                                };
                                let tip = err_diags
                                    .iter()
                                    .take(5)
                                    .map(|d| format!("Ln {}: {}", d.line, d.message))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                ui.separator();
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(diag_txt).small().strong().color(diag_col),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    if let Some(first) = err_diags.first() {
                                        jump_to_line = Some(first.line);
                                    }
                                }
                            }
                            ui.separator();
                            let (ln, col) = self.cursor_ln_col;
                            ui.label(RichText::new(format!("Ln {ln}, Col {col}")).small());
                            ui.separator();
                            ui.label(RichText::new(lang_label(&t.path)).small().strong());
                            if !compact_ui {
                                ui.separator();
                                ui.label(RichText::new(file_name(&t.path)).small().weak());
                            }
                        }
                    });
                });
                });
            });

        // ── LEFT: explorer + GitHub (resolution-adaptive & resizable) ──
        let left_default = (screen_w * 0.19).clamp(190.0, 290.0);
        let left_max = (screen_w * 0.36).max(220.0);
        let mut explorer_panel = egui::SidePanel::left("explorer")
            .resizable(true)
            .default_width(left_default)
            .width_range(165.0..=left_max);
        let exp_fill = self
            .custom_explorer_bg
            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
            .unwrap_or_else(|| {
                if is_dark {
                    Color32::from_rgb(20, 24, 33)
                } else {
                    Color32::from_rgb(246, 248, 251)
                }
            });
        explorer_panel = explorer_panel.frame(
            egui::Frame::side_top_panel(&ctx.style()).fill(exp_fill),
        );
        explorer_panel.show(ctx, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("EXPLORER").small().strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("Open Folder")
                                .on_hover_text("Open a project folder")
                                .clicked()
                            {
                                open_folder = true;
                            }
                        });
                    });
                    ui.add_space(3.0);

                    // Windows 11 File Explorer-style icon toolbar: (+) New v | Cut Copy Paste Rename Delete
                    let selected_item = self
                        .selected
                        .as_ref()
                        .filter(|p| self.root.as_ref() != Some(*p))
                        .cloned();
                    let has_sel = selected_item.is_some();
                    let new_menu_id = egui::Id::new("explorer_new_menu_open");
                    let mut new_menu_open = ctx.data_mut(|d| d.get_temp::<bool>(new_menu_id).unwrap_or(false));
                    let mut new_btn_rect = egui::Rect::NOTHING;

                    egui::Frame::none()
                        .fill(if is_dark {
                            Color32::from_rgb(24, 28, 38)
                        } else {
                            Color32::from_rgb(238, 242, 249)
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_dark {
                                Color32::from_rgb(44, 50, 64)
                            } else {
                                Color32::from_rgb(212, 219, 230)
                            },
                        ))
                        .rounding(6.0)
                        .inner_margin(Margin::symmetric(4.0, 3.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let nr = draw_explorer_new_btn(ui, is_dark, accent_col);
                                new_btn_rect = nr.rect;
                                if nr.clicked() {
                                    new_menu_open = !new_menu_open;
                                }
                                ui.separator();

                                if draw_explorer_icon_btn(
                                    ui,
                                    ExplorerIcon::Cut,
                                    has_sel,
                                    is_dark,
                                    accent_col,
                                    if has_sel {
                                        "Cut selected item"
                                    } else {
                                        "Select a file or folder to Cut"
                                    },
                                )
                                .clicked()
                                {
                                    if let Some(p) = selected_item.clone() {
                                        ops.push(FileOp::Cut(p));
                                    }
                                }

                                if draw_explorer_icon_btn(
                                    ui,
                                    ExplorerIcon::Copy,
                                    has_sel,
                                    is_dark,
                                    accent_col,
                                    if has_sel {
                                        "Copy selected item"
                                    } else {
                                        "Select a file or folder to Copy"
                                    },
                                )
                                .clicked()
                                {
                                    if let Some(p) = selected_item.clone() {
                                        ops.push(FileOp::Copy(p));
                                    }
                                }

                                let can_paste = self.clipboard.is_some();
                                if draw_explorer_icon_btn(
                                    ui,
                                    ExplorerIcon::Paste,
                                    can_paste,
                                    is_dark,
                                    accent_col,
                                    if can_paste {
                                        "Paste into folder"
                                    } else {
                                        "Nothing in clipboard to Paste"
                                    },
                                )
                                .clicked()
                                {
                                    if let Some(d) = self.target_dir() {
                                        ops.push(FileOp::Paste(d));
                                    } else {
                                        self.dialog = Some(Dialog::FolderRequired);
                                    }
                                }

                                if draw_explorer_icon_btn(
                                    ui,
                                    ExplorerIcon::Rename,
                                    has_sel,
                                    is_dark,
                                    accent_col,
                                    if has_sel {
                                        "Rename selected item"
                                    } else {
                                        "Select a file or folder to Rename"
                                    },
                                )
                                .clicked()
                                {
                                    if let Some(p) = selected_item.clone() {
                                        ops.push(FileOp::Rename(p));
                                    }
                                }

                                if draw_explorer_icon_btn(
                                    ui,
                                    ExplorerIcon::Delete,
                                    has_sel,
                                    is_dark,
                                    accent_col,
                                    if has_sel {
                                        "Delete selected item"
                                    } else {
                                        "Select a file or folder to Delete"
                                    },
                                )
                                .clicked()
                                {
                                    if let Some(p) = selected_item.clone() {
                                        ops.push(FileOp::Delete(p));
                                    }
                                }
                            });
                        });

                    if new_menu_open {
                        let area_resp = egui::Area::new(egui::Id::new("explorer_new_dropdown"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(new_btn_rect.left_bottom() + vec2(0.0, 3.0))
                            .show(ctx, |ui| {
                                egui::Frame::popup(ui.style())
                                    .rounding(6.0)
                                    .inner_margin(Margin::same(5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_width(126.0);
                                        if ui
                                            .add_sized([122.0, 26.0], egui::Button::new("New File"))
                                            .clicked()
                                        {
                                            new_menu_open = false;
                                            if let Some(d) = self.target_dir() {
                                                ops.push(FileOp::NewFile(d));
                                            } else {
                                                self.dialog = Some(Dialog::FolderRequired);
                                                self.status = "Please choose a folder first".into();
                                            }
                                        }
                                        if ui
                                            .add_sized([122.0, 26.0], egui::Button::new("New Folder"))
                                            .clicked()
                                        {
                                            new_menu_open = false;
                                            if let Some(d) = self.target_dir() {
                                                ops.push(FileOp::NewFolder(d));
                                            } else {
                                                self.dialog = Some(Dialog::FolderRequired);
                                                self.status = "Please choose a folder first".into();
                                            }
                                        }
                                    });
                            });
                        let clicked_outside = ctx.input(|i| {
                            if i.key_pressed(Key::Escape) {
                                return true;
                            }
                            if i.pointer.any_click() {
                                if let Some(pos) = i.pointer.interact_pos() {
                                    return !area_resp.response.rect.contains(pos)
                                        && !new_btn_rect.contains(pos);
                                }
                            }
                            false
                        });
                        if clicked_outside {
                            new_menu_open = false;
                        }
                    }
                    ctx.data_mut(|d| d.insert_temp(new_menu_id, new_menu_open));
                    if let Some((msg, ts)) = self.explorer_notice.clone() {
                        if ts.elapsed() < Duration::from_secs(3) {
                            ui.add_space(3.0);
                            egui::Frame::none()
                                .fill(if is_dark {
                                    Color32::from_rgb(24, 46, 36)
                                } else {
                                    Color32::from_rgb(230, 246, 236)
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if is_dark {
                                        Color32::from_rgb(48, 118, 78)
                                    } else {
                                        Color32::from_rgb(138, 205, 162)
                                    },
                                ))
                                .rounding(5.0)
                                .inner_margin(Margin::symmetric(8.0, 3.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(msg)
                                            .small()
                                            .strong()
                                            .color(if is_dark {
                                                Color32::from_rgb(142, 236, 174)
                                            } else {
                                                Color32::from_rgb(18, 118, 52)
                                            }),
                                    );
                                });
                            ctx.request_repaint_after(Duration::from_millis(250));
                        } else {
                            self.explorer_notice = None;
                        }
                    }
                    ui.separator();

                    // Compact GitHub row: disabled (visually dimmed) if Git is not installed;
                    // clicking either disabled button opens the Git Download popup.
                    ui.horizontal(|ui| {
                        let muted_fill = if is_dark {
                            Color32::from_rgb(44, 48, 56)
                        } else {
                            Color32::from_rgb(212, 216, 224)
                        };
                        let muted_txt = if is_dark {
                            Color32::from_rgb(122, 128, 140)
                        } else {
                            Color32::from_rgb(120, 126, 138)
                        };

                        if self.git_installed {
                            let gh_lbl = if self.gh_connected {
                                "GitHub •"
                            } else {
                                "GitHub"
                            };
                            if ui
                                .button(RichText::new(gh_lbl).strong())
                                .on_hover_text("Open GitHub account, repositories & logs")
                                .clicked()
                            {
                                self.github_open = !self.github_open;
                            }
                        } else {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("GitHub").strong().color(muted_txt),
                                    )
                                    .fill(muted_fill),
                                )
                                .on_hover_text("Git is not installed — click to download & install Git")
                                .clicked()
                            {
                                self.github_open = false;
                                self.git_uac_denied = false;
                                self.git_install_log.clear();
                                self.git_prompt = true;
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let btn_txt = if self.publishing {
                                "Publishing..."
                            } else {
                                "Publish All"
                            };
                            if !self.git_installed {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(btn_txt).small().color(muted_txt),
                                        )
                                        .fill(muted_fill),
                                    )
                                    .on_hover_text("Git is not installed — click to download & install Git")
                                    .clicked()
                                {
                                    self.github_open = false;
                                    self.git_uac_denied = false;
                                    self.git_install_log.clear();
                                    self.git_prompt = true;
                                }
                            } else if self.is_online {
                                ui.add_enabled_ui(!self.publishing, |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(btn_txt).small().color(accent_fg),
                                            )
                                            .fill(accent_col),
                                        )
                                        .on_hover_text(format!(
                                            "Publish all enabled files ({}) to GitHub (respects Never Publish)",
                                            self.publish_settings.summary_label()
                                        ))
                                        .clicked()
                                    {
                                        do_publish = true;
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("Select").small()))
                                        .on_hover_text("Choose specific files to publish to GitHub")
                                        .clicked()
                                    {
                                        do_select_publish = true;
                                    }
                                });
                            } else {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(btn_txt).small().color(muted_txt),
                                        )
                                        .fill(muted_fill),
                                    )
                                    .on_hover_text("No internet connection")
                                    .clicked()
                                {
                                    self.offline_notice = Some(Instant::now());
                                    self.status = "No internet connection".into();
                                    self.last_net_check = None;
                                }
                            }
                        });
                    });

                    if let Some(t) = self.offline_notice {
                        if t.elapsed() < Duration::from_secs(5) {
                            ui.label(
                                RichText::new("No internet connection")
                                    .small()
                                    .strong()
                                    .color(if is_dark {
                                        Color32::from_rgb(245, 115, 115)
                                    } else {
                                        Color32::from_rgb(195, 42, 42)
                                    }),
                            );
                        } else {
                            self.offline_notice = None;
                        }
                    }

                    ui.separator();

                    // File Sort bar ("Sort:" centered cleanly with sort pills)
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(RichText::new("Sort:").small().strong().weak());
                            for s_opt in [FileSort::AToZ, FileSort::Newest, FileSort::Oldest] {
                                if ui
                                    .selectable_value(
                                        &mut self.file_sort,
                                        s_opt,
                                        RichText::new(s_opt.label()).small(),
                                    )
                                    .changed()
                                {
                                    self.save_config();
                                }
                            }
                        },
                    );
                    ui.separator();

                    let st = TreeState {
                        root: self.root.clone(),
                        active: self.tabs.get(self.active).map(|t| t.path.clone()),
                        can_paste: self.clipboard.is_some(),
                        can_publish: self.git_installed && self.is_online,
                        publishing: self.publishing,
                        sort: self.file_sort,
                        never_publish: self.never_publish.clone(),
                        pinned_files: self.pinned_files.clone(),
                        explorer_filter: self.explorer_filter.clone(),
                        publish_settings: self.publish_settings.clone(),
                        custom_pinned_bg: self.custom_pinned_bg,
                    };
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match self.root.clone() {
                            Some(root) if root.is_dir() => {
                                let title = root
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_uppercase())
                                    .unwrap_or_else(|| root.display().to_string());
                                let root_menu_id = egui::Id::new("root_folder_options_popup");
                                let row_w = ui.available_width();
                                let mut dots_resp: Option<egui::Response> = None;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let title_w = (row_w - 28.0).max(40.0);
                                    ui.allocate_ui_with_layout(
                                        vec2(title_w, 20.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_max_width(title_w);
                                            let r = ui
                                                .scope(|ui| {
                                                    ui.style_mut().wrap_mode =
                                                        Some(egui::TextWrapMode::Truncate);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(title).strong(),
                                                        )
                                                        .sense(Sense::click()),
                                                    )
                                                })
                                                .inner;
                                            if r.clicked() {
                                                ops.push(FileOp::Select(root.clone()));
                                            }
                                        },
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let dr = paint_three_dots_button(ui, is_dark)
                                                .on_hover_text("Folder options");
                                            if dr.clicked() {
                                                ui.memory_mut(|m| m.toggle_popup(root_menu_id));
                                            }
                                            dots_resp = Some(dr);
                                        },
                                    );
                                });
                                if let Some(dr) = dots_resp {
                                    egui::popup_below_widget(
                                        ui,
                                        root_menu_id,
                                        &dr,
                                        egui::PopupCloseBehavior::CloseOnClickOutside,
                                        |ui| {
                                            ui.set_min_width(180.0);
                                            item_menu(ui, &root, true, &st, &mut ops);
                                        },
                                    );
                                }
                                draw_dir(ui, &root, &st, &mut ops);
                            }
                            _ => {
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("No folder selected.")
                                        .strong()
                                        .color(if is_dark {
                                            Color32::from_rgb(235, 190, 120)
                                        } else {
                                            Color32::from_rgb(160, 95, 10)
                                        }),
                                );
                                ui.label(
                                    RichText::new(
                                        "Please choose a folder first to create or edit files.",
                                    )
                                    .small()
                                    .weak(),
                                );
                                ui.add_space(6.0);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Choose Folder").color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(35, 100, 170)),
                                    )
                                    .clicked()
                                {
                                    open_folder = true;
                                }
                            }
                        });
                });
            });

        // ── RIGHT: Unified Output / AI Assistant Dock (modularized in ui_output_panel.rs) ──
        let ai_action = self.draw_right_dock_panel(
            ctx,
            screen_w,
            is_dark,
            modal_open,
            accent_col,
            accent_fg,
            &editor_font,
            &output_font,
            &mut jump_to_line,
        );

        // ── CENTER: tabs, find bar, editor + redesigned autocomplete ──
        let mut accept_ac: Option<(egui::Id, usize)> = None;

        let ed_fill = self
            .custom_editor_bg
            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
            .unwrap_or_else(|| {
                if is_dark {
                    Color32::from_rgb(13, 17, 23)
                } else {
                    Color32::WHITE
                }
            });
        let center_panel = egui::CentralPanel::default().frame(
            egui::Frame::central_panel(&ctx.style()).fill(ed_fill),
        );
        center_panel.show(ctx, |ui| {
            ui.add_enabled_ui(!modal_open, |ui| {
                // Modern Editor File Tabs Strip
                let mut select: Option<usize> = None;
                let mut close: Option<usize> = None;
                let strip_bg = self
                    .custom_tabbar_bg
                    .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                    .unwrap_or_else(|| {
                        if is_dark {
                            Color32::from_rgb(18, 21, 28)
                        } else {
                            Color32::from_rgb(236, 240, 247)
                        }
                    });
                let strip_border = if is_dark {
                    Color32::from_rgb(38, 44, 58)
                } else {
                    Color32::from_rgb(212, 219, 232)
                };
                egui::Frame::none()
                    .fill(strip_bg)
                    .stroke(Stroke::new(1.0_f32, strip_border))
                    .rounding(7.0)
                    .inner_margin(Margin::symmetric(6.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::horizontal()
                            .id_salt("editor_tabs_scroll")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    for (i, t) in self.tabs.iter().enumerate() {
                                        let active = i == self.active;
                                        let (fill, stroke_col) = match (is_dark, active) {
                                            (true, true) => (
                                                Color32::from_rgb(30, 36, 48),
                                                Color32::from_rgb(62, 74, 96),
                                            ),
                                            (true, false) => (
                                                Color32::from_rgb(22, 26, 35),
                                                Color32::from_rgb(36, 42, 54),
                                            ),
                                            (false, true) => (
                                                Color32::WHITE,
                                                Color32::from_rgb(196, 206, 224),
                                            ),
                                            (false, false) => (
                                                Color32::from_rgb(242, 245, 250),
                                                Color32::from_rgb(220, 226, 236),
                                            ),
                                        };
                                        let ext = file_ext_lower(&t.path);
                                        let (badge_txt, badge_col) =
                                            file_badge_for_ext(ext.as_str(), accent_col);

                                        let fr = egui::Frame::none()
                                            .fill(fill)
                                            .stroke(Stroke::new(
                                                if active { 1.25_f32 } else { 1.0_f32 },
                                                if active {
                                                    Color32::from_rgba_unmultiplied(
                                                        accent_col.r(),
                                                        accent_col.g(),
                                                        accent_col.b(),
                                                        175,
                                                    )
                                                } else {
                                                    stroke_col
                                                },
                                            ))
                                            .rounding(6.0)
                                            .inner_margin(Margin::symmetric(9.0, 5.0))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    // Mini file-type pill badge
                                                    egui::Frame::none()
                                                        .fill(Color32::from_rgba_unmultiplied(
                                                            badge_col.r(),
                                                            badge_col.g(),
                                                            badge_col.b(),
                                                            if is_dark { 46 } else { 34 },
                                                        ))
                                                        .rounding(4.0)
                                                        .inner_margin(Margin::symmetric(5.0, 1.0))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(badge_txt)
                                                                    .size(10.5)
                                                                    .strong()
                                                                    .color(if is_dark {
                                                                        Color32::from_rgb(
                                                                            badge_col.r().saturating_add(55),
                                                                            badge_col.g().saturating_add(55),
                                                                            badge_col.b().saturating_add(55),
                                                                        )
                                                                    } else {
                                                                        badge_col
                                                                    }),
                                                            );
                                                        });

                                                    let color = match (is_dark, active) {
                                                        (true, true) => Color32::from_rgb(240, 245, 255),
                                                        (true, false) => Color32::from_rgb(154, 164, 180),
                                                        (false, true) => Color32::from_rgb(20, 24, 32),
                                                        (false, false) => Color32::from_rgb(95, 104, 120),
                                                    };
                                                    let name_rt = if active {
                                                        RichText::new(&t.name).strong().color(color)
                                                    } else {
                                                        RichText::new(&t.name).color(color)
                                                    };
                                                    let lbl = ui.add(
                                                        egui::Label::new(name_rt)
                                                            .selectable(false)
                                                            .sense(Sense::click()),
                                                    );
                                                    if lbl.clicked() {
                                                        select = Some(i);
                                                    }
                                                    if close_button(ui, t.dirty, is_dark).clicked() {
                                                        close = Some(i);
                                                    }
                                                });
                                            });
                                        if active {
                                            let r = fr.response.rect;
                                            let bar = egui::Rect::from_min_max(
                                                Pos2::new(r.left() + 8.0, r.bottom() - 2.2),
                                                Pos2::new(r.right() - 8.0, r.bottom()),
                                            );
                                            ui.painter().rect_filled(bar, 1.5, accent_col);
                                        }
                                    }
                                });
                            });
                    });
                if let Some(i) = select {
                    self.active = i;
                    self.ac.open = false;
                    self.ac.show_popup = false;
                    self.save_config();
                }
                if let Some(i) = close {
                    self.close_tab(i);
                }
                ui.add_space(4.0);

                // Modern Find & Replace Card
                if self.finder.open {
                    let count = self
                        .tabs
                        .get(self.active)
                        .map(|t| find_all(&t.text, &self.finder.query, self.finder.case).len())
                        .unwrap_or(0);
                    let (find_bg, find_border, muted_fg) = if is_dark {
                        (
                            Color32::from_rgb(25, 29, 39),
                            Color32::from_rgb(52, 60, 78),
                            Color32::from_rgb(148, 158, 174),
                        )
                    } else {
                        (
                            Color32::from_rgb(246, 248, 252),
                            Color32::from_rgb(208, 216, 230),
                            Color32::from_rgb(95, 105, 120),
                        )
                    };
                    egui::Frame::none()
                        .fill(find_bg)
                        .stroke(Stroke::new(1.0_f32, find_border))
                        .rounding(8.0)
                        .inner_margin(Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

                            // Row 1: Find input + Match pill + Prev/Next + Case Sensitive checkbox + Close
                            ui.horizontal_wrapped(|ui| {
                                ui.add_sized(
                                    [54.0, 22.0],
                                    egui::Label::new(RichText::new("Find").small().strong().color(muted_fg)),
                                );
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut self.finder.query)
                                        .hint_text("Search in file...")
                                        .desired_width(175.0)
                                        .id(egui::Id::new("find_input")),
                                );
                                if self.finder.focus {
                                    r.request_focus();
                                    self.finder.focus = false;
                                }
                                if r.changed() {
                                    self.finder.cur = None;
                                }
                                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                    fact = Some(if ui.input(|i| i.modifiers.shift) {
                                        FindAct::Prev
                                    } else {
                                        FindAct::Next
                                    });
                                    r.request_focus();
                                }

                                if ui
                                    .add(egui::Button::new(RichText::new("Prev").small()).rounding(5.0))
                                    .on_hover_text("Previous match (Shift+Enter)")
                                    .clicked()
                                {
                                    fact = Some(FindAct::Prev);
                                }
                                if ui
                                    .add(egui::Button::new(RichText::new("Next").small()).rounding(5.0))
                                    .on_hover_text("Next match (Enter)")
                                    .clicked()
                                {
                                    fact = Some(FindAct::Next);
                                }

                                if ui
                                    .checkbox(&mut self.finder.case, RichText::new("Case sensitive").small())
                                    .on_hover_text("Enable or disable case-sensitive matching")
                                    .changed()
                                {
                                    self.finder.cur = None;
                                }

                                if !self.finder.query.is_empty() {
                                    let (info, pill_bg, pill_fg) = if count == 0 {
                                        (
                                            "No results".to_string(),
                                            if is_dark {
                                                Color32::from_rgb(64, 28, 34)
                                            } else {
                                                Color32::from_rgb(252, 232, 234)
                                            },
                                            if is_dark {
                                                Color32::from_rgb(255, 145, 145)
                                            } else {
                                                Color32::from_rgb(185, 36, 42)
                                            },
                                        )
                                    } else {
                                        let txt = match self.finder.cur {
                                            Some(c) => format!("{} / {}", c + 1, count),
                                            None => format!("{count} found"),
                                        };
                                        (
                                            txt,
                                            if is_dark {
                                                Color32::from_rgb(26, 44, 68)
                                            } else {
                                                Color32::from_rgb(228, 240, 254)
                                            },
                                            if is_dark {
                                                Color32::from_rgb(142, 202, 255)
                                            } else {
                                                Color32::from_rgb(22, 92, 185)
                                            },
                                        )
                                    };
                                    egui::Frame::none()
                                        .fill(pill_bg)
                                        .rounding(5.0)
                                        .inner_margin(Margin::symmetric(7.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(info).small().strong().color(pill_fg));
                                        });
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if close_button(ui, false, is_dark).clicked() {
                                            fact = Some(FindAct::Close);
                                        }
                                    },
                                );
                            });

                            // Row 2: Replace input + Replace & Replace All buttons
                            ui.horizontal_wrapped(|ui| {
                                ui.add_sized(
                                    [54.0, 22.0],
                                    egui::Label::new(RichText::new("Replace").small().strong().color(muted_fg)),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.finder.replace)
                                        .hint_text("Replace with...")
                                        .desired_width(175.0),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Replace").small().color(accent_fg),
                                        )
                                        .fill(accent_col)
                                        .rounding(5.0),
                                    )
                                    .clicked()
                                {
                                    fact = Some(FindAct::Replace);
                                }
                                if ui
                                    .add(egui::Button::new(RichText::new("Replace All").small()).rounding(5.0))
                                    .clicked()
                                {
                                    fact = Some(FindAct::ReplaceAll);
                                }
                            });
                        });
                    ui.add_space(4.0);
                }

                // editor
                let search = if self.finder.open && !self.finder.query.is_empty() {
                    Some((self.finder.query.clone(), self.finder.case, self.finder.cur))
                } else {
                    None
                };
                let mut scroll_to = self.pending_scroll.take();

                if let Some(tab) = self.tabs.get_mut(self.active) {
                    let eid = egui::Id::new(("editor", tab.id));

                    if self.ac.open && !self.ac.items.is_empty() {
                        let n = self.ac.items.len();
                        if self.ac.show_popup {
                            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                                self.ac.selected = (self.ac.selected + 1) % n;
                            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                                self.ac.selected = (self.ac.selected + n - 1) % n;
                            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                                self.ac.open = false;
                                self.ac.show_popup = false;
                                self.ac.dismissed_at = Some(self.ac.cursor_idx);
                            } else if ctx.input_mut(|i| {
                                i.consume_key(Modifiers::NONE, Key::Tab)
                                    || i.consume_key(Modifiers::NONE, Key::Enter)
                            }) {
                                accept_ac = Some((eid, self.ac.selected));
                            }
                        } else {
                            // Inline ghost-text mode: never hijack Enter or Arrow keys
                            if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::CloseBracket)) {
                                self.ac.selected = (self.ac.selected + 1) % n;
                            } else if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::OpenBracket)) {
                                self.ac.selected = (self.ac.selected + n - 1) % n;
                            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                                self.ac.open = false;
                                self.ac.show_popup = false;
                                self.ac.dismissed_at = Some(self.ac.cursor_idx);
                            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                                accept_ac = Some((eid, self.ac.selected));
                            }
                        }
                    }

                    let rows = (ui.available_height() / (self.editor_font_size + 4.0)).max(10.0)
                        as usize;
                    let mut n_lines = tab.text.lines().count().max(1);
                    if tab.text.ends_with('\n') {
                        n_lines += 1;
                    }
                    let width = n_lines.to_string().len();
                    let numbers = (1..=n_lines)
                        .map(|n| format!("{n:>width$}"))
                        .collect::<Vec<_>>()
                        .join("\n");

                    let is_c_like_tab = is_c_family_file(&tab.path);
                    let hl_font = editor_font.clone();
                    let editor_fg = self.custom_editor_fg;
                    let mut layouter = |ui: &egui::Ui, text: &str, _wrap: f32| {
                        let s = search.as_ref().map(|(q, c, cur)| Search {
                            q: q.as_str(),
                            case: *c,
                            cur: *cur,
                        });
                        let job = if is_c_like_tab {
                            highlight(text, s.as_ref(), &hl_font, is_dark, editor_fg)
                        } else {
                            let fg = editor_fg
                                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                .unwrap_or_else(|| {
                                    if is_dark {
                                        Color32::from_rgb(220, 226, 236)
                                    } else {
                                        Color32::from_rgb(28, 34, 44)
                                    }
                                });
                            let mut plain = LayoutJob::default();
                            plain.wrap.max_width = f32::INFINITY;
                            plain.append(
                                text,
                                0.0,
                                TextFormat {
                                    font_id: hl_font.clone(),
                                    color: fg,
                                    ..Default::default()
                                },
                            );
                            plain
                        };
                        ui.fonts(|f| f.layout_job(job))
                    };

                    let mut editor_out = None;
                    ui.push_id(tab.id, |ui| {
                        let mut sa = egui::ScrollArea::both().auto_shrink([false, false]);
                        if let Some(y) = scroll_to.take() {
                            sa = sa.vertical_scroll_offset(y);
                        }
                        sa.show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                if self.show_line_numbers {
                                    let gutter_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(numbers)
                                                .font(editor_font.clone())
                                                .color(if is_dark {
                                                    Color32::from_rgb(104, 116, 134)
                                                } else {
                                                    Color32::from_rgb(138, 149, 166)
                                                }),
                                        )
                                        .selectable(false),
                                    );
                                    let sep_x = gutter_resp.rect.max.x + 4.0;
                                    let sep_col = if is_dark {
                                        Color32::from_rgb(36, 43, 56)
                                    } else {
                                        Color32::from_rgb(226, 232, 240)
                                    };
                                    ui.painter().line_segment(
                                        [
                                            Pos2::new(sep_x, gutter_resp.rect.min.y),
                                            Pos2::new(sep_x, gutter_resp.rect.max.y.max(ui.max_rect().max.y)),
                                        ],
                                        Stroke::new(1.0_f32, sep_col),
                                    );
                                    ui.add_space(4.0);
                                }
                                let out = egui::TextEdit::multiline(&mut tab.text)
                                    .id(eid)
                                    .code_editor()
                                    .font(editor_font.clone())
                                    .frame(false)
                                    .margin(Margin::ZERO)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(rows)
                                    .layouter(&mut layouter)
                                    .show(ui);
                                if self.highlight_current_line && out.response.has_focus() {
                                    let cur_ln = self.cursor_ln_col.0.saturating_sub(1);
                                    if let Some(row) = out.galley.rows.get(cur_ln) {
                                        let line_top = out.galley_pos.y + row.rect.top();
                                        let line_bot = out.galley_pos.y + row.rect.bottom();
                                        let line_rect = egui::Rect::from_min_max(
                                            Pos2::new(out.response.rect.min.x - 2.0, line_top),
                                            Pos2::new(out.response.rect.max.x, line_bot),
                                        );
                                        let hl_col = if is_dark {
                                            Color32::from_rgba_unmultiplied(148, 163, 184, 11)
                                        } else {
                                            Color32::from_rgba_unmultiplied(37, 99, 235, 10)
                                        };
                                        ui.painter().rect_filled(line_rect, 2.0, hl_col);
                                    }
                                }
                                editor_out = Some(out);
                            });
                        });
                    });

                    if let Some(out) = editor_out {
                        let mut live_cursor = out.cursor_range.map(|r| r.primary.ccursor.index);
                        if out.response.changed() {
                            if accept_ac.is_none() {
                                if let Some(c_idx) = live_cursor {
                                    live_cursor =
                                        Some(handle_auto_pairs_and_indent(tab, c_idx, ctx, eid, self.auto_close_pairs, self.tab_size));
                                }
                            }
                            tab.prev_text = tab.text.clone();
                            tab.dirty = true;
                            tab.last_edit = Instant::now();
                            self.ac.dismissed_at = None;
                        }
                        if let Some(c_idx) = live_cursor {
                            let (ln, col) = cursor_line_col(&tab.text, c_idx);
                            self.cursor_ln_col = (ln + 1, col + 1);

                        }
                        // Compute exact cursor line/rest-of-line & exact pixel coordinates in galley
                        let rest_of_line: String = if let Some(c_idx) = live_cursor {
                            tab.text
                                .chars()
                                .skip(c_idx)
                                .take_while(|&ch| ch != '\n')
                                .collect()
                        } else {
                            String::new()
                        };
                        let rest_trimmed = rest_of_line.trim();
                        let line_is_open_for_ac = rest_trimmed.is_empty()
                            || rest_trimmed
                                .chars()
                                .all(|c| matches!(c, ')' | ']' | ';' | ','));
                        let line_is_empty_after_cursor = rest_trimmed.is_empty();

                        let exact_cursor_rect = |c_idx: usize| -> (Pos2, f32) {
                            let (line_i, _col_i) = cursor_line_col(&tab.text, c_idx);
                            let line_before: String = tab
                                .text
                                .lines()
                                .nth(line_i)
                                .map(|l| l.chars().take(_col_i).collect())
                                .unwrap_or_default();
                            let measured_x = ui
                                .fonts(|f| {
                                    f.layout_no_wrap(
                                        line_before,
                                        editor_font.clone(),
                                        Color32::TRANSPARENT,
                                    )
                                })
                                .size()
                                .x;
                            let (top_y, bot_y) = out
                                .galley
                                .rows
                                .get(line_i)
                                .map(|r| {
                                    (
                                        out.galley_pos.y + r.rect.top(),
                                        out.galley_pos.y + r.rect.bottom(),
                                    )
                                })
                                .unwrap_or((
                                    out.galley_pos.y + line_i as f32 * row_h,
                                    out.galley_pos.y + (line_i as f32 + 1.0) * row_h,
                                ));
                            (Pos2::new(out.galley_pos.x + measured_x, top_y), bot_y)
                        };

                        if out.response.has_focus() {
                            self.console_focused = false;
                            let manual_ac = ctx.input_mut(|i| {
                                i.consume_key(Modifiers::COMMAND, Key::Space)
                                    || i.consume_key(Modifiers::CTRL, Key::Space)
                            });
                            if manual_ac {
                                self.ac.dismissed_at = None;
                            }
                            if !self.ac_enabled || !is_c_like_tab || (!line_is_open_for_ac && !manual_ac) {
                                self.ac.open = false;
                                self.ac.show_popup = false;
                            } else if accept_ac.is_none() {
                                if let Some(c_idx) = live_cursor {
                                    // Close suggestion if user merely clicked/moved cursor without typing
                                    let actively_typing = out.response.changed() || manual_ac;
                                    let staying_on_open_ac =
                                        self.ac.open && self.ac.cursor_idx == c_idx;
                                    if !actively_typing && !staying_on_open_ac {
                                        self.ac.open = false;
                                        self.ac.show_popup = false;
                                    } else if self.ac.dismissed_at != Some(c_idx) {
                                        if let Some((start, prefix)) =
                                            extract_token_prefix(&tab.text, c_idx, manual_ac)
                                        {
                                            let items = build_completions(
                                                &self.intellisense,
                                                &tab.text,
                                                c_idx,
                                                tab.path.parent(),
                                                self.ac_smart_context,
                                            );
                                            if !items.is_empty() {
                                                let (top_pos, bot_y) = exact_cursor_rect(c_idx);
                                                // Store exact cursor bottom-left anchor; layout computes non-overlapping placement
                                                let pos = Pos2::new(top_pos.x, bot_y);
                                                let prefix_changed = self.ac.prefix != prefix;
                                                self.ac.open = true;
                                                if manual_ac || out.response.changed() {
                                                    self.ac.show_popup = true;
                                                }
                                                self.ac.prefix = prefix;
                                                self.ac.prefix_start = start;
                                                self.ac.cursor_idx = c_idx;
                                                self.ac.selected = if prefix_changed {
                                                    0
                                                } else {
                                                    self.ac
                                                        .selected
                                                        .min(items.len().saturating_sub(1))
                                                };
                                                self.ac.items = items;
                                                self.ac.popup_pos = pos;
                                            } else {
                                                self.ac.open = false;
                                                self.ac.show_popup = false;
                                            }
                                        } else {
                                            self.ac.open = false;
                                            self.ac.show_popup = false;
                                        }
                                    }
                                }
                            }
                        } else {
                            // Keep popup alive if user is hovering/clicking inside the suggestion list or explanation drawer
                            let saved_ac_rect: egui::Rect = ctx
                                .data(|d| d.get_temp(egui::Id::new("ac_last_combined_rect")))
                                .unwrap_or_else(|| {
                                    egui::Rect::from_min_size(self.ac.popup_pos, vec2(570.0, 285.0))
                                });
                            let popup_rect = saved_ac_rect;
                            let pointer_on_popup = self.ac.open
                                && self.ac.show_popup
                                && ctx.input(|i| {
                                    i.pointer
                                        .hover_pos()
                                        .or(i.pointer.interact_pos())
                                        .map(|p| popup_rect.expand(18.0).contains(p))
                                        .unwrap_or(false)
                                });
                            if !pointer_on_popup {
                                self.ac.open = false;
                                self.ac.show_popup = false;
                            }
                        }

                        // Inline light-colored auto-suggestion right inside the code editor
                        // (shown directly at the cursor without hiding surrounding code)
                        if self.ac_enabled
                            && self.ac_ghost_text
                            && self.ac.open
                            && line_is_empty_after_cursor
                            && out.response.has_focus()
                            && accept_ac.is_none()
                        {
                            if let (Some(c_idx), Some(item)) =
                                (live_cursor, self.ac.items.get(self.ac.selected))
                            {
                                let first_line = item.insert.lines().next().unwrap_or("");
                                let is_multiline = item.insert.contains('\n');
                                let pref_len = self.ac.prefix.len();
                                let ghost_text = if first_line.len() > pref_len
                                    && first_line.is_char_boundary(pref_len)
                                    && first_line
                                        .to_lowercase()
                                        .starts_with(&self.ac.prefix.to_lowercase())
                                {
                                    let tail = &first_line[pref_len..];
                                    if is_multiline {
                                        Some(format!("{tail} ...  [Tab]"))
                                    } else {
                                        Some(tail.to_string())
                                    }
                                } else if item.label.len() > pref_len
                                    && item.label.is_char_boundary(pref_len)
                                    && item
                                        .label
                                        .to_lowercase()
                                        .starts_with(&self.ac.prefix.to_lowercase())
                                {
                                    Some(item.label[pref_len..].to_string())
                                } else {
                                    None
                                };
                                if let Some(suffix) = ghost_text {
                                    let (ghost_pos, _) = exact_cursor_rect(c_idx);
                                    let ghost_col = if is_dark {
                                        Color32::from_rgba_unmultiplied(172, 186, 208, 120)
                                    } else {
                                        Color32::from_rgba_unmultiplied(105, 118, 138, 125)
                                    };
                                    ui.painter().text(
                                        ghost_pos,
                                        Align2::LEFT_TOP,
                                        suffix,
                                        editor_font.clone(),
                                        ghost_col,
                                    );
                                }
                            }
                        }
                    }

                    // Two-Pane IntelliSense Popup (modularized in ui_autocomplete.rs)
                    self.draw_autocomplete_popup(ctx, is_dark, eid, row_h, &mut accept_ac);
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(80.0);
                            if self.root.is_none() {
                                ui.label(
                                    RichText::new("Welcome to C Compiler")
                                        .size(20.0)
                                        .strong(),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "Choose a folder first to create or open your C files.",
                                    )
                                    .size(15.0)
                                    .weak(),
                                );
                                ui.add_space(12.0);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Choose Folder")
                                                .size(15.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(35, 100, 170))
                                        .min_size(vec2(150.0, 34.0)),
                                    )
                                    .clicked()
                                {
                                    open_folder = true;
                                }
                            } else {
                                ui.label(
                                    RichText::new(
                                        "Open a file from the explorer or click 'New File' to start coding.",
                                    )
                                    .size(15.0)
                                    .weak(),
                                );
                            }
                        });
                    });
                }
            });
        });

        if let Some((eid, idx)) = accept_ac {
            self.apply_autocomplete(ctx, eid, idx);
        }

        // ── Modals & Dialogs (modularized into ui_settings.rs and ui_modals.rs) ──
        self.draw_settings_modal(ctx, is_dark, accent_col, compiler_missing);
        self.draw_ai_settings_modal(
            ctx,
            is_dark,
            accent_col,
            compiler_missing,
            &mut do_ai_fetch_models,
            &mut do_ai_test_conn,
        );

        let mut gh_actions = GithubModalActions::default();
        self.draw_github_modals(ctx, is_dark, accent_col, compiler_missing, &mut gh_actions);
        do_auth |= gh_actions.do_auth;
        do_gh_disconnect |= gh_actions.do_gh_disconnect;
        do_refresh_repos |= gh_actions.do_refresh_repos;
        do_publish |= gh_actions.do_publish;
        do_select_publish |= gh_actions.do_select_publish;
        if gh_actions.do_publish_selected.is_some() {
            do_publish_selected = gh_actions.do_publish_selected;
        }
        browse_dest |= gh_actions.browse_dest;
        if gh_actions.select_detected_repo.is_some() {
            select_detected_repo = gh_actions.select_detected_repo;
        }
        if gh_actions.clone_remote_url.is_some() {
            clone_remote_url = gh_actions.clone_remote_url;
        }

        let mut setup_actions = SetupModalActions::default();
        self.draw_setup_modals(
            ctx,
            is_dark,
            accent_col,
            accent_fg,
            compiler_missing,
            show_toolchain_modal,
            &mut setup_actions,
        );
        open_folder |= setup_actions.open_folder;
        open_single_file |= setup_actions.open_single_file;
        do_install_compiler |= setup_actions.do_install_compiler;
        do_install_git |= setup_actions.do_install_git;
        do_install_git_portable |= setup_actions.do_install_git_portable;
        do_browser_auth_now |= setup_actions.do_browser_auth_now;

        self.draw_file_dialogs(ctx, is_dark, compiler_missing, &mut open_folder);

        // ── deferred actions ──
        for op in ops {
            match op {
                FileOp::Open(p) => {
                    self.selected = Some(p.clone());
                    self.open_file(p);
                }
                FileOp::Select(p) => self.selected = Some(p),
                FileOp::NewFile(dir) => {
                    if dir.is_dir() {
                        self.dialog = Some(Dialog::NewFile {
                            dir,
                            name: String::new(),
                        });
                        self.dialog_focus = true;
                    } else {
                        self.dialog = Some(Dialog::FolderRequired);
                    }
                }
                FileOp::NewFolder(dir) => {
                    if dir.is_dir() {
                        self.dialog = Some(Dialog::NewFolder {
                            dir,
                            name: String::new(),
                        });
                        self.dialog_focus = true;
                    } else {
                        self.dialog = Some(Dialog::FolderRequired);
                    }
                }
                FileOp::Rename(path) => {
                    let name = file_name(&path);
                    self.dialog = Some(Dialog::Rename { path, name });
                    self.dialog_focus = true;
                }
                FileOp::Delete(path) => self.dialog = Some(Dialog::Delete { path }),
                FileOp::Copy(p) => {
                    let msg = format!("Copied {}", file_name(&p));
                    self.status = msg.clone();
                    self.explorer_notice = Some((msg, Instant::now()));
                    self.clipboard = Some((p, false));
                }
                FileOp::Cut(p) => {
                    let msg = format!("Cut {}", file_name(&p));
                    self.status = msg.clone();
                    self.explorer_notice = Some((msg, Instant::now()));
                    self.clipboard = Some((p, true));
                }
                FileOp::Paste(dir) => self.paste(dir),
                FileOp::PublishSingle(p) => {
                    do_publish_single = Some(p);
                }
                FileOp::ToggleNeverPublish(p) => self.toggle_never_publish(p),
                FileOp::TogglePin(p) => self.toggle_pin_file(p),
                FileOp::ToggleFilterC => {
                    self.explorer_filter.show_c = !self.explorer_filter.show_c;
                    if self.explorer_filter.show_c {
                        self.explorer_filter.show_all = false;
                    }
                    self.save_config();
                }
                FileOp::ToggleFilterTxt => {
                    self.explorer_filter.show_txt = !self.explorer_filter.show_txt;
                    if self.explorer_filter.show_txt {
                        self.explorer_filter.show_all = false;
                    }
                    self.save_config();
                }
                FileOp::ToggleFilterExe => {
                    self.explorer_filter.show_exe = !self.explorer_filter.show_exe;
                    if self.explorer_filter.show_exe {
                        self.explorer_filter.show_all = false;
                    }
                    self.save_config();
                }
                FileOp::ToggleFilterAll => {
                    self.explorer_filter.show_all = !self.explorer_filter.show_all;
                    self.save_config();
                }
            }
        }
        if let Some(a) = fact {
            if matches!(a, FindAct::Close) {
                self.finder.open = false;
            } else {
                self.do_find(a, row_h);
            }
        }
        if let Some(ln) = jump_to_line {
            let y = ((ln.saturating_sub(1)) as f32 * row_h - 120.0).max(0.0);
            self.pending_scroll = Some(y);
            self.status = format!("Jumped to line {ln}");
        }
        if open_folder {
            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                self.set_root(p);
            }
        }
        if open_single_file {
            if let Some(p) = rfd::FileDialog::new().pick_file() {
                self.open_single_file(p);
            }
        }
        if browse_dest {
            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                self.clone_dest = p;
                if let Some(root) = &self.root {
                    self.detected_repos = discover_git_repos(root, &self.clone_dest);
                } else {
                    self.detected_repos = discover_git_repos(&self.clone_dest, &self.clone_dest);
                }
                self.save_config();
            }
        }
        if let Some(repo) = select_detected_repo {
            self.set_root(repo);
        }
        if let Some(url) = clone_remote_url {
            self.clone_from_url(url, ctx);
        }
        if do_install_compiler {
            self.start_install_compiler(ctx);
        }
        if do_install_git {
            self.start_install_git(false, ctx);
        }
        if do_install_git_portable {
            self.start_install_git(true, ctx);
        }
        if save {
            self.save_active();
        }
        if do_format {
            self.format_active_code();
        }
        if do_refresh_repos {
            self.refresh_github_repos_silent(ctx, true);
        }
        if do_gh_disconnect {
            self.gh_connected = false;
            self.gh_username.clear();
            self.remote_repos.clear();
            if self.git_installed {
                clear_gcm_github_credentials();
            }
            self.save_config();
            self.status = "Disconnected from GitHub".into();
        }
        if do_auth {
            self.begin_github_connect();
        }
        if do_browser_auth_now {
            self.authorize_github_browser(ctx);
        }
        if do_publish {
            self.start_publish(ctx, false);
        }
        if do_select_publish {
            self.open_select_publish();
        }
        if let Some(files) = do_publish_selected {
            self.start_publish_files(ctx, false, Some(files));
        }
        if let Some(path) = do_publish_single {
            self.start_publish_files(ctx, false, Some(vec![path]));
        }
        if do_ai_fetch_models {
            self.fetch_ai_models(ctx);
        }
        if do_ai_test_conn {
            self.test_ai_connection(ctx);
        }
        if stop {
            self.stop.store(true, Ordering::Relaxed);
        }
        if run {
            self.run(ctx);
        }
        if let Some(act) = ai_action {
            match act {
                AiUiAction::SendPrompt(prompt, kind) => {
                    self.trigger_ai_chat(prompt, kind, ctx);
                }
                AiUiAction::StopGeneration => {
                    self.stop_ai_chat();
                }
                AiUiAction::ApplyCodeToActiveFile(code) => {
                    self.apply_ai_code_to_active_file(&code);
                }
                AiUiAction::UndoLastAutoFill => {
                    self.undo_last_ai_fill();
                }
                AiUiAction::OpenSettings => {
                    self.ai_settings_open = true;
                }
                AiUiAction::ClearChat => {
                    self.ai.messages.truncate(1);
                }
                AiUiAction::FetchModels => {
                    self.fetch_ai_models(ctx);
                }
                AiUiAction::ModelChanged => {
                    self.save_config();
                }
            }
        }

        self.draw_splash_overlay(ctx, is_dark);
    }
}

