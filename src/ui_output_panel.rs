// Right-hand unified Output & AI Assistant dock panel.
//
// Hosts the segmented `Output | AI Chat` switcher, the styled AI Chatbox,
// and the interactive C execution output console (compiler error jump-to-line,
// animated border, post-output blinking cursor, live stdin, and Ask AI strip).

impl App {
    #[allow(clippy::too_many_arguments)]
    fn draw_right_dock_panel(
        &mut self,
        ctx: &egui::Context,
        screen_w: f32,
        is_dark: bool,
        modal_open: bool,
        accent_col: Color32,
        accent_fg: Color32,
        editor_font: &FontId,
        output_font: &FontId,
        jump_to_line: &mut Option<usize>,
    ) -> Option<AiUiAction> {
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
                    // Sleek segmented dock switcher: [ Output | AI Chat ]
                    ui.add_space(4.0);
                    let track_bg = if is_dark {
                        Color32::from_rgb(16, 20, 28)
                    } else {
                        Color32::from_rgb(232, 237, 246)
                    };
                    let track_border = if is_dark {
                        Color32::from_rgb(38, 46, 62)
                    } else {
                        Color32::from_rgb(206, 215, 229)
                    };
                    let idle_fg = if is_dark {
                        Color32::from_rgb(154, 166, 186)
                    } else {
                        Color32::from_rgb(76, 86, 104)
                    };
                    let ready_dot = if is_dark {
                        Color32::from_rgb(52, 211, 153)
                    } else {
                        Color32::from_rgb(22, 163, 74)
                    };

                    ui.horizontal(|ui| {
                        egui::Frame::none()
                            .fill(track_bg)
                            .stroke(Stroke::new(1.0_f32, track_border))
                            .rounding(9.0)
                            .inner_margin(Margin::same(3.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    let out_active = !self.ai.panel_open;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("  Output  ")
                                                    .size(11.8)
                                                    .strong()
                                                    .color(if out_active {
                                                        accent_fg
                                                    } else {
                                                        idle_fg
                                                    }),
                                            )
                                            .fill(if out_active {
                                                accent_col
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .rounding(6.5)
                                            .min_size(vec2(66.0, 22.0)),
                                        )
                                        .clicked()
                                    {
                                        self.ai.panel_open = false;
                                    }

                                    let ai_active = self.ai.panel_open;
                                    let ai_ready = self.ai.is_ready();
                                    let ai_btn = ui.add(
                                        egui::Button::new(
                                            RichText::new(if ai_ready {
                                                "  AI Chat   "
                                            } else {
                                                "  AI Chat  "
                                            })
                                            .size(11.8)
                                            .strong()
                                            .color(if ai_active {
                                                accent_fg
                                            } else {
                                                idle_fg
                                            }),
                                        )
                                        .fill(if ai_active {
                                            accent_col
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .stroke(Stroke::NONE)
                                        .rounding(6.5)
                                        .min_size(vec2(74.0, 22.0)),
                                    );
                                    if ai_ready {
                                        let dp = egui::pos2(
                                            ai_btn.rect.right() - 10.0,
                                            ai_btn.rect.center().y,
                                        );
                                        ui.painter().circle_filled(
                                            dp,
                                            2.8,
                                            if ai_active {
                                                Color32::from_rgb(167, 243, 208)
                                            } else {
                                                ready_dot
                                            },
                                        );
                                    }
                                    if ai_btn.clicked() {
                                        self.ai.panel_open = true;
                                    }
                                });
                            });
                    });
                    ui.add_space(4.0);
                    let sep_w = ui.available_width().max(40.0);
                    let (sep_r, _) = ui.allocate_exact_size(vec2(sep_w, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(sep_r, 0.0, track_border);

                    if self.ai.panel_open {
                        let has_file = self.active < self.tabs.len();
                        let active_name = self.tabs.get(self.active).map(|t| t.name.clone());
                        let has_err = !self.last_run_errors.trim().is_empty();
                        let ai_frame = match self.custom_ai_bg {
                            Some([r, g, b]) => egui::Frame::none()
                                .fill(Color32::from_rgb(r, g, b))
                                .rounding(6.0)
                                .inner_margin(Margin::same(4.0)),
                            None => egui::Frame::none(),
                        };
                        ai_frame.show(ui, |ui| {
                            ai_action = ai_assistant::draw_ai_chat_panel(
                                ui,
                                &mut self.ai,
                                has_file,
                                active_name.as_deref(),
                                has_err,
                                is_dark,
                                editor_font,
                                &self.border_cfg,
                            );
                        });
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
                                *jump_to_line = Some(ln);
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
                                Color32::from_rgb(15, 19, 26)
                            } else {
                                Color32::from_rgb(248, 250, 252)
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
                    // After execution finishes, blink the cursor at the exact end of actual program output
                    // (before the `=== Code Execution ... ===` banner). If the program produced NO output
                    // at all (only Info status lines), do NOT show any cursor after execution.
                    let post_cursor_idx: Option<usize> = if !self.running && self.output_blink_cursor {
                        self.output
                            .iter()
                            .rposition(|(t, k)| !matches!(k, Kind::Info) && !t.is_empty())
                    } else {
                        None
                    };
                    let show_post_cursor = post_cursor_idx.is_some();
                    let show_live_cursor = self.running && self.console_focused;
                    let blink_on = if show_post_cursor || show_live_cursor {
                        ctx.request_repaint_after(Duration::from_millis(480));
                        ((ctx.input(|i| i.time) * 2.0) as i64) % 2 == 0
                    } else {
                        false
                    };
                    let cursor_fmt = TextFormat {
                        font_id: output_font.clone(),
                        color: if blink_on { col_input } else { Color32::TRANSPARENT },
                        ..Default::default()
                    };

                    for (idx, (text, kind)) in self.output.iter().enumerate() {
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
                        if post_cursor_idx == Some(idx) {
                            job.append("▌", 0.0, cursor_fmt.clone());
                        }
                    }

                    if self.running && !self.input_buf.is_empty() {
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
                    if show_live_cursor {
                        job.append("▌", 0.0, cursor_fmt);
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

        ai_action
    }
}
