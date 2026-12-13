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
    Ai,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PublishMode {
    OnlyC,
    OnlyExe,
    CAndExe,
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
    fn from_str(s: &str) -> Self {
        if s.trim() == "light" {
            Self::Light
        } else {
            Self::Dark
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
    CompilerInstallLog(String),
    CompilerInstallDone(Result<PathBuf, String>),
    #[allow(dead_code)]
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
    #[allow(dead_code)]
    cur: Option<usize>,
}

struct Search<'a> {
    q: &'a str,
    case: bool,
    #[allow(dead_code)]
    cur: Option<usize>,
}

struct TreeState {
    active: Option<PathBuf>,
    can_paste: bool,
    sort: FileSort,
}

#[derive(Clone, Copy)]
enum CompKind {
    Function,
    Snippet,
    Keyword,
    Type,
    Header,
    Local,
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
        }
    }
}

#[derive(Clone)]
struct CompletionItem {
    label: String,
    insert: String,
    detail: &'static str,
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
    custom_out_bg: Option<[u8; 3]>,
    custom_editor_fg: Option<[u8; 3]>,
    custom_output_fg: Option<[u8; 3]>,
    custom_input_fg: Option<[u8; 3]>,
    border_mode: Option<BorderEffectMode>,
    border_trigger: Option<BorderTrigger>,
    border_color1: Option<[u8; 3]>,
    border_color2: Option<[u8; 3]>,
    border_color3: Option<[u8; 3]>,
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
    ai_model: String,
    ai_custom_url: String,
    ai_auto_fill: Option<bool>,
    ai_auto_explain_errors: Option<bool>,
    ai_auto_fix_errors: Option<bool>,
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
    github_open: bool,
    theme: ThemeMode,
    custom_bg: Option<[u8; 3]>,
    custom_btn: Option<[u8; 3]>,
    custom_out_bg: Option<[u8; 3]>,
    custom_editor_fg: Option<[u8; 3]>,
    custom_output_fg: Option<[u8; 3]>,
    custom_input_fg: Option<[u8; 3]>,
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

    // compulsory C compiler auto-installer
    compilers: Compilers,
    installing_compiler: bool,
    compiler_install_log: String,

    // editor state
    autosave: bool,
    finder: Finder,
    ac: AutoComplete,
    cursor_ln_col: (usize, usize),
    pending_scroll: Option<f32>,
    status: String,

    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}
