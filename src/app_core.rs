impl Drop for App {
    fn drop(&mut self) {
        self.save_all();
        self.save_config();
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_system_fonts(&cc.egui_ctx);

        let cfg = load_config();
        let system_is_dark = detect_system_dark_mode();
        let theme = cfg.theme.unwrap_or(ThemeMode::System);
        let ui_compact = cfg.ui_compact.unwrap_or(false);
        let ui_rounding = cfg.ui_rounding.unwrap_or(6.0).clamp(2.0, 12.0);
        let effective_dark = match theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => system_is_dark,
        };
        let custom_bg = cfg.custom_bg;
        let custom_btn = cfg.custom_btn;
        apply_theme_and_ui_fonts(
            &cc.egui_ctx,
            effective_dark,
            custom_bg,
            custom_btn,
            ui_compact,
            ui_rounding,
        );

        let (tx, rx) = channel();

        // Only restore a folder if the user previously chose one and it still exists.
        // If no folder was chosen yet, start with root = None so we prompt to choose a folder first.
        let mut root = cfg.root.filter(|p| p.is_dir());
        let clone_dest = cfg
            .clone_dest
            .filter(|p| p.is_dir())
            .or_else(|| root.clone())
            .unwrap_or_else(default_clone_dir);

        let mut detected_repos = match &root {
            Some(r) => discover_git_repos(r, &clone_dest),
            None => discover_git_repos(&clone_dest, &clone_dest),
        };

        // If a folder was opened and isn't a git repo with top-level C files, auto-select any cloned repo inside it.
        if let Some(r) = root.clone() {
            if !r.join(".git").exists() && first_c_file(&r).is_none() {
                if let Some(existing_repo) = detected_repos
                    .iter()
                    .find(|d| d.starts_with(&r))
                    .cloned()
                {
                    root = Some(existing_repo.clone());
                    detected_repos = discover_git_repos(&existing_repo, &clone_dest);
                }
            }
        }

        let mut clone_url = cfg.clone_url;
        if let Some(r) = &root {
            if r.join(".git").exists() {
                if let Some(remote) = git_remote_url(r) {
                    clone_url = remote;
                }
            }
        }

        let compilers = detect_compilers();
        warmup_c_compiler_bg(&compilers);
        let status = if compilers.c.is_none() {
            "No C compiler found — setup required".to_string()
        } else if let Some(r) = &root {
            format!("Opened {}", r.display())
        } else {
            "Choose a folder to start creating or editing files".to_string()
        };

        let git_installed = detect_git().is_some();

        let mut app = App {
            root: root.clone(),
            selected: None,
            tabs: vec![],
            active: 0,
            next_id: 1,
            clipboard: None,
            dialog: None,
            dialog_focus: false,

            settings_open: false,
            settings_tab: SettingsTab::Appearance,
            settings_search: String::new(),
            ai_settings_open: false,
            ai_settings_tab: AiSettingsTab::Provider,
            ai_settings_search: String::new(),
            github_open: false,
            github_tab: GithubTab::Account,
            github_search: String::new(),
            theme,
            system_is_dark,
            ui_compact,
            ui_rounding,
            custom_bg,
            custom_btn,
            custom_topbar_bg: cfg.custom_topbar_bg,
            custom_tabbar_bg: cfg.custom_tabbar_bg,
            custom_statusbar_bg: cfg.custom_statusbar_bg,
            custom_out_bg: cfg.custom_out_bg,
            custom_explorer_bg: cfg.custom_explorer_bg,
            custom_pinned_bg: cfg.custom_pinned_bg,
            custom_editor_bg: cfg.custom_editor_bg,
            custom_ai_bg: cfg.custom_ai_bg,
            custom_editor_fg: cfg.custom_editor_fg,
            custom_output_fg: cfg.custom_output_fg,
            custom_input_fg: cfg.custom_input_fg,
            output_blink_cursor: cfg.output_blink_cursor.unwrap_or(false),
            border_cfg: BorderConfig {
                mode: cfg.border_mode.unwrap_or(BorderEffectMode::Standard),
                trigger: cfg.border_trigger.unwrap_or(BorderTrigger::AlwaysOn),
                color1: cfg.border_color1.unwrap_or([56, 130, 246]),
                color2: cfg.border_color2,
                color3: cfg.border_color3,
                color4: cfg.border_color4,
                color5: cfg.border_color5,
                apply_output: cfg.border_apply_output.unwrap_or(true),
                apply_chatbox: cfg.border_apply_chatbox.unwrap_or(true),
            },
            file_sort: cfg.file_sort.unwrap_or(FileSort::AToZ),
            is_online: true,
            last_net_check: None,
            offline_notice: None,
            explorer_notice: None,
            editor_font_size: cfg.editor_font_size.unwrap_or(15.0).clamp(11.0, 28.0),
            editor_font_style: cfg.editor_font_style.unwrap_or(FontStyle::Consolas),
            output_font_size: cfg.output_font_size.unwrap_or(15.0).clamp(11.0, 28.0),
            output_font_style: cfg.output_font_style.unwrap_or(FontStyle::Consolas),

            clone_url,
            gh_url_input: String::new(),
            clone_dest,
            commit_msg: String::new(),
            git_log: String::new(),
            cloning: false,
            publishing: false,
            authorizing: false,
            auto_publish: cfg.auto_publish.unwrap_or(false),
            publish_mode: cfg.publish_mode.unwrap_or(PublishMode::OnlyC),
            publish_settings: PublishFileSettings {
                c_cpp: cfg.pub_c_cpp.unwrap_or(true),
                executables: cfg.pub_exe.unwrap_or(false),
                text_docs: cfg.pub_text.unwrap_or(true),
                images: cfg.pub_images.unwrap_or(true),
                videos: cfg.pub_videos.unwrap_or(true),
                pdfs: cfg.pub_pdfs.unwrap_or(true),
                other_project: cfg.pub_other.unwrap_or(true),
                custom_exts: cfg.pub_custom_exts,
            },
            never_publish: cfg.never_publish.into_iter().collect(),
            pinned_files: cfg.pinned_files.into_iter().collect(),
            explorer_filter: ExplorerFilter {
                show_c: cfg.exp_show_c.unwrap_or(true),
                show_txt: cfg.exp_show_txt.unwrap_or(true),
                show_exe: cfg.exp_show_exe.unwrap_or(false),
                show_all: cfg.exp_show_all.unwrap_or(false),
            },
            select_publish_open: false,
            select_publish_files: Vec::new(),
            publish_due: None,
            detected_repos,
            remote_repos: vec![],
            gh_connected: false,
            gh_username: cfg.gh_username,
            gh_startup_checked: false,
            gh_auth_interactive: false,
            repo_filter: String::new(),
            show_git_logs: cfg.show_git_logs.unwrap_or(false),
            git_installed,
            git_prompt: !git_installed,
            git_uac_denied: false,
            installing_git: false,
            git_install_log: String::new(),
            git_identity_prompt: false,
            git_user_name: if git_installed {
                read_git_global_config("user.name").unwrap_or_default()
            } else {
                String::new()
            },
            git_user_email: if git_installed {
                read_git_global_config("user.email").unwrap_or_default()
            } else {
                String::new()
            },
            git_identity_err: String::new(),

            output: vec![],
            out_len: 0,
            running: false,
            stop: Arc::new(AtomicBool::new(false)),
            stdin_tx: None,
            input_buf: String::new(),
            console_focused: false,
            last_error_line: None,
            last_run_errors: String::new(),
            auto_fix_pending: false,

            ai: {
                let prov = cfg.ai_provider.unwrap_or(AiProvider::AutoDetect);
                let mut saved_keys = cfg.ai_saved_keys;
                let mut active_key = cfg.ai_api_key;
                if !active_key.trim().is_empty() {
                    let slot = prov
                        .resolve(&active_key, &cfg.ai_custom_url)
                        .unwrap_or(prov)
                        .as_str()
                        .to_string();
                    saved_keys.entry(slot).or_insert_with(|| active_key.trim().to_string());
                    if prov != AiProvider::AutoDetect {
                        saved_keys
                            .entry(prov.as_str().to_string())
                            .or_insert_with(|| active_key.trim().to_string());
                    }
                } else if let Some(k) = saved_keys.get(prov.as_str()) {
                    active_key = k.clone();
                }
                let cached_models = cfg.ai_cached_models;
                let init_slot = prov
                    .resolve(&active_key, &cfg.ai_custom_url)
                    .unwrap_or(prov)
                    .as_str()
                    .to_string();
                let init_fetched = cached_models
                    .get(&init_slot)
                    .cloned()
                    .unwrap_or_default();
                AiState {
                    config: AiConfig {
                        provider: prov,
                        api_key: active_key,
                        saved_keys,
                        cached_models,
                        model: cfg.ai_model,
                        custom_url: cfg.ai_custom_url,
                        auto_fill: cfg.ai_auto_fill.unwrap_or(false),
                        auto_explain_errors: cfg.ai_auto_explain_errors.unwrap_or(false),
                        auto_fix_errors: cfg.ai_auto_fix_errors.unwrap_or(false),
                    },
                    fetched_models: init_fetched,
                    ..Default::default()
                }
            },

            compilers,
            clang_format_path: None,
            toolchain_setup_open: false,
            toolchain_setup_seen: cfg.toolchain_setup_seen,
            open_picker_open: false,
            installing_compiler: false,
            compiler_install_log: String::new(),

            autosave: cfg.autosave.unwrap_or(true),
            finder: Finder::default(),
            ac: AutoComplete::default(),
            ac_enabled: cfg.ac_enabled.unwrap_or(true),
            ac_ghost_text: cfg.ac_ghost_text.unwrap_or(true),
            ac_smart_context: cfg.ac_smart_context.unwrap_or(true),
            show_line_numbers: cfg.show_line_numbers.unwrap_or(true),
            highlight_current_line: cfg.highlight_current_line.unwrap_or(true),
            auto_close_pairs: cfg.auto_close_pairs.unwrap_or(true),
            format_on_save: cfg.format_on_save.unwrap_or(false),
            formatter_mode: cfg.formatter_mode.unwrap_or(FormatterMode::BuiltIn),
            tab_size: cfg.tab_size.unwrap_or(4).clamp(2, 8),
            intellisense: c_intellisense::CompletionEngine::new(c_intellisense::CompletionConfig::default()),
            cursor_ln_col: (1, 1),
            diag_cache: None,
            splash_started: Instant::now(),
            splash_done: false,
            pending_scroll: None,
            status,
            tx,
            rx,
        };

        if let Some(r) = &root {
            if let Some(last) = cfg.last_file.filter(|p| p.is_file() && p.starts_with(r)) {
                app.open_file(last);
            } else if let Some(first) = first_c_file(r) {
                app.open_file(first);
            }
        }

        app.clang_format_path = find_clang_format();
        if app.formatter_mode == FormatterMode::ClangFormat && app.clang_format_path.is_none() {
            app.formatter_mode = FormatterMode::BuiltIn;
        } else if cfg.formatter_mode.is_none() && app.clang_format_path.is_some() {
            app.formatter_mode = FormatterMode::ClangFormat;
        }
        app.toolchain_setup_open = app.compilers.c.is_none()
            || (!app.toolchain_setup_seen && app.clang_format_path.is_none());
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        app.save_config();
        app
    }

    fn effective_is_dark(&self) -> bool {
        match self.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => self.system_is_dark,
        }
    }

    fn apply_current_theme(&self, ctx: &egui::Context) {
        apply_theme_and_ui_fonts(
            ctx,
            self.effective_is_dark(),
            self.custom_bg,
            self.custom_btn,
            self.ui_compact,
            self.ui_rounding,
        );
    }

    fn save_config(&self) {
        let cfg = SavedConfig {
            root: self.root.clone(),
            clone_dest: Some(self.clone_dest.clone()),
            clone_url: self.clone_url.clone(),
            publish_mode: Some(self.publish_mode),
            autosave: Some(self.autosave),
            auto_publish: Some(self.auto_publish),
            show_git_logs: Some(self.show_git_logs),
            gh_connected: Some(self.gh_connected),
            gh_username: self.gh_username.clone(),
            theme: Some(self.theme),
            custom_bg: self.custom_bg,
            custom_btn: self.custom_btn,
            custom_topbar_bg: self.custom_topbar_bg,
            custom_tabbar_bg: self.custom_tabbar_bg,
            custom_statusbar_bg: self.custom_statusbar_bg,
            custom_out_bg: self.custom_out_bg,
            custom_explorer_bg: self.custom_explorer_bg,
            custom_pinned_bg: self.custom_pinned_bg,
            custom_editor_bg: self.custom_editor_bg,
            custom_ai_bg: self.custom_ai_bg,
            custom_editor_fg: self.custom_editor_fg,
            custom_output_fg: self.custom_output_fg,
            custom_input_fg: self.custom_input_fg,
            output_blink_cursor: Some(self.output_blink_cursor),
            border_mode: Some(self.border_cfg.mode),
            border_trigger: Some(self.border_cfg.trigger),
            border_color1: Some(self.border_cfg.color1),
            border_color2: self.border_cfg.color2,
            border_color3: self.border_cfg.color3,
            border_color4: self.border_cfg.color4,
            border_color5: self.border_cfg.color5,
            border_apply_output: Some(self.border_cfg.apply_output),
            border_apply_chatbox: Some(self.border_cfg.apply_chatbox),
            file_sort: Some(self.file_sort),
            editor_font_size: Some(self.editor_font_size),
            editor_font_style: Some(self.editor_font_style),
            output_font_size: Some(self.output_font_size),
            output_font_style: Some(self.output_font_style),
            last_file: self.tabs.get(self.active).map(|t| t.path.clone()),
            ai_provider: Some(self.ai.config.provider),
            ai_api_key: self.ai.config.api_key.clone(),
            ai_saved_keys: self.ai.config.saved_keys.clone(),
            ai_cached_models: self.ai.config.cached_models.clone(),
            ai_model: self.ai.config.model.clone(),
            ai_custom_url: self.ai.config.custom_url.clone(),
            ai_auto_fill: Some(self.ai.config.auto_fill),
            ai_auto_explain_errors: Some(self.ai.config.auto_explain_errors),
            ai_auto_fix_errors: Some(self.ai.config.auto_fix_errors),
            pub_c_cpp: Some(self.publish_settings.c_cpp),
            pub_exe: Some(self.publish_settings.executables),
            pub_text: Some(self.publish_settings.text_docs),
            pub_images: Some(self.publish_settings.images),
            pub_videos: Some(self.publish_settings.videos),
            pub_pdfs: Some(self.publish_settings.pdfs),
            pub_other: Some(self.publish_settings.other_project),
            pub_custom_exts: self.publish_settings.custom_exts.clone(),
            never_publish: self.never_publish.iter().cloned().collect(),
            pinned_files: self.pinned_files.iter().cloned().collect(),
            exp_show_c: Some(self.explorer_filter.show_c),
            exp_show_txt: Some(self.explorer_filter.show_txt),
            exp_show_exe: Some(self.explorer_filter.show_exe),
            exp_show_all: Some(self.explorer_filter.show_all),
            ac_enabled: Some(self.ac_enabled),
            ac_ghost_text: Some(self.ac_ghost_text),
            ac_smart_context: Some(self.ac_smart_context),
            ui_compact: Some(self.ui_compact),
            ui_rounding: Some(self.ui_rounding),
            show_line_numbers: Some(self.show_line_numbers),
            highlight_current_line: Some(self.highlight_current_line),
            auto_close_pairs: Some(self.auto_close_pairs),
            format_on_save: Some(self.format_on_save),
            formatter_mode: Some(self.formatter_mode),
            tab_size: Some(self.tab_size),
            toolchain_setup_seen: self.toolchain_setup_seen,
        };
        write_config(&cfg);
    }

    fn set_root(&mut self, mut p: PathBuf) {
        let repos = discover_git_repos(&p, &self.clone_dest);
        if !p.join(".git").exists() && first_c_file(&p).is_none() {
            if let Some(repo) = repos.iter().find(|r| r.starts_with(&p)).cloned() {
                p = repo;
            }
        }
        self.root = Some(p.clone());
        self.selected = None;
        self.detected_repos = discover_git_repos(&p, &self.clone_dest);
        if p.join(".git").exists() {
            if let Some(remote) = git_remote_url(&p) {
                self.clone_url = remote;
            }
            self.status = format!("Selected repository: {}", file_name(&p));
        } else {
            self.status = format!("Opened folder: {}", p.display());
        }
        if let Some(f) = first_c_file(&p) {
            self.open_file(f);
        }
        self.save_config();
    }

    // ───── output ─────

    fn push_out(&mut self, s: String, k: Kind) {
        if k == Kind::Error {
            if self.last_error_line.is_none() {
                if let Some(ln) = parse_gcc_error_line(&s) {
                    self.last_error_line = Some(ln);
                }
            }
            if self.last_run_errors.len() < 8000 {
                self.last_run_errors.push_str(&s);
            }
        }
        if self.out_len > MAX_OUTPUT {
            if self.out_len != usize::MAX {
                self.output
                    .push(("\n[output truncated]\n".into(), Kind::Info));
                self.out_len = usize::MAX;
            }
            return;
        }
        self.out_len += s.len();
        if let Some(last) = self.output.last_mut() {
            if last.1 == k {
                last.0.push_str(&s);
                return;
            }
        }
        self.output.push((s, k));
    }

    fn clear_output(&mut self) {
        self.output.clear();
        self.out_len = 0;
        self.input_buf.clear();
        self.last_error_line = None;
        self.last_run_errors.clear();
    }

    // ───── tabs / files ─────

    fn open_file(&mut self, path: PathBuf) {
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            self.active = i;
            self.save_config();
            return;
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                let name = file_name(&path);
                let prev_text = text.clone();
                self.tabs.push(OpenFile {
                    id: self.next_id,
                    path,
                    name,
                    text,
                    prev_text,
                    dirty: false,
                    last_edit: Instant::now(),
                });
                self.next_id += 1;
                self.active = self.tabs.len() - 1;
                self.ac.open = false;
                self.ac.show_popup = false;
                self.save_config();
            }
            Err(e) => self.status = format!("Cannot open {}: {e}", path.display()),
        }
    }

    fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.tabs[i].dirty {
            let _ = fs::write(&self.tabs[i].path, &self.tabs[i].text);
        }
        self.tabs.remove(i);
        if i < self.active || self.active >= self.tabs.len() {
            self.active = self
                .active
                .saturating_sub(1)
                .min(self.tabs.len().saturating_sub(1));
        }
        self.ac.open = false;
                self.ac.show_popup = false;
        self.save_config();
    }

    fn on_saved(&mut self) {
        if self.auto_publish && self.repo_exists() {
            self.publish_due = Some(Instant::now() + AUTOPUBLISH_DELAY);
        }
    }

    fn save_active(&mut self) {
        if self.format_on_save {
            let is_c_file = self
                .tabs
                .get(self.active)
                .map(|t| is_c_header_or_source(&t.path))
                .unwrap_or(false);
            if is_c_file {
                self.format_active_code();
            }
        }
        if let Some(t) = self.tabs.get_mut(self.active) {
            match fs::write(&t.path, &t.text) {
                Ok(_) => {
                    t.dirty = false;
                    self.status = format!("Saved {}", t.name);
                    self.on_saved();
                }
                Err(e) => self.status = format!("Save failed: {e}"),
            }
        }
    }

    fn save_all(&mut self) {
        let mut any = false;
        for t in self.tabs.iter_mut().filter(|t| t.dirty) {
            if fs::write(&t.path, &t.text).is_ok() {
                t.dirty = false;
                any = true;
            }
        }
        if any {
            self.on_saved();
        }
    }

    fn repo_exists(&self) -> bool {
        self.root
            .as_ref()
            .map(|r| r.join(".git").exists())
            .unwrap_or(false)
    }

    fn target_dir(&self) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        if !root.is_dir() {
            return None;
        }
        match &self.selected {
            Some(p) if p.is_dir() => Some(p.clone()),
            Some(p) => p.parent().filter(|x| x.is_dir()).map(|x| x.to_path_buf()),
            None => Some(root.clone()),
        }
    }

    fn retarget_tabs(&mut self, old: &Path, new: &Path) {
        for t in self.tabs.iter_mut() {
            if let Ok(rest) = t.path.strip_prefix(old) {
                t.path = if rest.as_os_str().is_empty() {
                    new.to_path_buf()
                } else {
                    new.join(rest)
                };
                t.name = file_name(&t.path);
            }
        }
    }

    fn close_tabs_under(&mut self, p: &Path) {
        self.tabs.retain(|t| !t.path.starts_with(p));
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        }
    }

    fn open_single_file(&mut self, path: PathBuf) {
        if self.root.is_none() {
            if let Some(parent) = path.parent() {
                self.set_root(parent.to_path_buf());
            }
        }
        self.open_file(path);
    }

    fn format_active_code(&mut self) {
        if self.clang_format_path.is_none() {
            self.clang_format_path = find_clang_format();
        }
        let cf_bin = self.clang_format_path.clone();
        let want_cf = self.formatter_mode == FormatterMode::ClangFormat;
        if want_cf && cf_bin.is_none() {
            self.status =
                "clang-format is not installed. Switch to Built-in Formatter or install it in Settings -> Editor."
                    .into();
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let (formatted, used_cf) = if want_cf {
            if let Some(bin) = &cf_bin {
                if let Some(out) = format_with_clang_format(bin, &tab.text, &tab.name) {
                    (out, true)
                } else {
                    self.status = "clang-format returned an error while formatting.".into();
                    return;
                }
            } else {
                return;
            }
        } else {
            (c_formatter::format_c_code_auto(&tab.text), false)
        };
        if formatted != tab.text {
            tab.text = formatted;
            tab.prev_text = tab.text.clone();
            tab.dirty = true;
            tab.last_edit = Instant::now();
            self.status = if used_cf {
                format!("Formatted {} (clang-format)", tab.name)
            } else {
                format!("Formatted {} (built-in)", tab.name)
            };
        } else {
            self.status = if used_cf {
                format!("{} is already formatted (clang-format)", tab.name)
            } else {
                format!("{} is already formatted", tab.name)
            };
        }
    }

    fn apply_ai_code_to_active_file(&mut self, code: &str) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            self.status = "Open or create a C file first so AI can fill it".into();
            return;
        };
        self.ai.last_backup_code = Some((tab.path.clone(), tab.text.clone()));
        let formatted = c_formatter::format_c_code_auto(code);
        tab.text = formatted;
        tab.prev_text = tab.text.clone();
        tab.dirty = true;
        tab.last_edit = Instant::now();
        if fs::write(&tab.path, &tab.text).is_ok() {
            tab.dirty = false;
        }
        self.status = format!("AI updated & formatted {}", tab.name);
    }

    fn undo_last_ai_fill(&mut self) {
        let Some((path, old_text)) = self.ai.last_backup_code.take() else {
            return;
        };
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            tab.text = old_text;
            tab.prev_text = tab.text.clone();
            tab.dirty = true;
            tab.last_edit = Instant::now();
            let _ = fs::write(&tab.path, &tab.text);
            self.status = format!("Reverted AI edit in {}", tab.name);
        }
    }

    fn fetch_ai_models(&mut self, ctx: &egui::Context) {
        if self.ai.fetching_models {
            return;
        }
        self.ai.fetching_models = true;
        self.ai.models_status = "Fetching available models...".into();
        ai_assistant::fetch_provider_models_bg(
            self.ai.config.clone(),
            self.tx.clone(),
            ctx.clone(),
            Msg::AiModels,
        );
    }

    fn test_ai_connection(&mut self, ctx: &egui::Context) {
        if self.ai.testing_connection {
            return;
        }
        self.ai.testing_connection = true;
        self.ai.test_result = None;
        ai_assistant::test_ai_connection_bg(
            self.ai.config.clone(),
            self.tx.clone(),
            ctx.clone(),
            Msg::AiTestResult,
        );
    }

    fn trigger_ai_chat(&mut self, prompt: String, kind: AiResponseKind, ctx: &egui::Context) {
        if self.ai.busy {
            return;
        }
        if !self.ai.is_ready() {
            self.ai_settings_open = true;
            self.status = "Configure an AI provider & API key in AI Settings".into();
            return;
        }
        self.ai.panel_open = true;
        self.ai.messages.push(ChatMessage {
            role: ChatRole::User,
            text: prompt,
            is_error: false,
        });
        let cancel = Arc::new(AtomicBool::new(false));
        self.ai.cancel_flag = cancel.clone();
        self.ai.busy = true;
        self.ai.pending_kind = Some(kind);
        let prov_lbl = self
            .ai
            .config
            .effective_provider()
            .map(|p| p.short_label())
            .unwrap_or("AI");
        self.status = format!("Asking {prov_lbl}...");

        let active_name = self.tabs.get(self.active).map(|t| t.name.clone());
        let active_code = self.tabs.get(self.active).map(|t| t.text.clone());
        let recent_err = if self.last_run_errors.trim().is_empty() {
            None
        } else {
            Some(self.last_run_errors.clone())
        };

        ai_assistant::send_ai_request_bg(
            self.ai.config.clone(),
            self.ai.messages.clone(),
            active_name,
            active_code,
            recent_err,
            cancel,
            self.tx.clone(),
            ctx.clone(),
            Msg::AiReply,
        );
    }

    fn stop_ai_chat(&mut self) {
        self.ai.cancel_flag.store(true, Ordering::Relaxed);
        self.ai.busy = false;
        self.ai.pending_kind = None;
        self.auto_fix_pending = false;
        self.status = "AI response stopped".into();
    }

    fn toggle_comment_active_line(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let eid = egui::Id::new(("editor", tab.id));
        let c_idx = egui::TextEdit::load_state(ctx, eid)
            .and_then(|st| st.cursor.char_range())
            .map(|r| r.primary.index)
            .unwrap_or(0);

        let chars: Vec<char> = tab.text.chars().collect();
        let pos = c_idx.min(chars.len());
        let mut line_start = pos;
        while line_start > 0 && chars[line_start - 1] != '\n' {
            line_start -= 1;
        }
        let mut first_non_ws = line_start;
        while first_non_ws < chars.len()
            && (chars[first_non_ws] == ' ' || chars[first_non_ws] == '\t')
        {
            first_non_ws += 1;
        }

        let b_pos = char_to_byte(&tab.text, first_non_ws);
        let new_cursor = if tab.text[b_pos..].starts_with("// ") {
            tab.text.replace_range(b_pos..b_pos + 3, "");
            pos.saturating_sub(if pos >= first_non_ws + 3 { 3 } else { 0 })
        } else if tab.text[b_pos..].starts_with("//") {
            tab.text.replace_range(b_pos..b_pos + 2, "");
            pos.saturating_sub(if pos >= first_non_ws + 2 { 2 } else { 0 })
        } else {
            tab.text.insert_str(b_pos, "// ");
            if pos >= first_non_ws { pos + 3 } else { pos }
        };

        tab.prev_text = tab.text.clone();
        tab.dirty = true;
        tab.last_edit = Instant::now();
        set_editor_cursor(ctx, eid, new_cursor);
    }

    // ───── dialogs & file operations ─────

    fn apply_dialog(&mut self, d: Dialog) {
        let bad = |n: &str| {
            n.is_empty() || n.contains('/') || n.contains('\\') || n == "." || n == ".."
        };
        match d {
            Dialog::FolderRequired => {}
            Dialog::NewFile { dir, name } => {
                if !dir.is_dir() {
                    self.dialog = Some(Dialog::FolderRequired);
                    self.status = "Please choose a folder first".into();
                    return;
                }
                let mut name = name.trim().to_string();
                if bad(&name) || name.ends_with('.') {
                    self.status = "Invalid file name".into();
                    return;
                }
                // Default to .c only when user omits an extension (e.g. "main" -> "main.c").
                // Any explicit extension ("main.txt", "main.csv", "data.json", etc.) is preserved verbatim.
                if !name.contains('.') {
                    name.push_str(".c");
                }
                let path = dir.join(&name);
                if path.exists() {
                    self.status = format!("'{name}' already exists");
                    return;
                }
                match fs::write(&path, template_for(&name)) {
                    Ok(_) if path.is_file() => {
                        // Make sure the newly created file is immediately visible in Explorer
                        if !self.explorer_filter.matches_file(&path) {
                            let ext = file_ext_lower(&path);
                            if matches!(ext.as_str(), "c" | "h") {
                                self.explorer_filter.show_c = true;
                            } else if ext == "txt" {
                                self.explorer_filter.show_txt = true;
                            } else {
                                self.explorer_filter.show_all = true;
                            }
                            self.save_config();
                        }
                        self.selected = Some(path.clone());
                        self.open_file(path);
                        self.status = format!("Created {name} ({})", file_kind_preview(&name));
                    }
                    Ok(_) => self.status = "File could not be verified on disk".into(),
                    Err(e) => self.status = format!("Cannot create file: {e}"),
                }
            }
            Dialog::NewFolder { dir, name } => {
                if !dir.is_dir() {
                    self.dialog = Some(Dialog::FolderRequired);
                    self.status = "Please choose a folder first".into();
                    return;
                }
                let name = name.trim().to_string();
                if bad(&name) {
                    self.status = "Invalid folder name".into();
                    return;
                }
                match fs::create_dir_all(dir.join(&name)) {
                    Ok(_) => self.status = format!("Created folder {name}"),
                    Err(e) => self.status = format!("Cannot create folder: {e}"),
                }
            }
            Dialog::Rename { path, name } => {
                let name = name.trim().to_string();
                if bad(&name) {
                    self.status = "Invalid name".into();
                    return;
                }
                let new = path.parent().unwrap_or(Path::new(".")).join(&name);
                if new == path {
                    return;
                }
                if new.exists() {
                    self.status = format!("'{name}' already exists");
                    return;
                }
                match fs::rename(&path, &new) {
                    Ok(_) => {
                        self.retarget_tabs(&path, &new);
                        if self.selected.as_ref() == Some(&path) {
                            self.selected = Some(new);
                        }
                        self.status = format!("Renamed to {name}");
                    }
                    Err(e) => self.status = format!("Rename failed: {e}"),
                }
            }
            Dialog::Delete { path } => {
                let res = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                match res {
                    Ok(_) => {
                        self.close_tabs_under(&path);
                        if self.selected.as_ref() == Some(&path) {
                            self.selected = None;
                        }
                        self.status = format!("Deleted {}", file_name(&path));
                        self.explorer_notice = Some((format!("Deleted {}", file_name(&path)), Instant::now()));
                    }
                    Err(e) => self.status = format!("Delete failed: {e}"),
                }
            }
        }
    }

    fn paste(&mut self, dir: PathBuf) {
        if !dir.is_dir() {
            self.dialog = Some(Dialog::FolderRequired);
            return;
        }
        let Some((src, cut)) = self.clipboard.clone() else {
            return;
        };
        if !src.exists() {
            self.status = "Copied item no longer exists".into();
            self.clipboard = None;
            return;
        }
        if src.is_dir() && dir.starts_with(&src) {
            self.status = "Cannot paste a folder into itself".into();
            return;
        }
        let name = src.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        let mut dest = dir.join(&name);
        if cut {
            if dest == src {
                return;
            }
            if dest.exists() {
                dest = unique_path(&dir, &name);
            }
            let moved = fs::rename(&src, &dest).is_ok()
                || (copy_recursive(&src, &dest).is_ok() && remove_any(&src).is_ok());
            if moved {
                self.retarget_tabs(&src, &dest);
                self.clipboard = None;
                self.status = format!("Pasted {}", file_name(&dest));
                self.explorer_notice = Some((format!("Pasted {}", file_name(&dest)), Instant::now()));
            } else {
                self.status = "Move failed".into();
            }
        } else {
            if dest.exists() {
                dest = unique_path(&dir, &name);
            }
            match copy_recursive(&src, &dest) {
                Ok(_) => {
                    self.status = format!("Pasted {}", file_name(&dest));
                    self.explorer_notice = Some((format!("Pasted {}", file_name(&dest)), Instant::now()));
                }
                Err(e) => self.status = format!("Paste failed: {e}"),
            }
        }
    }

    // ───── run (inline interactive runtime screen) ─────

    fn run(&mut self, ctx: &egui::Context) {
        if self.compilers.c.is_none() {
            self.status = "C compiler is required — please click Agree & Download".into();
            return;
        }
        if self.running || self.active >= self.tabs.len() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        let _ = fs::write(&tab.path, &tab.text);
        tab.dirty = false;
        let file = tab.path.clone();
        let name = tab.name.clone();

        self.clear_output();
        self.push_out(format!("Running {name} ...\n"), Kind::Info);
        self.running = true;
        self.console_focused = true;
        self.ai.panel_open = false;
        self.ac.open = false;
                self.ac.show_popup = false;

        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });

        self.stop = Arc::new(AtomicBool::new(false));
        let (stx, srx) = channel::<StdinCmd>();
        self.stdin_tx = Some(stx);

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let stop = self.stop.clone();
        let comp = self.compilers.clone();
        thread::spawn(move || {
            execute(&file, srx, &stop, &comp, &tx, &ctx);
            let _ = tx.send(Msg::RunDone);
            ctx.request_repaint();
        });
    }

    fn send_line(&mut self, line: String) {
        if !self.running {
            return;
        }
        self.push_out(format!("{line}\n"), Kind::Input);
        if let Some(tx) = &self.stdin_tx {
            let _ = tx.send(StdinCmd::Line(line));
        }
    }

    fn send_eof(&mut self) {
        if self.running {
            if !self.input_buf.is_empty() {
                let line = std::mem::take(&mut self.input_buf);
                self.send_line(line);
            }
            self.push_out("^D\n".into(), Kind::Input);
            if let Some(tx) = &self.stdin_tx {
                let _ = tx.send(StdinCmd::Eof);
            }
        }
    }

    fn handle_console_keys(&mut self, ctx: &egui::Context) {
        if !self.running
            || !self.console_focused
            || self.dialog.is_some()
            || self.settings_open
            || self.github_open
            || self.compilers.c.is_none()
        {
            return;
        }
        if ctx.memory(|m| m.focused()).is_some() {
            self.console_focused = false;
            return;
        }

        let events = ctx.input(|i| i.events.clone());
        let mut stop_now = false;
        let mut eof_now = false;

        for ev in events {
            match ev {
                Event::Text(text) => {
                    for ch in text.chars() {
                        if !ch.is_control() {
                            self.input_buf.push(ch);
                        }
                    }
                }
                Event::Paste(pasted) => {
                    let normalized = pasted.replace("\r\n", "\n").replace('\r', "\n");
                    if normalized.contains('\n') {
                        let mut parts = normalized.split('\n').peekable();
                        while let Some(part) = parts.next() {
                            self.input_buf.push_str(part);
                            if parts.peek().is_some() {
                                let line = std::mem::take(&mut self.input_buf);
                                self.send_line(line);
                            }
                        }
                    } else {
                        self.input_buf.push_str(&normalized);
                    }
                }
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    self.input_buf.pop();
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => {
                    let line = std::mem::take(&mut self.input_buf);
                    self.send_line(line);
                }
                Event::Key {
                    key: Key::D,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl => {
                    eof_now = true;
                }
                Event::Key {
                    key: Key::C,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl => {
                    stop_now = true;
                }
                _ => {}
            }
        }

        if eof_now {
            self.send_eof();
        }
        if stop_now {
            self.stop.store(true, Ordering::Relaxed);
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    // ───── GitHub & Git setup ─────

    fn begin_github_connect(&mut self) {
        self.git_installed = detect_git().is_some();
        if !self.git_installed {
            self.git_prompt = true;
            self.status = "Git is not installed — confirm download to continue".into();
            return;
        }
        if self.git_user_name.trim().is_empty() {
            if let Some(n) = read_git_global_config("user.name") {
                self.git_user_name = n;
            }
        }
        if self.git_user_email.trim().is_empty() {
            if let Some(e) = read_git_global_config("user.email") {
                self.git_user_email = e;
            }
        }
        self.git_identity_err.clear();
        self.git_identity_prompt = true;
    }

    fn start_install_git(&mut self, portable: bool, ctx: &egui::Context) {
        if self.installing_git {
            return;
        }
        self.installing_git = true;
        self.git_prompt = true;
        self.git_uac_denied = false;
        self.git_install_log.clear();
        self.status = if portable {
            "Installing Portable Git (no admin needed)...".into()
        } else {
            "Downloading & installing Git...".into()
        };

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = install_git_job(portable, &tx, &ctx);
            let _ = tx.send(Msg::GitInstallDone(res));
            ctx.request_repaint();
        });
    }

    fn refresh_github_repos_silent(&mut self, ctx: &egui::Context, manual: bool) {
        if self.authorizing {
            return;
        }
        self.git_installed = detect_git().is_some();
        if !self.git_installed {
            if manual {
                self.git_prompt = true;
            }
            return;
        }
        self.authorizing = true;
        self.gh_auth_interactive = manual;
        if manual {
            self.git_log.clear();
        }
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let ok = silent_fetch_github_repos_job(manual, &tx, &ctx);
            let _ = tx.send(Msg::AuthDone(ok));
            ctx.request_repaint();
        });
    }

    fn authorize_github_browser(&mut self, ctx: &egui::Context) {
        if self.authorizing {
            return;
        }
        self.git_installed = detect_git().is_some();
        if !self.git_installed {
            self.git_prompt = true;
            return;
        }
        self.authorizing = true;
        self.gh_auth_interactive = true;
        self.git_log.clear();
        self.status = "Opening browser for GitHub authorization...".into();

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let ok = github_browser_auth_job(&tx, &ctx);
            let _ = tx.send(Msg::AuthDone(ok));
            ctx.request_repaint();
        });
    }

    fn clone_from_url(&mut self, url: String, ctx: &egui::Context) {
        if self.cloning {
            return;
        }
        self.git_installed = detect_git().is_some();
        if !self.git_installed {
            self.git_prompt = true;
            self.status = "Git is required to clone repositories".into();
            return;
        }
        let url = normalize_url(&url);
        if url.is_empty() {
            return;
        }
        self.clone_url = url.clone();
        self.save_config();

        let parent = self.clone_dest.clone();
        let _ = fs::create_dir_all(&parent);
        let dest = parent.join(repo_name(&url));

        if dest.join(".git").exists() {
            self.set_root(dest);
            self.status = "Repository already cloned — selected automatically".into();
            return;
        }

        self.cloning = true;
        self.git_log.clear();
        self.status = format!("Cloning {}...", repo_name(&url));

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            glog(&tx, &ctx, format!("Cloning {} with Git...\n", repo_name(&url)));
            let dest_s = dest.to_string_lossy().to_string();
            let res = match git_interactive(
                &parent,
                &["clone", "--progress", &url, &dest_s],
                &tx,
                &ctx,
            ) {
                Some(o) if o.status.success() => Ok(dest),
                Some(_) => Err("git clone failed — check GitHub browser sign-in & log".to_string()),
                None => Err("git is not installed".to_string()),
            };
            let _ = tx.send(Msg::CloneDone(res));
            ctx.request_repaint();
        });
    }

    fn start_publish(&mut self, ctx: &egui::Context, auto: bool) {
        self.start_publish_files(ctx, auto, None);
    }

    fn start_publish_files(
        &mut self,
        ctx: &egui::Context,
        auto: bool,
        specific: Option<Vec<PathBuf>>,
    ) {
        if self.publishing {
            return;
        }
        self.git_installed = detect_git().is_some();
        if !self.git_installed {
            if !auto {
                self.git_prompt = true;
                self.status = "Git is not installed — confirm download to publish".into();
            }
            return;
        }
        let Some(root) = self.root.clone() else {
            if !auto {
                self.dialog = Some(Dialog::FolderRequired);
                self.status = "Please choose a folder first".into();
            }
            return;
        };
        self.save_all();
        let url = if self.clone_url.trim().is_empty() {
            String::new()
        } else {
            normalize_url(&self.clone_url)
        };
        let settings = self.publish_settings.clone();
        let never_publish = self.never_publish.clone();
        let msg = if auto {
            format!("Auto-update ({}) from {APP_NAME}", settings.summary_label())
        } else if self.commit_msg.trim().is_empty() {
            match &specific {
                Some(list) if list.len() == 1 => {
                    format!("Update {}", file_name(&list[0]))
                }
                Some(list) => format!("Update {} selected file(s)", list.len()),
                None => format!("Update {} files", settings.summary_label()),
            }
        } else {
            self.commit_msg.trim().to_string()
        };
        self.publishing = true;
        self.git_log.clear();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let comp = self.compilers.clone();
        thread::spawn(move || {
            let ok = publish_job(
                &root,
                &url,
                &msg,
                &settings,
                &never_publish,
                specific,
                &comp,
                &tx,
                &ctx,
            );
            let _ = tx.send(Msg::PublishDone(ok));
            ctx.request_repaint();
        });
    }

    fn open_select_publish(&mut self) {
        self.git_installed = detect_git().is_some();
        if !self.git_installed {
            self.git_prompt = true;
            self.status = "Git is not installed — confirm download to publish".into();
            return;
        }
        let Some(root) = self.root.clone() else {
            self.dialog = Some(Dialog::FolderRequired);
            self.status = "Please choose a folder first".into();
            return;
        };
        let files = collect_publishable_files(&root, &self.publish_settings, &self.never_publish);
        self.select_publish_files = files.into_iter().map(|p| (p, true)).collect();
        self.select_publish_open = true;
    }

    fn toggle_pin_file(&mut self, path: PathBuf) {
        let key = normalize_exclude_key(self.root.as_deref(), &path);
        let name = file_name(&path);
        if self.pinned_files.remove(&key) {
            self.status = format!("Unpinned {name}");
        } else {
            self.pinned_files.insert(key);
            self.status = format!("Pinned {name} to top");
        }
        self.save_config();
    }

    fn toggle_never_publish(&mut self, path: PathBuf) {
        let key = normalize_exclude_key(self.root.as_deref(), &path);
        let name = file_name(&path);
        if self.never_publish.remove(&key) {
            self.status = format!("Re-enabled GitHub publishing for {name}");
        } else {
            self.never_publish.insert(key);
            self.status = format!("{name} marked as Never Publish (excluded from GitHub)");
        }
        self.save_config();
    }

    // ───── automatic MinGW-w64 installer ─────

    fn start_install_compiler(&mut self, ctx: &egui::Context) {
        if self.installing_compiler {
            return;
        }
        self.installing_compiler = true;
        self.compiler_install_log.clear();
        let need_gcc = self.compilers.c.is_none();
        let need_clang_format = self.clang_format_path.is_none();
        self.status = if cfg!(windows) {
            "Downloading standalone C Toolchain (no full LLVM)..."
        } else {
            "Installing C Toolchain..."
        }
        .into();

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = install_full_toolchain_job(
                need_gcc,
                need_clang_format,
                &tx,
                &ctx,
            );
            let _ = tx.send(Msg::CompilerInstallDone(res));
            ctx.request_repaint();
        });
    }

    // ───── background bookkeeping ─────

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Out(s, k) => self.push_out(s, k),
                Msg::RunDone => {
                    self.running = false;
                    self.stdin_tx = None;
                    self.input_buf.clear();
                    let has_err = !self.last_run_errors.trim().is_empty()
                        && !self.last_run_errors.contains("Stopped by user");
                    if has_err
                        && self.ai.is_ready()
                        && (self.ai.config.auto_explain_errors || self.ai.config.auto_fix_errors)
                    {
                        self.auto_fix_pending = true;
                    }
                }
                Msg::AiReply(res) => {
                    if !self.ai.busy || self.ai.cancel_flag.load(Ordering::Relaxed) {
                        continue;
                    }
                    self.ai.busy = false;
                    let kind = self.ai.pending_kind.take().unwrap_or(AiResponseKind::Normal);
                    match res {
                        Ok(reply) => {
                            self.ai.messages.push(ChatMessage {
                                role: ChatRole::Assistant,
                                text: reply.clone(),
                                is_error: false,
                            });
                            let should_apply = match kind {
                                AiResponseKind::ExplainError => false,
                                AiResponseKind::AutoFixError => self.ai.config.auto_fix_errors,
                                AiResponseKind::Normal => self.ai.config.auto_fill,
                            };
                            if should_apply {
                                if let Some(code) = ai_assistant::extract_c_code_block(&reply) {
                                    self.apply_ai_code_to_active_file(&code);
                                } else {
                                    self.status = "AI replied".into();
                                }
                            } else {
                                self.status = "AI replied".into();
                            }
                        }
                        Err(err) => {
                            self.ai.messages.push(ChatMessage {
                                role: ChatRole::Assistant,
                                text: err,
                                is_error: true,
                            });
                            self.status = "AI request failed — see AI Chat".into();
                        }
                    }
                }
                Msg::AiModels(res) => {
                    self.ai.fetching_models = false;
                    match res {
                        Ok((models, local_flag)) => {
                            if let Some(online) = local_flag {
                                self.ai.local_server_online = Some(online);
                                if !online {
                                    self.ai.fetched_models.clear();
                                    self.ai.models_status = "Local server not detected on localhost.".into();
                                } else {
                                    self.ai.models_status = format!("Loaded {} local model(s).", models.len());
                                    self.ai.fetched_models = models;
                                }
                            } else {
                                self.ai.models_status = format!("Loaded {} live model(s) from provider.", models.len());
                                self.ai.fetched_models = models;
                            }
                            if !self.ai.fetched_models.is_empty() {
                                let slot = self
                                    .ai
                                    .config
                                    .effective_provider()
                                    .unwrap_or(self.ai.config.provider)
                                    .as_str()
                                    .to_string();
                                self.ai
                                    .config
                                    .cached_models
                                    .insert(slot, self.ai.fetched_models.clone());
                                if let Some(first) = self.ai.fetched_models.first() {
                                    if self.ai.config.model.trim().is_empty() {
                                        self.ai.config.model = first.clone();
                                    }
                                }
                                self.save_config();
                            }
                        }
                        Err(e) => {
                            self.ai.models_status = e;
                        }
                    }
                }
                Msg::AiTestResult(res) => {
                    self.ai.testing_connection = false;
                    match res {
                        Ok(msg) => {
                            if self
                                .ai
                                .config
                                .effective_provider()
                                .map(|p| p.is_local())
                                .unwrap_or(false)
                            {
                                self.ai.local_server_online = Some(true);
                            }
                            self.ai.test_result = Some((true, msg));
                        }
                        Err(err) => {
                            if self
                                .ai
                                .config
                                .effective_provider()
                                .map(|p| p.is_local())
                                .unwrap_or(false)
                            {
                                self.ai.local_server_online = Some(false);
                            }
                            self.ai.test_result = Some((false, err));
                        }
                    }
                }
                Msg::GitLog(s) => {
                    self.git_log.push_str(&s);
                    if self.git_log.len() > 8000 {
                        let mut cut = self.git_log.len() - 6000;
                        while !self.git_log.is_char_boundary(cut) {
                            cut += 1;
                        }
                        self.git_log.drain(..cut);
                    }
                }
                Msg::CloneDone(r) => {
                    self.cloning = false;
                    match r {
                        Ok(p) => {
                            self.set_root(p);
                            self.status = "Cloned and opened repository".into();
                        }
                        Err(e) => self.status = format!("Clone failed: {e}"),
                    }
                }
                Msg::PublishDone(ok) => {
                    self.publishing = false;
                    self.status = if ok {
                        format!("Published ({}) to GitHub", self.publish_mode.label())
                    } else {
                        "Publish failed (enable Show Git Logs for details)".into()
                    };
                }
                Msg::GitHubRepos(user, repos) => {
                    self.gh_connected = true;
                    if !user.is_empty() {
                        self.gh_username = user;
                    }
                    self.remote_repos = repos;
                    self.save_config();
                }
                Msg::InternetStatus(online) => {
                    self.is_online = online;
                    if online {
                        self.offline_notice = None;
                    }
                }
                Msg::SystemTheme(dark) => {
                    self.system_is_dark = dark;
                }
                Msg::AuthDone(ok) => {
                    self.authorizing = false;
                    let was_interactive = self.gh_auth_interactive;
                    self.gh_auth_interactive = false;
                    if ok {
                        self.gh_connected = true;
                        self.save_config();
                        if was_interactive {
                            self.status = "Connected to GitHub — repositories loaded".into();
                        }
                    } else {
                        if self.remote_repos.is_empty() {
                            self.gh_connected = false;
                        }
                        if was_interactive {
                            self.status = "GitHub sign-in cancelled or failed — click Connect with GitHub to retry".into();
                        }
                    }
                }
                Msg::CompilerInstallLog(line) => {
                    self.compiler_install_log.push_str(&line);
                }
                Msg::CompilerInstallDone(res) => {
                    self.installing_compiler = false;
                    match res {
                        Ok(bin_dir) => {
                            self.compilers = detect_compilers();
                            warmup_c_compiler_bg(&self.compilers);
                            self.clang_format_path = find_clang_format();
                            self.toolchain_setup_seen = true;
                            if self.compilers.c.is_some() {
                                self.toolchain_setup_open = false;
                            }
                            self.save_config();
                            self.status = format!(
                                "Toolchain ready ({})",
                                bin_dir.display()
                            );
                        }
                        Err(err) => {
                            self.compiler_install_log
                                .push_str(&format!("\nError: {err}\n"));
                            self.status = "Toolchain installation failed — click Agree & Download All to retry".into();
                        }
                    }
                }
                Msg::GitInstallLog(line) => {
                    self.git_install_log.push_str(&line);
                }
                Msg::GitInstallDone(res) => {
                    self.installing_git = false;
                    match res {
                        Ok(bin_dir) => {
                            self.git_installed = detect_git().is_some();
                            self.git_prompt = false;
                            self.git_uac_denied = false;
                            self.status = format!(
                                "Git installed & added to PATH ({})",
                                bin_dir.display()
                            );
                            if self.git_installed {
                                self.github_open = true;
                            }
                        }
                        Err(err) => {
                            if let Some(clean_err) = err.strip_prefix("UAC_DENIED:") {
                                self.git_uac_denied = true;
                                self.git_install_log.push_str(&format!("\n{clean_err}\n"));
                                self.status = if cfg!(windows) { "Windows permission denied — retry or use No-Admin Portable Git" } else { "Authorization cancelled — retry or install gcc/git in terminal" }.into();
                            } else {
                                self.git_uac_denied = true;
                                self.git_install_log.push_str(&format!("\nError: {err}\n"));
                                self.status = if cfg!(windows) { "Git installation failed — retry or install without admin" } else { "Git installation failed — click Retry Install or install in terminal" }.into();
                            }
                        }
                    }
                }
            }
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if self.autosave {
            let now = Instant::now();
            let mut pending = false;
            let mut saved = false;
            for t in self.tabs.iter_mut().filter(|t| t.dirty) {
                if now.duration_since(t.last_edit) > AUTOSAVE_DELAY {
                    if fs::write(&t.path, &t.text).is_ok() {
                        t.dirty = false;
                        saved = true;
                    }
                } else {
                    pending = true;
                }
            }
            if pending {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
            if saved {
                self.status = "Autosaved".into();
                self.on_saved();
            }
        }
        if let Some(due) = self.publish_due {
            if Instant::now() >= due {
                self.publish_due = None;
                if self.auto_publish && !self.publishing && self.git_installed {
                    self.start_publish(ctx, true);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
    }

    fn do_find(&mut self, act: FindAct, row_h: f32) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let f = &mut self.finder;
        let matches = find_all(&tab.text, &f.query, f.case);
        let n = matches.len();
        if n == 0 {
            f.cur = None;
            return;
        }
        match act {
            FindAct::Next => f.cur = Some(f.cur.map(|c| (c + 1) % n).unwrap_or(0)),
            FindAct::Prev => f.cur = Some(f.cur.map(|c| (c + n - 1) % n).unwrap_or(n - 1)),
            FindAct::Replace => match f.cur.filter(|c| *c < n) {
                Some(c) => {
                    let (s, e) = matches[c];
                    let bs = char_to_byte(&tab.text, s);
                    let be = char_to_byte(&tab.text, e);
                    tab.text.replace_range(bs..be, &f.replace);
                    tab.prev_text = tab.text.clone();
                    tab.dirty = true;
                    tab.last_edit = Instant::now();
                    let m2 = find_all(&tab.text, &f.query, f.case);
                    f.cur = if m2.is_empty() {
                        None
                    } else {
                        Some(c.min(m2.len() - 1))
                    };
                }
                None => f.cur = Some(0),
            },
            FindAct::ReplaceAll => {
                for (s, e) in matches.iter().rev() {
                    let bs = char_to_byte(&tab.text, *s);
                    let be = char_to_byte(&tab.text, *e);
                    tab.text.replace_range(bs..be, &f.replace);
                }
                tab.prev_text = tab.text.clone();
                tab.dirty = true;
                tab.last_edit = Instant::now();
                f.cur = None;
                self.status = format!("Replaced {n} occurrence(s)");
                return;
            }
            FindAct::Close => return,
        }
        let matches = find_all(&tab.text, &f.query, f.case);
        if let Some((s, _)) = f.cur.and_then(|c| matches.get(c)) {
            let line = tab.text.chars().take(*s).filter(|c| *c == '\n').count();
            self.pending_scroll = Some((line as f32 * row_h - 140.0).max(0.0));
        }
    }

    fn apply_autocomplete(&mut self, ctx: &egui::Context, eid: egui::Id, idx: usize) {
        let Some(item) = self.ac.items.get(idx).cloned() else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let bs = char_to_byte(&tab.text, self.ac.prefix_start);
        let be = char_to_byte(&tab.text, self.ac.cursor_idx);
        if bs <= be && be <= tab.text.len() {
            // Multi-line snippets are already indentation-aligned with exact cursor_back by `c_intellisense`
            let inserted_chars = item.insert.chars().count();
            let mut new_cursor =
                (self.ac.prefix_start + inserted_chars).saturating_sub(item.cursor_back);
            tab.text.replace_range(bs..be, &item.insert);

            // Auto-add required C header if missing (and never duplicate)
            let is_c_file = is_c_header_or_source(&tab.path);
            if is_c_file {
                if let Some(hdr) = item.header {
                    let added = ensure_header(&mut tab.text, hdr);
                    if added > 0 {
                        new_cursor += added;
                        self.status = format!("Auto-added #include {hdr}");
                    }
                }
            }

            tab.prev_text = tab.text.clone();
            tab.dirty = true;
            tab.last_edit = Instant::now();
            set_editor_cursor(ctx, eid, new_cursor);
        }
        self.ac.open = false;
                self.ac.show_popup = false;
        self.ac.dismissed_at = None;
    }
}

// ───────────────────────────── UI ─────────────────────────────

