fn default_clone_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Documents")
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| p.display().to_string())
}

/// Returns the lowercase file extension (without leading dot), or empty string if none.
fn file_ext_lower(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default()
}

/// True for `.c` and `.h` files.
fn is_c_header_or_source(p: &Path) -> bool {
    matches!(file_ext_lower(p).as_str(), "c" | "h")
}

/// True for C / C++ source and header files.
fn is_c_family_file(p: &Path) -> bool {
    matches!(
        file_ext_lower(p).as_str(),
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp"
    )
}

/// Shared short badge label & accent color for editor tabs and New File previews.
fn file_badge_for_ext(ext: &str, accent_col: Color32) -> (&'static str, Color32) {
    match ext {
        "c" => ("C", accent_col),
        "h" => ("H", Color32::from_rgb(156, 108, 245)),
        "txt" => ("TXT", Color32::from_rgb(86, 182, 140)),
        "csv" | "tsv" => ("CSV", Color32::from_rgb(52, 198, 130)),
        "json" => ("JSON", Color32::from_rgb(235, 178, 65)),
        "md" | "markdown" => ("MD", Color32::from_rgb(96, 165, 250)),
        "log" => ("LOG", Color32::from_rgb(148, 163, 184)),
        _ => ("FILE", Color32::from_rgb(148, 163, 184)),
    }
}

fn lang_label(p: &Path) -> &'static str {
    match file_ext_lower(p).as_str() {
        "c" => "C",
        "h" => "C Header",
        "cpp" | "cc" | "cxx" => "C++",
        "txt" => "Text",
        "csv" => "CSV",
        "tsv" => "TSV",
        "json" => "JSON",
        "md" | "markdown" => "Markdown",
        "xml" => "XML",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "js" => "JavaScript",
        "ts" => "TypeScript",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "ini" | "cfg" | "conf" => "Config",
        "log" => "Log",
        "sql" => "SQL",
        "sh" | "bat" | "ps1" => "Script",
        "rs" => "Rust",
        "py" => "Python",
        _ => "Plain Text",
    }
}

fn file_kind_preview(name: &str) -> String {
    let ext = file_ext_lower(Path::new(name));
    match ext.as_str() {
        "c" => "C Source File".to_string(),
        "h" => "C Header File".to_string(),
        "cpp" | "cc" | "cxx" => "C++ Source File".to_string(),
        "txt" => "Text File".to_string(),
        "csv" => "CSV File".to_string(),
        "tsv" => "TSV File".to_string(),
        "json" => "JSON File".to_string(),
        "md" | "markdown" => "Markdown File".to_string(),
        "xml" => "XML File".to_string(),
        "html" | "htm" => "HTML File".to_string(),
        "css" => "CSS File".to_string(),
        "js" => "JavaScript File".to_string(),
        "ts" => "TypeScript File".to_string(),
        "yaml" | "yml" => "YAML File".to_string(),
        "toml" => "TOML File".to_string(),
        "ini" | "cfg" | "conf" => "Config File".to_string(),
        "log" => "Log File".to_string(),
        "sql" => "SQL File".to_string(),
        "py" => "Python File".to_string(),
        "rs" => "Rust File".to_string(),
        "" => "File".to_string(),
        other => format!("{} File", other.to_uppercase()),
    }
}

fn template_for(name: &str) -> String {
    let ext = file_ext_lower(Path::new(name));
    match ext.as_str() {
        "c" => C_TEMPLATE.to_string(),
        "h" => {
            let guard = Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("HEADER")
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>();
            format!("#ifndef {guard}_H\n#define {guard}_H\n\n\n#endif // {guard}_H\n")
        }
        "cpp" | "cc" | "cxx" => CPP_TEMPLATE.to_string(),
        "rs" => RS_TEMPLATE.to_string(),
        "py" => PY_TEMPLATE.to_string(),
        _ => String::new(),
    }
}

fn unique_path(dir: &Path, name: &OsStr) -> PathBuf {
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut n = 1;
    loop {
        let cand = if n == 1 {
            format!("{stem} copy{ext}")
        } else {
            format!("{stem} copy {n}{ext}")
        };
        let path = dir.join(cand);
        if !path.exists() {
            return path;
        }
        n += 1;
    }
}

fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_recursive(&e.path(), &dst.join(e.file_name()))?;
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

fn remove_any(p: &Path) -> std::io::Result<()> {
    if p.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}

fn first_c_file(dir: &Path) -> Option<PathBuf> {
    let main = dir.join("main.c");
    if main.exists() {
        return Some(main);
    }
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "c").unwrap_or(false))
        .collect();
    v.sort();
    v.into_iter().next()
}


fn char_to_byte(t: &str, c: usize) -> usize {
    t.char_indices().nth(c).map(|(b, _)| b).unwrap_or(t.len())
}

fn find_all(text: &str, q: &str, case: bool) -> Vec<(usize, usize)> {
    if q.is_empty() {
        return vec![];
    }
    let norm = |c: char| {
        if case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let t: Vec<char> = text.chars().map(norm).collect();
    let p: Vec<char> = q.chars().map(norm).collect();
    let mut out = vec![];
    let mut i = 0;
    while i + p.len() <= t.len() {
        if t[i..i + p.len()] == p[..] {
            out.push((i, i + p.len()));
            i += p.len();
        } else {
            i += 1;
        }
    }
    out
}

// ───────────────────────────── compilers ─────────────────────────────

fn new_cmd(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn add_path(cmd: &mut Command, dir: &Option<PathBuf>) {
    if let Some(d) = dir {
        let mut paths = vec![d.clone()];
        if let Some(old) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&old));
        }
        if let Ok(j) = std::env::join_paths(paths) {
            cmd.env("PATH", j);
        }
    }
}

