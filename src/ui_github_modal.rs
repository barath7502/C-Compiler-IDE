// ───────────────────────────── GitHub & Publish Modals ─────────────────────────────

impl App {
    fn draw_github_modals(
        &mut self,
        ctx: &egui::Context,
        is_dark: bool,
        accent_col: Color32,
        compiler_missing: bool,
        actions: &mut GithubModalActions,
    ) {
        let screen_rect = ctx.screen_rect();
        let screen_w = screen_rect.width().max(640.0);
        // ── GITHUB POPUP WINDOW (VS Code-style sidebar + card layout matching Settings) ──
        if self.github_open && self.git_installed && !compiler_missing {
            let mut open = self.github_open;
            let mut close_clicked = false;
            let win_w = (screen_w - 80.0).clamp(620.0, 840.0);
            let content_h = (screen_rect.height() * 0.62).clamp(340.0, 500.0);
            let sidebar_w = 168.0_f32;
            let pane_w = (win_w - sidebar_w - 36.0).max(380.0);
            let pal = SettingsPalette::new(is_dark, accent_col);

            show_modal_backdrop(ctx, "github_modal_backdrop", if is_dark { 145 } else { 85 });

            egui::Window::new(RichText::new("GitHub").size(15.5).strong())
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
                        let gh_q_snapshot = self.github_search.clone();
                        let gh_searching_pre = !gh_q_snapshot.trim().is_empty();
                        let gh_card_keywords = [
                            "account connect sign in disconnect github remote repositories",
                            "repositories local git repo folder switch open",
                            "clone repository remote url destination folder browse",
                            "publish commit push changes branch message",
                            "publish mode auto publish automatic save push",
                            "file types extensions c cpp exe text images videos pdf never publish exclude",
                            "git logs output console terminal history",
                        ];
                        let gh_match_count = if gh_searching_pre {
                            Some(
                                gh_card_keywords
                                    .iter()
                                    .filter(|kw| search_matches(&gh_q_snapshot, kw))
                                    .count(),
                            )
                        } else {
                            None
                        };
                        draw_modal_search_bar(
                            ui,
                            &pal,
                            &mut self.github_search,
                            "Search GitHub (account, clone, repo, publish, commit, auto-publish, logs)...",
                            win_w,
                            gh_match_count,
                        );
                        ui.add_space(8.0);

                        let q_text = self.github_search.clone();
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
                                    (GithubTab::Account, "Account"),
                                    (GithubTab::Repositories, "Repositories"),
                                    (GithubTab::Publish, "Publish & Files"),
                                    (GithubTab::Logs, "Git Logs"),
                                ],
                                &mut self.github_tab,
                                searching,
                                &mut self.github_search,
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
                                            .id_salt("github_popup_scroll")
                                            .max_height(content_h - 24.0)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                ui.vertical(|ui| {
                                                    ui.set_width((pane_w - 36.0).max(320.0));
                                                    let show_account = searching || self.github_tab == GithubTab::Account;
                                                    let show_repos = searching || self.github_tab == GithubTab::Repositories;
                                                    let show_publish = searching || self.github_tab == GithubTab::Publish;
                                                    let show_logs = searching || self.github_tab == GithubTab::Logs;
                                                    let mut any_shown = false;

                                                    // ══════════════════ ACCOUNT ══════════════════
                                                    if show_account {
                                                        if matches_q("account connect sign in disconnect github remote repositories") {
                                                            any_shown = true;
                                                            settings_card(
                                                                ui,
                                                                &pal,
                                                                "GitHub Account",
                                                                "Connect your GitHub account via browser sign-in to browse and clone repositories.",
                                                                |ui| {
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
                                                                                        actions.do_gh_disconnect = true;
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
                                                                                        actions.do_refresh_repos = true;
                                                                                    }
                                                                                },
                                                                            );
                                                                        } else {
                                                                            ui.label(
                                                                                RichText::new("Not connected to GitHub")
                                                                                    .strong()
                                                                                    .color(pal.muted_col),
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
                                                                                        actions.do_auth = true;
                                                                                    }
                                                                                },
                                                                            );
                                                                        }
                                                                    });

                                                                    if self.gh_connected {
                                                                        ui.add_space(8.0);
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
                                                                                .color(pal.muted_col),
                                                                            );
                                                                        } else {
                                                                            ui.add(
                                                                                egui::TextEdit::singleline(&mut self.repo_filter)
                                                                                    .hint_text("Filter your GitHub repositories...")
                                                                                    .desired_width(f32::INFINITY),
                                                                            );
                                                                            ui.add_space(4.0);
                                                                            let rq = self.repo_filter.trim().to_lowercase();
                                                                            egui::ScrollArea::vertical()
                                                                                .max_height(180.0)
                                                                                .id_salt("gh_popup_remote_repos")
                                                                                .show(ui, |ui| {
                                                                                    for (name, url) in &self.remote_repos {
                                                                                        if !rq.is_empty()
                                                                                            && !name.to_lowercase().contains(&rq)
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
                                                                                            actions.clone_remote_url = Some(url.clone());
                                                                                        }
                                                                                    }
                                                                                });
                                                                        }
                                                                    }
                                                                },
                                                            );
                                                        }
                                                    }

                                                    // ══════════════════ REPOSITORIES ══════════════════
                                                    if show_repos {
                                                        if matches_q("clone repository url local detected destination folder browse") {
                                                            any_shown = true;
                                                            if !self.detected_repos.is_empty() {
                                                                settings_card(
                                                                    ui,
                                                                    &pal,
                                                                    "Local Repositories",
                                                                    "Auto-detected Git repositories on your machine. Click to open.",
                                                                    |ui| {
                                                                        ui.horizontal_wrapped(|ui| {
                                                                            for repo in &self.detected_repos {
                                                                                let is_cur = self.root.as_ref() == Some(repo);
                                                                                let lbl = format!("{}", file_name(repo));
                                                                                if ui.selectable_label(is_cur, lbl).clicked() && !is_cur {
                                                                                    actions.select_detected_repo = Some(repo.clone());
                                                                                }
                                                                            }
                                                                        });
                                                                    },
                                                                );
                                                            }

                                                            settings_card(
                                                                ui,
                                                                &pal,
                                                                "Clone by URL",
                                                                "Clone any public or authorized GitHub repository into your workspace.",
                                                                |ui| {
                                                                    ui.horizontal(|ui| {
                                                                        let r = ui.add(
                                                                            egui::TextEdit::singleline(&mut self.gh_url_input)
                                                                                .hint_text("https://github.com/username/repo")
                                                                                .desired_width((ui.available_width() - 82.0).max(160.0)),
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
                                                                                    egui::Button::new(
                                                                                        RichText::new(if self.cloning {
                                                                                            "Cloning..."
                                                                                        } else {
                                                                                            "Clone"
                                                                                        })
                                                                                        .color(Color32::WHITE),
                                                                                    )
                                                                                    .fill(pal.accent_col)
                                                                                    .rounding(5.0),
                                                                                )
                                                                                .clicked()
                                                                        {
                                                                            actions.clone_remote_url =
                                                                                Some(self.gh_url_input.trim().to_string());
                                                                        }
                                                                    });
                                                                    ui.add_space(6.0);
                                                                    ui.horizontal(|ui| {
                                                                        ui.label(RichText::new("Destination:").small().strong());
                                                                        ui.label(
                                                                            RichText::new(self.clone_dest.display().to_string())
                                                                                .small()
                                                                                .monospace()
                                                                                .color(pal.muted_col),
                                                                        );
                                                                        ui.with_layout(
                                                                            egui::Layout::right_to_left(egui::Align::Center),
                                                                            |ui| {
                                                                                if ui.small_button("Browse").clicked() {
                                                                                    actions.browse_dest = true;
                                                                                }
                                                                            },
                                                                        );
                                                                    });
                                                                },
                                                            );
                                                        }
                                                    }

                                                    // ══════════════════ PUBLISH & FILES ══════════════════
                                                    if show_publish {
                                                        if matches_q("publish commit message auto-publish files extensions never exclude") {
                                                            any_shown = true;
                                                            settings_card(
                                                                ui,
                                                                &pal,
                                                                "Commit & Publish",
                                                                "Push project changes to GitHub or enable automatic publishing after saving.",
                                                                |ui| {
                                                                    ui.label(RichText::new("Commit message").small().strong());
                                                                    ui.add_space(2.0);
                                                                    ui.add(
                                                                        egui::TextEdit::singleline(&mut self.commit_msg)
                                                                            .hint_text("Update project files")
                                                                            .desired_width(f32::INFINITY),
                                                                    );
                                                                    ui.add_space(8.0);
                                                                    ui.horizontal_wrapped(|ui| {
                                                                        let btn_txt = if self.publishing {
                                                                            "Publishing..."
                                                                        } else {
                                                                            "Publish All"
                                                                        };
                                                                        if self.is_online {
                                                                            ui.add_enabled_ui(!self.publishing, |ui| {
                                                                                if ui
                                                                                    .add(
                                                                                        egui::Button::new(
                                                                                            RichText::new(btn_txt).color(Color32::WHITE),
                                                                                        )
                                                                                        .fill(pal.accent_col)
                                                                                        .rounding(5.0),
                                                                                    )
                                                                                    .clicked()
                                                                                {
                                                                                    actions.do_publish = true;
                                                                                }
                                                                                if ui
                                                                                    .add(
                                                                                        egui::Button::new("Select & Publish...")
                                                                                            .rounding(5.0),
                                                                                    )
                                                                                    .on_hover_text("Pick specific files to publish to GitHub")
                                                                                    .clicked()
                                                                                {
                                                                                    self.github_open = false;
                                                                                    actions.do_select_publish = true;
                                                                                }
                                                                            });
                                                                        } else {
                                                                            let muted_fill = if is_dark {
                                                                                Color32::from_rgb(64, 68, 76)
                                                                            } else {
                                                                                Color32::from_rgb(205, 209, 216)
                                                                            };
                                                                            if ui
                                                                                .add(
                                                                                    egui::Button::new(
                                                                                        RichText::new(btn_txt).color(pal.muted_col),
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
                                                                            .checkbox(&mut self.auto_publish, "Auto-publish after save")
                                                                            .on_hover_text("Publish automatically a few seconds after every save")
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
                                                                },
                                                            );

                                                            settings_card(
                                                                ui,
                                                                &pal,
                                                                "File Publishing Filters",
                                                                "Choose which file types are included when publishing to GitHub.",
                                                                |ui| {
                                                                    let mut settings_changed = false;
                                                                    ui.horizontal_wrapped(|ui| {
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.c_cpp, "C/C++ & Headers")
                                                                            .on_hover_text(".c, .h, .cpp, .hpp, .cc, .hh")
                                                                            .changed();
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.text_docs, "Text & Docs")
                                                                            .on_hover_text(".txt, .md, .json, .csv, .xml, .yaml, .ini, .toml")
                                                                            .changed();
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.images, "Images")
                                                                            .on_hover_text(".png, .jpg, .jpeg, .gif, .bmp, .webp, .svg, .ico")
                                                                            .changed();
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.pdfs, "PDFs")
                                                                            .on_hover_text(".pdf")
                                                                            .changed();
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.videos, "Videos")
                                                                            .on_hover_text(".mp4, .mkv, .avi, .mov, .webm")
                                                                            .changed();
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.executables, "Executables")
                                                                            .on_hover_text(".exe, .out, .dll, .so")
                                                                            .changed();
                                                                        settings_changed |= ui
                                                                            .checkbox(&mut self.publish_settings.other_project, "Other Project Files")
                                                                            .on_hover_text(".py, .rs, .js, .html, .css, Makefile, CMakeLists.txt, .sh, .bat, .zip, etc.")
                                                                            .changed();
                                                                    });
                                                                    ui.add_space(6.0);
                                                                    ui.horizontal(|ui| {
                                                                        ui.label(RichText::new("Extra extensions:").small().color(pal.muted_col));
                                                                        if ui
                                                                            .add(
                                                                                egui::TextEdit::singleline(
                                                                                    &mut self.publish_settings.custom_exts,
                                                                                )
                                                                                .hint_text("e.g. sql, bin, dat")
                                                                                .desired_width(200.0),
                                                                            )
                                                                            .changed()
                                                                        {
                                                                            settings_changed = true;
                                                                        }
                                                                    });
                                                                    if settings_changed {
                                                                        self.save_config();
                                                                    }

                                                                    if !self.never_publish.is_empty() {
                                                                        ui.add_space(8.0);
                                                                        ui.label(
                                                                            RichText::new(format!(
                                                                                "Never Publish ({} excluded):",
                                                                                self.never_publish.len()
                                                                            ))
                                                                            .small()
                                                                            .strong()
                                                                            .color(if is_dark {
                                                                                Color32::from_rgb(240, 155, 130)
                                                                            } else {
                                                                                Color32::from_rgb(175, 70, 40)
                                                                            }),
                                                                        );
                                                                        let mut re_enable: Option<String> = None;
                                                                        egui::ScrollArea::vertical()
                                                                            .id_salt("never_publish_list")
                                                                            .max_height(80.0)
                                                                            .show(ui, |ui| {
                                                                                for key in &self.never_publish {
                                                                                    ui.horizontal(|ui| {
                                                                                        ui.label(RichText::new(format!("⊘ {key}")).small().weak());
                                                                                        if ui
                                                                                            .small_button("Allow")
                                                                                            .on_hover_text("Re-enable publishing for this item")
                                                                                            .clicked()
                                                                                        {
                                                                                            re_enable = Some(key.clone());
                                                                                        }
                                                                                    });
                                                                                }
                                                                            });
                                                                        if let Some(k) = re_enable {
                                                                            self.never_publish.remove(&k);
                                                                            self.save_config();
                                                                            self.status = format!("Re-enabled publishing for {k}");
                                                                        }
                                                                    }
                                                                },
                                                            );
                                                        }
                                                    }

                                                    // ══════════════════ GIT LOGS ══════════════════
                                                    if show_logs {
                                                        if matches_q("git logs output history clear command") {
                                                            any_shown = true;
                                                            settings_card(
                                                                ui,
                                                                &pal,
                                                                "Git Command Logs",
                                                                "Inspect output from Git clone, pull, commit, and push operations.",
                                                                |ui| {
                                                                    ui.horizontal(|ui| {
                                                                        if ui.checkbox(&mut self.show_git_logs, "Show Git Logs").changed() {
                                                                            self.save_config();
                                                                        }
                                                                        if !self.git_log.is_empty() {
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
                                                                    ui.add_space(6.0);
                                                                    if !self.show_git_logs {
                                                                        ui.label(
                                                                            RichText::new("Enable \"Show Git Logs\" above to view Git command output.")
                                                                                .small()
                                                                                .color(pal.muted_col),
                                                                        );
                                                                    } else if self.git_log.is_empty() {
                                                                        ui.label(
                                                                            RichText::new("No Git log entries yet.")
                                                                                .small()
                                                                                .color(pal.muted_col),
                                                                        );
                                                                    } else {
                                                                        egui::Frame::none()
                                                                            .fill(if is_dark {
                                                                                Color32::from_rgb(15, 18, 24)
                                                                            } else {
                                                                                Color32::from_rgb(248, 250, 253)
                                                                            })
                                                                            .stroke(Stroke::new(1.0_f32, pal.border_col))
                                                                            .rounding(6.0)
                                                                            .inner_margin(Margin::same(8.0))
                                                                            .show(ui, |ui| {
                                                                                egui::ScrollArea::vertical()
                                                                                    .max_height(240.0)
                                                                                    .stick_to_bottom(true)
                                                                                    .id_salt("git_log")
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
                                                                },
                                                            );
                                                        }
                                                    }

                                                    if !any_shown {
                                                        draw_empty_search_state(
                                                            ui,
                                                            &pal,
                                                            "GitHub options",
                                                            &self.github_search,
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
                            let status_lbl = if self.gh_connected && !self.gh_username.is_empty() {
                                format!("@{}  •  {}", self.gh_username, if self.is_online { "Online" } else { "Offline" })
                            } else if self.is_online {
                                "Online".to_string()
                            } else {
                                "Offline".to_string()
                            };
                            ui.label(RichText::new(status_lbl).small().color(pal.muted_col));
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
            self.github_open = open && !close_clicked;
        }

        // ── SELECT & PUBLISH MODAL ──
        if self.select_publish_open {
            let (card_bg, card_border, muted_col, accent_blue) = if is_dark {
                (
                    Color32::from_rgb(28, 32, 42),
                    Color32::from_rgb(48, 55, 70),
                    Color32::from_rgb(152, 162, 178),
                    Color32::from_rgb(45, 125, 218),
                )
            } else {
                (
                    Color32::from_rgb(248, 250, 253),
                    Color32::from_rgb(214, 220, 232),
                    Color32::from_rgb(95, 105, 122),
                    Color32::from_rgb(26, 108, 206),
                )
            };

            show_modal_backdrop(ctx, "select_publish_backdrop", 145);

            let mut open = self.select_publish_open;
            let mut close_now = false;
            let win_w = (screen_w - 48.0).clamp(400.0, 540.0);
            egui::Window::new(RichText::new("Select & Publish Files").size(16.0).strong())
                .open(&mut open)
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(win_w);
                    ui.label(
                        RichText::new(format!(
                            "Active types: {}  |  Never Publish excluded: {}",
                            self.publish_settings.summary_label(),
                            self.never_publish.len()
                        ))
                        .small()
                        .color(muted_col),
                    );
                    ui.add_space(6.0);

                    let total = self.select_publish_files.len();
                    let selected_count = self
                        .select_publish_files
                        .iter()
                        .filter(|(_, checked)| *checked)
                        .count();

                    ui.horizontal(|ui| {
                        if ui.small_button("Select All").clicked() {
                            for (_, c) in &mut self.select_publish_files {
                                *c = true;
                            }
                        }
                        if ui.small_button("Clear All").clicked() {
                            for (_, c) in &mut self.select_publish_files {
                                *c = false;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{selected_count} / {total} selected"))
                                    .small()
                                    .strong(),
                            );
                        });
                    });
                    ui.add_space(4.0);

                    ui_card_frame(card_bg, card_border, 8.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if self.select_publish_files.is_empty() {
                                ui.label(
                                    RichText::new(
                                        "No eligible files found. Enable more file types in GitHub settings or check Never Publish exclusions.",
                                    )
                                    .small()
                                    .color(muted_col),
                                );
                            } else {
                                let root_ref = self.root.as_deref();
                                egui::ScrollArea::vertical()
                                    .id_salt("select_publish_scroll")
                                    .auto_shrink([false, false])
                                    .max_height(220.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        for (path, checked) in &mut self.select_publish_files {
                                            let display_name = root_ref
                                                .and_then(|r| path.strip_prefix(r).ok())
                                                .map(|rel| rel.to_string_lossy().replace('\\', "/"))
                                                .unwrap_or_else(|| file_name(path));
                                            let icon = file_icon_for(path);
                                            ui.checkbox(
                                                checked,
                                                format!("{icon} {display_name}"),
                                            );
                                        }
                                    });
                            }
                        });

                    ui.add_space(6.0);
                    ui.label(RichText::new("Commit message").small().strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.commit_msg)
                            .hint_text("Update selected files")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let can_go = selected_count > 0 && self.is_online && !self.publishing;
                            ui.add_enabled_ui(can_go, |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(format!(
                                                "Publish Selected ({selected_count})"
                                            ))
                                            .color(Color32::WHITE),
                                        )
                                        .fill(accent_blue)
                                        .rounding(5.0)
                                        .min_size(vec2(140.0, 28.0)),
                                    )
                                    .clicked()
                                {
                                    let chosen: Vec<PathBuf> = self
                                        .select_publish_files
                                        .iter()
                                        .filter(|(_, c)| *c)
                                        .map(|(p, _)| p.clone())
                                        .collect();
                                    if !chosen.is_empty() {
                                        actions.do_publish_selected = Some(chosen);
                                        close_now = true;
                                    }
                                }
                            });
                            if ui
                                .add(
                                    egui::Button::new("Cancel")
                                        .rounding(5.0)
                                        .min_size(vec2(72.0, 28.0)),
                                )
                                .clicked()
                            {
                                close_now = true;
                            }
                        });
                    });
                });
            self.select_publish_open = open && !close_now;
        }

    }
}
