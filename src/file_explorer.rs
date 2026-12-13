impl ScrollCompat for egui::ScrollArea {
    fn id_salt_compat(self, s: &str) -> Self {
        self.id_salt(s)
    }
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

fn item_menu(ui: &mut egui::Ui, path: &Path, is_dir: bool, can_paste: bool, ops: &mut Vec<FileOp>) {
    let p = path.to_path_buf();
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
    } else if ui.button("Open").clicked() {
        ops.push(FileOp::Open(p.clone()));
        ui.close_menu();
    }
    if ui.button("Copy").clicked() {
        ops.push(FileOp::Copy(p.clone()));
        ui.close_menu();
    }
    if ui.button("Cut").clicked() {
        ops.push(FileOp::Cut(p.clone()));
        ui.close_menu();
    }
    if is_dir && ui.add_enabled(can_paste, egui::Button::new("Paste")).clicked() {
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
                if name == ".git" || name == "target" || name == "node_modules" {
                    return false;
                }
                if p.is_dir() {
                    return true;
                }
                p.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| matches!(ext.to_lowercase().as_str(), "c" | "txt"))
                    .unwrap_or(false)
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
        let dir_ord = (!a.path().is_dir()).cmp(&(!b.path().is_dir()));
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

    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            let resp = egui::CollapsingHeader::new(format!("📁 {name}")).show(ui, |ui| {
                draw_dir(ui, &path, st, ops);
            });
            let hr = resp.header_response;
            if hr.clicked() {
                ops.push(FileOp::Select(path.clone()));
            }
            hr.context_menu(|ui| item_menu(ui, &path, true, st.can_paste, ops));
        } else {
            let is_active = st.active.as_deref() == Some(path.as_path());
            let r = ui.selectable_label(is_active, format!("📄 {name}"));
            if r.clicked() {
                ops.push(FileOp::Open(path.clone()));
            }
            r.context_menu(|ui| item_menu(ui, &path, false, st.can_paste, ops));
        }
    }
}

// ───────────────────────────── file helpers ─────────────────────────────

