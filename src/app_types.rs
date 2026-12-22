#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Error,
    Info,
    Input,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Editor,
    Output,
    Workspace,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiSettingsTab {
    Provider,
    Models,
    Automation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GithubTab {
    Account,
    Repositories,
    Publish,
    Logs,
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum PublishMode {
    OnlyC,
    OnlyExe,
    CAndExe,
}

#[allow(dead_code)]
impl PublishMode {
    fn label(self) -> &'static str {
        match self {
            Self::OnlyC => ".c",
            Self::OnlyExe => ".exe",
            Self::CAndExe => ".c & .exe",
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::OnlyC => "c",
            Self::OnlyExe => "exe",
            Self::CAndExe => "both",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.trim() {
            "exe" => Self::OnlyExe,
            "both" => Self::CAndExe,
            _ => Self::OnlyC,
        }
    }
}

#[derive(Clone)]
struct PublishFileSettings {
    c_cpp: bool,
    executables: bool,
    text_docs: bool,
    images: bool,
    videos: bool,
    pdfs: bool,
    other_project: bool,
    custom_exts: String,
}

impl Default for PublishFileSettings {
    fn default() -> Self {
        Self {
            c_cpp: true,
            executables: false,
            text_docs: true,
            images: true,
            videos: true,
            pdfs: true,
            other_project: true,
            custom_exts: String::new(),
        }
    }
}

impl PublishFileSettings {
    fn allowed_extensions(&self) -> Vec<String> {
        let mut exts: Vec<String> = Vec::new();
        if self.c_cpp {
            for e in ["c", "h", "cpp", "hpp", "cc", "cxx", "hh"] {
                exts.push(e.to_string());
            }
        }
        if self.executables {
            for e in ["exe", "out", "bin", "dll"] {
                exts.push(e.to_string());
            }
        }
        if self.text_docs {
            for e in ["txt", "md", "csv", "json", "xml", "yaml", "yml", "ini", "toml", "log"] {
                exts.push(e.to_string());
            }
        }
        if self.images {
            for e in ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico"] {
                exts.push(e.to_string());
            }
        }
        if self.videos {
            for e in ["mp4", "mkv", "webm", "mov", "avi"] {
                exts.push(e.to_string());
            }
        }
        if self.pdfs {
            exts.push("pdf".to_string());
        }
        if self.other_project {
            for e in ["rs", "py", "js", "ts", "html", "css", "sh", "bat", "ps1", "sql", "zip"] {
                exts.push(e.to_string());
            }
        }
        for raw in self.custom_exts.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
            let clean = raw.trim().trim_start_matches('.').to_lowercase();
            if !clean.is_empty() && !exts.contains(&clean) {
                exts.push(clean);
            }
        }
        exts
    }

    fn matches_path(&self, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return self.text_docs
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| matches!(n, "Makefile" | "README" | "LICENSE" | "Dockerfile"))
                    .unwrap_or(false);
        };
        let low = ext.to_lowercase();
        self.allowed_extensions().iter().any(|x| x == &low)
    }

    fn summary_label(&self) -> String {
        let mut parts = Vec::new();
        if self.c_cpp { parts.push("C/C++"); }
        if self.executables { parts.push("Exe"); }
        if self.text_docs { parts.push("Text"); }
        if self.images { parts.push("Img"); }
        if self.videos { parts.push("Vid"); }
        if self.pdfs { parts.push("PDF"); }
        if self.other_project { parts.push("Other"); }
        if parts.is_empty() && !self.custom_exts.trim().is_empty() {
            return "Custom".to_string();
        }
        if parts.len() >= 4 {
            "All".to_string()
        } else if parts.is_empty() {
            "None".to_string()
        } else {
            parts.join("+")
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeMode {
    System,
    Dark,
    Light,
}

impl ThemeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
    fn from_str(s: &str) -> Self {
        match s.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FormatterMode {
    BuiltIn,
    ClangFormat,
}

impl FormatterMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::BuiltIn => "builtin",
            Self::ClangFormat => "clang-format",
        }
    }
    fn from_str(s: &str) -> Self {
        match s.trim() {
            "clang-format" => Self::ClangFormat,
            _ => Self::BuiltIn,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontStyle {
    DefaultMono,
    Consolas,
    CascadiaMono,
    CourierNew,
    LucidaConsole,
    SegoeUi,
    Calibri,
    Georgia,
    Verdana,
    Proportional,
}

impl FontStyle {
    const ALL: [FontStyle; 10] = [
        Self::DefaultMono,
        Self::Consolas,
        Self::CascadiaMono,
        Self::CourierNew,
        Self::LucidaConsole,
        Self::SegoeUi,
        Self::Calibri,
        Self::Georgia,
        Self::Verdana,
        Self::Proportional,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::DefaultMono => "Default Mono",
            Self::Consolas => "Consolas",
            Self::CascadiaMono => "Cascadia Mono",
            Self::CourierNew => "Courier New",
            Self::LucidaConsole => "Lucida Console",
            Self::SegoeUi => "Segoe UI",
            Self::Calibri => "Calibri",
            Self::Georgia => "Georgia (Serif)",
            Self::Verdana => "Verdana",
            Self::Proportional => "Sans-Serif",
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::DefaultMono => "default_mono",
            Self::Consolas => "consolas",
            Self::CascadiaMono => "cascadia",
            Self::CourierNew => "courier",
            Self::LucidaConsole => "lucida",
            Self::SegoeUi => "segoe",
            Self::Calibri => "calibri",
            Self::Georgia => "georgia",
            Self::Verdana => "verdana",
            Self::Proportional => "proportional",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.trim() {
            "consolas" => Self::Consolas,
            "cascadia" => Self::CascadiaMono,
            "courier" => Self::CourierNew,
            "lucida" => Self::LucidaConsole,
            "segoe" => Self::SegoeUi,
            "calibri" => Self::Calibri,
            "georgia" => Self::Georgia,
            "verdana" => Self::Verdana,
            "proportional" => Self::Proportional,
            _ => Self::DefaultMono,
        }
    }

    fn font_id(self, size: f32) -> FontId {
        match self {
            Self::DefaultMono => FontId::monospace(size),
            Self::Consolas => FontId::new(size, FontFamily::Name("consolas".into())),
            Self::CascadiaMono => FontId::new(size, FontFamily::Name("cascadia".into())),
            Self::CourierNew => FontId::new(size, FontFamily::Name("courier".into())),
            Self::LucidaConsole => FontId::new(size, FontFamily::Name("lucida".into())),
            Self::SegoeUi => FontId::new(size, FontFamily::Name("segoe".into())),
            Self::Calibri => FontId::new(size, FontFamily::Name("calibri".into())),
            Self::Georgia => FontId::new(size, FontFamily::Name("georgia".into())),
            Self::Verdana => FontId::new(size, FontFamily::Name("verdana".into())),
            Self::Proportional => FontId::proportional(size),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileSort {
    AToZ,
    Newest,
    Oldest,
}

impl FileSort {
    fn label(self) -> &'static str {
        match self {
            Self::AToZ => "A-Z",
            Self::Newest => "Newest",
            Self::Oldest => "Oldest",
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::AToZ => "atoz",
            Self::Newest => "newest",
            Self::Oldest => "oldest",
        }
    }
    fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "newest" => Self::Newest,
            "oldest" => Self::Oldest,
            _ => Self::AToZ,
        }
    }
}

enum Msg {
    Out(String, Kind),
    RunDone,
    GitLog(String),
    CloneDone(Result<PathBuf, String>),
    PublishDone(bool),
    GitHubRepos(String, Vec<(String, String)>),
    AuthDone(bool),
    InternetStatus(bool),
    SystemTheme(bool),
    CompilerInstallLog(String),
    CompilerInstallDone(Result<PathBuf, String>),
    GitInstallLog(String),
    GitInstallDone(Result<PathBuf, String>),
    AiReply(Result<String, String>),
    AiModels(Result<(Vec<String>, Option<bool>), String>),
    AiTestResult(Result<String, String>),
}

enum StdinCmd {
    Line(String),
    Eof,
}

#[derive(Clone)]
struct Tool {
    cmd: String,
    dir: Option<PathBuf>,
    version: String,
}

#[derive(Clone, Default)]
struct Compilers {
    c: Option<Tool>,
    cpp: Option<Tool>,
}

struct OpenFile {
    id: u64,
    path: PathBuf,
    name: String,
    text: String,
    prev_text: String,
    dirty: bool,
    last_edit: Instant,
}

enum FileOp {
    Open(PathBuf),
    Select(PathBuf),
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    Copy(PathBuf),
    Cut(PathBuf),
    Paste(PathBuf),
    PublishSingle(PathBuf),
    ToggleNeverPublish(PathBuf),
    TogglePin(PathBuf),
    ToggleFilterC,
    ToggleFilterTxt,
    ToggleFilterExe,
    ToggleFilterAll,
}

enum Dialog {
    NewFile { dir: PathBuf, name: String },
    NewFolder { dir: PathBuf, name: String },
    Rename { path: PathBuf, name: String },
    Delete { path: PathBuf },
    FolderRequired,
}

#[derive(Clone, Copy)]
enum FindAct {
    Next,
    Prev,
    Replace,
    ReplaceAll,
    Close,
}

#[derive(Default)]
struct Finder {
    open: bool,
    focus: bool,
    query: String,
    replace: String,
    case: bool,
    cur: Option<usize>,
}

struct Search<'a> {
    q: &'a str,
    case: bool,
    #[allow(dead_code)]
    cur: Option<usize>,
}

#[derive(Clone, PartialEq, Eq)]
struct ExplorerFilter {
    show_c: bool,
    show_txt: bool,
    show_exe: bool,
    show_all: bool,
}

impl Default for ExplorerFilter {
    fn default() -> Self {
        Self {
            show_c: true,
            show_txt: true,
            show_exe: false,
            show_all: false,
        }
    }
}

impl ExplorerFilter {
    fn matches_file(&self, path: &Path) -> bool {
        if self.show_all {
            return true;
        }
        let ext = file_ext_lower(path);
        if self.show_c && matches!(ext.as_str(), "c" | "h") {
            return true;
        }
        if self.show_txt && ext == "txt" {
            return true;
        }
        if self.show_exe && matches!(ext.as_str(), "exe" | "out") {
            return true;
        }
        false
    }
}

struct TreeState {
    root: Option<PathBuf>,
    active: Option<PathBuf>,
    can_paste: bool,
    can_publish: bool,
    publishing: bool,
    sort: FileSort,
    never_publish: BTreeSet<String>,
    pinned_files: BTreeSet<String>,
    explorer_filter: ExplorerFilter,
    publish_settings: PublishFileSettings,
    custom_pinned_bg: Option<[u8; 3]>,
}

#[derive(Clone, Copy, Debug)]
enum CompKind {
    Function,
    Snippet,
    Keyword,
    Type,
    Header,
    Local,
    Field,
    Macro,
    Constant,
}

impl CompKind {
    fn badge(self) -> (&'static str, Color32) {
        match self {
            Self::Function => ("f", Color32::from_rgb(97, 175, 239)),
            Self::Snippet => ("s", Color32::from_rgb(229, 192, 123)),
            Self::Keyword => ("k", Color32::from_rgb(198, 120, 221)),
            Self::Type => ("t", Color32::from_rgb(86, 182, 194)),
            Self::Header => ("#", Color32::from_rgb(224, 108, 117)),
            Self::Local => ("v", Color32::from_rgb(152, 195, 121)),
            Self::Field => ("m", Color32::from_rgb(110, 200, 235)),
            Self::Macro => ("M", Color32::from_rgb(235, 130, 110)),
            Self::Constant => ("c", Color32::from_rgb(209, 154, 102)),
        }
    }

    fn kind_name(self) -> &'static str {
        match self {
            Self::Function => "Function",
            Self::Snippet => "Snippet",
            Self::Keyword => "Keyword",
            Self::Type => "Type",
            Self::Header => "Header",
            Self::Local => "Variable",
            Self::Field => "Field",
            Self::Macro => "Macro",
            Self::Constant => "Constant",
        }
    }
}

#[derive(Clone)]
struct CompletionItem {
    label: String,
    insert: String,
    detail: String,
    kind: CompKind,
    header: Option<&'static str>,
    cursor_back: usize,
}

#[derive(Default)]
struct AutoComplete {
    open: bool,
    prefix: String,
    prefix_start: usize,
    cursor_idx: usize,
    items: Vec<CompletionItem>,
    selected: usize,
    popup_pos: Pos2,
    dismissed_at: Option<usize>,
    show_popup: bool,
}

#[derive(Default)]
struct SavedConfig {
    root: Option<PathBuf>,
    clone_dest: Option<PathBuf>,
    clone_url: String,
    publish_mode: Option<PublishMode>,
    autosave: Option<bool>,
    auto_publish: Option<bool>,
    show_git_logs: Option<bool>,
    gh_connected: Option<bool>,
    gh_username: String,
    theme: Option<ThemeMode>,
    custom_bg: Option<[u8; 3]>,
    custom_btn: Option<[u8; 3]>,
    custom_topbar_bg: Option<[u8; 3]>,
    custom_tabbar_bg: Option<[u8; 3]>,
    custom_statusbar_bg: Option<[u8; 3]>,
    custom_out_bg: Option<[u8; 3]>,
    custom_explorer_bg: Option<[u8; 3]>,
    custom_pinned_bg: Option<[u8; 3]>,
    custom_editor_bg: Option<[u8; 3]>,
    custom_ai_bg: Option<[u8; 3]>,
    custom_editor_fg: Option<[u8; 3]>,
    custom_output_fg: Option<[u8; 3]>,
    custom_input_fg: Option<[u8; 3]>,
    output_blink_cursor: Option<bool>,
    border_mode: Option<BorderEffectMode>,
    border_trigger: Option<BorderTrigger>,
    border_color1: Option<[u8; 3]>,
    border_color2: Option<[u8; 3]>,
    border_color3: Option<[u8; 3]>,
    border_color4: Option<[u8; 3]>,
    border_color5: Option<[u8; 3]>,
    border_apply_output: Option<bool>,
    border_apply_chatbox: Option<bool>,
    file_sort: Option<FileSort>,
    editor_font_size: Option<f32>,
    editor_font_style: Option<FontStyle>,
    output_font_size: Option<f32>,
    output_font_style: Option<FontStyle>,
    last_file: Option<PathBuf>,
    ai_provider: Option<AiProvider>,
    ai_api_key: String,
    ai_saved_keys: std::collections::BTreeMap<String, String>,
    ai_cached_models: std::collections::BTreeMap<String, Vec<String>>,
    ai_model: String,
    ai_custom_url: String,
    ai_auto_fill: Option<bool>,
    ai_auto_explain_errors: Option<bool>,
    ai_auto_fix_errors: Option<bool>,
    pub_c_cpp: Option<bool>,
    pub_exe: Option<bool>,
    pub_text: Option<bool>,
    pub_images: Option<bool>,
    pub_videos: Option<bool>,
    pub_pdfs: Option<bool>,
    pub_other: Option<bool>,
    pub_custom_exts: String,
    never_publish: Vec<String>,
    pinned_files: Vec<String>,
    exp_show_c: Option<bool>,
    exp_show_txt: Option<bool>,
    exp_show_exe: Option<bool>,
    exp_show_all: Option<bool>,
    ac_enabled: Option<bool>,
    ac_ghost_text: Option<bool>,
    ac_smart_context: Option<bool>,
    ui_compact: Option<bool>,
    ui_rounding: Option<f32>,
    show_line_numbers: Option<bool>,
    highlight_current_line: Option<bool>,
    auto_close_pairs: Option<bool>,
    format_on_save: Option<bool>,
    formatter_mode: Option<FormatterMode>,
    tab_size: Option<u8>,
    toolchain_setup_seen: bool,
}

// ───────────────────────────── app ─────────────────────────────

struct App {
    root: Option<PathBuf>,
    selected: Option<PathBuf>,
    tabs: Vec<OpenFile>,
    active: usize,
    next_id: u64,
    clipboard: Option<(PathBuf, bool)>,
    dialog: Option<Dialog>,
    dialog_focus: bool,

    // Settings (theme, typography & tabs)
    settings_open: bool,
    settings_tab: SettingsTab,
    settings_search: String,
    ai_settings_open: bool,
    ai_settings_tab: AiSettingsTab,
    ai_settings_search: String,
    github_open: bool,
    github_tab: GithubTab,
    github_search: String,
    theme: ThemeMode,
    system_is_dark: bool,
    ui_compact: bool,
    ui_rounding: f32,
    custom_bg: Option<[u8; 3]>,
    custom_btn: Option<[u8; 3]>,
    custom_topbar_bg: Option<[u8; 3]>,
    custom_tabbar_bg: Option<[u8; 3]>,
    custom_statusbar_bg: Option<[u8; 3]>,
    custom_out_bg: Option<[u8; 3]>,
    custom_explorer_bg: Option<[u8; 3]>,
    custom_pinned_bg: Option<[u8; 3]>,
    custom_editor_bg: Option<[u8; 3]>,
    custom_ai_bg: Option<[u8; 3]>,
    custom_editor_fg: Option<[u8; 3]>,
    custom_output_fg: Option<[u8; 3]>,
    custom_input_fg: Option<[u8; 3]>,
    output_blink_cursor: bool,
    border_cfg: BorderConfig,
    file_sort: FileSort,
    is_online: bool,
    last_net_check: Option<Instant>,
    offline_notice: Option<Instant>,
    explorer_notice: Option<(String, Instant)>,
    editor_font_size: f32,
    editor_font_style: FontStyle,
    output_font_size: f32,
    output_font_style: FontStyle,

    // GitHub & Git
    clone_url: String,
    gh_url_input: String,
    clone_dest: PathBuf,
    commit_msg: String,
    git_log: String,
    cloning: bool,
    publishing: bool,
    authorizing: bool,
    auto_publish: bool,
    publish_mode: PublishMode,
    publish_settings: PublishFileSettings,
    never_publish: BTreeSet<String>,
    pinned_files: BTreeSet<String>,
    explorer_filter: ExplorerFilter,
    select_publish_open: bool,
    select_publish_files: Vec<(PathBuf, bool)>,
    publish_due: Option<Instant>,
    detected_repos: Vec<PathBuf>,
    remote_repos: Vec<(String, String)>,
    gh_connected: bool,
    gh_username: String,
    gh_startup_checked: bool,
    gh_auth_interactive: bool,
    repo_filter: String,
    show_git_logs: bool,
    git_installed: bool,
    git_prompt: bool,
    git_uac_denied: bool,
    installing_git: bool,
    git_install_log: String,
    git_identity_prompt: bool,
    git_user_name: String,
    git_user_email: String,
    git_identity_err: String,

    // inline interactive runtime console (no separate input box)
    output: Vec<(String, Kind)>,
    out_len: usize,
    running: bool,
    stop: Arc<AtomicBool>,
    stdin_tx: Option<Sender<StdinCmd>>,
    input_buf: String,
    console_focused: bool,
    last_error_line: Option<usize>,
    last_run_errors: String,
    auto_fix_pending: bool,

    // Universal AI Assistant
    ai: AiState,

    // C compiler + toolchain (GCC, clang-format, built-in C IntelliSense & tree-sitter-c)
    compilers: Compilers,
    clang_format_path: Option<PathBuf>,
    toolchain_setup_open: bool,
    toolchain_setup_seen: bool,
    open_picker_open: bool,
    installing_compiler: bool,
    compiler_install_log: String,

    // editor state
    autosave: bool,
    finder: Finder,
    ac: AutoComplete,
    ac_enabled: bool,
    ac_ghost_text: bool,
    ac_smart_context: bool,
    show_line_numbers: bool,
    highlight_current_line: bool,
    auto_close_pairs: bool,
    format_on_save: bool,
    formatter_mode: FormatterMode,
    tab_size: u8,
    intellisense: c_intellisense::CompletionEngine,
    cursor_ln_col: (usize, usize),
    diag_cache: Option<(u64, u64, Vec<c_intellisense::DiagnosticHint>)>,
    splash_started: Instant,
    splash_done: bool,
    pending_scroll: Option<f32>,
    status: String,

    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}
