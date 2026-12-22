// Git/GitHub integration helpers used by the application.
// Git is strictly required for all GitHub operations (browser sign-in via Git Credential Manager,
// repository cloning via `git clone`, and publishing via `git add/commit/push`).

fn prepend_process_path(dir: &Path) {
    let mut paths = vec![dir.to_path_buf()];
    if let Some(old) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&old) {
            if p != dir {
                paths.push(p);
            }
        }
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        std::env::set_var("PATH", joined);
    }
}

#[cfg(windows)]
fn add_dir_to_user_path(dir: &Path) -> Result<(), String> {
    prepend_process_path(dir);
    if !cfg!(windows) {
        return Ok(());
    }
    let dir_ps = dir.to_string_lossy().replace('\'', "''");
    let ps_path = format!(
        "$bin = '{dir_ps}'; \
         $cur = [Environment]::GetEnvironmentVariable('Path', 'User'); \
         if (-not $cur) {{ $cur = '' }}; \
         $parts = $cur -split ';' | Where-Object {{ $_ -ne '' }}; \
         if ($parts -notcontains $bin) {{ \
             $newPath = ($parts + $bin) -join ';'; \
             [Environment]::SetEnvironmentVariable('Path', $newPath, 'User'); \
         }}"
    );
    let out = new_cmd("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps_path,
        ])
        .output()
        .map_err(|e| format!("Failed to update User PATH: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Failed to update User PATH: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn windows_git_candidate_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        v.push(local.join("CCompiler").join("git").join("cmd").join("git.exe"));
        v.push(local.join("Programs").join("Git").join("cmd").join("git.exe"));
    }
    v.push(PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"));
    v.push(PathBuf::from(r"C:\Program Files (x86)\Git\cmd\git.exe"));
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        v.push(
            home.join("scoop")
                .join("apps")
                .join("git")
                .join("current")
                .join("cmd")
                .join("git.exe"),
        );
    }
    v
}

fn detect_git() -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if cfg!(windows) {
        new_cmd("where")
            .arg("git")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|s| PathBuf::from(s.trim()))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        new_cmd("which")
            .arg("git")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|s| PathBuf::from(s.trim()))
                    .collect()
            })
            .unwrap_or_default()
    };
    if let Some(p) = candidates.into_iter().find(|p| p.exists()) {
        return Some(p);
    }
    if cfg!(windows) {
        for p in windows_git_candidate_paths() {
            if p.exists() {
                if let Some(dir) = p.parent() {
                    prepend_process_path(dir);
                }
                return Some(p);
            }
        }
    }
    let output = new_cmd("git").arg("--version").output().ok()?;
    output.status.success().then(|| PathBuf::from("git"))
}

