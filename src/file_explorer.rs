fn normalize_exclude_key(root: Option<&Path>, path: &Path) -> String {
    if let Some(r) = root {
        if let Ok(rel) = path.strip_prefix(r) {
            return rel.to_string_lossy().replace('\\', "/").to_lowercase();
        }
    }
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn is_path_never_publish(never: &BTreeSet<String>, root: Option<&Path>, path: &Path) -> bool {
    if never.is_empty() {
        return false;
    }
    let key = normalize_exclude_key(root, path);
    if never.contains(&key) {
        return true;
    }
    let abs_key = path.to_string_lossy().replace('\\', "/").to_lowercase();
    if never.contains(&abs_key) {
        return true;
    }
    for excl in never {
        let prefix = format!("{excl}/");
        if key.starts_with(&prefix) || abs_key.starts_with(&prefix) {
            return true;
        }
    }
    false
}

fn is_path_pinned(pinned: &BTreeSet<String>, root: Option<&Path>, path: &Path) -> bool {
    if pinned.is_empty() {
        return false;
    }
    let key = normalize_exclude_key(root, path);
    pinned.contains(&key)
        || pinned.contains(&path.to_string_lossy().replace('\\', "/").to_lowercase())
}

fn file_icon_for(path: &Path) -> &'static str {
    let ext = file_ext_lower(path);
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => "🖼",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "🎬",
        "pdf" => "📕",
        "csv" | "tsv" => "📊",
        "txt" | "md" | "log" => "📝",
        "json" | "toml" | "yaml" | "yml" | "xml" | "ini" => "📋",
        "exe" | "out" | "bin" | "dll" => "⚙",
        _ => "📄",
    }
}

/// Crisp vector-painted pin icon for pinned files.
fn paint_pin_icon_at(p: &egui::Painter, c: Pos2, is_dark: bool) {
    let col = if is_dark {
        Color32::from_rgb(245, 195, 75)
    } else {
        Color32::from_rgb(205, 132, 14)
    };
    // Pin head (rounded top bar)
    p.line_segment(
        [Pos2::new(c.x - 3.0, c.y - 4.0), Pos2::new(c.x + 3.0, c.y - 4.0)],
        Stroke::new(2.0_f32, col),
    );
    // Pin body
    p.rect_filled(
        egui::Rect::from_center_size(Pos2::new(c.x, c.y - 1.5), vec2(4.4, 3.6)),
        1.0,
        col,
    );
    // Pin collar
    p.line_segment(
        [Pos2::new(c.x - 3.5, c.y + 0.6), Pos2::new(c.x + 3.5, c.y + 0.6)],
        Stroke::new(1.5_f32, col),
    );
    // Pin needle
    p.line_segment(
        [Pos2::new(c.x, c.y + 0.6), Pos2::new(c.x, c.y + 5.2)],
        Stroke::new(1.4_f32, col),
    );
}