fn probe(cmd: &str) -> Option<String> {
    let o = new_cmd(cmd).arg("--version").output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
    )
}

fn windows_compiler_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        r"C:\msys64\ucrt64\bin",
        r"C:\msys64\mingw64\bin",
        r"C:\msys64\clang64\bin",
        r"C:\msys64\mingw32\bin",
        r"C:\MinGW\bin",
        r"C:\mingw64\bin",
        r"C:\mingw32\bin",
        r"C:\w64devkit\bin",
        r"C:\TDM-GCC-64\bin",
        r"C:\Program Files\LLVM\bin",
        r"C:\Program Files\CodeBlocks\MinGW\bin",
        r"C:\Program Files (x86)\Dev-Cpp\MinGW64\bin",
        r"C:\Dev-Cpp\MinGW64\bin",
        r"C:\ProgramData\mingw64\mingw64\bin",
        r"C:\ProgramData\chocolatey\lib\mingw\tools\install\mingw64\bin",
        r"C:\tcc",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        v.insert(0, local.join("CCompiler").join("w64devkit").join("bin"));
        v.insert(1, local.join("CCompiler").join("mingw64").join("bin"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        v.push(
            home.join("scoop")
                .join("apps")
                .join("gcc")
                .join("current")
                .join("bin"),
        );
        v.push(
            home.join("scoop")
                .join("apps")
                .join("mingw")
                .join("current")
                .join("bin"),
        );
        v.push(home.join("w64devkit").join("bin"));
        v.push(home.join("mingw64").join("bin"));
    }
    v
}

fn find_tool(names: &[&str]) -> Option<Tool> {
    // 1. Check system PATH directly
    for n in names {
        if let Some(v) = probe(n) {
            return Some(Tool {
                cmd: n.to_string(),
                dir: None,
                version: v,
            });
        }
    }
    // 2. On Windows, check `where` and all known MinGW / MSYS2 / LLVM / CodeBlocks / Dev-C++ paths
    if cfg!(windows) {
        for n in names {
            if let Ok(o) = new_cmd("where").arg(n).output() {
                if o.status.success() {
                    if let Some(first) = String::from_utf8_lossy(&o.stdout).lines().next() {
                        let p = PathBuf::from(first.trim());
                        if p.exists() {
                            if let Some(v) = probe(&p.to_string_lossy()) {
                                return Some(Tool {
                                    cmd: p.to_string_lossy().to_string(),
                                    dir: p.parent().map(|d| d.to_path_buf()),
                                    version: v,
                                });
                            }
                        }
                    }
                }
            }
        }
        for d in windows_compiler_dirs() {
            for n in names {
                let p = d.join(format!("{n}.exe"));
                if p.exists() {
                    if let Some(v) = probe(&p.to_string_lossy()) {
                        return Some(Tool {
                            cmd: p.to_string_lossy().to_string(),
                            dir: Some(d.clone()),
                            version: v,
                        });
                    }
                }
            }
        }
    }
    None
}

fn detect_compilers() -> Compilers {
    Compilers {
        c: find_tool(&["gcc", "cc", "clang", "tcc"]),
        cpp: find_tool(&["g++", "clang++"]),
    }
}