fn detect_gh_cli() -> bool {
    new_cmd("gh")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn read_git_global_config(key: &str) -> Option<String> {
    let output = new_cmd("git")
        .args(["config", "--global", "--get", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn read_git_effective_config(root: &Path, key: &str) -> Option<String> {
    let output = new_cmd("git")
        .arg("-C")
        .arg(root)
        .args(["config", "--get", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn set_git_global_config(key: &str, value: &str) -> bool {
    new_cmd("git")
        .args(["config", "--global", key, value])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn git_remote_url(root: &Path) -> Option<String> {
    let output = new_cmd("git")
        .arg("-C")
        .arg(root)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn git_current_branch(root: &Path) -> Option<String> {
    let output = new_cmd("git")
        .arg("-C")
        .arg(root)
        .args(["branch", "--show-current"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn discover_git_repos(root: &Path, exclude: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, exclude: &Path, found: &mut Vec<PathBuf>, depth: usize) {
        if depth > 6 {
            return;
        }
        if dir.join(".git").exists() {
            found.push(dir.to_path_buf());
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if path.is_dir()
                && !["target", "node_modules", ".cache", "appdata"].contains(&name.as_str())
            {
                walk(&path, exclude, found, depth + 1);
            }
        }
    }
    let mut found = Vec::new();
    if root.is_dir() {
        walk(root, exclude, &mut found, 0);
    }
    if exclude.is_dir() && !exclude.starts_with(root) {
        walk(exclude, root, &mut found, 0);
    }
    found.sort();
    found.dedup();
    found
}

fn normalize_url(input: &str) -> String {
    let mut value = input
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string();
    if value.starts_with("github.com/") {
        value = format!("https://{value}");
    }
    if value.starts_with("www.github.com/") {
        value = format!("https://{value}");
    }
    if value.contains("github.com/") && !value.contains("://") {
        value = format!("https://{value}");
    }
    while value.ends_with('/') {
        value.pop();
    }
    if value.ends_with(".git") {
        value.truncate(value.len() - 4);
    }
    if !value.is_empty() && !value.ends_with(".git") && value.contains("github.com/") {
        value.push_str(".git");
    }
    value
}

fn repo_name(url: &str) -> String {
    url.trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit('/')
        .next()
        .unwrap_or("repository")
        .trim()
        .to_string()
}

fn glog(tx: &Sender<Msg>, ctx: &egui::Context, message: impl Into<String>) {
    let _ = tx.send(Msg::GitLog(message.into()));
    ctx.request_repaint();
}

fn git_ilog(tx: &Sender<Msg>, ctx: &egui::Context, message: impl Into<String>) {
    let _ = tx.send(Msg::GitInstallLog(message.into()));
    ctx.request_repaint();
}

fn git_interactive(
    dir: &Path,
    args: &[&str],
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> Option<std::process::Output> {
    glog(tx, ctx, format!("> git {}\n", args.join(" ")));
    let output = new_cmd("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stdout.is_empty() {
        glog(tx, ctx, stdout.to_string());
    }
    if !stderr.is_empty() {
        glog(tx, ctx, stderr.to_string());
    }
    Some(output)
}

#[cfg(windows)]
fn find_mingit_asset_url(json: &str) -> Option<String> {
    let mut rest = json;
    while let Some((url, rem)) = extract_json_str_by_key(rest, "browser_download_url") {
        let low = url.to_lowercase();
        if low.contains("mingit-")
            && low.contains("64-bit.zip")
            && !low.contains("busybox")
        {
            return Some(url);
        }
        rest = rem;
    }
    None
}

#[cfg(windows)]
fn install_portable_git_job(tx: &Sender<Msg>, ctx: &egui::Context) -> Result<PathBuf, String> {
    let install_dir = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CCompiler")
        .join("git");
    let _ = fs::create_dir_all(&install_dir);

    git_ilog(
        tx,
        ctx,
        format!("Installing Portable Git (no admin needed) to {}\n", install_dir.display()),
    );
    git_ilog(tx, ctx, "1/4 Fetching latest Git for Windows release...\n");

    let api_out = new_cmd("curl")
        .args([
            "-sSL",
            "-H",
            "User-Agent: C-Compiler-IDE",
            "https://api.github.com/repos/git-for-windows/git/releases/latest",
        ])
        .output()
        .map_err(|e| format!("Failed to run curl: {e}"))?;
    if !api_out.status.success() {
        return Err("Could not reach GitHub to download Portable Git. Check your internet connection.".into());
    }

    let json = String::from_utf8_lossy(&api_out.stdout);
    let dl_url = find_mingit_asset_url(&json)
        .ok_or_else(|| "Could not locate MinGit 64-bit zip in latest Git for Windows release.".to_string())?;
    let zip_path = std::env::temp_dir().join("MinGit-64-bit.zip");

    git_ilog(tx, ctx, "2/4 Downloading Portable Git archive...\n");
    let dl_out = new_cmd("curl")
        .args(["-sSL", "-o"])
        .arg(&zip_path)
        .arg(&dl_url)
        .output()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !dl_out.status.success() || !zip_path.exists() {
        return Err("Failed to download Portable Git archive.".into());
    }

    git_ilog(tx, ctx, "3/4 Extracting Portable Git (no UAC prompt required)...\n");
    let zip_ps = zip_path.to_string_lossy().replace('\'', "''");
    let dst_ps = install_dir.to_string_lossy().replace('\'', "''");
    let ps_cmd = format!(
        "Expand-Archive -LiteralPath '{zip_ps}' -DestinationPath '{dst_ps}' -Force"
    );
    let ex_out = new_cmd("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps_cmd,
        ])
        .output()
        .map_err(|e| format!("Extraction failed: {e}"))?;
    let _ = fs::remove_file(&zip_path);
    if !ex_out.status.success() {
        return Err(format!(
            "Could not extract Portable Git: {}",
            String::from_utf8_lossy(&ex_out.stderr).trim()
        ));
    }

    let cmd_dir = install_dir.join("cmd");
    if !cmd_dir.join("git.exe").exists() {
        return Err("Portable Git extracted, but git.exe was not found.".into());
    }

    git_ilog(tx, ctx, "4/4 Adding Git to your User PATH...\n");
    add_dir_to_user_path(&cmd_dir)?;
    let _ = set_git_global_config("credential.helper", "manager");
    git_ilog(tx, ctx, "Done! Git is installed and ready to use.\n");
    Ok(cmd_dir)
}

fn install_git_job(
    portable: bool,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        let _ = portable;
        let Some((args, manual_cmd)) = linux_pkg_install_args("git") else {
            return Err("No supported package manager found. Please install git manually.".into());
        };
        if probe("pkexec").is_none() {
            return Err(format!("pkexec not found. Run in terminal: {manual_cmd}"));
        }
        git_ilog(tx, ctx, format!("Running with pkexec: {manual_cmd}
"));
        let out = new_cmd("pkexec")
            .args(&args)
            .output()
            .map_err(|e| format!("Failed to run pkexec: {e}
Run manually: {manual_cmd}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !stdout.trim().is_empty() {
            git_ilog(tx, ctx, format!("{stdout}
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
        git_ilog(tx, ctx, "Done! Git is installed and ready to use.
");
        return Ok(PathBuf::from("/usr/bin"));
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        let _ = portable;
        return Err("Install Git using your operating system package manager.".into());
    }
    #[cfg(windows)]
    {
    if portable {
        return install_portable_git_job(tx, ctx);
    }

    git_ilog(tx, ctx, "1/3 Starting Git for Windows installer (winget)...\n");
    git_ilog(
        tx,
        ctx,
        "Please click 'Yes' if Windows asks for permission to install Git.\n",
    );

    let out_res = new_cmd("winget")
        .args([
            "install",
            "--id",
            "Git.Git",
            "--exact",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ])
        .output();

    match out_res {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            if !stdout.trim().is_empty() {
                git_ilog(tx, ctx, format!("{}\n", stdout.trim()));
            }
            if !stderr.trim().is_empty() {
                git_ilog(tx, ctx, format!("{}\n", stderr.trim()));
            }

            if !out.status.success() {
                let code = out.status.code().unwrap_or(-1);
                let combined = format!("{stdout}\n{stderr}").to_lowercase();
                let uac_denied = code == 1223
                    || code == 1602
                    || code == 5
                    || code == -1978335189
                    || code == -1978335216
                    || combined.contains("cancel")
                    || combined.contains("denied")
                    || combined.contains("elevation")
                    || combined.contains("administrator")
                    || combined.contains("uac");
                if uac_denied {
                    return Err(
                        "UAC_DENIED:Windows permission was denied or cancelled. Click 'Retry Admin Install' and choose 'Yes', or click 'Install Without Admin' to install Portable Git with no UAC prompt."
                            .into(),
                    );
                }
                return Err(
                    "UAC_DENIED:Standard Git installer did not complete. You can retry Admin Install or click 'Install Without Admin' to install Portable Git automatically."
                        .into(),
                );
            }
        }
        Err(_) => {
            git_ilog(
                tx,
                ctx,
                "winget not available — switching to Portable Git (no admin needed)...\n",
            );
            return install_portable_git_job(tx, ctx);
        }
    }

    git_ilog(tx, ctx, "2/3 Locating Git and adding it to PATH...\n");
    if let Some(git_path) = detect_git() {
        let dir = git_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Git\cmd"));
        if dir.exists() {
            let _ = add_dir_to_user_path(&dir);
        }
        git_ilog(tx, ctx, "3/3 Git installed and configured in PATH!\n");
        Ok(dir)
    } else {
        Err(
            "UAC_DENIED:Git was not detected after running the installer (permission may have been denied). Click 'Retry Admin Install' or 'Install Without Admin'."
                .into(),
        )
    }
    }
}

/// Reads a GitHub credential via Git Credential Manager.
/// When `interactive` is true, triggers browser OAuth Sign-In with GitHub.
fn read_gcm_github_token(interactive: bool) -> Option<String> {
    // On Linux/macOS, prefer an existing GitHub CLI session if available.
    if !cfg!(windows) && detect_gh_cli() {
        if let Ok(out) = new_cmd("gh").args(["auth", "token"]).output() {
            if out.status.success() {
                let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !tok.is_empty() {
                    return Some(tok);
                }
            }
        }
    }
    if cfg!(windows) {
        if read_git_global_config("credential.helper").is_none() {
            let _ = set_git_global_config("credential.helper", "manager");
        }
    } else if probe("git-credential-manager").is_none() {
        return None;
    }
    let mut cmd = new_cmd("git");
    cmd.args(["credential", "fill"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", if interactive { "always" } else { "never" })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"protocol=https\nhost=github.com\n\n");
    }
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if let Some(pw) = line.strip_prefix("password=") {
            let pw = pw.trim();
            if !pw.is_empty() {
                return Some(pw.to_string());
            }
        }
    }
    None
}

fn clear_gcm_github_credentials() {
    if let Ok(mut child) = new_cmd("git")
        .args(["credential", "reject"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"protocol=https\nhost=github.com\n\n");
        }
        let _ = child.wait();
    }
}

/// Fetches the authenticated user's GitHub username + repositories using the OAuth token obtained from Git Credential Manager.
fn fetch_github_repos_via_api(token: &str) -> Result<(String, Vec<(String, String)>), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("Not signed in to GitHub.".into());
    }

    let user_out = new_cmd("curl")
        .args([
            "-sS",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: C-Compiler-IDE",
            "-H",
            &format!("Authorization: Bearer {token}"),
            "https://api.github.com/user",
        ])
        .output()
        .map_err(|e| format!("Failed to call GitHub API: {e}"))?;

    if !user_out.status.success() {
        return Err("Could not reach GitHub API. Check your internet connection.".into());
    }
    let user_json = String::from_utf8_lossy(&user_out.stdout);
    let username = match extract_json_str_by_key(&user_json, "login") {
        Some((u, _)) if !u.is_empty() => u,
        _ => {
            if let Some((msg, _)) = extract_json_str_by_key(&user_json, "message") {
                return Err(format!("GitHub sign-in failed: {msg}"));
            }
            return Err("GitHub session expired — click Connect with GitHub to sign in again.".into());
        }
    };

    let repos_out = new_cmd("curl")
        .args([
            "-sS",
            "--max-time",
            "20",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: C-Compiler-IDE",
            "-H",
            &format!("Authorization: Bearer {token}"),
            "https://api.github.com/user/repos?per_page=100&sort=updated&affiliation=owner,collaborator,organization_member",
        ])
        .output()
        .map_err(|e| format!("Failed to list GitHub repositories: {e}"))?;

    if !repos_out.status.success() {
        return Err("Failed to load repositories from GitHub.".into());
    }

    let json = String::from_utf8_lossy(&repos_out.stdout);
    let mut repos = Vec::new();
    let mut rest = json.as_ref();
    while let Some((full_name, after_name)) = extract_json_str_by_key(rest, "full_name") {
        if let Some((clone_url, next)) = extract_json_str_by_key(after_name, "clone_url") {
            if !full_name.is_empty() && !clone_url.is_empty() {
                repos.push((full_name, clone_url));
            }
            if next.len() >= rest.len() {
                break;
            }
            rest = next;
        } else {
            if after_name.len() >= rest.len() {
                break;
            }
            rest = after_name;
        }
    }

    Ok((username, repos))
}

/// Silently restores a GitHub session using Git Credential Manager or GitHub CLI (`gh`) when Git is installed.
fn silent_fetch_github_repos_job(
    manual_trigger: bool,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> bool {
    if detect_git().is_none() {
        return false;
    }

    // Path 1: Git Credential Manager stored browser OAuth session
    if let Some(gcm_token) = read_gcm_github_token(false) {
        match fetch_github_repos_via_api(&gcm_token) {
            Ok((user, repos)) => {
                let _ = tx.send(Msg::GitHubRepos(user, repos));
                ctx.request_repaint();
                return true;
            }
            Err(e) => {
                if manual_trigger {
                    glog(tx, ctx, format!("{e}\n"));
                }
            }
        }
    }

    // Path 2: GitHub CLI (`gh`) if installed and already signed in
    if detect_gh_cli() {
        if let Ok(out) = new_cmd("gh").args(["auth", "token"]).output() {
            if out.status.success() {
                let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !token.is_empty() {
                    if let Ok((user, repos)) = fetch_github_repos_via_api(&token) {
                        if manual_trigger {
                            glog(
                                tx,
                                ctx,
                                format!("Loaded {} repositories for @{user}.\n", repos.len()),
                            );
                        }
                        let _ = tx.send(Msg::GitHubRepos(user, repos));
                        ctx.request_repaint();
                        return true;
                    }
                }
            }
        }
    }

    if manual_trigger {
        glog(
            tx,
            ctx,
            "No saved GitHub sign-in found. Click 'Connect with GitHub' to sign in via your browser.\n",
        );
    }
    false
}

fn process_gh_login_line(
    line: &str,
    tx_l: &Sender<Msg>,
    ctx_l: &egui::Context,
    sent_e: &AtomicBool,
    opened_b: &AtomicBool,
    stdin_m: &std::sync::Mutex<Option<std::process::ChildStdin>>,
) {
    let mut clean = String::with_capacity(line.len());
    let mut in_esc = false;
    for ch in line.chars() {
        if ch == '\x1b' {
            in_esc = true;
            continue;
        }
        if in_esc {
            if ch.is_ascii_alphabetic() {
                in_esc = false;
            }
            continue;
        }
        if ch != '\r' {
            clean.push(ch);
        }
    }
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return;
    }
    glog(tx_l, ctx_l, format!("{trimmed}\n"));

    // Extract XXXX-XXXX one-time code and copy it to clipboard
    for word in trimmed.split_whitespace() {
        let w = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if w.len() == 9
            && w.as_bytes()[4] == b'-'
            && w.bytes().enumerate().all(|(i, b)| i == 4 || b.is_ascii_alphanumeric())
        {
            let _ = new_cmd("wl-copy").arg(w).status();
            let _ = new_cmd("xclip")
                .args(["-selection", "clipboard"])
                .stdin(Stdio::piped())
                .spawn()
                .and_then(|mut p| {
                    if let Some(mut s) = p.stdin.take() {
                        let _ = s.write_all(w.as_bytes());
                    }
                    Ok(())
                });
            glog(
                tx_l,
                ctx_l,
                format!("One-time code {w} copied to clipboard — paste it in your browser!\n"),
            );
        }
    }

    // Open browser directly with no terminal popup
    if cfg!(target_os = "linux")
        && !opened_b.load(Ordering::Relaxed)
        && trimmed.contains("https://github.com/login/device")
    {
        opened_b.store(true, Ordering::Relaxed);
        let _ = new_cmd("xdg-open")
            .arg("https://github.com/login/device")
            .spawn();
    }

    // Advance past "Press Enter to open..." inside invisible PTY
    if !sent_e.load(Ordering::Relaxed)
        && (trimmed.contains("Press Enter") || trimmed.contains("login/device"))
    {
        sent_e.store(true, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(250));
        if let Ok(mut guard) = stdin_m.lock() {
            if let Some(ref mut si) = *guard {
                let _ = si.write_all(b"\n");
                let _ = si.flush();
            }
        }
    }
}

/// Authenticates with GitHub in the user's browser using Git Credential Manager (Windows)
/// or an invisible GitHub CLI (`gh`) device-flow PTY (Linux, zero terminal popup).
fn github_browser_auth_job(tx: &Sender<Msg>, ctx: &egui::Context) -> bool {
    if detect_git().is_none() {
        glog(tx, ctx, "Git is required to connect with GitHub.\n");
        return false;
    }

    if cfg!(windows) || probe("git-credential-manager").is_some() {
        glog(
            tx,
            ctx,
            "Opening browser for GitHub Sign-In via Git Credential Manager...\n",
        );
        if let Some(token) = read_gcm_github_token(true) {
            match fetch_github_repos_via_api(&token) {
                Ok((user, repos)) => {
                    glog(
                        tx,
                        ctx,
                        format!("Signed in as @{user} ({} repositories loaded).\n", repos.len()),
                    );
                    let _ = tx.send(Msg::GitHubRepos(user, repos));
                    ctx.request_repaint();
                    return true;
                }
                Err(e) => {
                    glog(tx, ctx, format!("{e}\n"));
                }
            }
        }
    }

    if detect_gh_cli() {
        // Check if already logged in via `gh`
        if let Ok(out) = new_cmd("gh").args(["auth", "token"]).output() {
            if out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().is_empty() {
                let _ = new_cmd("gh").args(["auth", "setup-git"]).status();
                return silent_fetch_github_repos_job(true, tx, ctx);
            }
        }

        glog(tx, ctx, "Starting in-app GitHub browser sign-in...\n");

        // On Linux, wrap `gh auth login` in an invisible PTY via `script` so NO terminal window opens.
        let mut child_opt = if cfg!(target_os = "linux") && probe("script").is_some() {
            new_cmd("script")
                .args([
                    "-qefc",
                    "gh auth login --web --git-protocol https",
                    "/dev/null",
                ])
                .env("BROWSER", "true")
                .env("GH_NO_UPDATE_NOTIFIER", "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .ok()
        } else {
            new_cmd("gh")
                .args(["auth", "login", "--web", "--git-protocol", "https"])
                .env("BROWSER", "true")
                .env("GH_NO_UPDATE_NOTIFIER", "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .ok()
        };

        if let Some(mut child) = child_opt.take() {
            let stdin_shared = Arc::new(std::sync::Mutex::new(child.stdin.take()));
            let sent_enter = Arc::new(AtomicBool::new(false));
            let opened_browser = Arc::new(AtomicBool::new(false));

            let mut handles = Vec::new();
            if let Some(stdout) = child.stdout.take() {
                let tx_o = tx.clone();
                let ctx_o = ctx.clone();
                let se = Arc::clone(&sent_enter);
                let ob = Arc::clone(&opened_browser);
                let sm = Arc::clone(&stdin_shared);
                handles.push(thread::spawn(move || {
                    use std::io::{BufRead, BufReader};
                    for line in BufReader::new(stdout).lines().flatten() {
                        process_gh_login_line(&line, &tx_o, &ctx_o, &se, &ob, &sm);
                    }
                }));
            }
            if let Some(stderr) = child.stderr.take() {
                let tx_e = tx.clone();
                let ctx_e = ctx.clone();
                let se = Arc::clone(&sent_enter);
                let ob = Arc::clone(&opened_browser);
                let sm = Arc::clone(&stdin_shared);
                handles.push(thread::spawn(move || {
                    use std::io::{BufRead, BufReader};
                    for line in BufReader::new(stderr).lines().flatten() {
                        process_gh_login_line(&line, &tx_e, &ctx_e, &se, &ob, &sm);
                    }
                }));
            }

            let status = child.wait();
            for h in handles {
                let _ = h.join();
            }
            if let Ok(st) = status {
                if st.success() {
                    let _ = new_cmd("gh").args(["auth", "setup-git"]).status();
                    return silent_fetch_github_repos_job(true, tx, ctx);
                }
            }
        }
    } else if !cfg!(windows) {
        glog(
            tx,
            ctx,
            "On Linux, browser sign-in requires GitHub CLI (gh). Install it with: sudo pacman -S github-cli (CachyOS/Arch) or sudo apt install gh (Ubuntu/Debian), then try again.\n",
        );
    }

    glog(
        tx,
        ctx,
        "GitHub browser sign-in was cancelled or could not complete.\n",
    );
    false
}

fn collect_all_project_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            ".git" | "target" | "node_modules" | ".vscode" | ".idea"
        ) {
            continue;
        }
        if p.is_dir() {
            collect_all_project_files(root, &p, out);
        } else {
            out.push(p);
        }
    }
}

fn collect_publishable_files(
    root: &Path,
    settings: &PublishFileSettings,
    never_publish: &BTreeSet<String>,
) -> Vec<PathBuf> {
    let mut all = Vec::new();
    collect_all_project_files(root, root, &mut all);
    all.retain(|p| {
        settings.matches_path(p) && !is_path_never_publish(never_publish, Some(root), p)
    });
    all.sort();
    all
}

fn publish_job(
    root: &Path,
    remote_url: &str,
    message: &str,
    settings: &PublishFileSettings,
    never_publish: &BTreeSet<String>,
    specific_files: Option<Vec<PathBuf>>,
    _compilers: &Compilers,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> bool {
    if detect_git().is_none() {
        glog(tx, ctx, "Git is not installed. Install Git first to publish.\n");
        return false;
    }
    if !root.join(".git").exists() {
        glog(
            tx,
            ctx,
            "This folder is not a Git repository. Clone a repository or open a Git project folder first.\n",
        );
        return false;
    }

    if !remote_url.trim().is_empty() {
        let set = new_cmd("git")
            .arg("-C")
            .arg(root)
            .args(["remote", "set-url", "origin", remote_url])
            .status();
        if !set.map(|s| s.success()).unwrap_or(false) {
            let _ = new_cmd("git")
                .arg("-C")
                .arg(root)
                .args(["remote", "add", "origin", remote_url])
                .status();
        }
    } else if git_remote_url(root).is_none() {
        glog(
            tx,
            ctx,
            "No GitHub remote ('origin') is configured for this repository.\n",
        );
        return false;
    }

    if read_git_effective_config(root, "user.name").is_none() {
        let _ = new_cmd("git")
            .arg("-C")
            .arg(root)
            .args(["config", "user.name", "C Compiler User"])
            .status();
    }
    if read_git_effective_config(root, "user.email").is_none() {
        let _ = new_cmd("git")
            .arg("-C")
            .arg(root)
            .args(["config", "user.email", "user@ccompiler.local"])
            .status();
    }

    // First unstage anything currently marked Never Publish so it can NEVER be committed accidentally
    if !never_publish.is_empty() {
        let mut all_proj = Vec::new();
        collect_all_project_files(root, root, &mut all_proj);
        let excluded_rels: Vec<String> = all_proj
            .iter()
            .filter(|p| is_path_never_publish(never_publish, Some(root), p))
            .filter_map(|p| p.strip_prefix(root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        for chunk in excluded_rels.chunks(30) {
            let mut rst = new_cmd("git");
            rst.arg("-C").arg(root).args(["reset", "-q", "HEAD", "--"]);
            for rel in chunk {
                rst.arg(rel);
            }
            let _ = rst.output();
        }
    }

    let is_specific = specific_files.is_some();
    let matched_abs: Vec<PathBuf> = match specific_files {
        Some(list) => list
            .into_iter()
            .filter(|p| p.exists() && !is_path_never_publish(never_publish, Some(root), p))
            .collect(),
        None => collect_publishable_files(root, settings, never_publish),
    };

    let mut rel_paths: Vec<String> = matched_abs
        .iter()
        .filter_map(|p| p.strip_prefix(root).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect();

    // Only auto-stage deleted files during Publish All (not single/selected file publish)
    if !is_specific {
        if let Ok(st_out) = new_cmd("git")
            .arg("-C")
            .arg(root)
            .args(["status", "--porcelain"])
            .output()
        {
            if st_out.status.success() {
                let text = String::from_utf8_lossy(&st_out.stdout);
                for line in text.lines() {
                    if line.len() < 4 {
                        continue;
                    }
                    let code = &line[..2];
                    if code.contains('D') {
                        let path_part = line[3..].trim().trim_matches('"');
                        let abs_del = root.join(path_part);
                        if settings.matches_path(&abs_del)
                            && !is_path_never_publish(never_publish, Some(root), &abs_del)
                        {
                            rel_paths.push(path_part.replace('\\', "/"));
                        }
                    }
                }
            }
        }
    }

    rel_paths.sort();
    rel_paths.dedup();

    if rel_paths.is_empty() {
        glog(
            tx,
            ctx,
            if is_specific {
                "Selected file(s) are excluded by Never Publish or outside this repository.\n"
            } else {
                "No eligible files found to publish (check File Publishing Settings or Never Publish exclusions).\n"
            },
        );
        return false;
    }

    // For specific-file publish, reset index first so unrelated modified files aren't committed
    if is_specific {
        let _ = new_cmd("git").arg("-C").arg(root).args(["reset", "-q"]).output();
    }

    for chunk in rel_paths.chunks(40) {
        let mut cmd = new_cmd("git");
        cmd.arg("-C").arg(root).args(["add", "-A", "--"]);
        for rel in chunk {
            cmd.arg(rel);
        }
        match cmd.output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                glog(
                    tx,
                    ctx,
                    if err.is_empty() {
                        "Git could not stage the selected files.\n".to_string()
                    } else {
                        format!("Staging error: {err}\n")
                    },
                );
                return false;
            }
            Err(e) => {
                glog(tx, ctx, format!("Failed to run git add: {e}\n"));
                return false;
            }
        }
    }
    glog(
        tx,
        ctx,
        format!("Staged {} file(s) for GitHub publish.\n", rel_paths.len()),
    );

    let has_staged = new_cmd("git")
        .arg("-C")
        .arg(root)
        .args(["diff", "--cached", "--quiet"])
        .status()
        .map(|s| !s.success())
        .unwrap_or(true);

    if has_staged {
        let commit = new_cmd("git")
            .arg("-C")
            .arg(root)
            .args(["commit", "-m", message])
            .output();
        match commit {
            Ok(o) if o.status.success() => {
                let out = String::from_utf8_lossy(&o.stdout);
                if !out.trim().is_empty() {
                    glog(tx, ctx, out.to_string());
                }
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).to_string();
                let out = String::from_utf8_lossy(&o.stdout).to_string();
                let combined = format!("{out}\n{err}").to_lowercase();
                if !combined.contains("nothing to commit") {
                    glog(tx, ctx, format!("{out}{err}"));
                    return false;
                }
                glog(tx, ctx, "Working tree already clean — checking remote sync...\n");
            }
            Err(e) => {
                glog(tx, ctx, format!("Commit failed: {e}\n"));
                return false;
            }
        }
    } else {
        glog(tx, ctx, "No new file changes to commit — syncing with GitHub...\n");
    }

    let branch = git_current_branch(root).unwrap_or_else(|| "main".into());

    let _ = new_cmd("git")
        .arg("-C")
        .arg(root)
        .args(["pull", "--rebase", "--autostash", "origin", &branch])
        .output();

    let push = new_cmd("git")
        .arg("-C")
        .arg(root)
        .args(["push", "-u", "origin", &branch])
        .output();

    match push {
        Ok(o) if o.status.success() => {
            let out = String::from_utf8_lossy(&o.stdout);
            let err = String::from_utf8_lossy(&o.stderr);
            if !out.trim().is_empty() {
                glog(tx, ctx, out.to_string());
            }
            if !err.trim().is_empty() {
                glog(tx, ctx, err.to_string());
            }
            glog(tx, ctx, format!("Published cleanly to origin/{branch}.\n"));
            true
        }
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).to_string();
            glog(tx, ctx, err);
            false
        }
        Err(e) => {
            glog(tx, ctx, format!("Push failed: {e}\n"));
            false
        }
    }
}
