//! AI Assistant Settings UI panel (provider selection, API keys, model picker, automation).

use super::client::clean_api_key;
use super::{AiProvider, AiSettingsOut, AiState, StatusTone};
use eframe::egui::{self, vec2, Color32, Margin, RichText, Stroke};

// ───────────────────────────── Settings UI Section ─────────────────────────────

/// Draws the redesigned AI Assistant configuration tab inside the Settings window.
pub fn draw_ai_settings_ui(
    ui: &mut egui::Ui,
    ai: &mut AiState,
    is_dark: bool,
    show_provider: bool,
    show_models: bool,
    show_automation: bool,
) -> AiSettingsOut {
    let mut out = AiSettingsOut::default();

    let (card_bg, card_border, muted_col, accent_blue) = if is_dark {
        (
            Color32::from_rgb(28, 32, 42),
            Color32::from_rgb(48, 55, 70),
            Color32::from_rgb(148, 158, 174),
            Color32::from_rgb(56, 130, 246),
        )
    } else {
        (
            Color32::from_rgb(248, 250, 253),
            Color32::from_rgb(214, 220, 232),
            Color32::from_rgb(100, 110, 126),
            Color32::from_rgb(37, 99, 235),
        )
    };

    // ── Status Banner ──
    let (status_txt, tone) = ai.status_summary();
    let (pill_bg, pill_stroke, pill_fg) = match tone {
        StatusTone::Ok => {
            if is_dark {
                (
                    Color32::from_rgb(22, 52, 36),
                    Color32::from_rgb(46, 130, 78),
                    Color32::from_rgb(130, 232, 160),
                )
            } else {
                (
                    Color32::from_rgb(232, 250, 238),
                    Color32::from_rgb(72, 170, 102),
                    Color32::from_rgb(20, 118, 52),
                )
            }
        }
        StatusTone::Warn => {
            if is_dark {
                (
                    Color32::from_rgb(54, 42, 20),
                    Color32::from_rgb(175, 128, 42),
                    Color32::from_rgb(245, 202, 112),
                )
            } else {
                (
                    Color32::from_rgb(255, 247, 224),
                    Color32::from_rgb(215, 162, 45),
                    Color32::from_rgb(145, 92, 8),
                )
            }
        }
        StatusTone::Err => {
            if is_dark {
                (
                    Color32::from_rgb(62, 26, 30),
                    Color32::from_rgb(185, 68, 72),
                    Color32::from_rgb(250, 135, 135),
                )
            } else {
                (
                    Color32::from_rgb(255, 236, 236),
                    Color32::from_rgb(210, 82, 82),
                    Color32::from_rgb(175, 32, 32),
                )
            }
        }
    };

    egui::Frame::none()
        .fill(pill_bg)
        .stroke(Stroke::new(1.0_f32, pill_stroke))
        .rounding(8.0)
        .inner_margin(Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(status_txt).small().strong().color(pill_fg));
        });

    ui.add_space(10.0);

    // ── Card 1: Provider & Credentials ──
    if show_provider {
    egui::Frame::none()
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, card_border))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Provider & Authentication").size(14.5).strong());
            ui.add_space(6.0);

            // Quick provider pills
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for p in AiProvider::QUICK_PICKS {
                    let sel = ai.config.provider == p
                        || (ai.config.provider == AiProvider::AutoDetect
                            && ai.config.effective_provider() == Some(p));
                    let has_saved = ai.config.saved_keys.contains_key(p.as_str());
                    let lbl = if has_saved {
                        format!("{} *", p.short_label())
                    } else {
                        p.short_label().to_string()
                    };
                    if ui
                        .selectable_label(sel, RichText::new(lbl).small())
                        .clicked()
                    {
                        ai.config.provider = p;
                        ai.config.load_key_for_provider(p);
                        ai.config.model = p.default_model().to_string();
                        ai.fetched_models = ai
                            .config
                            .cached_models
                            .get(p.as_str())
                            .cloned()
                            .unwrap_or_default();
                        ai.model_filter.clear();
                        ai.models_status = if ai.fetched_models.is_empty() {
                            String::new()
                        } else {
                            format!("{} saved model(s) loaded.", ai.fetched_models.len())
                        };
                        ai.test_result = None;
                        ai.local_server_online = None;
                        out.changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("All Providers:").strong());
                let prev = ai.config.provider;
                egui::ComboBox::from_id_salt("ai_provider_combo")
                    .selected_text(ai.config.provider.label())
                    .width(290.0)
                    .show_ui(ui, |ui| {
                        for p in AiProvider::ALL {
                            ui.selectable_value(&mut ai.config.provider, p, p.label());
                        }
                    });
                if ai.config.provider != prev {
                    let next_p = ai.config.provider;
                    if next_p != AiProvider::AutoDetect {
                        ai.config.load_key_for_provider(next_p);
                        ai.config.model = next_p.default_model().to_string();
                    }
                    let slot = ai
                        .config
                        .effective_provider()
                        .unwrap_or(next_p)
                        .as_str()
                        .to_string();
                    ai.fetched_models = ai
                        .config
                        .cached_models
                        .get(&slot)
                        .cloned()
                        .unwrap_or_default();
                    ai.model_filter.clear();
                    ai.models_status = if ai.fetched_models.is_empty() {
                        String::new()
                    } else {
                        format!("{} saved model(s) loaded.", ai.fetched_models.len())
                    };
                    ai.test_result = None;
                    ai.local_server_online = None;
                    out.changed = true;
                    if next_p.is_local() || (ai.fetched_models.is_empty() && !ai.config.api_key.trim().is_empty()) {
                        out.fetch_models = true;
                    }
                }
            });

            let resolved = ai.config.effective_provider();
            let active_prov = resolved.unwrap_or(ai.config.provider);

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("API Key:").strong());
                ui.add_space(4.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut ai.config.api_key)
                        .password(!ai.show_key)
                        .hint_text(active_prov.key_hint())
                        .desired_width((ui.available_width() - 122.0).max(130.0)),
                );
                let enter_in_key = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if r.changed() {
                    ai.test_result = None;
                }
                if ui
                    .small_button(if ai.show_key { "Hide" } else { "Show" })
                    .clicked()
                {
                    ai.show_key = !ai.show_key;
                }
                let can_save_key = !ai.config.api_key.trim().is_empty() || ai.config.provider.is_local();
                let save_clicked = ui
                    .add_enabled(
                        can_save_key,
                        egui::Button::new(
                            RichText::new("Save")
                                .small()
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(34, 139, 64))
                        .rounding(5.0),
                    )
                    .on_hover_text("Save API key and automatically fetch available models")
                    .clicked();
                if save_clicked || (enter_in_key && can_save_key) {
                    let was_saved = ai.config.is_current_key_saved();
                    ai.config.save_current_key();
                    out.changed = true;
                    let slot = ai
                        .config
                        .effective_provider()
                        .unwrap_or(active_prov)
                        .as_str()
                        .to_string();
                    if let Some(cached) = ai.config.cached_models.get(&slot) {
                        if ai.fetched_models.is_empty() {
                            ai.fetched_models = cached.clone();
                        }
                    }
                    // Automatically fetch & store all models when a new/first API key is entered
                    if (!was_saved || ai.fetched_models.is_empty()) && !ai.fetching_models {
                        out.fetch_models = true;
                    }
                }
            });
            if ai.config.is_current_key_saved()
            {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(format!("Saved ({}) — stored in ai_credentials.dat", active_prov.short_label()))
                        .small()
                        .strong()
                        .color(if is_dark {
                            Color32::from_rgb(130, 232, 160)
                        } else {
                            Color32::from_rgb(20, 130, 55)
                        }),
                );
            } else if !ai.config.api_key.trim().is_empty() {
                ui.add_space(3.0);
                ui.label(
                    RichText::new("Unsaved — click Save to store provider and API key")
                        .small()
                        .color(if is_dark {
                            Color32::from_rgb(245, 200, 105)
                        } else {
                            Color32::from_rgb(175, 110, 12)
                        }),
                );
            }
            let cleaned_k = clean_api_key(&ai.config.api_key);
            if !cleaned_k.is_empty() {
                let expected_prefix = match active_prov {
                    AiProvider::Nvidia => Some(("nvapi-", "build.nvidia.com")),
                    AiProvider::Gemini => Some(("AIza", "aistudio.google.com")),
                    AiProvider::Groq => Some(("gsk_", "console.groq.com")),
                    AiProvider::Claude => Some(("sk-ant-", "console.anthropic.com")),
                    AiProvider::OpenRouter => Some(("sk-or-", "openrouter.ai")),
                    _ => None,
                };
                if let Some((pfx, site)) = expected_prefix {
                    if !cleaned_k.starts_with(pfx) {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!(
                                "Warning: {} keys normally start with '{pfx}' (get one from {site}).",
                                active_prov.short_label()
                            ))
                            .small()
                            .color(Color32::from_rgb(245, 130, 115)),
                        );
                    }
                }
            }

            if matches!(
                ai.config.provider,
                AiProvider::Custom | AiProvider::Ollama | AiProvider::LmStudio
            ) {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Base URL:").strong());
                    let hint = match ai.config.provider {
                        AiProvider::Ollama => "http://localhost:11434/v1/chat/completions",
                        AiProvider::LmStudio => "http://localhost:1234/v1/chat/completions",
                        _ => "https://your-api-host/v1/chat/completions",
                    };
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut ai.config.custom_url)
                                .hint_text(hint)
                                .desired_width(ui.available_width().max(180.0)),
                        )
                        .changed()
                    {
                        ai.test_result = None;
                        out.changed = true;
                    }
                });
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let can_fetch = ai.config.has_credentials() && !ai.fetching_models;
                if ui
                    .add_enabled(
                        can_fetch,
                        egui::Button::new(
                            RichText::new(if ai.fetching_models {
                                "Fetching Models..."
                            } else {
                                "Refresh Models from Provider"
                            })
                            .small()
                            .color(Color32::WHITE),
                        )
                        .fill(accent_blue)
                        .rounding(5.0),
                    )
                    .on_hover_text("Query the provider's live API for every model available on your account")
                    .clicked()
                {
                    out.fetch_models = true;
                }

                let can_test = ai.config.has_credentials() && !ai.testing_connection;
                if ui
                    .add_enabled(
                        can_test,
                        egui::Button::new(
                            RichText::new(if ai.testing_connection {
                                "Testing..."
                            } else {
                                "Test Connection"
                            })
                            .small(),
                        )
                        .rounding(5.0),
                    )
                    .clicked()
                {
                    out.test_connection = true;
                }
            });

            if let Some((ok, msg)) = &ai.test_result {
                ui.add_space(4.0);
                let col = if *ok {
                    if is_dark {
                        Color32::from_rgb(130, 232, 160)
                    } else {
                        Color32::from_rgb(20, 125, 55)
                    }
                } else if is_dark {
                    Color32::from_rgb(248, 130, 130)
                } else {
                    Color32::from_rgb(185, 35, 35)
                };
                ui.label(RichText::new(msg).small().color(col));
            }
        });

    ui.add_space(10.0);
    }

    // ── Card 2: Model Selection (Curated + Live Fetched Models) ──
    if show_models {
    egui::Frame::none()
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, card_border))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let active_prov = ai.config.effective_provider().unwrap_or(ai.config.provider);
            let presets = active_prov.preset_models();
            let total_available = if ai.fetched_models.is_empty() {
                presets.len()
            } else {
                ai.fetched_models.len()
            };

            ui.horizontal(|ui| {
                ui.label(RichText::new("Model Selection").size(14.5).strong());
                ui.label(
                    RichText::new(format!("({} models)", total_available))
                        .small()
                        .color(muted_col),
                );
            });
            ui.add_space(4.0);

            // Active model indicator + direct searchable model picker (always clickable & filterable)
            let cur_model = ai.config.effective_model();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Active Model:").small().color(muted_col));
                ui.label(
                    RichText::new(&cur_model)
                        .small()
                        .strong()
                        .monospace()
                        .color(accent_blue),
                );
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ai.model_filter)
                        .hint_text("Search models (e.g. flash, coder, 70b, claude, free)...")
                        .desired_width((ui.available_width() - 52.0).max(180.0)),
                );
                if !ai.model_filter.is_empty() && ui.small_button("Clear").clicked() {
                    ai.model_filter.clear();
                }
            });
            ui.add_space(4.0);

            let q = ai.model_filter.trim().to_lowercase();
            let list_bg = if is_dark {
                Color32::from_rgb(18, 22, 30)
            } else {
                Color32::from_rgb(255, 255, 255)
            };
            egui::Frame::none()
                .fill(list_bg)
                .stroke(Stroke::new(1.0_f32, card_border))
                .rounding(6.0)
                .inner_margin(Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_salt("ai_searchable_model_list")
                        .max_height(155.0)
                        .show(ui, |ui| {
                            let mut shown = 0usize;
                            if !ai.fetched_models.is_empty() {
                                let matching_live: Vec<&String> = ai
                                    .fetched_models
                                    .iter()
                                    .filter(|m| q.is_empty() || m.to_lowercase().contains(&q))
                                    .collect();
                                if !matching_live.is_empty() {
                                    ui.label(
                                        RichText::new(format!(
                                            "Saved / Live Models ({})",
                                            matching_live.len()
                                        ))
                                        .small()
                                        .strong()
                                        .color(accent_blue),
                                    );
                                    for m in matching_live {
                                        shown += 1;
                                        let sel = cur_model == *m;
                                        if ui
                                            .selectable_label(
                                                sel,
                                                RichText::new(m).monospace().size(12.5),
                                            )
                                            .clicked()
                                        {
                                            ai.config.model = m.clone();
                                            out.changed = true;
                                        }
                                    }
                                    ui.add_space(4.0);
                                    ui.separator();
                                    ui.add_space(2.0);
                                }
                            }

                            let matching_presets: Vec<&(&str, &str)> = presets
                                .iter()
                                .filter(|(id, desc)| {
                                    q.is_empty()
                                        || id.to_lowercase().contains(&q)
                                        || desc.to_lowercase().contains(&q)
                                })
                                .collect();
                            if !matching_presets.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "Recommended for {}",
                                        active_prov.short_label()
                                    ))
                                    .small()
                                    .strong()
                                    .color(muted_col),
                                );
                                for (id, desc) in matching_presets {
                                    shown += 1;
                                    let sel = cur_model == *id;
                                    let lbl = format!("{id}  —  {desc}");
                                    if ui
                                        .selectable_label(sel, RichText::new(lbl).size(12.5))
                                        .clicked()
                                    {
                                        ai.config.model = (*id).to_string();
                                        out.changed = true;
                                    }
                                }
                            }

                            if shown == 0 {
                                ui.label(
                                    RichText::new("No matching models found. Try a different search or enter a Custom ID below.")
                                        .small()
                                        .color(muted_col),
                                );
                            }
                        });
                });

            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label("Custom ID:  ");
                let hint = format!("Default: {}", active_prov.default_model());
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut ai.config.model)
                            .hint_text(hint)
                            .desired_width(ui.available_width().max(180.0)),
                    )
                    .changed()
                {
                    out.changed = true;
                }
            });

            if !ai.models_status.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&ai.models_status).small().color(muted_col));
            }
        });

    ui.add_space(10.0);
    }

    // ── Card 3: Coding Automation ──
    if show_automation {
    egui::Frame::none()
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, card_border))
        .rounding(8.0)
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Coding Automation").size(14.5).strong());
            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut ai.config.auto_fill,
                    "Auto-fill & format active C file from AI code replies",
                )
                .changed()
            {
                out.changed = true;
            }
            if ui
                .checkbox(
                    &mut ai.config.auto_explain_errors,
                    "Auto-explain compiler & runtime errors in AI chat",
                )
                .changed()
            {
                out.changed = true;
            }
            if ui
                .checkbox(
                    &mut ai.config.auto_fix_errors,
                    "Auto-rectify active C file when compiler/runtime errors occur",
                )
                .changed()
            {
                out.changed = true;
            }
        });
    }

    out
}