#[cfg(target_os = "linux")]
fn linux_pkg_install_args(pkg_kind: &str) -> Option<(Vec<&'static str>, &'static str)> {
    if probe("apt-get").is_some() {
        if pkg_kind == "git" {
            Some((vec!["apt-get", "install", "-y", "git"], "sudo apt install -y git"))
        } else {
            Some((vec!["apt-get", "install", "-y", "build-essential"], "sudo apt install -y build-essential"))
        }
    } else if probe("dnf").is_some() {
        if pkg_kind == "git" {
            Some((vec!["dnf", "install", "-y", "git"], "sudo dnf install -y git"))
        } else {
            Some((vec!["dnf", "install", "-y", "gcc", "gcc-c++", "make"], "sudo dnf install -y gcc gcc-c++ make"))
        }
    } else if probe("pacman").is_some() {
        if pkg_kind == "git" {
            Some((vec!["pacman", "-S", "--noconfirm", "git"], "sudo pacman -S git"))
        } else {
            Some((vec!["pacman", "-S", "--noconfirm", "base-devel"], "sudo pacman -S base-devel"))
        }
    } else if probe("zypper").is_some() {
        if pkg_kind == "git" {
            Some((vec!["zypper", "install", "-y", "git"], "sudo zypper install -y git"))
        } else {
            Some((vec!["zypper", "install", "-y", "gcc", "gcc-c++", "make"], "sudo zypper install -y gcc gcc-c++ make"))
        }
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn install_linux_compiler_job(tx: &Sender<Msg>, ctx: &egui::Context) -> Result<PathBuf, String> {
    let Some((args, manual_cmd)) = linux_pkg_install_args("compiler") else {
        return Err("No supported package manager found (apt, dnf, pacman, zypper). Please install gcc and g++ manually.".into());
    };
    if probe("pkexec").is_none() {
        return Err(format!("pkexec not found. Run in terminal: {manual_cmd}"));
    }
    clog(tx, ctx, format!("Running with pkexec: {manual_cmd}
"));
    let out = new_cmd("pkexec")
        .args(&args)
        .output()
        .map_err(|e| format!("Failed to run pkexec: {e}
Run manually: {manual_cmd}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !stdout.trim().is_empty() {
        clog(tx, ctx, format!("{stdout}
"));
    }
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        if code == 126 || code == 127 {
            return Err(format!("UAC_DENIED: Authorization cancelled. Run manually: {manual_cmd}"));
        }
        return Err(format!("Install failed: {stderr}
Run manually: {manual_cmd}"));
    }
    clog(tx, ctx, "Done! C compiler installed.
");
    Ok(PathBuf::from("/usr/bin"))
}

fn clog(tx: &Sender<Msg>, ctx: &egui::Context, s: impl Into<String>) {
    let _ = tx.send(Msg::CompilerInstallLog(s.into()));
    ctx.request_repaint();
}

fn install_mingw_job(tx: &Sender<Msg>, ctx: &egui::Context) -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        return install_linux_compiler_job(tx, ctx);
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        return Err(
            "Automatic compiler download is for Windows and Linux. On macOS run `xcode-select --install`."
                .to_string(),
        );
    }

    #[cfg(windows)]
    {
    let install_root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CCompiler");
    let _ = fs::create_dir_all(&install_root);

    clog(tx, ctx, format!("Install folder: {}\n", install_root.display()));
    clog(
        tx,
        ctx,
        "1/4 Fetching latest MinGW-w64 (w64devkit) release from GitHub...\n",
    );

    let api_out = new_cmd("curl")
        .args([
            "-sSL",
            "-H",
            "User-Agent: C-Compiler-IDE",
            "https://api.github.com/repos/skeeto/w64devkit/releases/latest",
        ])
        .output()
        .map_err(|e| format!("Failed to run curl: {e}"))?;
    if !api_out.status.success() {
        return Err("Could not reach GitHub to fetch MinGW-w64 release info.".into());
    }

    let json = String::from_utf8_lossy(&api_out.stdout);
    let dl_url = find_w64devkit_asset_url(&json).ok_or_else(|| {
        "Could not find w64devkit x64 download URL in release metadata.".to_string()
    })?;
    let archive_name = dl_url.rsplit('/').next().unwrap_or("w64devkit.7z.exe");
    let archive_path = std::env::temp_dir().join(archive_name);

    clog(tx, ctx, format!("2/4 Downloading {archive_name}...\n"));
    let dl_out = new_cmd("curl")
        .args(["-sSL", "-o"])
        .arg(&archive_path)
        .arg(&dl_url)
        .output()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !dl_out.status.success() || !archive_path.exists() {
        return Err("Failed to download MinGW-w64 archive. Check your internet connection.".into());
    }

    clog(tx, ctx, "3/4 Extracting MinGW-w64...\n");
    if archive_name.ends_with(".zip") {
        let ps = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            archive_path.display().to_string().replace('\'', "''"),
            install_root.display().to_string().replace('\'', "''"),
        );
        let ex = new_cmd("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .output()
            .map_err(|e| format!("Extraction failed: {e}"))?;
        if !ex.status.success() {
            return Err(format!(
                "Extraction failed: {}",
                String::from_utf8_lossy(&ex.stderr).trim()
            ));
        }
    } else {
        let out_arg = format!("-o{}", install_root.display());
        let ex = new_cmd(&archive_path)
            .args(["-y", &out_arg])
            .output()
            .map_err(|e| format!("Extraction failed: {e}"))?;
        if !ex.status.success() {
            return Err(format!(
                "Extraction failed: {}",
                String::from_utf8_lossy(&ex.stderr).trim()
            ));
        }
    }
    let _ = fs::remove_file(&archive_path);

    let bin_dir = find_gcc_bin_dir(&install_root)
        .ok_or_else(|| "Extracted archive, but gcc.exe was not found.".to_string())?;

    clog(
        tx,
        ctx,
        format!(
            "4/4 Adding {} to User Environment PATH...\n",
            bin_dir.display()
        ),
    );
    let bin_escaped = bin_dir.display().to_string().replace('\'', "''");
    let ps_path = format!(
        "$bin = '{bin_escaped}'; \
         $cur = [Environment]::GetEnvironmentVariable('Path', 'User'); \
         if (-not $cur) {{ $cur = '' }}; \
         $parts = $cur -split ';' | Where-Object {{ $_ -ne '' }}; \
         if ($parts -notcontains $bin) {{ \
             $newPath = ($parts + $bin) -join ';'; \
             [Environment]::SetEnvironmentVariable('Path', $newPath, 'User'); \
         }}"
    );
    let path_out = new_cmd("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps_path,
        ])
        .output()
        .map_err(|e| format!("Failed to update PATH: {e}"))?;
    if !path_out.status.success() {
        return Err(format!(
            "Failed to update PATH: {}",
            String::from_utf8_lossy(&path_out.stderr).trim()
        ));
    }

    let mut paths = vec![bin_dir.clone()];
    if let Some(old) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&old));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        std::env::set_var("PATH", joined);
    }

    clog(tx, ctx, "Done! MinGW-w64 is ready to use.\n");
    Ok(bin_dir)
    }
}

#[cfg(windows)]
fn find_w64devkit_asset_url(json: &str) -> Option<String> {
    let mut best_zip: Option<String> = None;
    let mut best_7z_exe: Option<String> = None;
    let mut rest = json;
    while let Some((url, rem)) = extract_json_str_by_key(rest, "browser_download_url") {
        let low = url.to_lowercase();
        if low.contains("w64devkit-x64-") && low.ends_with(".zip") {
            best_zip = Some(url);
        } else if low.contains("w64devkit-x64-") && low.ends_with(".7z.exe") {
            best_7z_exe = Some(url);
        }
        rest = rem;
    }
    best_zip.or(best_7z_exe)
}

#[cfg(windows)]
fn find_gcc_bin_dir(root: &Path) -> Option<PathBuf> {
    for rel in ["w64devkit/bin", "mingw64/bin", "bin"] {
        let d = root.join(rel);
        if d.join("gcc.exe").exists() {
            return Some(d);
        }
    }
    if let Ok(rd) = fs::read_dir(root) {
        for e in rd.filter_map(|x| x.ok()) {
            let p = e.path().join("bin");
            if p.join("gcc.exe").exists() {
                return Some(p);
            }
        }
    }
    None
}

// ───────────────────────────── compile & run ─────────────────────────────

fn fnv1a_hash_str(parts: &[&[u8]]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for chunk in parts {
        for &b in *chunk {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn is_tcc_tool(tool: &Tool) -> bool {
    let low = tool.cmd.to_lowercase();
    low.ends_with("tcc") || low.ends_with("tcc.exe") || low.contains("\\tcc\\")
}

fn ensure_unbuf_header(build: &Path, is_c: bool, tool: &Tool) -> PathBuf {
    let hdr = build.join(if is_c {
        "ide_unbuf.h"
    } else {
        "ide_unbuf_cpp.h"
    });
    let need_write = fs::read_to_string(&hdr)
        .map(|s| s != UNBUF_HEADER)
        .unwrap_or(true);
    if need_write {
        let _ = fs::write(&hdr, UNBUF_HEADER);
    }

    // Precompile ide_unbuf.h into ide_unbuf.h.gch once per GCC/Clang version
    // so <stdio.h> doesn't get re-parsed from scratch on every compile.
    if is_c && !is_tcc_tool(tool) {
        let gch = build.join("ide_unbuf.h.gch");
        let ver_file = build.join("ide_unbuf.gch.ver");
        let sig = format!("{}|{}|{}", tool.cmd, tool.version, UNBUF_HEADER.len());
        let up_to_date = gch.exists()
            && fs::read_to_string(&ver_file)
                .map(|v| v == sig)
                .unwrap_or(false);
        if !up_to_date {
            let _ = fs::remove_file(&gch);
            let mut pch = new_cmd(&tool.cmd);
            pch.args([
                "-x",
                "c-header",
                "-pipe",
                "-O0",
                "-g0",
                "-fno-asynchronous-unwind-tables",
            ])
            .arg(&hdr)
            .arg("-o")
            .arg(&gch);
            add_path(&mut pch, &tool.dir);
            if pch.output().map(|o| o.status.success()).unwrap_or(false) && gch.exists() {
                let _ = fs::write(&ver_file, sig);
            } else {
                let _ = fs::remove_file(&gch);
            }
        }
    }
    hdr
}

fn c_build_dir() -> PathBuf {
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("CCompiler").join("build");
        if fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    #[cfg(unix)]
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    {
        let p = cache.join("c-compiler-ide").join("build");
        if fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    let p = std::env::temp_dir().join("c_compiler_build");
    let _ = fs::create_dir_all(&p);
    p
}

#[cfg(windows)]
fn add_defender_build_exclusion(compiler_dir: Option<PathBuf>) {
    #[cfg(windows)]
    {
        let build = c_build_dir();
        let build_esc = build.to_string_lossy().replace('\'', "''");
        let mut ps = format!("Add-MpPreference -ExclusionPath '{build_esc}'");
        if let Some(cdir) = compiler_dir {
            let cdir_esc = cdir.to_string_lossy().replace('\'', "''");
            ps.push_str(&format!("; Add-MpPreference -ExclusionPath '{cdir_esc}'"));
        }
        let ps_escaped = ps.replace('"', "`\"");
        let arg = format!(
            "Start-Process powershell -Verb RunAs -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command',\"{ps_escaped}\""
        );
        thread::spawn(move || {
            let _ = new_cmd("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &arg])
                .status();
        });
    }
    #[cfg(not(windows))]
    {
        let _ = compiler_dir;
    }
}

/// Keeps only the `keep` most recently run compiled binaries + `.hash` files in `build`.
/// Preserves shared precompiled header files (`ide_unbuf.h`, `ide_unbuf.h.gch`).
fn prune_build_cache(build: &Path, keep: usize, keep_stem: &str) {
    let Ok(rd) = fs::read_dir(build) else {
        return;
    };
    let mut entries: std::collections::HashMap<String, std::time::SystemTime> =
        std::collections::HashMap::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem = if let Some(s) = name.strip_suffix("_run.hash") {
            s
        } else if let Some(s) = name.strip_suffix("_run.exe") {
            s
        } else if let Some(s) = name.strip_suffix("_run") {
            s
        } else {
            continue;
        };
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        let cur = entries.entry(stem.to_string()).or_insert(UNIX_EPOCH);
        if modified > *cur {
            *cur = modified;
        }
    }
    if entries.len() <= keep {
        return;
    }
    let mut list: Vec<(String, std::time::SystemTime)> = entries.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1));
    let mut kept = 0usize;
    for (stem, _) in list {
        if stem == keep_stem || kept < keep {
            kept += 1;
            continue;
        }
        let _ = fs::remove_file(build.join(format!("{stem}_run.exe")));
        let _ = fs::remove_file(build.join(format!("{stem}_run")));
        let _ = fs::remove_file(build.join(format!("{stem}_run.hash")));
    }
}

/// Deletes all cached compiled binaries and `.hash` files in the build folder.
fn clear_build_cache() -> usize {
    let build = c_build_dir();
    let Ok(rd) = fs::read_dir(&build) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in rd.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.ends_with("_run.exe") || name.ends_with("_run") || name.ends_with("_run.hash") {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn warmup_c_compiler_bg(comp: &Compilers) {
    let Some(tool) = comp.c.clone() else {
        return;
    };
    if is_tcc_tool(&tool) {
        return;
    }
    thread::spawn(move || {
        let build = c_build_dir();
        let _ = ensure_unbuf_header(&build, true, &tool);
    });
}

fn any_local_header_newer(dir: &Path, exe: &Path) -> bool {
    let Ok(exe_meta) = fs::metadata(exe) else {
        return true;
    };
    let Ok(exe_mod) = exe_meta.modified() else {
        return true;
    };
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for e in rd.flatten() {
        let p = e.path();
        if matches!(file_ext_lower(&p).as_str(), "h" | "hpp") {
            if let Ok(m) = fs::metadata(&p).and_then(|md| md.modified()) {
                if m > exe_mod {
                    return true;
                }
            }
        }
    }
    false
}

fn emit(tx: &Sender<Msg>, ctx: &egui::Context, s: impl Into<String>, k: Kind) {
    let _ = tx.send(Msg::Out(s.into(), k));
    ctx.request_repaint();
}

fn pipe_reader<R: Read + Send + 'static>(
    mut r: R,
    tx: Sender<Msg>,
    ctx: egui::Context,
    kind: Kind,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut buf = [0u8; 2048];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => emit(
                    &tx,
                    &ctx,
                    String::from_utf8_lossy(&buf[..n]).to_string(),
                    kind,
                ),
            }
        }
    })
}

fn execute(
    file: &Path,
    srx: Receiver<StdinCmd>,
    stop: &AtomicBool,
    comp: &Compilers,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) {
    let ext = file_ext_lower(file);
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let build = c_build_dir();
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or("program".into());
    let exe = build.join(if cfg!(windows) {
        format!("{stem}_run.exe")
    } else {
        format!("{stem}_run")
    });
    let hash_file = build.join(format!("{stem}_run.hash"));

    let mut run_cmd: Command;
    let mut run_dir: Option<PathBuf> = None;
    let mut freshly_compiled = false;

    match ext.as_str() {
        "py" => {
            let py = ["python3", "python"].iter().find(|n| probe(n).is_some());
            let Some(py) = py else {
                emit(tx, ctx, "Python was not found on this machine.\n", Kind::Error);
                return;
            };
            run_cmd = new_cmd(py);
            run_cmd.arg("-u").arg(file);
        }
        "c" | "cpp" | "cc" | "cxx" | "rs" => {
            let is_c = ext == "c";
            let src_bytes = fs::read(file).unwrap_or_default();
            let tool_opt = if ext == "rs" {
                None
            } else if is_c {
                comp.c.as_ref()
            } else {
                comp.cpp.as_ref()
            };

            let cache_key = fnv1a_hash_str(&[
                file.to_string_lossy().as_bytes(),
                &src_bytes,
                ext.as_bytes(),
                tool_opt.map(|t| t.cmd.as_bytes()).unwrap_or(b"rustc"),
                tool_opt.map(|t| t.version.as_bytes()).unwrap_or(b""),
            ]);

            let can_use_cache = exe.exists()
                && fs::read_to_string(&hash_file)
                    .map(|h| h.trim() == cache_key)
                    .unwrap_or(false)
                && !any_local_header_newer(&dir, &exe);

            if can_use_cache {
                if let Some(tool) = tool_opt {
                    run_dir = tool.dir.clone();
                }
                let _ = fs::write(&hash_file, &cache_key);
                prune_build_cache(&build, 10, &stem);
                emit(tx, ctx, "Compiled (cached 0.00s)\n\n", Kind::Info);
            } else {
                let _ = fs::remove_file(&exe);
                let mut compile;
                if ext == "rs" {
                    if probe("rustc").is_none() {
                        emit(
                            tx,
                            ctx,
                            "rustc was not found. Install Rust from https://rustup.rs\n",
                            Kind::Error,
                        );
                        return;
                    }
                    compile = new_cmd("rustc");
                    compile.arg("-C").arg("opt-level=0").arg(file).arg("-o").arg(&exe);
                } else {
                    let Some(tool) = tool_opt else {
                        emit(
                            tx,
                            ctx,
                            if is_c {
                                "No C compiler found.\n"
                            } else {
                                "No C++ compiler (g++) found.\n"
                            },
                            Kind::Error,
                        );
                        return;
                    };
                    let hdr = ensure_unbuf_header(&build, is_c, tool);
                    let is_tcc = is_tcc_tool(tool);
                    compile = new_cmd(&tool.cmd);
                    if !is_tcc {
                        // Fast dev build flags: stream cc1->as in memory (-pipe), skip optimization & debug/unwind tables
                        compile.args([
                            "-pipe",
                            "-O0",
                            "-g0",
                            "-fno-asynchronous-unwind-tables",
                        ]);
                    }
                    compile
                        .arg("-include")
                        .arg(&hdr)
                        .arg(file)
                        .arg("-o")
                        .arg(&exe);
                    if is_c {
                        let src_text = String::from_utf8_lossy(&src_bytes);
                        if src_text.contains("math.h")
                            || src_text.contains("complex.h")
                            || src_text.contains("tgmath.h")
                        {
                            compile.arg("-lm");
                        }
                    }
                    add_path(&mut compile, &tool.dir);
                    run_dir = tool.dir.clone();
                }

                let c_start = Instant::now();
                emit(tx, ctx, "Compiling...\n", Kind::Info);
                match compile.current_dir(&dir).output() {
                    Err(e) => {
                        emit(
                            tx,
                            ctx,
                            format!("Failed to start compiler: {e}\n"),
                            Kind::Error,
                        );
                        return;
                    }
                    Ok(o) => {
                        let diag = String::from_utf8_lossy(&o.stderr).to_string();
                        if !o.status.success() {
                            emit(tx, ctx, diag, Kind::Error);
                            emit(tx, ctx, "\n=== Compilation Failed ===\n", Kind::Error);
                            return;
                        }
                        if !diag.trim().is_empty() {
                            emit(tx, ctx, diag, Kind::Error);
                        }
                    }
                }
                let _ = fs::write(&hash_file, &cache_key);
                prune_build_cache(&build, 10, &stem);
                let c_secs = c_start.elapsed().as_secs_f32();
                emit(tx, ctx, format!("Compiled in {c_secs:.2}s\n\n"), Kind::Info);
                freshly_compiled = true;
            }
            run_cmd = new_cmd(&exe);
            add_path(&mut run_cmd, &run_dir);
        }
        _ => {
            emit(
                tx,
                ctx,
                format!("Unsupported file type '.{ext}'. Use .c, .cpp, .rs or .py\n"),
                Kind::Error,
            );
            return;
        }
    }

    let start = Instant::now();
    let mut child = match run_cmd
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            emit(
                tx,
                ctx,
                format!("Failed to start program: {e}\n"),
                Kind::Error,
            );
            return;
        }
    };

    let had_stdin = Arc::new(AtomicBool::new(false));
    if let Some(mut si) = child.stdin.take() {
        let had_stdin_bg = Arc::clone(&had_stdin);
        thread::spawn(move || {
            while let Ok(cmd) = srx.recv() {
                match cmd {
                    StdinCmd::Line(s) => {
                        had_stdin_bg.store(true, Ordering::Relaxed);
                        if si.write_all(s.as_bytes()).is_err()
                            || si.write_all(b"\n").is_err()
                            || si.flush().is_err()
                        {
                            break;
                        }
                    }
                    StdinCmd::Eof => break,
                }
            }
        });
    }
    let h1 = child
        .stdout
        .take()
        .map(|p| pipe_reader(p, tx.clone(), ctx.clone(), Kind::Normal));
    let h2 = child
        .stderr
        .take()
        .map(|p| pipe_reader(p, tx.clone(), ctx.clone(), Kind::Error));

    let mut stopped = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {}
            Err(_) => break None,
        }
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            stopped = true;
            break None;
        }
        thread::sleep(Duration::from_millis(2));
    };
    if let Some(h) = h1 {
        let _ = h.join();
    }
    if let Some(h) = h2 {
        let _ = h.join();
    }

    let secs = start.elapsed().as_secs_f32();
    let is_void_main = (ext == "c" || ext == "cpp") && uses_void_main(file);
    let void_main_ok = is_void_main
        && status
            .and_then(|s| s.code())
            .map(|c| (0..=100_000).contains(&c))
            .unwrap_or(false);
    match status {
        Some(s) if s.success() || void_main_ok => {
            emit(
                tx,
                ctx,
                format!("\n\n=== Code Execution Successful ===  ({secs:.2}s)\n"),
                Kind::Info,
            );
            if cfg!(windows)
                && freshly_compiled
                && !had_stdin.load(Ordering::Relaxed)
                && secs >= 2.0
            {
                emit(
                    tx,
                    ctx,
                    "Tip: Slow first run is caused by Windows Defender scanning the new .exe. Go to Settings -> Workspace & Build -> Build Cache & Windows Defender to exclude the build folder (~0.02s).\n",
                    Kind::Info,
                );
            }
        }
        Some(s) => emit(
            tx,
            ctx,
            format!(
                "\n\n=== Code Exited With Errors (exit code {}) ===  ({secs:.2}s)\n",
                s.code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "signal".into())
            ),
            Kind::Error,
        ),
        None if stopped => emit(tx, ctx, "\n\n=== Stopped by user ===\n", Kind::Error),
        None => emit(tx, ctx, "\n\n=== Execution error ===\n", Kind::Error),
    }
}


