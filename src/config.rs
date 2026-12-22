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
                if let Some(prov_id) = key.strip_prefix("ai_models.") {
                    let list: Vec<String> = v
                        .split('|')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !list.is_empty() {
                        cfg.ai_cached_models.insert(prov_id.to_string(), list);
                    }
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
    for (prov, models) in &cfg.ai_cached_models {
        if !models.is_empty() {
            out.push_str(&format!("ai_models.{prov}={}\n", models.join("|")));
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
            "custom_topbar_bg" => cfg.custom_topbar_bg = parse_hex_rgb(v),
            "custom_tabbar_bg" => cfg.custom_tabbar_bg = parse_hex_rgb(v),
            "custom_statusbar_bg" => cfg.custom_statusbar_bg = parse_hex_rgb(v),
            "custom_out_bg" => cfg.custom_out_bg = parse_hex_rgb(v),
            "custom_explorer_bg" => cfg.custom_explorer_bg = parse_hex_rgb(v),
            "custom_pinned_bg" => cfg.custom_pinned_bg = parse_hex_rgb(v),
            "custom_editor_bg" => cfg.custom_editor_bg = parse_hex_rgb(v),
            "custom_ai_bg" => cfg.custom_ai_bg = parse_hex_rgb(v),
            "custom_editor_fg" => cfg.custom_editor_fg = parse_hex_rgb(v),
            "custom_output_fg" => cfg.custom_output_fg = parse_hex_rgb(v),
            "custom_input_fg" => cfg.custom_input_fg = parse_hex_rgb(v),
            "output_blink_cursor" => cfg.output_blink_cursor = Some(v == "true"),
            "border_mode" => cfg.border_mode = Some(BorderEffectMode::from_str(v)),
            "border_trigger" => cfg.border_trigger = Some(BorderTrigger::from_str(v)),
            "border_color1" => cfg.border_color1 = parse_hex_rgb(v),
            "border_color2" => cfg.border_color2 = parse_hex_rgb(v),
            "border_color3" => cfg.border_color3 = parse_hex_rgb(v),
            "border_color4" => cfg.border_color4 = parse_hex_rgb(v),
            "border_color5" => cfg.border_color5 = parse_hex_rgb(v),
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
            "pub_c_cpp" => cfg.pub_c_cpp = Some(v == "true"),
            "pub_exe" => cfg.pub_exe = Some(v == "true"),
            "pub_text" => cfg.pub_text = Some(v == "true"),
            "pub_images" => cfg.pub_images = Some(v == "true"),
            "pub_videos" => cfg.pub_videos = Some(v == "true"),
            "pub_pdfs" => cfg.pub_pdfs = Some(v == "true"),
            "pub_other" => cfg.pub_other = Some(v == "true"),
            "pub_custom_exts" => cfg.pub_custom_exts = v.to_string(),
            "never_publish" => {
                for item in v.split('|') {
                    let t = item.trim();
                    if !t.is_empty() {
                        cfg.never_publish.push(t.to_string());
                    }
                }
            }
            "pinned_files" => {
                for item in v.split('|') {
                    let t = item.trim();
                    if !t.is_empty() {
                        cfg.pinned_files.push(t.to_string());
                    }
                }
            }
            "exp_show_c" => cfg.exp_show_c = Some(v == "true"),
            "exp_show_txt" => cfg.exp_show_txt = Some(v == "true"),
            "exp_show_exe" => cfg.exp_show_exe = Some(v == "true"),
            "exp_show_all" => cfg.exp_show_all = Some(v == "true"),
            "ac_enabled" => cfg.ac_enabled = Some(v == "true"),
            "ac_ghost_text" => cfg.ac_ghost_text = Some(v == "true"),
            "ac_smart_context" => cfg.ac_smart_context = Some(v == "true"),
            "ui_compact" => cfg.ui_compact = Some(v == "true"),
            "ui_rounding" => cfg.ui_rounding = v.parse::<f32>().ok(),
            "show_line_numbers" => cfg.show_line_numbers = Some(v == "true"),
            "highlight_current_line" => cfg.highlight_current_line = Some(v == "true"),
            "auto_close_pairs" => cfg.auto_close_pairs = Some(v == "true"),
            "format_on_save" => cfg.format_on_save = Some(v == "true"),
            "formatter_mode" => cfg.formatter_mode = Some(FormatterMode::from_str(v)),
            "tab_size" => cfg.tab_size = v.parse::<u8>().ok(),
            "toolchain_setup_seen" => cfg.toolchain_setup_seen = v == "true" || v == "1", 
            other => {
                if let Some(prov_id) = other.strip_prefix("ai_key.") {
                    cfg.ai_saved_keys.insert(prov_id.to_string(), v.to_string());
                } else if let Some(prov_id) = other.strip_prefix("ai_models.") {
                    let list: Vec<String> = v
                        .split('|')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !list.is_empty() {
                        cfg.ai_cached_models.insert(prov_id.to_string(), list);
                    }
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
    if let Some([r, g, b]) = cfg.custom_topbar_bg {
        out.push_str(&format!("custom_topbar_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_tabbar_bg {
        out.push_str(&format!("custom_tabbar_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_statusbar_bg {
        out.push_str(&format!("custom_statusbar_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_out_bg {
        out.push_str(&format!("custom_out_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_explorer_bg {
        out.push_str(&format!("custom_explorer_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_pinned_bg {
        out.push_str(&format!("custom_pinned_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_editor_bg {
        out.push_str(&format!("custom_editor_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.custom_ai_bg {
        out.push_str(&format!("custom_ai_bg={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some(ob) = cfg.output_blink_cursor {
        out.push_str(&format!("output_blink_cursor={ob}\n"));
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
    if let Some([r, g, b]) = cfg.border_color4 {
        out.push_str(&format!("border_color4={r:02x}{g:02x}{b:02x}\n"));
    }
    if let Some([r, g, b]) = cfg.border_color5 {
        out.push_str(&format!("border_color5={r:02x}{g:02x}{b:02x}\n"));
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
    for (prov, models) in &cfg.ai_cached_models {
        if !models.is_empty() {
            out.push_str(&format!("ai_models.{prov}={}\n", models.join("|")));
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
    if let Some(v) = cfg.pub_c_cpp { out.push_str(&format!("pub_c_cpp={v}\n")); }
    if let Some(v) = cfg.pub_exe { out.push_str(&format!("pub_exe={v}\n")); }
    if let Some(v) = cfg.pub_text { out.push_str(&format!("pub_text={v}\n")); }
    if let Some(v) = cfg.pub_images { out.push_str(&format!("pub_images={v}\n")); }
    if let Some(v) = cfg.pub_videos { out.push_str(&format!("pub_videos={v}\n")); }
    if let Some(v) = cfg.pub_pdfs { out.push_str(&format!("pub_pdfs={v}\n")); }
    if let Some(v) = cfg.pub_other { out.push_str(&format!("pub_other={v}\n")); }
    if !cfg.pub_custom_exts.trim().is_empty() {
        out.push_str(&format!("pub_custom_exts={}\n", cfg.pub_custom_exts.trim()));
    }
    if !cfg.never_publish.is_empty() {
        out.push_str(&format!("never_publish={}\n", cfg.never_publish.join("|")));
    }
    if !cfg.pinned_files.is_empty() {
        out.push_str(&format!("pinned_files={}\n", cfg.pinned_files.join("|")));
    }
    if let Some(v) = cfg.exp_show_c {
        out.push_str(&format!("exp_show_c={v}\n"));
    }
    if let Some(v) = cfg.exp_show_txt {
        out.push_str(&format!("exp_show_txt={v}\n"));
    }
    if let Some(v) = cfg.exp_show_exe {
        out.push_str(&format!("exp_show_exe={v}\n"));
    }
    if let Some(v) = cfg.exp_show_all {
        out.push_str(&format!("exp_show_all={v}\n"));
    }
    if let Some(v) = cfg.ac_enabled {
        out.push_str(&format!("ac_enabled={v}\n"));
    }
    if let Some(v) = cfg.ac_ghost_text {
        out.push_str(&format!("ac_ghost_text={v}\n"));
    }
    if let Some(v) = cfg.ac_smart_context {
        out.push_str(&format!("ac_smart_context={v}\n"));
    }
    if let Some(v) = cfg.ui_compact {
        out.push_str(&format!("ui_compact={v}\n"));
    }
    if let Some(v) = cfg.ui_rounding {
        out.push_str(&format!("ui_rounding={v}\n"));
    }
    if let Some(v) = cfg.show_line_numbers {
        out.push_str(&format!("show_line_numbers={v}\n"));
    }
    if let Some(v) = cfg.highlight_current_line {
        out.push_str(&format!("highlight_current_line={v}\n"));
    }
    if let Some(v) = cfg.auto_close_pairs {
        out.push_str(&format!("auto_close_pairs={v}\n"));
    }
    if let Some(v) = cfg.format_on_save {
        out.push_str(&format!("format_on_save={v}\n"));
    }
    if let Some(fm) = cfg.formatter_mode {
        out.push_str(&format!("formatter_mode={}\n", fm.as_str()));
    }
    if let Some(v) = cfg.tab_size {
        out.push_str(&format!("tab_size={v}\n"));
    }
    if cfg.toolchain_setup_seen {
        out.push_str("toolchain_setup_seen=true\n");
    }
    let _ = fs::write(p, out);
    write_ai_credentials(cfg);
}

