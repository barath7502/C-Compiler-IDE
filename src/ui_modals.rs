// ───────────────────────────── Setup & File Dialog Modals ─────────────────────────────

impl App {
    fn draw_setup_modals(
        &mut self,
        ctx: &egui::Context,
        is_dark: bool,
        accent_col: Color32,
        accent_fg: Color32,
        compiler_missing: bool,
        show_toolchain_modal: bool,
        actions: &mut SetupModalActions,
    ) {
        let screen_rect = ctx.screen_rect();
        let screen_w = screen_rect.width().max(640.0);
        let pal = SettingsPalette::new(is_dark, accent_col);
        let console_bg = if is_dark {
            Color32::from_rgb(14, 17, 24)
        } else {
            Color32::from_rgb(248, 250, 252)
        };
        let ok_col = if is_dark {
            Color32::from_rgb(110, 220, 155)
        } else {
            Color32::from_rgb(20, 128, 60)
        };
        let need_col = if is_dark {
            Color32::from_rgb(245, 182, 76)
        } else {
            Color32::from_rgb(180, 102, 12)
        };

        // ── OPEN FILE OR FOLDER QUICK PICKER (Ctrl+O) ──
        if self.open_picker_open {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.open_picker_open = false;
            }
            if show_modal_backdrop(ctx, "open_picker_backdrop", if is_dark { 145 } else { 85 }) {
                self.open_picker_open = false;
            }

            let mut open = self.open_picker_open;
            let mut close_now = false;
            let win_w = 396.0_f32;
            egui::Window::new(RichText::new("Open File or Folder").size(15.5).strong())
                .open(&mut open)
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(win_w);
                        ui.label(
                            RichText::new("Choose what you want to open in the workspace:")
                                .size(12.2)
                                .color(pal.muted_col),
                        );
                        ui.add_space(10.0);
                        egui::Frame::none()
                            .fill(pal.card_bg)
                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                            .rounding(8.0)
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(win_w - 24.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        let half_w = (win_w - 34.0) * 0.5;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Open File...")
                                                        .size(13.5)
                                                        .strong()
                                                        .color(accent_fg),
                                                )
                                                .fill(accent_col)
                                                .rounding(6.0)
                                                .min_size(vec2(half_w, 36.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.open_single_file = true;
                                            close_now = true;
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Open Folder...")
                                                        .size(13.5)
                                                        .strong(),
                                                )
                                                .rounding(6.0)
                                                .min_size(vec2(half_w, 36.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.open_folder = true;
                                            close_now = true;
                                        }
                                    });
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new("Shortcuts: Ctrl+N (New)  |  Ctrl+O (Open)  |  Ctrl+Shift+O (Folder)")
                                            .size(11.4)
                                            .color(pal.muted_col),
                                    );
                                });
                            });
                    });
                });
            self.open_picker_open = open && !close_now;
        }

        // ── FIRST-RUN TOOLCHAIN SETUP (C Compiler + clang-format installed together) ──
        if show_toolchain_modal {
            show_modal_backdrop(ctx, "compiler_modal_backdrop", if is_dark { 165 } else { 95 });

            let has_gcc = self.compilers.c.is_some();
            let has_clang_format = self.clang_format_path.is_some();
            let any_missing = !has_gcc || !has_clang_format;
            let win_w = (screen_w - 48.0).clamp(460.0, 560.0);

            egui::Window::new(RichText::new("C IDE Toolchain Setup").size(15.5).strong())
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(win_w);
                        ui.add_space(4.0);

                        if self.installing_compiler {
                            egui::Frame::none()
                                .fill(pal.card_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_col))
                                .rounding(8.0)
                                .inner_margin(Margin::same(14.0))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(win_w - 28.0);
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new("Installing C Compiler & clang-format...")
                                                    .size(14.5)
                                                    .strong()
                                                    .color(pal.text_col),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(
                                                "Downloading lightweight standalone binaries and configuring your PATH automatically.",
                                            )
                                            .size(12.0)
                                            .color(pal.muted_col),
                                        );
                                        ui.add_space(10.0);
                                        egui::Frame::none()
                                            .fill(console_bg)
                                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                                            .rounding(6.0)
                                            .inner_margin(Margin::same(8.0))
                                            .show(ui, |ui| {
                                                ui.set_width(win_w - 44.0);
                                                egui::ScrollArea::vertical()
                                                    .max_height(190.0)
                                                    .stick_to_bottom(true)
                                                    .id_salt("compiler_install_log")
                                                    .show(ui, |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&self.compiler_install_log)
                                                                    .monospace()
                                                                    .size(12.2),
                                                            )
                                                            .wrap(),
                                                        );
                                                    });
                                            });
                                    });
                                });
                        } else {
                            // Outer panel container
                            egui::Frame::none()
                                .fill(pal.pane_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_col))
                                .rounding(8.0)
                                .inner_margin(Margin::same(14.0))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let inner_w = win_w - 28.0;
                                        ui.set_width(inner_w);

                                        // Header row with C Logo + title
                                        ui.horizontal(|ui| {
                                            draw_c_logo(ui, 30.0);
                                            ui.add_space(4.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new("C Development Toolchain")
                                                        .size(15.0)
                                                        .strong()
                                                        .color(pal.text_col),
                                                );
                                                ui.label(
                                                    RichText::new(
                                                        "Lightweight standalone downloads — installed together on first setup.",
                                                    )
                                                    .size(12.0)
                                                    .color(pal.muted_col),
                                                );
                                            });
                                        });
                                        ui.add_space(12.0);

                                        let tool_row = |ui: &mut egui::Ui,
                                                        title: &str,
                                                        desc: &str,
                                                        ready: bool,
                                                        badge: &str| {
                                            egui::Frame::none()
                                                .fill(pal.card_bg)
                                                .stroke(Stroke::new(1.0_f32, pal.border_col))
                                                .rounding(7.0)
                                                .inner_margin(Margin::symmetric(12.0, 9.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(inner_w - 24.0);
                                                    ui.horizontal(|ui| {
                                                        ui.vertical(|ui| {
                                                            ui.set_max_width(inner_w - 175.0);
                                                            ui.label(
                                                                RichText::new(title)
                                                                    .strong()
                                                                    .size(13.4)
                                                                    .color(pal.text_col),
                                                            );
                                                            ui.add_space(1.0);
                                                            ui.label(
                                                                RichText::new(desc)
                                                                    .size(11.8)
                                                                    .color(pal.muted_col),
                                                            );
                                                        });
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(egui::Align::Center),
                                                            |ui| {
                                                                let col = if ready { ok_col } else { need_col };
                                                                egui::Frame::none()
                                                                    .fill(Color32::from_rgba_unmultiplied(
                                                                        col.r(),
                                                                        col.g(),
                                                                        col.b(),
                                                                        if is_dark { 34 } else { 24 },
                                                                    ))
                                                                    .stroke(Stroke::new(
                                                                        1.0_f32,
                                                                        Color32::from_rgba_unmultiplied(
                                                                            col.r(),
                                                                            col.g(),
                                                                            col.b(),
                                                                            if is_dark { 95 } else { 80 },
                                                                        ),
                                                                    ))
                                                                    .rounding(5.0)
                                                                    .inner_margin(Margin::symmetric(9.0, 4.0))
                                                                    .show(ui, |ui| {
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 5.0;
                                                                            let (dot_r, _) = ui.allocate_exact_size(
                                                                                vec2(7.0, 7.0),
                                                                                Sense::hover(),
                                                                            );
                                                                            ui.painter().circle_filled(
                                                                                dot_r.center(),
                                                                                3.2,
                                                                                col,
                                                                            );
                                                                            ui.label(
                                                                                RichText::new(badge)
                                                                                    .size(11.6)
                                                                                    .strong()
                                                                                    .color(col),
                                                                            );
                                                                        });
                                                                    });
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(7.0);
                                        };

                                        tool_row(
                                            ui,
                                            "C Compiler (MinGW-w64 GCC)",
                                            "Compiles and runs C programs natively with fast build caching.",
                                            has_gcc,
                                            if has_gcc { "Installed" } else { "Required" },
                                        );
                                        tool_row(
                                            ui,
                                            "clang-format (C Code Formatter)",
                                            "Standalone ~3 MB formatter — switchable with Built-in Formatter in Settings.",
                                            has_clang_format,
                                            if has_clang_format { "Installed" } else { "Standalone" },
                                        );
                                    });
                                });

                            if !self.compiler_install_log.is_empty() {
                                ui.add_space(8.0);
                                egui::Frame::none()
                                    .fill(console_bg)
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(175, 65, 65)))
                                    .rounding(6.0)
                                    .inner_margin(Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(win_w - 16.0);
                                        egui::ScrollArea::vertical()
                                            .max_height(110.0)
                                            .stick_to_bottom(true)
                                            .id_salt("compiler_install_err")
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&self.compiler_install_log)
                                                            .monospace()
                                                            .size(12.0)
                                                            .color(if is_dark {
                                                                Color32::from_rgb(255, 130, 130)
                                                            } else {
                                                                Color32::from_rgb(185, 36, 36)
                                                            }),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });
                            }

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if any_missing {
                                        let dl_lbl = if !has_gcc {
                                            "Agree & Download All"
                                        } else {
                                            "Download clang-format"
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(dl_lbl)
                                                        .size(13.5)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(Color32::from_rgb(28, 138, 68))
                                                .rounding(6.0)
                                                .min_size(vec2(182.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.do_install_compiler = true;
                                        }
                                    }
                                    if has_gcc {
                                        let close_lbl = if any_missing {
                                            "Skip for Now"
                                        } else {
                                            "Continue to IDE"
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new(close_lbl).size(13.2))
                                                    .rounding(6.0)
                                                    .min_size(vec2(115.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            self.toolchain_setup_seen = true;
                                            self.toolchain_setup_open = false;
                                            self.save_config();
                                        }
                                    }
                                });
                            });
                        }
                    });
                });
        }

        // ── Git Setup prompt (Unified VS Code Card Design + UAC Denial Recovery) ──
        if self.git_prompt && !compiler_missing {
            let mut agree = false;
            #[allow(unused_mut)]
            let mut agree_portable = false;
            let mut cancel = false;

            if !self.installing_git && ctx.memory(|m| m.focused()).is_none() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                    cancel = true;
                }
            }

            show_modal_backdrop(ctx, "git_setup_backdrop", if is_dark { 150 } else { 85 });

            let win_w = (screen_w - 48.0).clamp(430.0, 520.0);
            egui::Window::new(RichText::new("Git Setup").size(15.5).strong())
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .auto_sized()
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(win_w);
                        ui.add_space(4.0);

                        if self.installing_git {
                            egui::Frame::none()
                                .fill(pal.card_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_col))
                                .rounding(8.0)
                                .inner_margin(Margin::same(14.0))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(win_w - 28.0);
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new(if cfg!(windows) {
                                                    "Installing Git for Windows..."
                                                } else {
                                                    "Installing Git..."
                                                })
                                                .size(14.5)
                                                .strong()
                                                .color(pal.text_col),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(if cfg!(windows) {
                                                "Downloading Git and adding it to your PATH automatically."
                                            } else {
                                                "Installing Git via your Linux package manager (pkexec). Approve the password prompt."
                                            })
                                            .size(12.0)
                                            .color(pal.muted_col),
                                        );
                                        ui.add_space(10.0);
                                        egui::Frame::none()
                                            .fill(console_bg)
                                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                                            .rounding(6.0)
                                            .inner_margin(Margin::same(8.0))
                                            .show(ui, |ui| {
                                                ui.set_width(win_w - 44.0);
                                                egui::ScrollArea::vertical()
                                                    .max_height(160.0)
                                                    .stick_to_bottom(true)
                                                    .id_salt("git_install_log")
                                                    .show(ui, |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&self.git_install_log)
                                                                    .monospace()
                                                                    .size(12.2),
                                                            )
                                                            .wrap(),
                                                        );
                                                    });
                                            });
                                    });
                                });
                        } else {
                            egui::Frame::none()
                                .fill(pal.pane_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_col))
                                .rounding(8.0)
                                .inner_margin(Margin::same(14.0))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let inner_w = win_w - 28.0;
                                        ui.set_width(inner_w);
                                        ui.label(
                                            RichText::new("Git Is Required for GitHub")
                                                .size(15.0)
                                                .strong()
                                                .color(pal.text_col),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(
                                                "Install Git to enable cloning repositories, committing, and publishing to GitHub.",
                                            )
                                            .size(12.2)
                                            .color(pal.muted_col),
                                        );
                                        ui.add_space(10.0);

                                        egui::Frame::none()
                                            .fill(pal.card_bg)
                                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                                            .rounding(7.0)
                                            .inner_margin(Margin::symmetric(12.0, 9.0))
                                            .show(ui, |ui| {
                                                ui.set_width(inner_w - 24.0);
                                                ui.horizontal(|ui| {
                                                    ui.vertical(|ui| {
                                                        ui.set_max_width(inner_w - 155.0);
                                                        ui.label(
                                                            RichText::new(if cfg!(windows) {
                                                                "Git for Windows"
                                                            } else {
                                                                "Git CLI"
                                                            })
                                                            .strong()
                                                            .size(13.4)
                                                            .color(pal.text_col),
                                                        );
                                                        ui.label(
                                                            RichText::new(if cfg!(windows) {
                                                                "Official installer or zero-admin Portable Git added to PATH."
                                                            } else {
                                                                "Installed via your system package manager (apt, dnf, pacman, zypper)."
                                                            })
                                                            .size(11.8)
                                                            .color(pal.muted_col),
                                                        );
                                                    });
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(egui::Align::Center),
                                                        |ui| {
                                                            egui::Frame::none()
                                                                .fill(Color32::from_rgba_unmultiplied(
                                                                    need_col.r(),
                                                                    need_col.g(),
                                                                    need_col.b(),
                                                                    if is_dark { 34 } else { 24 },
                                                                ))
                                                                .stroke(Stroke::new(
                                                                    1.0_f32,
                                                                    Color32::from_rgba_unmultiplied(
                                                                        need_col.r(),
                                                                        need_col.g(),
                                                                        need_col.b(),
                                                                        if is_dark { 95 } else { 80 },
                                                                    ),
                                                                ))
                                                                .rounding(5.0)
                                                                .inner_margin(Margin::symmetric(9.0, 4.0))
                                                                .show(ui, |ui| {
                                                                    ui.horizontal(|ui| {
                                                                        ui.spacing_mut().item_spacing.x = 5.0;
                                                                        let (dot_r, _) = ui.allocate_exact_size(
                                                                            vec2(7.0, 7.0),
                                                                            Sense::hover(),
                                                                        );
                                                                        ui.painter().circle_filled(
                                                                            dot_r.center(),
                                                                            3.2,
                                                                            need_col,
                                                                        );
                                                                        ui.label(
                                                                            RichText::new("Not Installed")
                                                                                .size(11.6)
                                                                                .strong()
                                                                                .color(need_col),
                                                                        );
                                                                    });
                                                                });
                                                        },
                                                    );
                                                });
                                            });
                                    });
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
                                    .rounding(7.0)
                                    .inner_margin(Margin::same(10.0))
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            ui.set_width(win_w - 20.0);
                                            ui.label(
                                                RichText::new(if cfg!(windows) {
                                                    "Windows Permission Was Denied or Cancelled"
                                                } else {
                                                    "Authorization Cancelled or Install Failed"
                                                })
                                                .size(13.0)
                                                .strong()
                                                .color(if is_dark {
                                                    Color32::from_rgb(252, 211, 102)
                                                } else {
                                                    Color32::from_rgb(154, 96, 12)
                                                }),
                                            );
                                            ui.add_space(3.0);
                                            ui.label(
                                                RichText::new(if cfg!(windows) {
                                                    "Click 'Retry Admin Install' to approve UAC, or click 'Install Without Admin' to install Portable Git into your user folder."
                                                } else {
                                                    "Click 'Retry Install' and enter your password at the prompt."
                                                })
                                                .size(11.8),
                                            );
                                        });
                                    });
                            }

                            if !self.git_install_log.is_empty() {
                                ui.add_space(8.0);
                                egui::Frame::none()
                                    .fill(console_bg)
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(175, 65, 65)))
                                    .rounding(6.0)
                                    .inner_margin(Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(win_w - 16.0);
                                        egui::ScrollArea::vertical()
                                            .max_height(100.0)
                                            .stick_to_bottom(true)
                                            .id_salt("git_install_err")
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&self.git_install_log)
                                                            .monospace()
                                                            .size(12.0)
                                                            .color(if is_dark {
                                                                Color32::from_rgb(255, 140, 140)
                                                            } else {
                                                                Color32::from_rgb(185, 36, 36)
                                                            }),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });
                            }

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if self.git_uac_denied {
                                    #[cfg(windows)]
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Install Without Admin")
                                                    .size(13.2)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(pal.accent_col)
                                            .rounding(6.0)
                                            .min_size(vec2(162.0, 34.0)),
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
                                                RichText::new(if cfg!(windows) {
                                                    "Retry Admin Install"
                                                } else {
                                                    "Retry Install"
                                                })
                                                .size(13.2)
                                                .strong()
                                                .color(Color32::WHITE),
                                            )
                                            .fill(Color32::from_rgb(28, 138, 68))
                                            .rounding(6.0)
                                            .min_size(vec2(142.0, 34.0)),
                                        )
                                        .clicked()
                                    {
                                        agree = true;
                                    }
                                } else if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(if cfg!(windows) {
                                                "Agree & Download"
                                            } else {
                                                "Agree & Install"
                                            })
                                            .size(13.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(28, 138, 68))
                                        .rounding(6.0)
                                        .min_size(vec2(158.0, 34.0)),
                                    )
                                    .clicked()
                                {
                                    agree = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("Cancel").size(13.2))
                                            .rounding(6.0)
                                            .min_size(vec2(84.0, 34.0)),
                                    )
                                    .clicked()
                                {
                                    cancel = true;
                                }
                                });
                            });
                        }
                    });
                });

            if agree {
                actions.do_install_git = true;
            } else if agree_portable {
                actions.do_install_git_portable = true;
            } else if cancel {
                self.git_prompt = false;
                self.git_uac_denied = false;
            }
        }

        // ── GitHub Account Identity (Username & Gmail/Email) before Browser Authentication ──
        if self.git_identity_prompt && self.git_installed && !compiler_missing {
            let mut proceed = false;
            let mut cancel = false;

            show_modal_backdrop(ctx, "git_identity_backdrop", if is_dark { 150 } else { 85 });

            let win_w = (screen_w - 48.0).clamp(390.0, 446.0);
            egui::Window::new(RichText::new("Connect with GitHub").size(15.5).strong())
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .auto_sized()
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(win_w);
                        egui::Frame::none()
                            .fill(pal.card_bg)
                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                            .rounding(8.0)
                            .inner_margin(Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(win_w - 28.0);
                                    ui.label(
                                        RichText::new(
                                            "Enter your GitHub username and email for Git commits, then sign in through your browser.",
                                        )
                                        .size(12.4)
                                        .color(pal.muted_col),
                                    );
                                    ui.add_space(10.0);

                                    ui.label(RichText::new("Username").size(12.2).strong().color(pal.text_col));
                                    ui.add_space(2.0);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.git_user_name)
                                            .hint_text("Your GitHub username")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(8.0);

                                    ui.label(RichText::new("Gmail / Email").size(12.2).strong().color(pal.text_col));
                                    ui.add_space(2.0);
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
                                                .size(11.8)
                                                .color(if is_dark {
                                                    Color32::from_rgb(255, 125, 125)
                                                } else {
                                                    Color32::from_rgb(190, 34, 34)
                                                }),
                                        );
                                    }
                                });
                            });

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Sign In with Browser")
                                            .size(13.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(28, 138, 68))
                                    .rounding(6.0)
                                    .min_size(vec2(168.0, 32.0)),
                                )
                                .clicked()
                            {
                                proceed = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Cancel").size(13.2))
                                        .rounding(6.0)
                                        .min_size(vec2(82.0, 32.0)),
                                )
                                .clicked()
                            {
                                cancel = true;
                            }
                            });
                        });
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
                    actions.do_browser_auth_now = true;
                }
            } else if cancel {
                self.git_identity_prompt = false;
            }
        }
    }

    fn draw_file_dialogs(
        &mut self,
        ctx: &egui::Context,
        is_dark: bool,
        compiler_missing: bool,
        open_folder: &mut bool,
    ) {
        let screen_rect = ctx.screen_rect();
        let screen_w = screen_rect.width().max(640.0);
        let _ = screen_w;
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

                if show_modal_backdrop(ctx, "file_dialog_backdrop", if is_dark { 120 } else { 70 }) {
                    keep = false;
                }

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
                                let card_bg = if is_dark {
                                    Color32::from_rgb(20, 24, 33)
                                } else {
                                    Color32::from_rgb(242, 246, 252)
                                };
                                let card_border = if is_dark {
                                    Color32::from_rgb(44, 52, 68)
                                } else {
                                    Color32::from_rgb(210, 219, 232)
                                };
                                let accent_col = Color32::from_rgb(56, 132, 244);
                                let accent_soft = if is_dark {
                                    Color32::from_rgb(24, 48, 84)
                                } else {
                                    Color32::from_rgb(225, 238, 255)
                                };

                                // Clean folder location chip
                                egui::Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0_f32, card_border))
                                    .rounding(7.0)
                                    .inner_margin(Margin::symmetric(9.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_width((dlg_w - 18.0).max(120.0));
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Folder")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(accent_col),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(dir.display().to_string())
                                                        .size(11.5)
                                                        .color(muted_col),
                                                )
                                                .truncate(),
                                            );
                                        });
                                    });

                                ui.add_space(2.0);
                                ui.label(RichText::new("File name").size(13.0).strong());
                                ui.visuals_mut().extreme_bg_color = input_bg;
                                let r = ui.add_sized(
                                    [dlg_w, 32.0],
                                    egui::TextEdit::singleline(name)
                                        .hint_text("e.g. main, main.c, notes.txt, data.csv")
                                        .font(FontId::proportional(14.0))
                                        .margin(Margin::symmetric(10.0, 7.0)),
                                );
                                if focus_now {
                                    r.request_focus();
                                }

                                let trimmed_now = name.trim().to_string();
                                let preview_name = if !trimmed_now.is_empty() && !trimmed_now.contains('.') {
                                    format!("{trimmed_now}.c")
                                } else {
                                    trimmed_now.clone()
                                };
                                let active_ext = Path::new(&preview_name)
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| format!(".{}", e.to_lowercase()))
                                    .unwrap_or_else(|| ".c".to_string());

                                // Sleek selectable file-type pills with active highlight
                                ui.add_space(2.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
                                    ui.label(RichText::new("Format:").size(11.5).color(muted_col));
                                    for (ext_btn, tip) in [
                                        (".c", "C Source File (with main() template)"),
                                        (".h", "C Header File (with #ifndef guard)"),
                                        (".txt", "Plain Text File"),
                                        (".csv", "Comma-Separated Values File"),
                                        (".json", "JSON Data File"),
                                        (".md", "Markdown Document"),
                                    ] {
                                        let is_sel = active_ext == ext_btn;
                                        let btn = egui::Button::new(
                                            RichText::new(ext_btn)
                                                .size(11.5)
                                                .strong()
                                                .color(if is_sel {
                                                    if is_dark {
                                                        Color32::from_rgb(160, 210, 255)
                                                    } else {
                                                        Color32::from_rgb(20, 82, 190)
                                                    }
                                                } else {
                                                    muted_col
                                                }),
                                        )
                                        .fill(if is_sel { accent_soft } else { card_bg })
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if is_sel { accent_col } else { card_border },
                                        ))
                                        .rounding(7.0);
                                        if ui.add(btn).on_hover_text(tip).clicked() {
                                            let t = name.trim().to_string();
                                            let stem = if t.is_empty() {
                                                "untitled".to_string()
                                            } else if let Some(dot) = t.rfind('.') {
                                                if dot > 0 {
                                                    t[..dot].to_string()
                                                } else {
                                                    t
                                                }
                                            } else {
                                                t
                                            };
                                            *name = format!("{stem}{ext_btn}");
                                        }
                                    }
                                });

                                let trimmed = name.trim();
                                let has_bad =
                                    has_invalid_filename_chars(trimmed) || trimmed.ends_with('.');
                                let effective = if !trimmed.is_empty() && !trimmed.contains('.') {
                                    format!("{trimmed}.c")
                                } else {
                                    trimmed.to_string()
                                };
                                let exists = !effective.is_empty() && dir.join(&effective).exists();
                                let valid = !trimmed.is_empty() && !has_bad && !exists;

                                ui.add_space(2.0);
                                if has_bad {
                                    egui::Frame::none()
                                        .fill(if is_dark {
                                            Color32::from_rgb(50, 24, 28)
                                        } else {
                                            Color32::from_rgb(254, 242, 242)
                                        })
                                        .stroke(Stroke::new(1.0_f32, err_col))
                                        .rounding(7.0)
                                        .inner_margin(Margin::symmetric(10.0, 6.0))
                                        .show(ui, |ui| {
                                            ui.set_width((dlg_w - 20.0).max(120.0));
                                            ui.label(
                                                RichText::new(if trimmed.ends_with('.') {
                                                    "File name cannot end with a dot."
                                                } else {
                                                    INVALID_FILENAME_MSG
                                                })
                                                .size(12.0)
                                                .color(err_col),
                                            );
                                        });
                                } else if exists {
                                    egui::Frame::none()
                                        .fill(if is_dark {
                                            Color32::from_rgb(50, 24, 28)
                                        } else {
                                            Color32::from_rgb(254, 242, 242)
                                        })
                                        .stroke(Stroke::new(1.0_f32, err_col))
                                        .rounding(7.0)
                                        .inner_margin(Margin::symmetric(10.0, 6.0))
                                        .show(ui, |ui| {
                                            ui.set_width((dlg_w - 20.0).max(120.0));
                                            ui.label(
                                                RichText::new(format!(
                                                    "'{effective}' already exists in this folder."
                                                ))
                                                .size(12.0)
                                                .color(err_col),
                                            );
                                        });
                                } else if !effective.is_empty() {
                                    let ext_l = file_ext_lower(Path::new(&effective));
                                    let (b_txt, b_col) =
                                        file_badge_for_ext(ext_l.as_str(), accent_col);
                                    let sub_note = match ext_l.as_str() {
                                        "c" => "Includes starter main() template",
                                        "h" => "Includes #ifndef header guard",
                                        "txt" => "Empty plain text file",
                                        "csv" | "tsv" => "Empty CSV data file",
                                        "json" => "Empty JSON file",
                                        "md" | "markdown" => "Empty Markdown file",
                                        _ => "Empty custom file",
                                    };
                                    egui::Frame::none()
                                        .fill(card_bg)
                                        .stroke(Stroke::new(1.0_f32, card_border))
                                        .rounding(8.0)
                                        .inner_margin(Margin::symmetric(10.0, 7.0))
                                        .show(ui, |ui| {
                                            ui.set_width((dlg_w - 20.0).max(120.0));
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                egui::Frame::none()
                                                    .fill(Color32::from_rgba_unmultiplied(
                                                        b_col.r(),
                                                        b_col.g(),
                                                        b_col.b(),
                                                        if is_dark { 44 } else { 32 },
                                                    ))
                                                    .rounding(5.0)
                                                    .inner_margin(Margin::symmetric(6.0, 3.0))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(b_txt)
                                                                .size(10.5)
                                                                .strong()
                                                                .color(b_col),
                                                        );
                                                    });
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 1.0;
                                                    ui.label(
                                                        RichText::new(&effective)
                                                            .size(12.5)
                                                            .strong(),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} · {sub_note}",
                                                            file_kind_preview(&effective)
                                                        ))
                                                        .size(11.0)
                                                        .color(muted_col),
                                                    );
                                                });
                                            });
                                        });
                                } else {
                                    ui.label(
                                        RichText::new(
                                            "No extension defaults to .c · Type any extension (.txt, .csv, .json, etc.) to create that file.",
                                        )
                                        .size(11.8)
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
                                let has_bad = has_invalid_filename_chars(trimmed);
                                let exists = !trimmed.is_empty() && dir.join(trimmed).exists();
                                let valid = !trimmed.is_empty() && !has_bad && !exists;

                                if has_bad {
                                    ui.label(
                                        RichText::new(INVALID_FILENAME_MSG)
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
                                let has_bad = has_invalid_filename_chars(trimmed);
                                let parent = path.parent().unwrap_or(Path::new("."));
                                let exists = !trimmed.is_empty()
                                    && parent.join(trimmed) != *path
                                    && parent.join(trimmed).exists();
                                let valid = !trimmed.is_empty() && !has_bad && !exists;

                                if has_bad {
                                    ui.label(
                                        RichText::new(INVALID_FILENAME_MSG)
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
                    *open_folder = true;
                } else if confirm {
                    self.apply_dialog(d);
                } else if keep {
                    self.dialog = Some(d);
                }
            }
        }

    }
}