/// Crisp vector-painted upload button (or crossed-out Never Publish button when `excluded` is true).
fn paint_upload_button(ui: &mut egui::Ui, enabled: bool, excluded: bool) -> egui::Response {
    let is_dark = ui.visuals().dark_mode;
    let sense = if enabled || excluded {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 19.0), sense);
    let hovered = (enabled || excluded) && resp.hovered();
    let p = ui.painter();

    let (bg, border, fg) = if excluded {
        if hovered {
            (
                if is_dark { Color32::from_rgb(68, 36, 40) } else { Color32::from_rgb(248, 224, 226) },
                if is_dark { Color32::from_rgb(200, 92, 96) } else { Color32::from_rgb(195, 70, 74) },
                if is_dark { Color32::from_rgb(235, 130, 134) } else { Color32::from_rgb(185, 52, 56) },
            )
        } else {
            (
                if is_dark { Color32::from_rgb(38, 30, 34) } else { Color32::from_rgb(244, 236, 237) },
                if is_dark { Color32::from_rgb(95, 55, 60) } else { Color32::from_rgb(218, 185, 188) },
                if is_dark { Color32::from_rgb(185, 95, 100) } else { Color32::from_rgb(175, 72, 76) },
            )
        }
    } else if hovered {
        (
            if is_dark { Color32::from_rgb(46, 92, 152) } else { Color32::from_rgb(212, 228, 250) },
            if is_dark { Color32::from_rgb(90, 165, 245) } else { Color32::from_rgb(45, 118, 210) },
            if is_dark { Color32::WHITE } else { Color32::from_rgb(18, 72, 150) },
        )
    } else if !enabled {
        (
            if is_dark { Color32::from_rgb(28, 32, 42) } else { Color32::from_rgb(238, 241, 246) },
            if is_dark { Color32::from_rgb(46, 52, 66) } else { Color32::from_rgb(212, 218, 228) },
            Color32::from_gray(110),
        )
    } else {
        (
            if is_dark { Color32::from_rgb(34, 40, 52) } else { Color32::from_rgb(235, 240, 248) },
            if is_dark { Color32::from_rgb(56, 65, 82) } else { Color32::from_rgb(202, 212, 226) },
            if is_dark { Color32::from_rgb(160, 205, 255) } else { Color32::from_rgb(35, 102, 190) },
        )
    };

    p.rect_filled(rect, 4.0, bg);
    p.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, border));

    let c = rect.center();
    let st = Stroke::new(1.4_f32, fg);
    // Upload arrow + tray
    p.line_segment([Pos2::new(c.x, c.y + 2.5), Pos2::new(c.x, c.y - 4.2)], st);
    p.line_segment([Pos2::new(c.x - 3.0, c.y - 1.3), Pos2::new(c.x, c.y - 4.5)], st);
    p.line_segment([Pos2::new(c.x + 3.0, c.y - 1.3), Pos2::new(c.x, c.y - 4.5)], st);
    p.line_segment([Pos2::new(c.x - 4.2, c.y + 4.8), Pos2::new(c.x + 4.2, c.y + 4.8)], st);

    // Diagonal slash across button when Never Publish is active (filename stays clean!)
    if excluded {
        p.line_segment(
            [Pos2::new(rect.left() + 3.5, rect.bottom() - 3.5), Pos2::new(rect.right() - 3.5, rect.top() + 3.5)],
            Stroke::new(1.6_f32, fg),
        );
    }

    resp
}


fn paint_three_dots_button(ui: &mut egui::Ui, is_dark: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(
                rect,
                4.0,
                if is_dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 18)
                },
            );
        }
        let dot_col = if resp.hovered() {
            if is_dark {
                Color32::from_rgb(230, 237, 243)
            } else {
                Color32::from_rgb(24, 30, 38)
            }
        } else if is_dark {
            Color32::from_rgb(152, 162, 178)
        } else {
            Color32::from_rgb(95, 105, 120)
        };
        let cx = rect.center().x;
        let cy = rect.center().y;
        for dy in [-4.5_f32, 0.0, 4.5] {
            p.circle_filled(Pos2::new(cx, cy + dy), 1.45, dot_col);
        }
    }
    resp
}

fn close_button(ui: &mut egui::Ui, dirty: bool, is_dark: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    if hovered {
        p.rect_filled(
            rect,
            3.0,
            if is_dark {
                Color32::from_gray(85)
            } else {
                Color32::from_gray(205)
            },
        );
    }
    let c = rect.center();
    if dirty && !hovered {
        p.circle_filled(
            c,
            3.5,
            if is_dark {
                Color32::from_gray(210)
            } else {
                Color32::from_rgb(0, 110, 200)
            },
        );
    } else {
        let col = match (is_dark, hovered) {
            (true, true) => Color32::WHITE,
            (true, false) => Color32::from_gray(185),
            (false, true) => Color32::BLACK,
            (false, false) => Color32::from_gray(100),
        };
        let st = Stroke::new(1.7_f32, col);
        let d = 4.5;
        p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], st);
        p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], st);
    }
    resp.on_hover_text("Close")
}