/// Returns true when a C/C++ source file declares `void main`.
fn uses_void_main(file: &Path) -> bool {
    fs::read_to_string(file)
        .map(|source| {
            let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
            compact.contains("voidmain(") || compact.contains("voidmain(void)")
        })
        .unwrap_or(false)
}


// Returns the decoded string value for a JSON key and the remaining input after it.
fn extract_json_str_by_key<'a>(input: &'a str, key: &str) -> Option<(String, &'a str)> {
    let needle = format!("\"{}\"", key);
    let key_pos = input.find(&needle)?;
    let after_key = &input[key_pos + needle.len()..];
    let colon = after_key.find(':')?;
    let mut rest = after_key[colon + 1..].trim_start();
    if !rest.starts_with('"') { return None; }
    rest = &rest[1..];
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Some((out, &rest[idx + 1..])),
            '\\' => {
                let (_, escaped) = chars.next()?;
                match escaped {
                    '"' => out.push('"'), '\\' => out.push('\\'), '/' => out.push('/'),
                    'n' => out.push('\n'), 'r' => out.push('\r'), 't' => out.push('\t'),
                    'b' => out.push('\u{0008}'), 'f' => out.push('\u{000c}'),
                    other => out.push(other),
                }
            }
            c => out.push(c),
        }
    }
    None
}

