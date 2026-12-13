fn parse_hex_rgb(v: &str) -> Option<[u8; 3]> {
    if v.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&v[0..2], 16),
            u8::from_str_radix(&v[2..4], 16),
            u8::from_str_radix(&v[4..6], 16),
        ) {
            return Some([r, g, b]);
        }
    }
    None
}

fn config_path() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
    };
    base.join("CCompiler").join("config.ini")
}

/// Built-in app credentials file stored alongside the compiled executable (`ai_credentials.dat`).
fn app_credentials_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("ai_credentials.dat")))
}

fn fallback_credentials_path() -> PathBuf {
    config_path()
        .parent()
        .map(|d| d.join("ai_credentials.dat"))
        .unwrap_or_else(|| PathBuf::from("ai_credentials.dat"))
}

fn load_ai_credentials_into(cfg: &mut SavedConfig) {
    let candidates: Vec<PathBuf> = [app_credentials_path(), Some(fallback_credentials_path())]
        .into_iter()
        .flatten()
        .collect();
    for path in candidates {
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                let v = v.trim();
                if v.is_empty() {
                    continue;
                }
                let key = k.trim();
                if let Some(prov_id) = key.strip_prefix("ai_key.") {
                    cfg.ai_saved_keys.insert(prov_id.to_string(), v.to_string());
                    continue;
                }
                match key {
                    "ai_provider" => cfg.ai_provider = Some(AiProvider::from_str(v)),
                    "ai_api_key" => cfg.ai_api_key = v.to_string(),
                    "ai_model" => cfg.ai_model = v.to_string(),
                    "ai_custom_url" => cfg.ai_custom_url = v.to_string(),
                    _ => {}
                }
            }
            return;
        }
    }
}

fn write_ai_credentials(cfg: &SavedConfig) {
    let mut out = String::new();
    if let Some(p) = cfg.ai_provider {
        out.push_str(&format!("ai_provider={}\n", p.as_str()));
    }
    if !cfg.ai_api_key.trim().is_empty() {
        out.push_str(&format!("ai_api_key={}\n", cfg.ai_api_key.trim()));
    }
    for (prov, k) in &cfg.ai_saved_keys {
        if !k.trim().is_empty() {
            out.push_str(&format!("ai_key.{prov}={}\n", k.trim()));
        }
    }
    if !cfg.ai_model.trim().is_empty() {
        out.push_str(&format!("ai_model={}\n", cfg.ai_model.trim()));
    }
    if !cfg.ai_custom_url.trim().is_empty() {
        out.push_str(&format!("ai_custom_url={}\n", cfg.ai_custom_url.trim()));
    }
    if let Some(app_path) = app_credentials_path() {
        if fs::write(&app_path, &out).is_ok() {
            return;
        }
    }
    let fb = fallback_credentials_path();
    if let Some(parent) = fb.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(fb, out);
}

fn load_config() -> SavedConfig {
    let mut cfg = SavedConfig::default();
    if let Ok(content) = fs::read_to_string(config_path()) {
    for line in content.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        if v.is_empty() {
            continue;
        }
        match k.trim() {
            "root" => cfg.root = Some(PathBuf::from(v)),
            "clone_dest" => cfg.clone_dest = Some(PathBuf::from(v)),
            "clone_url" => cfg.clone_url = v.to_string(),
            "publish_mode" => cfg.publish_mode = Some(PublishMode::from_str(v)),
            "autosave" => cfg.autosave = Some(v == "true"),
            "auto_publish" => cfg.auto_publish = Some(v == "true"),
            "show_git_logs" => cfg.show_git_logs = Some(v == "true"),
            "gh_connected" => cfg.gh_connected = Some(v == "true"),
            "gh_username" => cfg.gh_username = v.to_string(),
            "theme" => cfg.theme = Some(ThemeMode::from_str(v)),
            "custom_bg" => cfg.custom_bg = parse_hex_rgb(v),
            "custom_btn" => cfg.custom_btn = parse_hex_rgb(v),
            "custom_out_bg" => cfg.custom_out_bg = parse_hex_rgb(v),
            "custom_editor_fg" => cfg.custom_editor_fg = parse_hex_rgb(v),
            "custom_output_fg" => cfg.custom_output_fg = parse_hex_rgb(v),
            "custom_input_fg" => cfg.custom_input_fg = parse_hex_rgb(v),
            "border_mode" => cfg.border_mode = Some(BorderEffectMode::from_str(v)),
            "border_trigger" => cfg.border_trigger = Some(BorderTrigger::from_str(v)),
            "border_color1" => cfg.border_color1 = parse_hex_rgb(v),
            "border_color2" => cfg.border_color2 = parse_hex_rgb(v),
            "border_color3" => cfg.border_color3 = parse_hex_rgb(v),
            "border_apply_output" => cfg.border_apply_output = Some(v == "true"),
            "border_apply_chatbox" => cfg.border_apply_chatbox = Some(v == "true"),
            "file_sort" => cfg.file_sort = Some(FileSort::from_str(v)),
            "editor_font_size" => cfg.editor_font_size = v.parse::<f32>().ok(),
            "editor_font_style" => cfg.editor_font_style = Some(FontStyle::from_str(v)),
            "output_font_size" => cfg.output_font_size = v.parse::<f32>().ok(),
            "output_font_style" => cfg.output_font_style = Some(FontStyle::from_str(v)),
            "last_file" => cfg.last_file = Some(PathBuf::from(v)),
            "ai_provider" => cfg.ai_provider = Some(AiProvider::from_str(v)),
            "ai_api_key" => cfg.ai_api_key = v.to_string(),
            "ai_model" => cfg.ai_model = v.to_string(),
            "ai_custom_url" => cfg.ai_custom_url = v.to_string(),
            "ai_auto_fill" => cfg.ai_auto_fill = Some(v == "true"),
            "ai_auto_explain_errors" => cfg.ai_auto_explain_errors = Some(v == "true"),
            "ai_auto_fix_errors" => cfg.ai_auto_fix_errors = Some(v == "true"),
            other => {
                if let Some(prov_id) = other.strip_prefix("ai_key.") {
                    cfg.ai_saved_keys.insert(prov_id.to_string(), v.to_string());
                }
            }
        }
    }
    }
    load_ai_credentials_into(&mut cfg);
    cfg
}