fn item_menu(
    ui: &mut egui::Ui,
    path: &Path,
    is_dir: bool,
    st: &TreeState,
    ops: &mut Vec<FileOp>,
) {
    let p = path.to_path_buf();
    let excluded = is_path_never_publish(&st.never_publish, st.root.as_deref(), path);

    if is_dir {
        if ui.button("New File...").clicked() {
            ops.push(FileOp::NewFile(p.clone()));
            ui.close_menu();
        }
        if ui.button("New Folder...").clicked() {
            ops.push(FileOp::NewFolder(p.clone()));
            ui.close_menu();
        }
        ui.separator();
        ui.label(RichText::new("View Files (multi-select)").small().weak());
        let mut sc = st.explorer_filter.show_c;
        if ui.checkbox(&mut sc, "C Files (.c, .h)").changed() {
            ops.push(FileOp::ToggleFilterC);
        }
        let mut stxt = st.explorer_filter.show_txt;
        if ui.checkbox(&mut stxt, "Text Files (.txt)").changed() {
            ops.push(FileOp::ToggleFilterTxt);
        }
        let mut se = st.explorer_filter.show_exe;
        if ui.checkbox(&mut se, if cfg!(windows) { "Exe Files (.exe)" } else { "Executables (.out / bin)" }).changed() {
            ops.push(FileOp::ToggleFilterExe);
        }
        let mut sa = st.explorer_filter.show_all;
        if ui.checkbox(&mut sa, "All Files").changed() {
            ops.push(FileOp::ToggleFilterAll);
        }
        ui.separator();
    } else {
        if ui.button("Open").clicked() {
            ops.push(FileOp::Open(p.clone()));
            ui.close_menu();
        }
        let pinned = is_path_pinned(&st.pinned_files, st.root.as_deref(), path);
        let pin_lbl = if pinned {
            "Unpin from Top"
        } else {
            "Pin to Top"
        };
        if ui.button(pin_lbl).clicked() {
            ops.push(FileOp::TogglePin(p.clone()));
            ui.close_menu();
        }
        if st.can_publish && !excluded {
            if ui
                .add_enabled(!st.publishing, egui::Button::new("Publish to GitHub"))
                .clicked()
            {
                ops.push(FileOp::PublishSingle(p.clone()));
                ui.close_menu();
            }
        }
        ui.separator();
    }

    let np_label = if excluded {
        "[x] Never Publish (click to allow)"
    } else {
        "[ ] Never Publish"
    };
    if ui.button(np_label).clicked() {
        ops.push(FileOp::ToggleNeverPublish(p.clone()));
        ui.close_menu();
    }

    ui.separator();
    if ui.button("Copy").clicked() {
        ops.push(FileOp::Copy(p.clone()));
        ui.close_menu();
    }
    if ui.button("Cut").clicked() {
        ops.push(FileOp::Cut(p.clone()));
        ui.close_menu();
    }
    if is_dir && ui.add_enabled(st.can_paste, egui::Button::new("Paste")).clicked() {
        ops.push(FileOp::Paste(p.clone()));
        ui.close_menu();
    }
    ui.separator();
    if ui.button("Rename...").clicked() {
        ops.push(FileOp::Rename(p.clone()));
        ui.close_menu();
    }
    if ui.button("Delete").clicked() {
        ops.push(FileOp::Delete(p));
        ui.close_menu();
    }
}