// ───────────────────────────── clang-format & Full Toolchain Installer ─────────────────────────────

fn find_clang_format() -> Option<PathBuf> {
    let probe_bin = |bin: &Path| -> bool {
        new_cmd(bin)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|st| st.success())
            .unwrap_or(false)
    };

    if probe_bin(Path::new("clang-format")) {
        return Some(PathBuf::from("clang-format"));
    }

    #[cfg(windows)]
    {
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files\LLVM\bin\clang-format.exe"),
            PathBuf::from(r"C:\msys64\ucrt64\bin\clang-format.exe"),
            PathBuf::from(r"C:\msys64\mingw64\bin\clang-format.exe"),
            PathBuf::from(r"C:\msys64\clang64\bin\clang-format.exe"),
            PathBuf::from(r"C:\mingw64\bin\clang-format.exe"),
        ];
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            candidates.push(local.join("Programs").join("LLVM").join("bin").join("clang-format.exe"));
            candidates.push(local.join("CCompiler").join("llvm").join("bin").join("clang-format.exe"));
            candidates.push(local.join("CCompiler").join("tools").join("bin").join("clang-format.exe"));
        }
        for c in candidates {
            if c.exists() && probe_bin(&c) {
                return Some(c);
            }
        }
    }
    None
}

fn format_with_clang_format(bin: &Path, code: &str, filename: &str) -> Option<String> {
    let style = "{BasedOnStyle: LLVM, IndentWidth: 4, TabWidth: 4, UseTab: Never, BreakBeforeBraces: Attach, ColumnLimit: 100}";
    let mut child = new_cmd(bin)
        .args([
            &format!("--assume-filename={filename}"),
            &format!("--style={style}"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(code.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if out.status.success() {
        String::from_utf8(out.stdout).ok()
    } else {
        None
    }
}

#[cfg(windows)]
fn prepend_process_and_user_path(bin_dir: &Path) {
    let bin_escaped = bin_dir.display().to_string().replace('\'', "''");
    let ps_path = format!(
        "$bin = '{bin_escaped}'; \
         $cur = [Environment]::GetEnvironmentVariable('Path', 'User'); \
         if (-not $cur) {{ $cur = '' }}; \
         $parts = $cur -split ';' | Where-Object {{ $_ -ne '' }}; \
         if ($parts -notcontains $bin) {{ \
             $newPath = ($parts + $bin) -join ';'; \
             [Environment]::SetEnvironmentVariable('Path', $newPath, 'User'); \
         }}"
    );
    let _ = new_cmd("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_path])
        .output();

    let mut paths = vec![bin_dir.to_path_buf()];
    if let Some(old) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&old));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        std::env::set_var("PATH", joined);
    }
}

#[cfg(windows)]
fn find_clang_format_windows_exe_url(json: &str) -> Option<String> {
    let mut best: Option<String> = None;
    let mut rest = json;
    while let Some((url, rem)) = extract_json_str_by_key(rest, "browser_download_url") {
        let low = url.to_lowercase();
        let fname = low.rsplit('/').next().unwrap_or("");
        if fname.starts_with("clang-format")
            && fname.contains("windows")
            && (fname.contains("amd64") || fname.contains("x86_64") || fname.contains("x64"))
            && fname.ends_with(".exe")
            && !fname.ends_with(".sig")
            && !fname.ends_with(".sha512")
        {
            best = Some(url);
        }
        rest = rem;
    }
    best
}

#[cfg(windows)]
fn install_clang_format_standalone_windows(
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> Option<PathBuf> {
    clog(
        tx,
        ctx,
        "\n── Downloading standalone clang-format.exe (no full LLVM) ──\n",
    );
    let bin_dir = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CCompiler")
        .join("tools")
        .join("bin");
    let _ = fs::create_dir_all(&bin_dir);
    let target_exe = bin_dir.join("clang-format.exe");

    let repos = [
        "https://api.github.com/repos/cpp-linter/clang-tools-static-binaries/releases/latest",
        "https://api.github.com/repos/muttleyxd/clang-tools-static-binaries/releases/latest",
    ];

    let mut dl_url: Option<String> = None;
    for api_url in repos {
        if let Ok(out) = new_cmd("curl")
            .args(["-sSL", "-H", "User-Agent: C-Compiler-IDE", api_url])
            .output()
        {
            if out.status.success() {
                let json = String::from_utf8_lossy(&out.stdout);
                if let Some(u) = find_clang_format_windows_exe_url(&json) {
                    dl_url = Some(u);
                    break;
                }
            }
        }
    }

    let Some(url) = dl_url else {
        clog(
            tx,
            ctx,
            "Could not locate standalone clang-format.exe release asset.\n",
        );
        return None;
    };

    clog(tx, ctx, "Downloading standalone clang-format.exe (~3 MB)...\n");
    let dl = new_cmd("curl")
        .args(["-sSL", "-o"])
        .arg(&target_exe)
        .arg(&url)
        .output()
        .ok()?;
    if dl.status.success() && target_exe.exists() {
        prepend_process_and_user_path(&bin_dir);
        clog(
            tx,
            ctx,
            format!("clang-format ready at {}\n", target_exe.display()),
        );
        return Some(bin_dir);
    }
    let _ = fs::remove_file(&target_exe);
    clog(tx, ctx, "Failed to download standalone clang-format.exe.\n");
    None
}

fn install_full_toolchain_job(
    need_gcc: bool,
    need_clang_format: bool,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> Result<PathBuf, String> {
    clog(
        tx,
        ctx,
        "Built-in C IntelliSense Engine & tree-sitter-c AST parser: Bundled and ready (0 MB download).\n",
    );

    let mut last_dir = PathBuf::from(".");
    if need_gcc {
        last_dir = install_mingw_job(tx, ctx)?;
    } else {
        clog(tx, ctx, "C Compiler (GCC): Already installed.\n");
    }

    #[cfg(windows)]
    {
        if need_clang_format {
            if let Some(bin) = install_clang_format_standalone_windows(tx, ctx) {
                last_dir = bin;
            } else {
                clog(
                    tx,
                    ctx,
                    "Note: clang-format could not be downloaded right now. Built-in C formatter remains active.\n",
                );
            }
        } else {
            clog(tx, ctx, "clang-format: Already installed.\n");
        }
    }

    #[cfg(not(windows))]
    {
        if need_clang_format {
            clog(
                tx,
                ctx,
                "Install clang-format via your system package manager if needed (e.g. `sudo pacman -S clang` or `sudo apt install clang-format`).\n",
            );
        }
    }

    clog(tx, ctx, "\nLightweight toolchain setup complete!\n");
    Ok(last_dir)
}


/// Detects whether the host OS is currently using Dark Mode (Windows Registry / Linux DE).
/// Defaults to dark (`true`) if the OS preference cannot be determined.
fn detect_system_dark_mode() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(out) = Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.contains("AppsUseLightTheme") {
                    if let Some(val) = line.split_whitespace().last() {
                        if val == "0x1" || val == "1" {
                            return false;
                        }
                        if val == "0x0" || val == "0" {
                            return true;
                        }
                    }
                }
            }
        }
        return true;
    }
    #[cfg(not(windows))]
    {
        if let Ok(gtk) = std::env::var("GTK_THEME") {
            let low = gtk.to_lowercase();
            if low.contains("dark") {
                return true;
            }
            if low.contains("light") {
                return false;
            }
        }
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            if text.contains("prefer-dark") {
                return true;
            }
            if text.contains("prefer-light") || text.contains("default") {
                return false;
            }
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            if let Ok(kde) = fs::read_to_string(home.join(".config").join("kdeglobals")) {
                for line in kde.lines() {
                    if let Some(val) = line.strip_prefix("ColorScheme=") {
                        let low = val.to_lowercase();
                        if low.contains("dark") {
                            return true;
                        }
                        if low.contains("light") {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod system_tools_tests {
    use super::*;

    #[test]
    fn file_ext_helpers_handle_case_and_missing_ext() {
        assert_eq!(file_ext_lower(Path::new("Main.C")), "c");
        assert_eq!(file_ext_lower(Path::new("data.TXT")), "txt");
        assert_eq!(file_ext_lower(Path::new("Makefile")), "");
        assert!(is_c_header_or_source(Path::new("utils.H")));
        assert!(!is_c_header_or_source(Path::new("notes.txt")));
        assert!(is_c_family_file(Path::new("demo.cpp")));
        assert!(!is_c_family_file(Path::new("data.csv")));
    }

    #[test]
    fn templates_and_labels_match_file_types() {
        assert_eq!(lang_label(Path::new("a.c")), "C");
        assert_eq!(lang_label(Path::new("a.txt")), "Text");
        assert_eq!(lang_label(Path::new("a.csv")), "CSV");
        assert_eq!(file_kind_preview("hello.c"), "C Source File");
        assert_eq!(file_kind_preview("notes.txt"), "Text File");
        assert!(template_for("math_utils.h").contains("#ifndef MATH_UTILS_H"));
        assert!(template_for("main.c").contains("int main()"));
        assert!(template_for("data.txt").is_empty());
    }
}
