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
        let modal_open = compiler_missing || self.settings_open || self.github_open || self.git_prompt || self.git_identity_prompt || self.dialog.is_some();
        let is_dark = self.theme == ThemeMode::Dark;
        let accent_col = accent_rgb(self.custom_btn);
        let accent_fg = contrast_fg(accent_col);

        if !modal_open {
            self.handle_console_keys(ctx);

            // Global shortcuts
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
                self.save_active();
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
        let char_w = ctx.fonts(|f| f.glyph_width(&editor_font, 'M'));

        let mut ops: Vec<FileOp> = vec![];
        let (mut run, mut stop, mut save, mut open_folder, mut do_format) =
            (false, false, false, false, false);
        let (mut do_auth, mut do_refresh_repos, mut do_publish) =
            (false, false, false);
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
                ctx_c.request_repaint();
            });
        }

        // Responsive screen dimensions for adaptive Windows resolution scaling
        let screen_rect = ctx.screen_rect();
        let screen_w = screen_rect.width().max(640.0);
        let compact_ui = screen_w < 1050.0;

        // ── top bar (Modernized IDE Toolbar) ──
        let top_frame = egui::Frame::side_top_panel(&ctx.style())
            .inner_margin(Margin::symmetric(12.0, 7.0));
        egui::TopBottomPanel::top("topbar")
            .frame(top_frame)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        draw_c_logo(ui, 24.0);
                        ui.label(RichText::new(APP_NAME).strong().size(15.5));
                        if let Some(root) = &self.root {
                            let pill_bg = if is_dark {
                                Color32::from_rgb(30, 36, 48)
                            } else {
                                Color32::from_rgb(232, 238, 248)
                            };
                            egui::Frame::none()
                                .fill(pill_bg)
                                .rounding(5.0)
                                .inner_margin(Margin::symmetric(7.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(file_name(root))
                                            .small()
                                            .weak(),
                                    );
                                });
                        }
                        ui.separator();
                        if ui.button("Save").on_hover_text("Save active file (Ctrl+S)").clicked() {
                            save = true;
                        }
                        if ui
                            .button("Format")
                            .on_hover_text("Auto-format C code (Ctrl+Shift+F)")
                            .clicked()
                        {
                            do_format = true;
                        }
                        if ui.button("Find").on_hover_text("Find & Replace (Ctrl+F)").clicked() {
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
                                .on_hover_text("Theme, Fonts & AI Providers")
                                .clicked()
                            {
                                self.settings_open = !self.settings_open;
                            }

                            let ai_ready = self.ai.is_ready();
                            let ai_lbl = if ai_ready {
                                let prov = self
                                    .ai
                                    .config
                                    .effective_provider()
                                    .map(|p| p.short_label())
                                    .unwrap_or("AI");
                                format!("AI • {prov}")
                            } else {
                                "AI Chat".to_string()
                            };
                            let ai_btn = egui::Button::new(
                                RichText::new(ai_lbl).color(if self.ai.panel_open {
                                    accent_fg
                                } else if is_dark {
                                    Color32::from_rgb(152, 212, 255)
                                } else {
                                    Color32::from_rgb(24, 92, 190)
                                }),
                            )
                            .fill(if self.ai.panel_open {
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
                                    "Toggle AI Assistant (Gemini, OpenAI, Claude, NVIDIA, Groq, DeepSeek, OpenRouter & more)",
                                )
                                .clicked()
                            {
                                self.ai.panel_open = !self.ai.panel_open;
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
        let status_frame = egui::Frame::side_top_panel(&ctx.style())
            .inner_margin(Margin::symmetric(12.0, 4.0));
        egui::TopBottomPanel::bottom("statusbar")
            .frame(status_frame)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.status).small());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(t) = &self.compilers.c {
                            ui.label(RichText::new(format!("GCC: {}", t.version)).small().weak());
                        } else {
                            ui.label(
                                RichText::new("Compiler: Setup Required")
                                    .small()
                                    .color(Color32::from_rgb(240, 120, 100)),
                            );
                        }
                        ui.separator();
                        let ai_pill = if self.ai.is_ready() {
                            format!(
                                "AI: {} ({})",
                                self.ai
                                    .config
                                    .effective_provider()
                                    .map(|p| p.short_label())
                                    .unwrap_or("AI"),
                                self.ai.config.effective_model()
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
                            self.settings_open = true;
                            self.settings_tab = SettingsTab::Ai;
                        }
                        if let Some(t) = self.tabs.get(self.active) {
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
        egui::SidePanel::left("explorer")
            .resizable(true)
            .default_width(left_default)
            .width_range(165.0..=left_max)
            .show(ctx, |ui| {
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
                            let btn_txt = if self.publishing {
                                "Publishing...".to_string()
                            } else {
                                format!("Publish ({})", self.publish_mode.label())
                            };
                            if !self.git_installed {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&btn_txt).small().color(muted_txt),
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
                                                RichText::new(&btn_txt).small().color(accent_fg),
                                            )
                                            .fill(accent_col),
                                        )
                                        .on_hover_text("Publish directly to GitHub")
                                        .clicked()
                                    {
                                        do_publish = true;
                                    }
                                });
                            } else {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&btn_txt).small().color(muted_txt),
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

                    // File Sort bar (Explorer shows .c and .txt files only)
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Sort:").small().weak());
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
                    });
                    ui.separator();

                    let st = TreeState {
                        active: self.tabs.get(self.active).map(|t| t.path.clone()),
                        can_paste: self.clipboard.is_some(),
                        sort: self.file_sort,
                    };
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match self.root.clone() {
                            Some(root) if root.is_dir() => {
                                let title = root
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_uppercase())
                                    .unwrap_or_else(|| root.display().to_string());
                                let r = ui.add(
                                    egui::Label::new(RichText::new(format!("{title}")).strong())
                                        .sense(Sense::click()),
                                );
                                if r.clicked() {
                                    ops.push(FileOp::Select(root.clone()));
                                }
                                r.context_menu(|ui| {
                                    item_menu(ui, &root, true, st.can_paste, &mut ops)
                                });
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

        // ── RIGHT: Unified Output / AI Assistant Dock (prevents squishing editor & width growth) ──
        let mut ai_action: Option<AiUiAction> = None;
        let right_default = (screen_w * 0.31).clamp(260.0, 440.0);
        let right_max = (screen_w * 0.48).max(280.0);
        egui::SidePanel::right("right_dock")
            .resizable(true)
            .default_width(right_default)
            .width_range(240.0..=right_max)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    // Clean segmented dock header: Output | AI Chat
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let idle_bg = if is_dark {
                            Color32::from_rgb(30, 35, 46)
                        } else {
                            Color32::from_rgb(234, 239, 247)
                        };
                        let idle_fg = if is_dark {
                            Color32::from_rgb(198, 206, 220)
                        } else {
                            Color32::from_rgb(45, 52, 66)
                        };

                        let out_active = !self.ai.panel_open;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Output")
                                        .small()
                                        .strong()
                                        .color(if out_active { accent_fg } else { idle_fg }),
                                )
                                .fill(if out_active { accent_col } else { idle_bg })
                                .rounding(5.0),
                            )
                            .clicked()
                        {
                            self.ai.panel_open = false;
                        }

                        let ai_active = self.ai.panel_open;
                        let ai_tab_lbl = if self.ai.is_ready() {
                            "AI Chat •"
                        } else {
                            "AI Chat"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(ai_tab_lbl)
                                        .small()
                                        .strong()
                                        .color(if ai_active { accent_fg } else { idle_fg }),
                                )
                                .fill(if ai_active { accent_col } else { idle_bg })
                                .rounding(5.0),
                            )
                            .clicked()
                        {
                            self.ai.panel_open = true;
                        }
                    });
                    ui.separator();

                    if self.ai.panel_open {
                        let has_file = self.active < self.tabs.len();
                        let active_name = self.tabs.get(self.active).map(|t| t.name.clone());
                        let has_err = !self.last_run_errors.trim().is_empty();
                        ai_action = ai_assistant::draw_ai_chat_panel(
                            ui,
                            &mut self.ai,
                            has_file,
                            active_name.as_deref(),
                            has_err,
                            is_dark,
                            &editor_font,
                            &self.border_cfg,
                        );
                    } else {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("OUTPUT").small().strong());
                        if self.running {
                            let hint = if self.console_focused {
                                "Running — type directly here"
                            } else {
                                "Running — click output to type"
                            };
                            ui.label(RichText::new(hint).small().color(if is_dark {
                                Color32::LIGHT_GREEN
                            } else {
                                Color32::from_rgb(20, 135, 55)
                            }));
                        } else if let Some(ln) = self.last_error_line {
                            if ui
                                .small_button(format!("Jump to Line {ln}"))
                                .on_hover_text("Scroll editor to compiler error line")
                                .clicked()
                            {
                                jump_to_line = Some(ln);
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Clear").clicked() {
                                self.clear_output();
                            }
                        });
                    });
                    ui.add_space(2.0);

                    let out_bg = self
                        .custom_out_bg
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or_else(|| {
                            if is_dark {
                                Color32::from_rgb(18, 18, 20)
                            } else {
                                Color32::from_rgb(247, 248, 250)
                            }
                        });
                    let col_normal = self
                        .custom_output_fg
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or_else(|| {
                            if is_dark {
                                Color32::from_rgb(225, 225, 225)
                            } else {
                                Color32::from_rgb(30, 32, 36)
                            }
                        });
                    let col_error = if is_dark {
                        Color32::from_rgb(255, 110, 110)
                    } else {
                        Color32::from_rgb(195, 30, 30)
                    };
                    let col_info = if is_dark {
                        Color32::from_rgb(120, 200, 255)
                    } else {
                        Color32::from_rgb(15, 95, 185)
                    };
                    let col_input = self
                        .custom_input_fg
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or_else(|| {
                            if is_dark {
                                Color32::from_rgb(150, 235, 150)
                            } else {
                                Color32::from_rgb(20, 135, 55)
                            }
                        });

                    let mut job = LayoutJob::default();
                    job.wrap.max_width = f32::INFINITY;
                    for (text, kind) in &self.output {
                        let color = match kind {
                            Kind::Normal => col_normal,
                            Kind::Error => col_error,
                            Kind::Info => col_info,
                            Kind::Input => col_input,
                        };
                        job.append(
                            text,
                            0.0,
                            TextFormat {
                                font_id: output_font.clone(),
                                color,
                                ..Default::default()
                            },
                        );
                    }

                    if self.running {
                        if !self.input_buf.is_empty() {
                            job.append(
                                &self.input_buf,
                                0.0,
                                TextFormat {
                                    font_id: output_font.clone(),
                                    color: col_input,
                                    ..Default::default()
                                },
                            );
                        }
                        let blink_on = ((ctx.input(|i| i.time) * 2.0) as i64) % 2 == 0;
                        if self.console_focused && blink_on {
                            job.append(
                                "▌",
                                0.0,
                                TextFormat {
                                    font_id: output_font.clone(),
                                    color: col_input,
                                    ..Default::default()
                                },
                            );
                        }
                    }

                    let border_col = if is_dark {
                        Color32::from_rgb(45, 48, 58)
                    } else {
                        Color32::from_rgb(205, 210, 218)
                    };

                    let show_err_ask = !self.running && !self.last_run_errors.trim().is_empty();
                    let out_h = (ui.available_height() - if show_err_ask { 56.0 } else { 4.0 }).max(80.0);

                    let show_custom_out_border =
                        self.border_cfg.apply_output && self.border_cfg.is_active_for(self.running);
                    let frame_resp = egui::Frame::none()
                        .fill(out_bg)
                        .stroke(if show_custom_out_border {
                            Stroke::NONE
                        } else {
                            Stroke::new(1.0_f32, border_col)
                        })
                        .rounding(6.0)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.set_max_height((out_h - 16.0).max(60.0));
                            egui::ScrollArea::both()
                                .stick_to_bottom(true)
                                .auto_shrink([false, false])
                                .max_height((out_h - 16.0).max(60.0))
                                .show(ui, |ui| {
                                    let avail = ui.available_size();
                                    let lbl_resp = ui.add(
                                        egui::Label::new(job)
                                            .selectable(!self.running)
                                            .sense(Sense::click()),
                                    );
                                    let rem_h = (avail.y - lbl_resp.rect.height()).max(20.0);
                                    let (_, pad_resp) = ui.allocate_exact_size(
                                        vec2(avail.x.max(10.0), rem_h),
                                        Sense::click(),
                                    );
                                    if lbl_resp.clicked() || pad_resp.clicked() {
                                        self.console_focused = true;
                                        ctx.memory_mut(|m| {
                                            if let Some(id) = m.focused() {
                                                m.surrender_focus(id);
                                            }
                                        });
                                    }
                                });
                        });

                    if show_custom_out_border {
                        paint_animated_border(ui, frame_resp.response.rect, 6.0, &self.border_cfg);
                    }

                    if frame_resp.response.clicked() {
                        self.console_focused = true;
                        ctx.memory_mut(|m| {
                            if let Some(id) = m.focused() {
                                m.surrender_focus(id);
                            }
                        });
                    }

                    // Bottom Ask AI error prompt bar (shows corrected code in chatbox without editing the file)
                    if show_err_ask {
                        ui.add_space(6.0);
                        let ask_bg = if is_dark {
                            Color32::from_rgb(36, 26, 30)
                        } else {
                            Color32::from_rgb(254, 242, 242)
                        };
                        let ask_border = if is_dark {
                            Color32::from_rgb(135, 62, 68)
                        } else {
                            Color32::from_rgb(236, 175, 175)
                        };
                        egui::Frame::none()
                            .fill(ask_bg)
                            .stroke(Stroke::new(1.0_f32, ask_border))
                            .rounding(7.0)
                            .inner_margin(Margin::symmetric(10.0, 7.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Error detected. Ask AI for help?")
                                            .small()
                                            .strong()
                                            .color(if is_dark {
                                                Color32::from_rgb(255, 165, 165)
                                            } else {
                                                Color32::from_rgb(175, 34, 34)
                                            }),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Ask AI")
                                                            .small()
                                                            .strong()
                                                            .color(accent_fg),
                                                    )
                                                    .fill(accent_col)
                                                    .rounding(5.0),
                                                )
                                                .on_hover_text(
                                                    "Open AI Chat and get corrected C code in the chatbox (will not modify your file)",
                                                )
                                                .clicked()
                                            {
                                                self.ai.panel_open = true;
                                                ai_action = Some(AiUiAction::SendPrompt(
                                                    "My C program produced an error in the output. Explain the error and provide the complete corrected C code in the chatbox.".into(),
                                                    AiResponseKind::ExplainError,
                                                ));
                                            }
                                        },
                                    );
                                });
                            });
                    }

                    }
                });
            });

        // ── CENTER: tabs, find bar, editor + redesigned autocomplete ──
        let mut accept_ac: Option<(egui::Id, usize)> = None;

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(!modal_open, |ui| {
                // Modern Editor File Tabs Strip
                let mut select: Option<usize> = None;
                let mut close: Option<usize> = None;
                let strip_bg = if is_dark {
                    Color32::from_rgb(18, 21, 28)
                } else {
                    Color32::from_rgb(236, 240, 247)
                };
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
                                        let ext = t
                                            .path
                                            .extension()
                                            .and_then(|e| e.to_str())
                                            .unwrap_or("")
                                            .to_lowercase();
                                        let (badge_txt, badge_col) = match ext.as_str() {
                                            "c" => ("C", accent_col),
                                            "h" => ("H", Color32::from_rgb(156, 108, 245)),
                                            "txt" => ("T", Color32::from_rgb(110, 168, 140)),
                                            _ => ("F", Color32::from_gray(135)),
                                        };

                                        let fr = egui::Frame::none()
                                            .fill(fill)
                                            .stroke(Stroke::new(1.0_f32, stroke_col))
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
                        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                            self.ac.selected = (self.ac.selected + 1) % n;
                        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                            self.ac.selected = (self.ac.selected + n - 1) % n;
                        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                            self.ac.open = false;
                            self.ac.dismissed_at = Some(self.ac.cursor_idx);
                        } else if ctx.input_mut(|i| {
                            i.consume_key(Modifiers::NONE, Key::Tab)
                                || i.consume_key(Modifiers::NONE, Key::Enter)
                        }) {
                            accept_ac = Some((eid, self.ac.selected));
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

                    let hl_font = editor_font.clone();
                    let editor_fg = self.custom_editor_fg;
                    let mut layouter = |ui: &egui::Ui, text: &str, _wrap: f32| {
                        let s = search.as_ref().map(|(q, c, cur)| Search {
                            q: q.as_str(),
                            case: *c,
                            cur: *cur,
                        });
                        ui.fonts(|f| {
                            f.layout_job(highlight(text, s.as_ref(), &hl_font, is_dark, editor_fg))
                        })
                    };

                    let mut editor_out = None;
                    ui.push_id(tab.id, |ui| {
                        let mut sa = egui::ScrollArea::both().auto_shrink([false, false]);
                        if let Some(y) = scroll_to.take() {
                            sa = sa.vertical_scroll_offset(y);
                        }
                        sa.show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(numbers)
                                            .font(editor_font.clone())
                                            .color(if is_dark {
                                                Color32::from_gray(110)
                                            } else {
                                                Color32::from_gray(145)
                                            }),
                                    )
                                    .selectable(false),
                                );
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
                                        Some(handle_auto_pairs_and_indent(tab, c_idx, ctx, eid));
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
                        if out.response.has_focus() {
                            self.console_focused = false;
                            if accept_ac.is_none() {
                                if let Some(c_idx) = live_cursor {
                                    if self.ac.dismissed_at != Some(c_idx) {
                                        if let Some((start, prefix)) =
                                            extract_token_prefix(&tab.text, c_idx)
                                        {
                                            let items = build_completions(&tab.text, &prefix);
                                            if !items.is_empty() {
                                                let (line_i, col_i) =
                                                    cursor_line_col(&tab.text, c_idx);
                                                let pos = out.galley_pos
                                                    + vec2(
                                                        col_i as f32 * char_w,
                                                        (line_i as f32 + 1.0) * row_h + 4.0,
                                                    );
                                                self.ac.open = true;
                                                self.ac.prefix = prefix;
                                                self.ac.prefix_start = start;
                                                self.ac.cursor_idx = c_idx;
                                                self.ac.selected = self
                                                    .ac
                                                    .selected
                                                    .min(items.len().saturating_sub(1));
                                                self.ac.items = items;
                                                self.ac.popup_pos = pos;
                                            } else {
                                                self.ac.open = false;
                                            }
                                        } else {
                                            self.ac.open = false;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Sleek IntelliSense autocomplete popup (VS Code / JetBrains inspired)
                    if self.ac.open && !self.ac.items.is_empty() && accept_ac.is_none() {
                        let screen = ctx.screen_rect();
                        let popup_w = 310.0;
                        let popup_h = (self.ac.items.len() as f32 * 26.0 + 34.0).min(260.0);
                        let mut pos = self.ac.popup_pos;
                        if pos.x + popup_w > screen.right() - 12.0 {
                            pos.x = (screen.right() - popup_w - 12.0).max(screen.left() + 12.0);
                        }
                        if pos.y + popup_h > screen.bottom() - 32.0 {
                            pos.y = (pos.y - popup_h - row_h - 8.0).max(screen.top() + 12.0);
                        }

                        let (
                            pop_bg,
                            pop_border,
                            sel_bg,
                            hover_bg,
                            lbl_col,
                            match_col,
                            detail_col,
                            sel_detail_col,
                            foot_bg,
                            foot_col,
                        ) = if is_dark {
                            (
                                Color32::from_rgb(30, 34, 42),
                                Color32::from_rgb(56, 63, 77),
                                Color32::from_rgb(38, 79, 120),
                                Color32::from_rgb(40, 45, 56),
                                Color32::from_rgb(230, 237, 243),
                                Color32::from_rgb(97, 200, 255),
                                Color32::from_rgb(139, 148, 158),
                                Color32::from_rgb(206, 228, 250),
                                Color32::from_rgb(24, 27, 34),
                                Color32::from_rgb(125, 134, 146),
                            )
                        } else {
                            (
                                Color32::from_rgb(255, 255, 255),
                                Color32::from_rgb(208, 215, 226),
                                Color32::from_rgb(218, 236, 255),
                                Color32::from_rgb(242, 246, 252),
                                Color32::from_rgb(26, 30, 36),
                                Color32::from_rgb(0, 102, 204),
                                Color32::from_rgb(108, 117, 128),
                                Color32::from_rgb(35, 70, 115),
                                Color32::from_rgb(245, 247, 250),
                                Color32::from_rgb(110, 118, 129),
                            )
                        };

                        let ac_font = self.editor_font_style.font_id(13.5);
                        let pref_low = self.ac.prefix.to_lowercase();

                        egui::Area::new(egui::Id::new("autocomplete_popup"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(pos)
                            .show(ctx, |ui| {
                                let outer = egui::Frame::popup(ui.style())
                                    .fill(pop_bg)
                                    .stroke(Stroke::new(1.0_f32, pop_border))
                                    .rounding(6.0)
                                    .inner_margin(Margin::same(4.0))
                                    .show(ui, |ui| {
                                        ui.set_width(popup_w);
                                        ui.spacing_mut().item_spacing = vec2(6.0, 2.0);

                                        for (i, item) in self.ac.items.iter().enumerate() {
                                            let selected = i == self.ac.selected;
                                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                                vec2(popup_w, 24.0),
                                                Sense::click(),
                                            );
                                            let hovered = row_resp.hovered();
                                            let p = ui.painter();

                                            if selected {
                                                p.rect_filled(row_rect, 4.0, sel_bg);
                                                let accent = egui::Rect::from_min_size(
                                                    row_rect.min + vec2(1.0, 3.0),
                                                    vec2(2.5, row_rect.height() - 6.0),
                                                );
                                                p.rect_filled(
                                                    accent,
                                                    1.5,
                                                    Color32::from_rgb(80, 175, 255),
                                                );
                                            } else if hovered {
                                                p.rect_filled(row_rect, 4.0, hover_bg);
                                            }

                                            // Clean rounded kind icon badge
                                            let (badge_txt, badge_col) = item.kind.badge();
                                            let badge_rect = egui::Rect::from_center_size(
                                                Pos2::new(
                                                    row_rect.left() + 16.0,
                                                    row_rect.center().y,
                                                ),
                                                vec2(17.0, 17.0),
                                            );
                                            p.rect_filled(
                                                badge_rect,
                                                4.0,
                                                Color32::from_rgba_unmultiplied(
                                                    badge_col.r(),
                                                    badge_col.g(),
                                                    badge_col.b(),
                                                    if is_dark { 42 } else { 36 },
                                                ),
                                            );
                                            p.text(
                                                badge_rect.center(),
                                                Align2::CENTER_CENTER,
                                                badge_txt,
                                                FontId::monospace(11.5),
                                                badge_col,
                                            );

                                            // Label with matched prefix highlighted
                                            let mut lbl_job = LayoutJob::default();
                                            let lbl_low = item.label.to_lowercase();
                                            if !pref_low.is_empty() && lbl_low.starts_with(&pref_low)
                                            {
                                                let split_at = item
                                                    .label
                                                    .char_indices()
                                                    .nth(self.ac.prefix.chars().count())
                                                    .map(|(b, _)| b)
                                                    .unwrap_or(item.label.len());
                                                lbl_job.append(
                                                    &item.label[..split_at],
                                                    0.0,
                                                    TextFormat {
                                                        font_id: ac_font.clone(),
                                                        color: match_col,
                                                        ..Default::default()
                                                    },
                                                );
                                                lbl_job.append(
                                                    &item.label[split_at..],
                                                    0.0,
                                                    TextFormat {
                                                        font_id: ac_font.clone(),
                                                        color: lbl_col,
                                                        ..Default::default()
                                                    },
                                                );
                                            } else {
                                                lbl_job.append(
                                                    &item.label,
                                                    0.0,
                                                    TextFormat {
                                                        font_id: ac_font.clone(),
                                                        color: lbl_col,
                                                        ..Default::default()
                                                    },
                                                );
                                            }
                                            let galley = ui.fonts(|f| f.layout_job(lbl_job));
                                            p.galley(
                                                Pos2::new(
                                                    row_rect.left() + 31.0,
                                                    row_rect.center().y - galley.size().y * 0.5,
                                                ),
                                                galley,
                                                lbl_col,
                                            );

                                            // Right-aligned signature + header hint
                                            let right_txt = if let Some(hdr) = item.header {
                                                if !has_header(&tab.text, hdr) {
                                                    format!("{}  +{hdr}", item.detail)
                                                } else {
                                                    item.detail.to_string()
                                                }
                                            } else {
                                                item.detail.to_string()
                                            };
                                            p.text(
                                                Pos2::new(
                                                    row_rect.right() - 8.0,
                                                    row_rect.center().y,
                                                ),
                                                Align2::RIGHT_CENTER,
                                                right_txt,
                                                FontId::proportional(11.5),
                                                if selected { sel_detail_col } else { detail_col },
                                            );

                                            if row_resp.clicked() {
                                                accept_ac = Some((eid, i));
                                            }
                                        }

                                        // Subtle recessed footer (pure ASCII — no missing arrow glyphs)
                                        ui.add_space(2.0);
                                        egui::Frame::none()
                                            .fill(foot_bg)
                                            .rounding(4.0)
                                            .inner_margin(Margin::symmetric(8.0, 3.0))
                                            .show(ui, |ui| {
                                                ui.set_width(popup_w - 16.0);
                                                ui.label(
                                                    RichText::new(
                                                        "Up/Down Move   |   Tab / Enter Insert   |   Esc Close",
                                                    )
                                                    .size(11.0)
                                                    .color(foot_col),
                                                );
                                            });
                                    });
                                let _ = outer;
                            });
                    }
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

        // ── SETTINGS WINDOW (Redesigned Tabbed Design: Appearance, Editor & Console, AI Assistant) ──
        if self.settings_open && !compiler_missing {
            let mut open = self.settings_open;
            let mut close_clicked = false;
            let mut changed = false;
            let win_w = (screen_w - 48.0).clamp(430.0, 580.0);
            let (card_bg, card_border, muted_col) = if is_dark {
                (
                    Color32::from_rgb(28, 32, 42),
                    Color32::from_rgb(48, 55, 70),
                    Color32::from_rgb(148, 158, 174),
                )
            } else {
                (
                    Color32::from_rgb(248, 250, 253),
                    Color32::from_rgb(214, 220, 232),
                    Color32::from_rgb(100, 110, 126),
                )
            };
            let accent_blue = accent_col;

            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("settings_modal_backdrop"))
                .order(egui::Order::Middle)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let _ = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter().rect_filled(
                        screen,
                        0.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, if is_dark { 135 } else { 85 }),
                    );
                });

            egui::Window::new(RichText::new("Settings").size(15.5).strong())
                .open(&mut open)
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(win_w);

                    // Top Navigation Tabs
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let tabs = [
                            (SettingsTab::Appearance, "Appearance"),
                            (SettingsTab::Editor, "Editor & Console"),
                            (SettingsTab::Ai, "AI Assistant"),
                        ];
                        for (tab_id, label) in tabs {
                            let active = self.settings_tab == tab_id;
                            let btn = egui::Button::new(
                                RichText::new(label)
                                    .strong()
                                    .color(if active {
                                        Color32::WHITE
                                    } else if is_dark {
                                        Color32::from_rgb(200, 208, 222)
                                    } else {
                                        Color32::from_rgb(45, 52, 66)
                                    }),
                            )
                            .fill(if active {
                                accent_blue
                            } else if is_dark {
                                Color32::from_rgb(32, 37, 48)
                            } else {
                                Color32::from_rgb(236, 240, 247)
                            })
                            .rounding(6.0);
                            if ui.add(btn).clicked() {
                                self.settings_tab = tab_id;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    egui::ScrollArea::vertical()
                        .max_height((screen_rect.height() * 0.58).clamp(260.0, 410.0))
                        .id_salt("settings_scroll_area")
                        .show(ui, |ui| match self.settings_tab {
                            SettingsTab::Appearance => {
                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(RichText::new("Theme Mode").size(14.5).strong());
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .selectable_value(
                                                    &mut self.theme,
                                                    ThemeMode::Dark,
                                                    "Dark Mode",
                                                )
                                                .changed()
                                            {
                                                apply_theme_and_ui_fonts(
                                                    ctx,
                                                    self.theme,
                                                    self.custom_bg,
                                                    self.custom_btn,
                                                );
                                                changed = true;
                                            }
                                            if ui
                                                .selectable_value(
                                                    &mut self.theme,
                                                    ThemeMode::Light,
                                                    "Light Mode",
                                                )
                                                .changed()
                                            {
                                                apply_theme_and_ui_fonts(
                                                    ctx,
                                                    self.theme,
                                                    self.custom_bg,
                                                    self.custom_btn,
                                                );
                                                changed = true;
                                            }
                                        });
                                    });

                                ui.add_space(10.0);

                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Workspace Background Color")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Custom Color:");
                                            let mut rgb = self.custom_bg.unwrap_or_else(|| {
                                                if matches!(self.theme, ThemeMode::Dark) {
                                                    [20, 23, 31]
                                                } else {
                                                    [245, 247, 251]
                                                }
                                            });
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                self.custom_bg = Some(rgb);
                                                apply_theme_and_ui_fonts(
                                                    ctx,
                                                    self.theme,
                                                    self.custom_bg,
                                                    self.custom_btn,
                                                );
                                                changed = true;
                                            }
                                            if self.custom_bg.is_some()
                                                && ui.small_button("Reset to Theme Default").clicked()
                                            {
                                                self.custom_bg = None;
                                                apply_theme_and_ui_fonts(
                                                    ctx,
                                                    self.theme,
                                                    self.custom_bg,
                                                    self.custom_btn,
                                                );
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.label(RichText::new("Presets:").small().color(muted_col));
                                        ui.horizontal_wrapped(|ui| {
                                            let presets: &[(&str, Option<[u8; 3]>)] = &[
                                                ("Default", None),
                                                ("Obsidian", Some([16, 18, 24])),
                                                ("Midnight", Some([15, 23, 42])),
                                                ("Nord Slate", Some([26, 31, 43])),
                                                ("Charcoal", Some([30, 32, 36])),
                                                ("Forest", Some([16, 28, 24])),
                                                ("Warm Paper", Some([246, 241, 231])),
                                                ("Ice", Some([238, 244, 252])),
                                            ];
                                            for (name, col) in presets {
                                                let selected = self.custom_bg == *col;
                                                if ui
                                                    .selectable_label(
                                                        selected,
                                                        RichText::new(*name).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.custom_bg = *col;
                                                    apply_theme_and_ui_fonts(
                                                        ctx,
                                                        self.theme,
                                                        self.custom_bg,
                                                        self.custom_btn,
                                                    );
                                                    changed = true;
                                                }
                                            }
                                        });
                                    });

                                ui.add_space(10.0);

                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Buttons & Accent Color")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Custom Color:");
                                            let mut rgb = self.custom_btn.unwrap_or([37, 99, 235]);
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                self.custom_btn = Some(rgb);
                                                apply_theme_and_ui_fonts(
                                                    ctx,
                                                    self.theme,
                                                    self.custom_bg,
                                                    self.custom_btn,
                                                );
                                                changed = true;
                                            }
                                            if self.custom_btn.is_some()
                                                && ui.small_button("Reset to Default").clicked()
                                            {
                                                self.custom_btn = None;
                                                apply_theme_and_ui_fonts(
                                                    ctx,
                                                    self.theme,
                                                    self.custom_bg,
                                                    self.custom_btn,
                                                );
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.label(RichText::new("Presets:").small().color(muted_col));
                                        ui.horizontal_wrapped(|ui| {
                                            let presets: &[(&str, Option<[u8; 3]>)] = &[
                                                ("Default", None),
                                                ("Royal Blue", Some([37, 99, 235])),
                                                ("Emerald", Some([16, 155, 96])),
                                                ("Crimson", Some([210, 48, 66])),
                                                ("Amber", Some([217, 119, 6])),
                                                ("Violet", Some([124, 58, 237])),
                                                ("Teal", Some([13, 148, 136])),
                                                ("Rose", Some([225, 29, 72])),
                                            ];
                                            for (name, col) in presets {
                                                let selected = self.custom_btn == *col;
                                                if ui
                                                    .selectable_label(
                                                        selected,
                                                        RichText::new(*name).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.custom_btn = *col;
                                                    apply_theme_and_ui_fonts(
                                                        ctx,
                                                        self.theme,
                                                        self.custom_bg,
                                                        self.custom_btn,
                                                    );
                                                    changed = true;
                                                }
                                            }
                                        });
                                    });

                                ui.add_space(10.0);

                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Output Screen Background")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Custom Color:");
                                            let mut rgb = self.custom_out_bg.unwrap_or_else(|| {
                                                if matches!(self.theme, ThemeMode::Dark) {
                                                    [18, 18, 20]
                                                } else {
                                                    [247, 248, 250]
                                                }
                                            });
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                self.custom_out_bg = Some(rgb);
                                                changed = true;
                                            }
                                            if self.custom_out_bg.is_some()
                                                && ui.small_button("Reset to Default").clicked()
                                            {
                                                self.custom_out_bg = None;
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.label(RichText::new("Presets:").small().color(muted_col));
                                        ui.horizontal_wrapped(|ui| {
                                            let presets: &[(&str, Option<[u8; 3]>)] = &[
                                                ("Default", None),
                                                ("Pitch Black", Some([10, 10, 12])),
                                                ("Deep Slate", Some([18, 24, 36])),
                                                ("Terminal Green", Some([10, 22, 16])),
                                                ("Midnight Navy", Some([12, 18, 34])),
                                                ("Warm Paper", Some([248, 244, 236])),
                                                ("Light Gray", Some([240, 242, 246])),
                                            ];
                                            for (name, col) in presets {
                                                let selected = self.custom_out_bg == *col;
                                                if ui
                                                    .selectable_label(
                                                        selected,
                                                        RichText::new(*name).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.custom_out_bg = *col;
                                                    changed = true;
                                                }
                                            }
                                        });
                                    });

                                ui.add_space(10.0);

                                // ── Console Input Text Color (separate from Output border) ──
                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Running Input Text Color (Console)")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Input Color:");
                                            let mut rgb = self.custom_input_fg.unwrap_or_else(|| {
                                                if is_dark { [150, 235, 150] } else { [20, 135, 55] }
                                            });
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                self.custom_input_fg = Some(rgb);
                                                changed = true;
                                            }
                                            if self.custom_input_fg.is_some()
                                                && ui.small_button("Reset to Default").clicked()
                                            {
                                                self.custom_input_fg = None;
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal_wrapped(|ui| {
                                            let in_presets: &[(&str, Option<[u8; 3]>)] = &[
                                                ("Default", None),
                                                ("Mint Green", Some([130, 240, 165])),
                                                ("Cyan", Some([105, 225, 255])),
                                                ("Gold", Some([255, 210, 95])),
                                                ("Violet", Some([195, 155, 255])),
                                                ("Coral", Some([255, 145, 135])),
                                            ];
                                            for (name, col) in in_presets {
                                                if ui
                                                    .selectable_label(
                                                        self.custom_input_fg == *col,
                                                        RichText::new(*name).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.custom_input_fg = *col;
                                                    changed = true;
                                                }
                                            }
                                        });
                                    });

                                ui.add_space(10.0);

                                // ── Border Style & Animation (Output Screen & AI Chatbox) ──
                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Border Style & Animation (Output & Chatbox)")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Effect:");
                                            for (m, lbl) in [
                                                (BorderEffectMode::Standard, "Standard"),
                                                (BorderEffectMode::Blinking, "Blinking"),
                                                (BorderEffectMode::Circling, "Circling"),
                                            ] {
                                                if ui
                                                    .selectable_value(&mut self.border_cfg.mode, m, lbl)
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(5.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label("Active:");
                                            for (tr, lbl) in [
                                                (BorderTrigger::AlwaysOn, "Always On"),
                                                (BorderTrigger::Running, "Running"),
                                            ] {
                                                if ui
                                                    .selectable_value(&mut self.border_cfg.trigger, tr, lbl)
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                            if self.border_cfg.trigger == BorderTrigger::Running {
                                                ui.label(
                                                    RichText::new("(when code is running / AI is answering)")
                                                        .small()
                                                        .color(muted_col),
                                                );
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label("Color 1:");
                                            if ui
                                                .color_edit_button_srgb(&mut self.border_cfg.color1)
                                                .changed()
                                            {
                                                changed = true;
                                            }

                                            let mut use_c2 = self.border_cfg.color2.is_some();
                                            if ui.checkbox(&mut use_c2, "Color 2").changed() {
                                                self.border_cfg.color2 =
                                                    if use_c2 { Some([168, 85, 247]) } else { None };
                                                changed = true;
                                            }
                                            if let Some(ref mut c2) = self.border_cfg.color2 {
                                                if ui.color_edit_button_srgb(c2).changed() {
                                                    changed = true;
                                                }
                                            }

                                            let mut use_c3 = self.border_cfg.color3.is_some();
                                            if ui.checkbox(&mut use_c3, "Color 3").changed() {
                                                self.border_cfg.color3 =
                                                    if use_c3 { Some([34, 211, 238]) } else { None };
                                                changed = true;
                                            }
                                            if let Some(ref mut c3) = self.border_cfg.color3 {
                                                if ui.color_edit_button_srgb(c3).changed() {
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(5.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut self.border_cfg.apply_output,
                                                    "Output Screen",
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.border_cfg.apply_chatbox,
                                                    "AI Chatbox",
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(6.0);
                                        let prev = egui::Frame::none()
                                            .fill(if is_dark {
                                                Color32::from_rgb(16, 19, 25)
                                            } else {
                                                Color32::WHITE
                                            })
                                            .rounding(6.0)
                                            .inner_margin(Margin::symmetric(10.0, 6.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new("Live Border Preview")
                                                        .small()
                                                        .color(muted_col),
                                                );
                                            });
                                        paint_animated_border(
                                            ui,
                                            prev.response.rect,
                                            6.0,
                                            &self.border_cfg,
                                        );
                                    });

                                ui.add_space(10.0);

                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(RichText::new("Workspace Behavior").size(14.5).strong());
                                        ui.add_space(4.0);
                                        if ui
                                            .checkbox(
                                                &mut self.autosave,
                                                "Autosave open files shortly after typing",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    });
                            }

                            SettingsTab::Editor => {
                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Code Editor Typography")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Font Size: ");
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut self.editor_font_size,
                                                        11.0..=28.0,
                                                    )
                                                    .step_by(1.0)
                                                    .suffix(" px"),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Font Style:");
                                            egui::ComboBox::from_id_salt("editor_font_style")
                                                .selected_text(self.editor_font_style.label())
                                                .width(200.0)
                                                .show_ui(ui, |ui| {
                                                    for fs in FontStyle::ALL {
                                                        if ui
                                                            .selectable_value(
                                                                &mut self.editor_font_style,
                                                                fs,
                                                                fs.label(),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Text Font Color:");
                                            let mut rgb = self.custom_editor_fg.unwrap_or_else(|| {
                                                if is_dark { [220, 224, 232] } else { [32, 34, 38] }
                                            });
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                self.custom_editor_fg = Some(rgb);
                                                changed = true;
                                            }
                                            if self.custom_editor_fg.is_some()
                                                && ui.small_button("Reset").clicked()
                                            {
                                                self.custom_editor_fg = None;
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            let fg_presets: &[(&str, Option<[u8; 3]>)] = &[
                                                ("Default", None),
                                                ("Soft White", Some([232, 236, 244])),
                                                ("Matrix Green", Some([110, 235, 145])),
                                                ("Amber", Some([250, 200, 105])),
                                                ("Ice Blue", Some([145, 210, 255])),
                                                ("Charcoal", Some([32, 36, 44])),
                                            ];
                                            for (name, col) in fg_presets {
                                                if ui
                                                    .selectable_label(
                                                        self.custom_editor_fg == *col,
                                                        RichText::new(*name).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.custom_editor_fg = *col;
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(6.0);
                                        let ed_prev_col = self
                                            .custom_editor_fg
                                            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                            .unwrap_or_else(|| {
                                                if is_dark {
                                                    Color32::from_rgb(220, 224, 232)
                                                } else {
                                                    Color32::from_rgb(32, 34, 38)
                                                }
                                            });
                                        egui::Frame::none()
                                            .fill(if is_dark {
                                                Color32::from_rgb(16, 19, 25)
                                            } else {
                                                Color32::WHITE
                                            })
                                            .stroke(Stroke::new(1.0_f32, card_border))
                                            .rounding(6.0)
                                            .inner_margin(Margin::symmetric(10.0, 6.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(
                                                        r#"int main(void) { printf("Hello, C!\n"); return 0; }"#,
                                                    )
                                                    .font(
                                                        self.editor_font_style
                                                            .font_id(self.editor_font_size),
                                                    )
                                                    .color(ed_prev_col),
                                                );
                                            });
                                    });

                                ui.add_space(10.0);

                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Output Console Typography")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Font Size: ");
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut self.output_font_size,
                                                        11.0..=28.0,
                                                    )
                                                    .step_by(1.0)
                                                    .suffix(" px"),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Font Style:");
                                            egui::ComboBox::from_id_salt("output_font_style")
                                                .selected_text(self.output_font_style.label())
                                                .width(200.0)
                                                .show_ui(ui, |ui| {
                                                    for fs in FontStyle::ALL {
                                                        if ui
                                                            .selectable_value(
                                                                &mut self.output_font_style,
                                                                fs,
                                                                fs.label(),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Text Font Color:");
                                            let mut rgb = self.custom_output_fg.unwrap_or_else(|| {
                                                if is_dark { [225, 225, 225] } else { [30, 32, 36] }
                                            });
                                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                                self.custom_output_fg = Some(rgb);
                                                changed = true;
                                            }
                                            if self.custom_output_fg.is_some()
                                                && ui.small_button("Reset").clicked()
                                            {
                                                self.custom_output_fg = None;
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            let fg_presets: &[(&str, Option<[u8; 3]>)] = &[
                                                ("Default", None),
                                                ("Soft White", Some([232, 236, 244])),
                                                ("Terminal Green", Some([120, 235, 155])),
                                                ("Amber", Some([250, 200, 105])),
                                                ("Sky Blue", Some([135, 205, 255])),
                                                ("Charcoal", Some([30, 32, 36])),
                                            ];
                                            for (name, col) in fg_presets {
                                                if ui
                                                    .selectable_label(
                                                        self.custom_output_fg == *col,
                                                        RichText::new(*name).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    self.custom_output_fg = *col;
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(6.0);
                                        let out_prev_bg = self
                                            .custom_out_bg
                                            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                            .unwrap_or_else(|| {
                                                if is_dark {
                                                    Color32::from_rgb(16, 19, 25)
                                                } else {
                                                    Color32::WHITE
                                                }
                                            });
                                        let out_prev_col = self
                                            .custom_output_fg
                                            .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                            .unwrap_or_else(|| {
                                                if is_dark {
                                                    Color32::from_rgb(225, 225, 225)
                                                } else {
                                                    Color32::from_rgb(30, 32, 36)
                                                }
                                            });
                                        egui::Frame::none()
                                            .fill(out_prev_bg)
                                            .stroke(Stroke::new(1.0_f32, card_border))
                                            .rounding(6.0)
                                            .inner_margin(Margin::symmetric(10.0, 6.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(
                                                        "Running main.c ...  Program exited with code 0",
                                                    )
                                                    .font(
                                                        self.output_font_style
                                                            .font_id(self.output_font_size),
                                                    )
                                                    .color(out_prev_col),
                                                );
                                            });
                                    });

                                ui.add_space(10.0);

                                // Card 5: Fast First-Run Execution (Windows Defender Exclusion)
                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(8.0)
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Fast First-Run Execution (Windows)")
                                                .size(14.5)
                                                .strong(),
                                        );
                                        ui.label(
                                            RichText::new("Windows Defender scans every newly compiled .exe on its first run (often 3-8s). Excluding the IDE build folder drops first-run execution to ~0.02s.")
                                                .small()
                                                .color(muted_col),
                                        );
                                        ui.add_space(6.0);
                                        let build_dir_str = c_build_dir().to_string_lossy().to_string();
                                        ui.label(
                                            RichText::new(format!("Build folder: {build_dir_str}"))
                                                .small()
                                                .monospace()
                                                .color(muted_col),
                                        );
                                        ui.label(
                                            RichText::new("Cache automatically keeps only the last 10 compiled files.")
                                                .small()
                                                .color(muted_col),
                                        );
                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Exclude Build Folder in Windows Defender")
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(accent_blue)
                                                    .rounding(6.0)
                                                    .min_size(egui::vec2(0.0, 28.0)),
                                                )
                                                .clicked()
                                            {
                                                let c_dir = self
                                                    .compilers
                                                    .c
                                                    .as_ref()
                                                    .and_then(|t| t.dir.clone());
                                                add_defender_build_exclusion(c_dir);
                                                self.status = "Approve the Windows admin prompt to exclude the build folder in Windows Defender.".into();
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Clear Build Cache").small(),
                                                    )
                                                    .rounding(6.0)
                                                    .min_size(egui::vec2(0.0, 28.0)),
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
                                    });
                            }

                            SettingsTab::Ai => {
                                let ai_out =
                                    ai_assistant::draw_ai_settings_ui(ui, &mut self.ai, is_dark);
                                if ai_out.changed {
                                    changed = true;
                                }
                                if ai_out.fetch_models {
                                    do_ai_fetch_models = true;
                                }
                                if ai_out.test_connection {
                                    do_ai_test_conn = true;
                                }
                            }
                        });

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("Done").rounding(5.0).min_size(vec2(72.0, 28.0)))
                            .clicked()
                        {
                            close_clicked = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Open AI Chat").color(Color32::WHITE),
                                )
                                .fill(accent_blue)
                                .rounding(5.0),
                            )
                            .clicked()
                        {
                            self.ai.panel_open = true;
                            close_clicked = true;
                        }
                        if ui.button("Reset Theme & Fonts").clicked() {
                            self.theme = ThemeMode::Dark;
                            self.custom_bg = None;
                            self.custom_btn = None;
                            self.custom_out_bg = None;
                            self.custom_editor_fg = None;
                            self.custom_output_fg = None;
                            self.custom_input_fg = None;
                            self.border_cfg = BorderConfig::default();
                            self.editor_font_size = 15.0;
                            self.editor_font_style = FontStyle::Consolas;
                            self.output_font_size = 15.0;
                            self.output_font_style = FontStyle::Consolas;
                            apply_theme_and_ui_fonts(ctx, self.theme, self.custom_bg, self.custom_btn);
                            changed = true;
                        }
                    });
                });
            self.settings_open = open && !close_clicked;
            if changed {
                self.save_config();
            }
        }

        // ── GITHUB POPUP WINDOW (Strictly requires Git; Browser Sign-In + Git Clone + Publish) ──
        if self.github_open && self.git_installed && !compiler_missing {
            let mut open = self.github_open;
            let mut close_clicked = false;
            let gh_w = (screen_w - 48.0).clamp(380.0, 520.0);
            let (card_bg, card_border, muted_col) = if is_dark {
                (
                    Color32::from_rgb(28, 32, 42),
                    Color32::from_rgb(48, 55, 70),
                    Color32::from_rgb(148, 158, 174),
                )
            } else {
                (
                    Color32::from_rgb(248, 250, 253),
                    Color32::from_rgb(214, 220, 232),
                    Color32::from_rgb(100, 110, 126),
                )
            };
            let accent_blue = accent_col;

            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("github_modal_backdrop"))
                .order(egui::Order::Middle)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let _ = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter().rect_filled(
                        screen,
                        0.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, if is_dark { 135 } else { 85 }),
                    );
                });

            egui::Window::new(RichText::new("GitHub").size(15.5).strong())
                .open(&mut open)
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .auto_sized()
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(gh_w);
                    egui::ScrollArea::vertical()
                        .max_height((screen_rect.height() - 160.0).max(280.0))
                        .id_salt_compat("github_popup_scroll")
                        .show(ui, |ui| {
                            // ── Card 1: Connection & Account ──
                            egui::Frame::none()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0_f32, card_border))
                                .rounding(8.0)
                                .inner_margin(Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        if self.gh_connected {
                                            let acct = if self.gh_username.is_empty() {
                                                "Connected to GitHub".to_string()
                                            } else {
                                                format!("Connected as @{}", self.gh_username)
                                            };
                                            ui.label(
                                                RichText::new(acct).strong().color(if is_dark {
                                                    Color32::from_rgb(130, 232, 160)
                                                } else {
                                                    Color32::from_rgb(20, 130, 55)
                                                }),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.small_button("Disconnect").clicked() {
                                                        do_gh_disconnect = true;
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            !self.authorizing && self.is_online,
                                                            egui::Button::new(if self.authorizing {
                                                                "Loading..."
                                                            } else {
                                                                "Refresh"
                                                            })
                                                            .small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        do_refresh_repos = true;
                                                    }
                                                },
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Not connected to GitHub")
                                                    .strong()
                                                    .color(muted_col),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add_enabled(
                                                            !self.authorizing && self.is_online,
                                                            egui::Button::new(
                                                                RichText::new(if self.authorizing {
                                                                    "Signing in..."
                                                                } else {
                                                                    "Connect with GitHub"
                                                                })
                                                                .small()
                                                                .strong()
                                                                .color(Color32::WHITE),
                                                            )
                                                            .fill(Color32::from_rgb(35, 134, 54))
                                                            .rounding(5.0),
                                                        )
                                                        .clicked()
                                                    {
                                                        do_auth = true;
                                                    }
                                                },
                                            );
                                        }
                                    });

                                    if !self.gh_connected {
                                        ui.add_space(5.0);
                                        ui.label(
                                            RichText::new(
                                                "Enter your username & Gmail/email and sign in through your browser with Git.",
                                            )
                                            .small()
                                            .color(muted_col),
                                        );
                                    }

                                    // Searchable remote repositories list when connected
                                    if self.gh_connected {
                                        ui.add_space(6.0);
                                        if self.remote_repos.is_empty() {
                                            ui.label(
                                                RichText::new(if self.authorizing {
                                                    "Loading your repositories..."
                                                } else if !self.is_online {
                                                    "Offline — connect to the internet to load repositories."
                                                } else {
                                                    "No repositories found — click Refresh."
                                                })
                                                .small()
                                                .color(muted_col),
                                            );
                                        } else {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.repo_filter)
                                                    .hint_text("Search your repositories...")
                                                    .desired_width(f32::INFINITY),
                                            );
                                            ui.add_space(3.0);
                                            let q = self.repo_filter.trim().to_lowercase();
                                            egui::ScrollArea::vertical()
                                                .max_height(130.0)
                                                .id_salt_compat("gh_popup_remote_repos")
                                                .show(ui, |ui| {
                                                    for (name, url) in &self.remote_repos {
                                                        if !q.is_empty()
                                                            && !name.to_lowercase().contains(&q)
                                                        {
                                                            continue;
                                                        }
                                                        if ui
                                                            .add_enabled(
                                                                !self.cloning && self.is_online,
                                                                egui::Button::new(format!(
                                                                    "Clone {name}"
                                                                ))
                                                                .small(),
                                                            )
                                                            .clicked()
                                                        {
                                                            clone_remote_url = Some(url.clone());
                                                        }
                                                    }
                                                });
                                        }
                                    }
                                });

                            ui.add_space(8.0);

                            // ── Card 2: Local Repositories & Direct URL Clone ──
                            egui::Frame::none()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0_f32, card_border))
                                .rounding(8.0)
                                .inner_margin(Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if !self.detected_repos.is_empty() {
                                        ui.label(
                                            RichText::new("Cloned Repositories (auto-detected)")
                                                .small()
                                                .strong()
                                                .color(if is_dark {
                                                    Color32::from_rgb(130, 210, 150)
                                                } else {
                                                    Color32::from_rgb(20, 130, 55)
                                                }),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for repo in &self.detected_repos {
                                                let is_cur = self.root.as_ref() == Some(repo);
                                                let lbl = format!("{}", file_name(repo));
                                                if ui.selectable_label(is_cur, lbl).clicked()
                                                    && !is_cur
                                                {
                                                    select_detected_repo = Some(repo.clone());
                                                }
                                            }
                                        });
                                        ui.add_space(6.0);
                                    }

                                    ui.label(RichText::new("Clone Repository by URL").small().strong());
                                    ui.horizontal(|ui| {
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut self.gh_url_input)
                                                .hint_text("https://github.com/username/repo")
                                                .desired_width(
                                                    (ui.available_width() - 78.0).max(160.0),
                                                ),
                                        );
                                        let can_clone = !self.cloning
                                            && self.is_online
                                            && !self.gh_url_input.trim().is_empty();
                                        let enter_clone = can_clone
                                            && r.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter));
                                        if enter_clone
                                            || ui
                                                .add_enabled(
                                                    can_clone,
                                                    egui::Button::new(if self.cloning {
                                                        "Cloning..."
                                                    } else {
                                                        "Clone"
                                                    })
                                                    .small(),
                                                )
                                                .clicked()
                                        {
                                            clone_remote_url =
                                                Some(self.gh_url_input.trim().to_string());
                                        }
                                    });

                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Clone to:").small().strong());
                                        ui.label(
                                            RichText::new(self.clone_dest.display().to_string())
                                                .small()
                                                .color(muted_col),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button("Browse").clicked() {
                                                    browse_dest = true;
                                                }
                                            },
                                        );
                                    });
                                });

                            ui.add_space(8.0);

                            // ── Card 3: Publish Changes ──
                            egui::Frame::none()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0_f32, card_border))
                                .rounding(8.0)
                                .inner_margin(Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Upload file type:").strong());
                                        for mode in [
                                            PublishMode::OnlyC,
                                            PublishMode::OnlyExe,
                                            PublishMode::CAndExe,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.publish_mode,
                                                    mode,
                                                    mode.label(),
                                                )
                                                .changed()
                                            {
                                                self.save_config();
                                            }
                                        }
                                    });

                                    ui.add_space(5.0);
                                    ui.label(RichText::new("Commit message").small().strong());
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.commit_msg)
                                            .hint_text("Update C files")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        let btn_txt = if self.publishing {
                                            "Publishing...".to_string()
                                        } else {
                                            format!("Publish ({})", self.publish_mode.label())
                                        };
                                        if self.is_online {
                                            ui.add_enabled_ui(!self.publishing, |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(&btn_txt)
                                                                .color(Color32::WHITE),
                                                        )
                                                        .fill(accent_blue)
                                                        .rounding(5.0),
                                                    )
                                                    .clicked()
                                                {
                                                    do_publish = true;
                                                }
                                            });
                                        } else {
                                            let muted_fill = if is_dark {
                                                Color32::from_rgb(64, 68, 76)
                                            } else {
                                                Color32::from_rgb(205, 209, 216)
                                            };
                                            let muted_txt = if is_dark {
                                                Color32::from_rgb(145, 150, 160)
                                            } else {
                                                Color32::from_rgb(115, 120, 130)
                                            };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(&btn_txt).color(muted_txt),
                                                    )
                                                    .fill(muted_fill)
                                                    .rounding(5.0),
                                                )
                                                .on_hover_text("No internet connection")
                                                .clicked()
                                            {
                                                self.offline_notice = Some(Instant::now());
                                                self.status = "No internet connection".into();
                                                self.last_net_check = None;
                                            }
                                        }
                                        if ui
                                            .checkbox(&mut self.auto_publish, "Auto-publish")
                                            .on_hover_text(
                                                "Publish automatically a few seconds after every save",
                                            )
                                            .changed()
                                        {
                                            self.save_config();
                                        }
                                    });

                                    if !self.is_online {
                                        ui.add_space(4.0);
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
                                    }

                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .checkbox(&mut self.show_git_logs, "Show Git Logs")
                                            .changed()
                                        {
                                            self.save_config();
                                        }
                                        if self.show_git_logs && !self.git_log.is_empty() {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.small_button("Clear Log").clicked() {
                                                        self.git_log.clear();
                                                    }
                                                },
                                            );
                                        }
                                    });
                                    if self.show_git_logs && !self.git_log.is_empty() {
                                        egui::Frame::none()
                                            .fill(if is_dark {
                                                Color32::from_rgb(16, 19, 25)
                                            } else {
                                                Color32::WHITE
                                            })
                                            .stroke(Stroke::new(1.0_f32, card_border))
                                            .rounding(6.0)
                                            .inner_margin(Margin::same(6.0))
                                            .show(ui, |ui| {
                                                egui::ScrollArea::vertical()
                                                    .max_height(110.0)
                                                    .stick_to_bottom(true)
                                                    .id_salt_compat("git_log")
                                                    .show(ui, |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&self.git_log)
                                                                    .monospace()
                                                                    .small(),
                                                            )
                                                            .wrap(),
                                                        );
                                                    });
                                            });
                                    }
                                });
                        });
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new("Done").rounding(5.0).min_size(vec2(72.0, 28.0)))
                                .clicked()
                            {
                                close_clicked = true;
                            }
                        });
                    });
                });
            self.github_open = open && !close_clicked;
        }

        // ── COMPULSORY C COMPILER SETUP (Modern Card Design matching Settings & GitHub) ──
        if compiler_missing {
            let (card_bg, card_border, muted_col, console_bg) = if is_dark {
                (
                    Color32::from_rgb(28, 32, 42),
                    Color32::from_rgb(48, 55, 70),
                    Color32::from_rgb(152, 162, 178),
                    Color32::from_rgb(16, 19, 25),
                )
            } else {
                (
                    Color32::from_rgb(248, 250, 253),
                    Color32::from_rgb(214, 220, 232),
                    Color32::from_rgb(95, 105, 122),
                    Color32::WHITE,
                )
            };

            egui::Area::new(egui::Id::new("compiler_modal_backdrop"))
                .order(egui::Order::Middle)
                .fixed_pos(Pos2::ZERO)
                .show(ctx, |ui| {
                    let rect = ctx.screen_rect();
                    ui.painter().rect_filled(
                        rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 175),
                    );
                });

            let win_w = (screen_w - 48.0).clamp(400.0, 510.0);
            egui::Window::new(RichText::new("C Compiler Setup").size(16.0).strong())
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(win_w);
                    ui.add_space(4.0);

                    if self.installing_compiler {
                        egui::Frame::none()
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0_f32, card_border))
                            .rounding(8.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Installing MinGW-w64 C Compiler...")
                                            .size(15.0)
                                            .strong(),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Downloading MinGW-w64 and adding it to your system PATH. Please wait.",
                                    )
                                    .small()
                                    .color(muted_col),
                                );
                                ui.add_space(8.0);
                                egui::Frame::none()
                                    .fill(console_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(6.0)
                                    .inner_margin(Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical()
                                            .max_height(180.0)
                                            .stick_to_bottom(true)
                                            .id_salt_compat("compiler_install_log")
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&self.compiler_install_log)
                                                            .monospace()
                                                            .size(12.5),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });
                            });
                    } else {
                        egui::Frame::none()
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0_f32, card_border))
                            .rounding(8.0)
                            .inner_margin(Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    draw_c_logo(ui, 26.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("C Compiler Required (MinGW-w64)")
                                                .size(15.5)
                                                .strong(),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "No GCC or C compiler was found on this system.",
                                            )
                                            .small()
                                            .color(muted_col),
                                        );
                                    });
                                });
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(
                                        "Click Agree & Download to automatically download MinGW-w64 GCC and configure your Windows Environment PATH so you can compile and run C programs immediately.",
                                    )
                                    .size(13.5),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Includes: gcc.exe, standard C headers, and automatic PATH setup.")
                                        .small()
                                        .color(muted_col),
                                );
                            });

                        if !self.compiler_install_log.is_empty() {
                            ui.add_space(8.0);
                            egui::Frame::none()
                                .fill(console_bg)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgb(160, 62, 62),
                                ))
                                .rounding(6.0)
                                .inner_margin(Margin::same(8.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    egui::ScrollArea::vertical()
                                        .max_height(120.0)
                                        .stick_to_bottom(true)
                                        .id_salt_compat("compiler_install_err")
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&self.compiler_install_log)
                                                        .monospace()
                                                        .size(12.5)
                                                        .color(Color32::from_rgb(255, 130, 130)),
                                                )
                                                .wrap(),
                                            );
                                        });
                                });
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Agree & Download")
                                            .size(14.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(34, 139, 64))
                                    .rounding(6.0)
                                    .min_size(vec2(168.0, 34.0)),
                                )
                                .clicked()
                            {
                                do_install_compiler = true;
                            }
                        });
                    }
                });
        }

        // ── Git Setup prompt (Modern Card Design + UAC Denial Recovery) ──
        if self.git_prompt && !compiler_missing {
            let mut agree = false;
            let mut agree_portable = false;
            let mut cancel = false;

            if !self.installing_git && ctx.memory(|m| m.focused()).is_none() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                    cancel = true;
                }
            }

            let (card_bg, card_border, muted_col, console_bg) = if is_dark {
                (
                    Color32::from_rgb(28, 32, 42),
                    Color32::from_rgb(48, 55, 70),
                    Color32::from_rgb(152, 162, 178),
                    Color32::from_rgb(16, 19, 25),
                )
            } else {
                (
                    Color32::from_rgb(248, 250, 253),
                    Color32::from_rgb(214, 220, 232),
                    Color32::from_rgb(95, 105, 122),
                    Color32::WHITE,
                )
            };

            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("git_setup_backdrop"))
                .order(egui::Order::Middle)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let _ = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter().rect_filled(
                        screen,
                        0.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, if is_dark { 135 } else { 85 }),
                    );
                });

            let win_w = (screen_w - 48.0).clamp(400.0, 510.0);
            egui::Window::new(RichText::new("Git Setup").size(16.0).strong())
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(win_w);
                    ui.add_space(4.0);

                    if self.installing_git {
                        egui::Frame::none()
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0_f32, card_border))
                            .rounding(8.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Installing Git for Windows...")
                                            .size(15.0)
                                            .strong(),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Downloading & installing Git and adding it to your PATH.",
                                    )
                                    .small()
                                    .color(muted_col),
                                );
                                ui.add_space(8.0);
                                egui::Frame::none()
                                    .fill(console_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(6.0)
                                    .inner_margin(Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical()
                                            .max_height(160.0)
                                            .stick_to_bottom(true)
                                            .id_salt_compat("git_install_log")
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&self.git_install_log)
                                                            .monospace()
                                                            .size(12.5),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });
                            });
                    } else {
                        egui::Frame::none()
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0_f32, card_border))
                            .rounding(8.0)
                            .inner_margin(Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("Git Is Required for GitHub")
                                        .size(15.5)
                                        .strong(),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Git is not installed on your system. GitHub and Publish stay disabled until Git is installed. Click Agree & Download to install Git and add it to your PATH automatically.",
                                    )
                                    .size(13.5),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "If you click Cancel, GitHub and Publish will remain disabled.",
                                    )
                                    .small()
                                    .color(muted_col),
                                );
                            });

                        if self.git_uac_denied {
                            ui.add_space(8.0);
                            egui::Frame::none()
                                .fill(if is_dark {
                                    Color32::from_rgb(52, 40, 20)
                                } else {
                                    Color32::from_rgb(255, 246, 222)
                                })
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(214, 158, 46)))
                                .rounding(8.0)
                                .inner_margin(Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("Windows Permission Was Denied or Cancelled")
                                            .size(13.5)
                                            .strong()
                                            .color(if is_dark {
                                                Color32::from_rgb(252, 211, 102)
                                            } else {
                                                Color32::from_rgb(154, 96, 12)
                                            }),
                                    );
                                    ui.add_space(3.0);
                                    ui.label(
                                        RichText::new(
                                            "If you clicked 'No' on the Windows prompt by mistake, click 'Retry Admin Install' and choose 'Yes' — OR click 'Install Without Admin' to install Portable Git into your user folder with no UAC prompt.",
                                        )
                                        .small(),
                                    );
                                });
                        }

                        if !self.git_install_log.is_empty() {
                            ui.add_space(8.0);
                            egui::Frame::none()
                                .fill(console_bg)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgb(160, 62, 62),
                                ))
                                .rounding(6.0)
                                .inner_margin(Margin::same(8.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    egui::ScrollArea::vertical()
                                        .max_height(100.0)
                                        .stick_to_bottom(true)
                                        .id_salt_compat("git_install_err")
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&self.git_install_log)
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(Color32::from_rgb(255, 140, 140)),
                                                )
                                                .wrap(),
                                            );
                                        });
                                });
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.git_uac_denied {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Install Without Admin")
                                                .size(13.5)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(37, 99, 235))
                                        .rounding(6.0)
                                        .min_size(vec2(165.0, 34.0)),
                                    )
                                    .on_hover_text(
                                        "Downloads official Portable Git into your user folder & adds to User PATH (no UAC prompt)",
                                    )
                                    .clicked()
                                {
                                    agree_portable = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Retry Admin Install")
                                                .size(13.5)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(34, 139, 64))
                                        .rounding(6.0)
                                        .min_size(vec2(145.0, 34.0)),
                                    )
                                    .clicked()
                                {
                                    agree = true;
                                }
                            } else {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Agree & Download")
                                                .size(14.0)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(34, 139, 64))
                                        .rounding(6.0)
                                        .min_size(vec2(160.0, 34.0)),
                                    )
                                    .clicked()
                                {
                                    agree = true;
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Cancel").size(14.0))
                                        .rounding(6.0)
                                        .min_size(vec2(86.0, 34.0)),
                                )
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    }
                });

            if agree {
                do_install_git = true;
            } else if agree_portable {
                do_install_git_portable = true;
            } else if cancel {
                self.git_prompt = false;
                self.git_uac_denied = false;
            }
        }

        // ── GitHub Account Identity (Username & Gmail/Email) before Browser Authentication ──
        if self.git_identity_prompt && self.git_installed && !compiler_missing {
            let mut proceed = false;
            let mut cancel = false;

            let (card_bg, card_border) = if is_dark {
                (Color32::from_rgb(28, 32, 42), Color32::from_rgb(48, 55, 70))
            } else {
                (Color32::from_rgb(248, 250, 253), Color32::from_rgb(214, 220, 232))
            };

            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("git_identity_backdrop"))
                .order(egui::Order::Middle)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let _ = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter().rect_filled(
                        screen,
                        0.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, if is_dark { 135 } else { 85 }),
                    );
                });

            egui::Window::new(RichText::new("Connect with GitHub").size(16.0).strong())
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width((screen_w - 48.0).clamp(380.0, 440.0));
                    egui::Frame::none()
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0_f32, card_border))
                        .rounding(8.0)
                        .inner_margin(Margin::same(12.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(
                                    "Enter your GitHub username and Gmail/email, then sign in through your browser.",
                                )
                                .size(13.5),
                            );
                            ui.add_space(10.0);

                            ui.label(RichText::new("Username").small().strong());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.git_user_name)
                                    .hint_text("Your GitHub username")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(8.0);

                            ui.label(RichText::new("Gmail / Email").small().strong());
                            let email_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.git_user_email)
                                    .hint_text("you@gmail.com")
                                    .desired_width(f32::INFINITY),
                            );
                            if email_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                proceed = true;
                            }

                            if !self.git_identity_err.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(&self.git_identity_err)
                                        .small()
                                        .color(Color32::from_rgb(255, 120, 120)),
                                );
                            }
                        });

                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Sign In with Browser")
                                        .size(14.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(35, 134, 54))
                                .rounding(6.0)
                                .min_size(vec2(168.0, 32.0)),
                            )
                            .clicked()
                        {
                            proceed = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Cancel").size(13.5))
                                    .rounding(6.0)
                                    .min_size(vec2(80.0, 32.0)),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });

            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                cancel = true;
            }
            if proceed {
                let name = self.git_user_name.trim().to_string();
                let email = self.git_user_email.trim().to_string();
                if name.is_empty() || email.is_empty() || !email.contains('@') {
                    self.git_identity_err =
                        "Please enter a valid username and email address.".into();
                } else {
                    set_git_global_config("user.name", &name);
                    set_git_global_config("user.email", &email);
                    self.git_identity_err.clear();
                    self.git_identity_prompt = false;
                    do_browser_auth_now = true;
                }
            } else if cancel {
                self.git_identity_prompt = false;
            }
        }

        // ── file & folder dialogs ──
        if !compiler_missing {
            if let Some(mut d) = self.dialog.take() {
                let mut keep = true;
                let mut confirm = false;
                let mut pick_folder_now = false;
                let focus_now = self.dialog_focus;
                let title = match &d {
                    Dialog::NewFile { .. } => "New File",
                    Dialog::NewFolder { .. } => "New Folder",
                    Dialog::Rename { .. } => "Rename",
                    Dialog::Delete { .. } => "Delete",
                    Dialog::FolderRequired => "Choose Folder First",
                };

                let screen = ctx.screen_rect();
                egui::Area::new(egui::Id::new("file_dialog_backdrop"))
                    .order(egui::Order::Middle)
                    .fixed_pos(screen.min)
                    .show(ctx, |ui| {
                        let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                        ui.painter().rect_filled(
                            screen,
                            0.0,
                            Color32::from_rgba_unmultiplied(
                                0,
                                0,
                                0,
                                if is_dark { 120 } else { 70 },
                            ),
                        );
                        if resp.clicked() {
                            keep = false;
                        }
                    });

                let (dlg_bg, dlg_border, input_bg, muted_col, err_col) = if is_dark {
                    (
                        Color32::from_rgb(30, 34, 42),
                        Color32::from_rgb(62, 70, 86),
                        Color32::from_rgb(20, 23, 29),
                        Color32::from_rgb(148, 158, 172),
                        Color32::from_rgb(245, 115, 115),
                    )
                } else {
                    (
                        Color32::from_rgb(255, 255, 255),
                        Color32::from_rgb(204, 212, 224),
                        Color32::from_rgb(248, 250, 252),
                        Color32::from_rgb(100, 110, 124),
                        Color32::from_rgb(200, 45, 45),
                    )
                };

                let dlg_frame = egui::Frame::window(&ctx.style())
                    .fill(dlg_bg)
                    .stroke(Stroke::new(1.0_f32, dlg_border))
                    .rounding(8.0)
                    .inner_margin(Margin::symmetric(18.0, 16.0));

                egui::Window::new(RichText::new(title).size(15.0).strong())
                    .collapsible(false)
                    .resizable(false)
                    .auto_sized()
                    .frame(dlg_frame)
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        let dlg_w = (screen_w - 48.0).clamp(280.0, 380.0);
                        ui.set_width(dlg_w);
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);

                        match &mut d {
                            Dialog::FolderRequired => {
                                ui.label(
                                    RichText::new("No folder is currently open.")
                                        .size(14.5)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(
                                        "Choose a project folder first before creating a new file or folder.",
                                    )
                                    .size(13.5)
                                    .color(muted_col),
                                );
                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Choose Folder")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Color32::from_rgb(35, 108, 195))
                                                    .rounding(5.0)
                                                    .min_size(vec2(115.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                pick_folder_now = true;
                                                keep = false;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Cancel").size(13.5),
                                                    )
                                                    .rounding(5.0)
                                                    .min_size(vec2(76.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                keep = false;
                                            }
                                        },
                                    );
                                });
                            }
                            Dialog::Delete { path } => {
                                ui.label(
                                    RichText::new(format!("Delete '{}'?", file_name(path)))
                                        .size(14.5)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new("This action cannot be undone.")
                                        .size(13.0)
                                        .color(muted_col),
                                );
                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Delete")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Color32::from_rgb(195, 52, 52))
                                                    .rounding(5.0)
                                                    .min_size(vec2(84.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                confirm = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Cancel").size(13.5),
                                                    )
                                                    .rounding(5.0)
                                                    .min_size(vec2(76.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                keep = false;
                                            }
                                        },
                                    );
                                });
                            }
                            Dialog::NewFile { dir, name } => {
                                ui.label(
                                    RichText::new(format!("Location: {}", dir.display()))
                                        .size(12.0)
                                        .color(muted_col),
                                );
                                ui.label(RichText::new("File name").size(13.5).strong());
                                ui.visuals_mut().extreme_bg_color = input_bg;
                                let r = ui.add_sized(
                                    [dlg_w, 30.0],
                                    egui::TextEdit::singleline(name)
                                        .hint_text("e.g. main.c or utils.h")
                                        .font(FontId::proportional(14.0))
                                        .margin(Margin::symmetric(10.0, 6.0)),
                                );
                                if focus_now {
                                    r.request_focus();
                                }

                                let trimmed = name.trim();
                                let has_bad = trimmed.chars().any(|c| {
                                    matches!(
                                        c,
                                        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                                    )
                                });
                                let effective = if !trimmed.is_empty() && !trimmed.contains('.') {
                                    format!("{trimmed}.c")
                                } else {
                                    trimmed.to_string()
                                };
                                let exists = !effective.is_empty() && dir.join(&effective).exists();
                                let valid = !trimmed.is_empty() && !has_bad && !exists;

                                if has_bad {
                                    ui.label(
                                        RichText::new("Name cannot contain \\ / : * ? \" < > |")
                                            .size(12.0)
                                            .color(err_col),
                                    );
                                } else if exists {
                                    ui.label(
                                        RichText::new(format!(
                                            "'{effective}' already exists in this folder."
                                        ))
                                        .size(12.0)
                                        .color(err_col),
                                    );
                                } else if !trimmed.is_empty() && !trimmed.contains('.') {
                                    ui.label(
                                        RichText::new(format!("Will create: {effective}"))
                                            .size(12.0)
                                            .color(muted_col),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(
                                            "Tip: .c extension is added automatically if omitted.",
                                        )
                                        .size(12.0)
                                        .color(muted_col),
                                    );
                                }

                                if valid
                                    && r.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    confirm = true;
                                }

                                ui.add_space(4.0);
                                ui.separator();
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    valid,
                                                    egui::Button::new(
                                                        RichText::new("Create File")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Color32::from_rgb(35, 108, 195))
                                                    .rounding(5.0)
                                                    .min_size(vec2(104.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                confirm = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Cancel").size(13.5),
                                                    )
                                                    .rounding(5.0)
                                                    .min_size(vec2(76.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                keep = false;
                                            }
                                        },
                                    );
                                });
                            }
                            Dialog::NewFolder { dir, name } => {
                                ui.label(
                                    RichText::new(format!("Location: {}", dir.display()))
                                        .size(12.0)
                                        .color(muted_col),
                                );
                                ui.label(RichText::new("Folder name").size(13.5).strong());
                                ui.visuals_mut().extreme_bg_color = input_bg;
                                let r = ui.add_sized(
                                    [dlg_w, 30.0],
                                    egui::TextEdit::singleline(name)
                                        .hint_text("e.g. src or algorithms")
                                        .font(FontId::proportional(14.0))
                                        .margin(Margin::symmetric(10.0, 6.0)),
                                );
                                if focus_now {
                                    r.request_focus();
                                }

                                let trimmed = name.trim();
                                let has_bad = trimmed.chars().any(|c| {
                                    matches!(
                                        c,
                                        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                                    )
                                });
                                let exists = !trimmed.is_empty() && dir.join(trimmed).exists();
                                let valid = !trimmed.is_empty() && !has_bad && !exists;

                                if has_bad {
                                    ui.label(
                                        RichText::new("Name cannot contain \\ / : * ? \" < > |")
                                            .size(12.0)
                                            .color(err_col),
                                    );
                                } else if exists {
                                    ui.label(
                                        RichText::new(format!(
                                            "'{trimmed}' already exists in this folder."
                                        ))
                                        .size(12.0)
                                        .color(err_col),
                                    );
                                }

                                if valid
                                    && r.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    confirm = true;
                                }

                                ui.add_space(4.0);
                                ui.separator();
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    valid,
                                                    egui::Button::new(
                                                        RichText::new("Create Folder")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Color32::from_rgb(35, 108, 195))
                                                    .rounding(5.0)
                                                    .min_size(vec2(114.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                confirm = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Cancel").size(13.5),
                                                    )
                                                    .rounding(5.0)
                                                    .min_size(vec2(76.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                keep = false;
                                            }
                                        },
                                    );
                                });
                            }
                            Dialog::Rename { path, name } => {
                                ui.label(
                                    RichText::new(format!("Renaming: {}", file_name(path)))
                                        .size(12.0)
                                        .color(muted_col),
                                );
                                ui.label(RichText::new("New name").size(13.5).strong());
                                ui.visuals_mut().extreme_bg_color = input_bg;
                                let r = ui.add_sized(
                                    [dlg_w, 30.0],
                                    egui::TextEdit::singleline(name)
                                        .hint_text("Enter new name...")
                                        .font(FontId::proportional(14.0))
                                        .margin(Margin::symmetric(10.0, 6.0)),
                                );
                                if focus_now {
                                    r.request_focus();
                                }

                                let trimmed = name.trim();
                                let has_bad = trimmed.chars().any(|c| {
                                    matches!(
                                        c,
                                        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                                    )
                                });
                                let parent = path.parent().unwrap_or(Path::new("."));
                                let exists = !trimmed.is_empty()
                                    && parent.join(trimmed) != *path
                                    && parent.join(trimmed).exists();
                                let valid = !trimmed.is_empty() && !has_bad && !exists;

                                if has_bad {
                                    ui.label(
                                        RichText::new("Name cannot contain \\ / : * ? \" < > |")
                                            .size(12.0)
                                            .color(err_col),
                                    );
                                } else if exists {
                                    ui.label(
                                        RichText::new(format!("'{trimmed}' already exists."))
                                            .size(12.0)
                                            .color(err_col),
                                    );
                                }

                                if valid
                                    && r.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    confirm = true;
                                }

                                ui.add_space(4.0);
                                ui.separator();
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    valid,
                                                    egui::Button::new(
                                                        RichText::new("Rename")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Color32::from_rgb(35, 108, 195))
                                                    .rounding(5.0)
                                                    .min_size(vec2(88.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                confirm = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Cancel").size(13.5),
                                                    )
                                                    .rounding(5.0)
                                                    .min_size(vec2(76.0, 30.0)),
                                                )
                                                .clicked()
                                            {
                                                keep = false;
                                            }
                                        },
                                    );
                                });
                            }
                        }
                    });
                self.dialog_focus = false;
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
                if pick_folder_now {
                    open_folder = true;
                } else if confirm {
                    self.apply_dialog(d);
                } else if keep {
                    self.dialog = Some(d);
                }
            }
        }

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
                    self.settings_open = true;
                    self.settings_tab = SettingsTab::Ai;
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
    }
}

// ───────────────────────────── Fonts & Theme ─────────────────────────────