fn draw_dir(ui: &mut egui::Ui, dir: &Path, st: &TreeState, ops: &mut Vec<FileOp>) {
    let mut entries: Vec<_> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if matches!(
                    name.as_str(),
                    ".git" | "target" | "node_modules" | ".vscode" | ".idea"
                ) {
                    return false;
                }
                if p.is_dir() {
                    true
                } else {
                    st.explorer_filter.matches_file(&p)
                }
            })
            .collect(),
        Err(_) => return,
    };

    let mtime_secs = |e: &fs::DirEntry| -> u64 {
        e.metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    };

    entries.sort_by(|a, b| {
        let a_dir = a.path().is_dir();
        let b_dir = b.path().is_dir();
        let a_pin = !a_dir && is_path_pinned(&st.pinned_files, st.root.as_deref(), &a.path());
        let b_pin = !b_dir && is_path_pinned(&st.pinned_files, st.root.as_deref(), &b.path());
        let pin_ord = b_pin.cmp(&a_pin);
        if pin_ord != std::cmp::Ordering::Equal {
            return pin_ord;
        }
        let dir_ord = (!a_dir).cmp(&(!b_dir));
        if dir_ord != std::cmp::Ordering::Equal {
            return dir_ord;
        }
        match st.sort {
            FileSort::AToZ => a
                .file_name()
                .to_string_lossy()
                .to_lowercase()
                .cmp(&b.file_name().to_string_lossy().to_lowercase()),
            FileSort::Newest => mtime_secs(b).cmp(&mtime_secs(a)).then_with(|| {
                a.file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.file_name().to_string_lossy().to_lowercase())
            }),
            FileSort::Oldest => mtime_secs(a).cmp(&mtime_secs(b)).then_with(|| {
                a.file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.file_name().to_string_lossy().to_lowercase())
            }),
        }
    });

    let mut had_pinned = false;
    let mut drew_pin_divider = false;
    let is_dark = ui.visuals().dark_mode;

    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let excluded = is_path_never_publish(&st.never_publish, st.root.as_deref(), &path);
        if path.is_dir() {
            if had_pinned && !drew_pin_divider {
                drew_pin_divider = true;
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(2.0);
            }
            let label = RichText::new(format!("📁 {name}"));
            let resp = egui::CollapsingHeader::new(label).show(ui, |ui| {
                draw_dir(ui, &path, st, ops);
            });
            let hr = resp.header_response;
            if hr.clicked() {
                ops.push(FileOp::Select(path.clone()));
            }
            hr.context_menu(|ui| item_menu(ui, &path, true, st, ops));
        } else {
            let is_active = st.active.as_deref() == Some(path.as_path());
            let pinned = is_path_pinned(&st.pinned_files, st.root.as_deref(), &path);
            if pinned {
                had_pinned = true;
            } else if had_pinned && !drew_pin_divider {
                drew_pin_divider = true;
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(2.0);
            }

            let icon = file_icon_for(&path);
            let show_pub_col = st.can_publish && (excluded || st.publish_settings.matches_path(&path));
            let row_w = ui.available_width();
            let btn_col_w = if show_pub_col { 28.0 } else { 0.0 };
            let name_col_w = (row_w - btn_col_w).max(60.0);

            let row_frame = if pinned && !is_active {
                let pin_fill = match st.custom_pinned_bg {
                    Some([r, g, b]) => Color32::from_rgba_unmultiplied(r, g, b, if is_dark { 38 } else { 42 }),
                    None if is_dark => Color32::from_rgba_unmultiplied(245, 195, 75, 18),
                    None => Color32::from_rgba_unmultiplied(215, 150, 20, 22),
                };
                egui::Frame::none()
                    .fill(pin_fill)
                    .rounding(5.0)
                    .inner_margin(Margin::symmetric(3.0, 1.0))
            } else {
                egui::Frame::none().inner_margin(Margin::symmetric(3.0, 1.0))
            };

            row_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    // Full-width clickable file row (icon, filename, and empty space) —
                    // single interactive Response with zero nested click handlers, completely
                    // separate from the right-hand upload/publish button.
                    let row_click_w = (name_col_w - 6.0).max(60.0);
                    let (row_rect, row_resp) =
                        ui.allocate_exact_size(vec2(row_click_w, 22.0), Sense::click());

                    if ui.is_rect_visible(row_rect) {
                        let p = ui.painter();
                        if is_active {
                            p.rect_filled(row_rect, 5.0, ui.visuals().selection.bg_fill);
                        } else if row_resp.hovered() {
                            p.rect_filled(
                                row_rect,
                                5.0,
                                if is_dark {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 18)
                                } else {
                                    Color32::from_rgba_unmultiplied(0, 0, 0, 14)
                                },
                            );
                        }

                        let mut text_x = row_rect.left() + 6.0;
                        if pinned {
                            paint_pin_icon_at(
                                p,
                                Pos2::new(text_x + 5.0, row_rect.center().y),
                                is_dark,
                            );
                            text_x += 16.0;
                        }

                        let text_max_w = (row_rect.right() - text_x - 6.0).max(20.0);
                        let text_col = if is_active {
                            ui.visuals().selection.stroke.color
                        } else if row_resp.hovered() {
                            ui.visuals().widgets.hovered.text_color()
                        } else {
                            ui.visuals().widgets.inactive.text_color()
                        };
                        let label_rt = if pinned {
                            RichText::new(format!("{icon} {name}")).strong().color(text_col)
                        } else {
                            RichText::new(format!("{icon} {name}")).color(text_col)
                        };
                        let galley = egui::WidgetText::from(label_rt).into_galley(
                            ui,
                            Some(egui::TextWrapMode::Truncate),
                            text_max_w,
                            egui::TextStyle::Button,
                        );
                        let text_pos = Pos2::new(
                            text_x,
                            row_rect.center().y - galley.size().y * 0.5,
                        );
                        p.galley(text_pos, galley, text_col);
                    }

                    if row_resp.clicked() {
                        ops.push(FileOp::Open(path.clone()));
                    }
                    if pinned {
                        row_resp
                            .clone()
                            .on_hover_text(format!("{name} (Pinned — right-click to unpin)"));
                    } else {
                        row_resp.clone().on_hover_text(&name);
                    }
                    row_resp.context_menu(|ui| item_menu(ui, &path, false, st, ops));

                    // Separate right column: dedicated upload / never-publish button
                    if show_pub_col {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let tip = if excluded {
                                format!("{name}: Never Publish active (click to re-enable publishing)")
                            } else {
                                format!("Publish {name} to GitHub")
                            };
                            let resp = paint_upload_button(ui, !st.publishing, excluded)
                                .on_hover_text(tip);
                            if resp.clicked() {
                                if excluded {
                                    ops.push(FileOp::ToggleNeverPublish(path.clone()));
                                } else if !st.publishing {
                                    ops.push(FileOp::PublishSingle(path.clone()));
                                }
                            }
                        });
                    }
                });
            });
        }
    }
}