fn write_config(cfg: &SavedConfig) {
    let p = config_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = String::new();
    if let Some(r) = &cfg.root {
        out.push_str(&format!("root={}\n", r.display()));
    }
    if let Some(d) = &cfg.clone_dest {
        out.push_str(&format!("clone_dest={}\n", d.display()));
    }
    if !cfg.clone_url.trim().is_empty() {
        out.push_str(&format!("clone_url={}\n", cfg.clone_url.trim()));
    }
    if let Some(m) = cfg.publish_mode {
        out.push_str(&format!("publish_mode={}\n", m.as_str()));
    }
    if let Some(a) = cfg.autosave {
        out.push_str(&format!("autosave={a}\n"));
    }
    if let Some(ap) = cfg.auto_publish {
        out.push_str(&format!("auto_publish={ap}\n"));
    }
    if let Some(sgl) = cfg.show_git_logs {
        out.push_str(&format!("show_git_logs={sgl}\n"));
    }
    if let Some(ghc) = cfg.gh_connected {
        out.push_str(&format!("gh_connected={ghc}\n"));
    }
    if !cfg.gh_username.trim().is_empty() {
        out.push_str(&format!("gh_username={}\n", cfg.gh_username.trim()));
    }
    if let Some(t) = cfg.theme {
        out.push_str(&format!("theme={}\n", t.as_str()));
    }
    if let Some([r, g, b]) = cfg.custom_bg {
        out.push_str(&format!("custom_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_btn {
        out.push_str(&format!("custom_btn={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_out_bg {
        out.push_str(&format!("custom_out_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_editor_fg {
        out.push_str(&format!("custom_editor_fg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_output_fg {
        out.push_str(&format!("custom_output_fg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_input_fg {
        out.push_str(&format!("custom_input_fg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some(bm) = cfg.border_mode {
        out.push_str(&format!("border_mode={}\n", bm.as_str()));
    }
    if let Some(bt) = cfg.border_trigger {
        out.push_str(&format!("border_trigger={}\n", bt.as_str()));
    }
    if let Some([r, g, b]) = cfg.border_color1 {
        out.push_str(&format!("border_color1={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.border_color2 {
        out.push_str(&format!("border_color2={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.border_color3 {
        out.push_str(&format!("border_color3={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some(v) = cfg.border_apply_output {
        out.push_str(&format!("border_apply_output={v}\n"));
    }
    if let Some(v) = cfg.border_apply_chatbox {
        out.push_str(&format!("border_apply_chatbox={v}\n"));
    }
    if let Some(fs) = cfg.file_sort {
        out.push_str(&format!("file_sort={}\n", fs.as_str()));
    }
    if let Some(s) = cfg.editor_font_size {
        out.push_str(&format!("editor_font_size={s}\n"));
    }
    if let Some(st) = cfg.editor_font_style {
        out.push_str(&format!("editor_font_style={}\n", st.as_str()));
    }
    if let Some(s) = cfg.output_font_size {
        out.push_str(&format!("output_font_size={s}\n"));
    }
    if let Some(st) = cfg.output_font_style {
        out.push_str(&format!("output_font_style={}\n", st.as_str()));
    }
    if let Some(f) = &cfg.last_file {
        out.push_str(&format!("last_file={}\n", f.display()));
    }
    if let Some(p) = cfg.ai_provider {
        out.push_str(&format!("ai_provider={}\n", p.as_str()));
    }
    if !cfg.ai_api_key.trim().is_empty() {
        out.push_str(&format!("ai_api_key={}\n", cfg.ai_api_key.trim()));
    }
    for (prov, k) in &cfg.ai_saved_keys {
        if !k.trim().is_empty() {
            out.push_str(&format!("ai_key.{prov}={}\n", k.trim()));
        }
    }
    if !cfg.ai_model.trim().is_empty() {
        out.push_str(&format!("ai_model={}\n", cfg.ai_model.trim()));
    }
    if !cfg.ai_custom_url.trim().is_empty() {
        out.push_str(&format!("ai_custom_url={}\n", cfg.ai_custom_url.trim()));
    }
    if let Some(v) = cfg.ai_auto_fill {
        out.push_str(&format!("ai_auto_fill={v}\n"));
    }
    if let Some(v) = cfg.ai_auto_explain_errors {
        out.push_str(&format!("ai_auto_explain_errors={v}\n"));
    }
    if let Some(v) = cfg.ai_auto_fix_errors {
        out.push_str(&format!("ai_auto_fix_errors={v}\n"));
    }
    let _ = fs::write(p, out);
    write_ai_credentials(cfg);
}

// ───────────────────────────── UI helpers ─────────────────────────────

trait ScrollCompat {
    fn id_salt_compat(self, s: &str) -> Self;
}
