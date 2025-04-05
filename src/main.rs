use std::env;
use std::ffi::{CStr, CString};
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::mem;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LOGO: &[u8] = include_bytes!("../assets/logo.png");
const LOGO_COLS: usize = 30;
const LOGO_ROWS: usize = 22;
const TEXT_COL: usize = LOGO_COLS + 5;
const IMAGE_ID: u32 = 0x6d616366;
const LABEL_WIDTH: usize = 12;

const RESET: &str = "\x1b[0m";
const BRIGHT_CYAN: &str = "\x1b[96m";
const BRIGHT_GREEN: &str = "\x1b[92m";
const BRIGHT_YELLOW: &str = "\x1b[93m";
const BRIGHT_RED: &str = "\x1b[91m";
const BRIGHT_MAGENTA: &str = "\x1b[95m";
const BRIGHT_BLUE: &str = "\x1b[94m";
const BRIGHT_WHITE: &str = "\x1b[97m";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OutputMode {
    Kitty,
    Ansi,
    Plain,
}

#[derive(Debug)]
pub(crate) struct TerminalEnv<'a> {
    pub(crate) is_tty: bool,
    pub(crate) no_color: bool,
    pub(crate) term: Option<&'a str>,
    pub(crate) term_program: Option<&'a str>,
}

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    identity: String,
    os: String,
    build: String,
    host: String,
    kernel: String,
    arch: String,
    uptime: String,
    packages: String,
    shell: String,
    shell_path: String,
    terminal: String,
    locale: String,
    cwd: String,
    display: String,
    cpu: String,
    cores: String,
    gpu: String,
    power: String,
    memory: String,
    swap: String,
    disk: String,
    desktop: String,
    compositor: String,
    git_branch: String,
    dev_rows: Vec<Row>,
}

#[derive(Clone, Debug)]
struct Group {
    icon: &'static str,
    name: &'static str,
    color: &'static str,
    rows: Vec<Row>,
}

#[derive(Clone, Debug)]
struct Row {
    icon: &'static str,
    label: &'static str,
    value: String,
}

#[cfg(not(target_os = "macos"))]
compile_error!("macfetch 只支持 macOS。");

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let term = env::var("TERM").ok();
    let term_program = env::var("TERM_PROGRAM").ok();
    let terminal = TerminalEnv {
        is_tty: io::stdout().is_terminal(),
        no_color: env::var_os("NO_COLOR").is_some(),
        term: term.as_deref(),
        term_program: term_program.as_deref(),
    };
    let mode = output_mode(&terminal);
    let snapshot = collect_snapshot();
    let output = render(&snapshot, mode);

    io::stdout()
        .write_all(output.as_bytes())
        .map(|_| 0)
        .unwrap_or(1)
}

pub(crate) fn output_mode(env: &TerminalEnv<'_>) -> OutputMode {
    if !env.is_tty || env.no_color {
        return OutputMode::Plain;
    }

    let term = env.term.unwrap_or("").to_ascii_lowercase();
    let term_program = env.term_program.unwrap_or("").to_ascii_lowercase();
    if term.contains("ghostty")
        || term.contains("kitty")
        || term.contains("wezterm")
        || term_program.contains("ghostty")
        || term_program.contains("kitty")
        || term_program.contains("wezterm")
    {
        OutputMode::Kitty
    } else {
        OutputMode::Ansi
    }
}

fn collect_snapshot() -> Snapshot {
    let cpu = clean_unknown(sysctl_string("machdep.cpu.brand_string"), "Apple CPU");
    let cwd_path = env::current_dir().ok();
    let dev_rows = cwd_path
        .as_ref()
        .map(|path| detect_project_languages_with_conda(path, &run_version_command, conda_env()))
        .unwrap_or_default();
    let cwd = cwd();
    let gpu = gpu_name(&cpu);

    Snapshot {
        identity: format!("{}@{}", username(), hostname()),
        os: macos_version(),
        build: clean_unknown(sysctl_string("kern.osversion"), "未知"),
        host: clean_unknown(sysctl_string("hw.model"), "Mac"),
        kernel: clean_unknown(sysctl_string("kern.osrelease"), "未知"),
        arch: arch(),
        uptime: uptime(),
        packages: packages(),
        shell: shell_name(),
        shell_path: shell_path(),
        terminal: terminal_name(),
        locale: locale(),
        cwd,
        display: display_resolution(),
        cpu,
        cores: cores(),
        gpu,
        power: power_source(),
        memory: memory(),
        swap: swap(),
        disk: disk(),
        desktop: "Aqua".to_string(),
        compositor: "Quartz Compositor".to_string(),
        git_branch: git_branch(),
        dev_rows,
    }
}

fn render(snapshot: &Snapshot, mode: OutputMode) -> String {
    let right = render_dashboard(snapshot, mode);

    match mode {
        OutputMode::Kitty => render_kitty(&right),
        OutputMode::Ansi | OutputMode::Plain => render_text_logo(&right, mode),
    }
}

fn render_dashboard(snapshot: &Snapshot, mode: OutputMode) -> Vec<String> {
    let groups = build_groups(snapshot);
    let mut lines = Vec::with_capacity(28);

    lines.push(paint(&snapshot.identity, BRIGHT_MAGENTA, mode));

    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            lines.push(String::new());
        }
        lines.push(paint(
            &format!("{} {}", group.icon, group.name),
            group.color,
            mode,
        ));

        for row in &group.rows {
            lines.push(compact_row(row, group.color, mode));
        }
    }

    lines
}

fn build_groups(snapshot: &Snapshot) -> Vec<Group> {
    let mut dev_rows = vec![row(
        "󰉖",
        "Repo",
        &format!("{} · {}", snapshot.cwd, snapshot.git_branch),
    )];
    dev_rows.extend(snapshot.dev_rows.iter().cloned());
    dev_rows.push(row("󰏖", "Brew", &snapshot.packages));

    vec![
        Group {
            icon: "󰌢",
            name: "系统",
            color: BRIGHT_CYAN,
            rows: vec![
                row(
                    "",
                    "OS",
                    &format!("{} ({}) {}", snapshot.os, snapshot.build, snapshot.arch),
                ),
                row(
                    "󰒋",
                    "设备",
                    &format!("{} · Kernel {}", snapshot.host, snapshot.kernel),
                ),
                row("󰅐", "运行", &snapshot.uptime),
            ],
        },
        Group {
            icon: "󰍛",
            name: "硬件",
            color: BRIGHT_GREEN,
            rows: vec![
                row(
                    "󰻠",
                    "CPU",
                    &format!("{} · {}", snapshot.cpu, snapshot.cores),
                ),
                row("󰢮", "GPU", &snapshot.gpu),
                row("󰍹", "显示", &snapshot.display),
                row("󰑭", "内存", &snapshot.memory),
                row("󰾆", "Swap", &snapshot.swap),
                row("󰋊", "磁盘", &snapshot.disk),
            ],
        },
        Group {
            icon: "󰇄",
            name: "桌面",
            color: BRIGHT_YELLOW,
            rows: vec![
                row(
                    "󰧨",
                    "UI",
                    &format!("{} · {}", snapshot.desktop, snapshot.compositor),
                ),
                row(
                    "",
                    "终端",
                    &format!(
                        "{} · {} ({}) · {}",
                        snapshot.terminal, snapshot.shell, snapshot.shell_path, snapshot.locale
                    ),
                ),
            ],
        },
        Group {
            icon: "󰊢",
            name: "Dev",
            color: BRIGHT_BLUE,
            rows: dev_rows,
        },
        Group {
            icon: "󰁹",
            name: "状态",
            color: BRIGHT_RED,
            rows: vec![row("󰚥", "电源", &snapshot.power)],
        },
    ]
}


fn detect_project_languages_with_conda<Run>(
    cwd: &Path,
    run_version: &Run,
    conda: CondaEnv,
) -> Vec<Row>
where
    Run: Fn(&str) -> Option<String>,
{
    let mut rows = Vec::new();

    if has_marker(cwd, &["Cargo.toml"]) {
        if let Some(version) = run_version("rustc").and_then(|output| parse_rust_version(&output)) {
            rows.push(row("", "Rust", &format!("rustc {version}")));
        }
    }

    if has_marker(cwd, &["package.json"]) {
        if let Some(version) = run_version("node").and_then(|output| parse_node_version(&output)) {
            rows.push(row("", "Node", &format!("node {version}")));
        }
    }

    if has_python_marker(cwd) || conda.is_active() {
        if let Some(version) = detect_python_version(run_version, conda.is_active()) {
            let value = conda
                .name
                .as_deref()
                .map(|name| format!("Python {version} · conda {name}"))
                .unwrap_or_else(|| format!("Python {version}"));
            rows.push(row("", "Python", &value));
        }
    }

    if has_marker(cwd, &["CMakeLists.txt", "compile_commands.json"]) {
        if let Some(version) = detect_clang_version(run_version) {
            rows.push(row("", "C/C++", &version));
        }
    }

    rows
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CondaEnv {
    name: Option<String>,
}

impl CondaEnv {
    const INACTIVE: Self = Self { name: None };

    fn is_active(&self) -> bool {
        self.name.is_some()
    }
}

fn conda_env() -> CondaEnv {
    let prefix = env::var_os("CONDA_PREFIX");
    let name = env::var("CONDA_DEFAULT_ENV")
        .ok()
        .filter(|value| !value.is_empty());

    if prefix.is_some() {
        CondaEnv {
            name: name.or_else(|| Some("active".to_string())),
        }
    } else {
        CondaEnv::INACTIVE
    }
}

fn detect_python_version<Run>(run_version: &Run, prefer_active_python: bool) -> Option<String>
where
    Run: Fn(&str) -> Option<String>,
{
    let commands = if prefer_active_python {
        ["python", "python3"]
    } else {
        ["python3", "python"]
    };

    commands
        .iter()
        .find_map(|command| run_version(command).and_then(|output| parse_python_version(&output)))
}

fn has_marker(cwd: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| cwd.join(name).exists())
}

fn has_python_marker(cwd: &Path) -> bool {
    has_marker(
        cwd,
        &[
            ".venv",
            "venv",
            "env",
            "pyproject.toml",
            "requirements.txt",
            "setup.py",
            ".python-version",
            "Pipfile",
            "poetry.lock",
            "uv.lock",
            "environment.yml",
            "environment.yaml",
            "conda-lock.yml",
            "conda-lock.yaml",
        ],
    ) || has_child_marker(cwd, "pyvenv.cfg")
        || has_child_marker(cwd, "conda-meta")
}

fn has_child_marker(cwd: &Path, marker: &str) -> bool {
    let Ok(entries) = fs::read_dir(cwd) else {
        return false;
    };

    entries
        .flatten()
        .filter(|entry| entry.file_type().map(|ty| ty.is_dir()).unwrap_or(false))
        .any(|entry| entry.path().join(marker).exists())
}

fn detect_clang_version<Run>(run_version: &Run) -> Option<String>
where
    Run: Fn(&str) -> Option<String>,
{
    for command in [
        "/opt/homebrew/opt/llvm/bin/clang",
        "/usr/local/opt/llvm/bin/clang",
        "clang",
    ] {
        if let Some(output) = run_version(command) {
            if let Some((version, is_apple)) = parse_clang_version(&output) {
                if is_apple && command == "clang" {
                    return Some(format!("Apple clang {version}"));
                }
                return Some(format!("clang {version}"));
            }
        }
    }

    None
}

fn parse_clang_version(output: &str) -> Option<(String, bool)> {
    if let Some(version) = output.lines().find_map(|line| {
        line.split_once("Apple clang version ")
            .and_then(|(_, tail)| first_version_token(tail).map(|value| (value, true)))
    }) {
        return Some(version);
    }

    output.lines().find_map(|line| {
        line.split_once("clang version ")
            .and_then(|(_, tail)| first_version_token(tail).map(|value| (value, false)))
    })
}

fn parse_rust_version(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .find(|pair| pair[0] == "rustc")
        .and_then(|pair| first_version_token(pair[1]))
}

fn parse_node_version(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .next()
        .and_then(first_version_token)
}

fn parse_python_version(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .find(|pair| pair[0] == "Python")
        .and_then(|pair| first_version_token(pair[1]))
}

fn first_version_token(value: &str) -> Option<String> {
    value
        .split(|c: char| c.is_ascii_whitespace() || c == '(' || c == ')')
        .find(|token| !token.is_empty())
        .map(|token| token.trim_start_matches('v').to_string())
}

fn run_version_command(command: &str) -> Option<String> {
    let output = Command::new(command).arg("--version").output().ok()?;
    let mut text = String::with_capacity(output.stdout.len().saturating_add(output.stderr.len()));
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (!text.trim().is_empty()).then_some(text)
}

fn row(icon: &'static str, label: &'static str, value: &str) -> Row {
    Row {
        icon,
        label,
        value: value.to_string(),
    }
}

fn compact_row(row: &Row, color: &str, mode: OutputMode) -> String {
    let key = pad_label(&format!("{} {}", row.icon, row.label), LABEL_WIDTH);
    format!(
        "  {} {}",
        paint(&key, color, mode),
        paint(&row.value, BRIGHT_WHITE, mode)
    )
}

fn render_kitty(right: &[String]) -> String {
    let mut out = kitty_png(LOGO, IMAGE_ID, LOGO_COLS, LOGO_ROWS);
    let rows = LOGO_ROWS.max(right.len());

    for index in 0..rows {
        out.push_str(&format!("\x1b[{}G", TEXT_COL));
        if let Some(line) = right.get(index) {
            out.push_str(line);
        }
        out.push('\n');
    }

    out
}

fn render_text_logo(right: &[String], mode: OutputMode) -> String {
    let left = fallback_logo(mode);
    let rows = left.len().max(right.len());
    let mut out = String::new();

    for index in 0..rows {
        let lhs = left.get(index).map(String::as_str).unwrap_or("");
        let rhs = right.get(index).map(String::as_str).unwrap_or("");
        out.push_str(&format!("{lhs:<28}    {rhs}\n"));
    }

    out
}

fn fallback_logo(mode: OutputMode) -> Vec<String> {
    let c = |s: &str, color: &str| paint(s, color, mode);
    vec![
        c("          ◢◣", BRIGHT_GREEN),
        c("        ◢██◤", BRIGHT_YELLOW),
        c("   ◢▌▌▌▌▌▌▌◣", BRIGHT_CYAN),
        c("  ◢▌▌▌▌▌▌▌▌◣", BRIGHT_BLUE),
        c(" ◢▌▌▌▌▌▌▌▌▌◣", BRIGHT_MAGENTA),
        c(" ▌▌▌▌▌▌▌▌▌  ◣", BRIGHT_RED),
        c(" ▌▌▌▌▌▌▌▌▌  ◤", BRIGHT_YELLOW),
        c(" ◥▌▌▌▌▌▌▌▌▌◤", BRIGHT_GREEN),
        c("  ◥▌▌▌▌▌▌▌◤", BRIGHT_CYAN),
        c("    ◥▌▌▌▌◤", BRIGHT_MAGENTA),
    ]
}

fn kitty_png(data: &[u8], image_id: u32, cols: usize, rows: usize) -> String {
    let encoded = base64(data);
    let mut out = String::new();
    let mut first = true;
    let mut offset = 0;

    while offset < encoded.len() {
        let end = (offset + 4096).min(encoded.len());
        let more = usize::from(end < encoded.len());
        let chunk = &encoded[offset..end];

        if first {
            out.push_str(&format!(
                "\x1b_Ga=T,f=100,t=d,i={image_id},c={cols},r={rows},C=1,q=2,m={more};{chunk}\x1b\\"
            ));
            first = false;
        } else {
            out.push_str(&format!("\x1b_Gm={more};{chunk}\x1b\\"));
        }

        offset = end;
    }

    out
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);

    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);

        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0b0000_0011) << 4) | (b1 >> 4)) as usize] as char);

        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0b0000_1111) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }

        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0b0011_1111) as usize] as char);
        } else {
            out.push('=');
        }
    }

    out
}

fn paint(value: &str, style: &str, mode: OutputMode) -> String {
    match mode {
        OutputMode::Plain => value.to_string(),
        OutputMode::Kitty | OutputMode::Ansi => format!("{style}{value}{RESET}"),
    }
}

fn pad_label(label: &str, target_width: usize) -> String {
    let width = display_width(label);
    if width >= target_width {
        label.to_string()
    } else {
        format!("{label}{}", " ".repeat(target_width - width))
    }
}

fn display_width(value: &str) -> usize {
    value.chars().map(char_width).sum()
}

fn char_width(ch: char) -> usize {
    match ch {
        '\u{1100}'..='\u{115F}'
        | '\u{2E80}'..='\u{A4CF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FE10}'..='\u{FE19}'
        | '\u{FE30}'..='\u{FE6F}'
        | '\u{FF00}'..='\u{FF60}'
        | '\u{FFE0}'..='\u{FFE6}' => 2,
        _ => 1,
    }
}

fn username() -> String {
    env::var("USER").unwrap_or_else(|_| "未知".to_string())
}

fn hostname() -> String {
    let mut buf = [0i8; 256];
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len()) == 0 };
    if !ok {
        return "未知".to_string();
    }

    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn macos_version() -> String {
    let content = fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok();
    let version = content
        .as_deref()
        .and_then(|content| plist_string(content, "ProductUserVisibleVersion"))
        .or_else(|| {
            content
                .as_deref()
                .and_then(|content| plist_string(content, "ProductVersion"))
        });

    match version {
        Some(version) => format!("macOS {version}"),
        None => "macOS".to_string(),
    }
}

fn plist_string(content: &str, key: &str) -> Option<String> {
    let key_marker = format!("<key>{key}</key>");
    let after_key = content.split_once(&key_marker)?.1;
    let after_open = after_key.split_once("<string>")?.1;
    let value = after_open.split_once("</string>")?.0.trim();

    (!value.is_empty()).then(|| value.to_string())
}

fn uptime() -> String {
    let boot = match sysctl_timeval("kern.boottime") {
        Some(value) => value,
        None => return "未知".to_string(),
    };
    let boot_secs = boot.tv_sec.max(0) as u64;
    let boot_time = UNIX_EPOCH + Duration::from_secs(boot_secs);
    let seconds = SystemTime::now()
        .duration_since(boot_time)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let days = seconds / 86_400;
    let hours = (seconds / 3_600) % 24;
    let minutes = (seconds / 60) % 60;

    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

fn packages() -> String {
    let formulae = count_dirs("/opt/homebrew/Cellar") + count_dirs("/usr/local/Cellar");
    let casks = count_dirs("/opt/homebrew/Caskroom") + count_dirs("/usr/local/Caskroom");
    format_brew_packages(formulae, casks)
}

fn format_brew_packages(formulae: usize, casks: usize) -> String {
    format!("{formulae} formulae · {casks} casks")
}

fn count_dirs(path: &str) -> usize {
    fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_type().map(|ty| ty.is_dir()).unwrap_or(false))
                .count()
        })
        .unwrap_or(0)
}

fn arch() -> String {
    match env::consts::ARCH {
        "aarch64" => "arm64".to_string(),
        arch => arch.to_string(),
    }
}

fn shell_name() -> String {
    let shell = shell_path();
    Path::new(&shell)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(shell)
}

fn shell_path() -> String {
    env::var("SHELL").unwrap_or_else(|_| "未知".to_string())
}

fn locale() -> String {
    env::var("LANG")
        .or_else(|_| env::var("LC_CTYPE"))
        .unwrap_or_else(|_| "未知".to_string())
        .trim_matches('"')
        .to_string()
}

fn cwd() -> String {
    env::current_dir()
        .ok()
        .map(|path| compact_path(&path.to_string_lossy(), 34))
        .unwrap_or_else(|| "~".to_string())
}

fn terminal_name() -> String {
    env::var("TERM_PROGRAM")
        .ok()
        .or_else(|| env::var("LC_TERMINAL").ok())
        .or_else(|| env::var("TERM").ok())
        .map(|value| match value.to_ascii_lowercase().as_str() {
            "ghostty" | "xterm-ghostty" => "Ghostty".to_string(),
            "apple_terminal" => "Apple Terminal".to_string(),
            "wezterm" | "wezterm-gui" => "WezTerm".to_string(),
            "kitty" | "xterm-kitty" => "Kitty".to_string(),
            _ => value,
        })
        .unwrap_or_else(|| "未知".to_string())
}

fn display_resolution() -> String {
    if let Some(summary) = active_displays() {
        return summary;
    }

    let display = unsafe { CGMainDisplayID() };
    let width = unsafe { CGDisplayPixelsWide(display) };
    let height = unsafe { CGDisplayPixelsHigh(display) };

    if width == 0 || height == 0 {
        "未知".to_string()
    } else {
        format!("{width}x{height}")
    }
}

fn active_displays() -> Option<String> {
    let mut count = 0u32;
    let mut displays = [0u32; 8];
    let ok = unsafe {
        CGGetActiveDisplayList(displays.len() as u32, displays.as_mut_ptr(), &mut count) == 0
    };
    if !ok || count == 0 {
        return None;
    }

    let mut out = Vec::new();
    for display in displays.iter().take(count as usize) {
        let mode = unsafe { CGDisplayCopyDisplayMode(*display) };
        if mode.is_null() {
            continue;
        }

        let width = unsafe { CGDisplayModeGetPixelWidth(mode) };
        let height = unsafe { CGDisplayModeGetPixelHeight(mode) };
        let refresh = unsafe { CGDisplayModeGetRefreshRate(mode) };
        unsafe { CFRelease(mode) };

        if width == 0 || height == 0 {
            continue;
        }

        if refresh > 0.0 {
            out.push(format!("{width}x{height}@{}Hz", refresh.round() as u64));
        } else {
            out.push(format!("{width}x{height}"));
        }
    }

    (!out.is_empty()).then(|| out.join(", "))
}

fn gpu_name(cpu: &str) -> String {
    if cpu.starts_with("Apple ") {
        cpu.to_string()
    } else {
        "未知".to_string()
    }
}

fn cores() -> String {
    let physical = sysctl_u64("hw.physicalcpu").unwrap_or(0);
    let logical = sysctl_u64("hw.logicalcpu").unwrap_or(0);
    let performance = sysctl_u64("hw.perflevel0.physicalcpu").unwrap_or(0);
    let efficiency = sysctl_u64("hw.perflevel1.physicalcpu").unwrap_or(0);

    if performance > 0 && efficiency > 0 {
        format!("{logical}-Core ({performance}P+{efficiency}E)")
    } else if physical > 0 && logical > 0 && physical != logical {
        format!("{physical} 物理 / {logical} 逻辑")
    } else if physical > 0 {
        format!("{physical}-Core")
    } else {
        "未知".to_string()
    }
}

fn power_source() -> String {
    power_source_iokit().unwrap_or_else(|| "AC Power".to_string())
}

fn memory() -> String {
    let total = match sysctl_u64("hw.memsize") {
        Some(total) if total > 0 => total,
        _ => return "未知".to_string(),
    };
    let used = used_memory_bytes().unwrap_or(0).min(total);
    let percent = (used as f64 / total as f64 * 100.0).round() as u64;

    format!("{:.1} / {:.1} GiB ({percent}%)", gib(used), gib(total))
}

fn swap() -> String {
    match sysctl_xsw_usage() {
        Some(usage) if usage.xsu_total > 0 => format_used_total(usage.xsu_used, usage.xsu_total),
        _ => "未知".to_string(),
    }
}

fn disk() -> String {
    disk_usage("/System/Volumes/Data")
        .or_else(|| disk_usage("/"))
        .unwrap_or_else(|| "未知".to_string())
}

fn git_branch() -> String {
    let mut current = match env::current_dir() {
        Ok(path) => path,
        Err(_) => return "非 Git repo".to_string(),
    };

    loop {
        let dot_git = current.join(".git");
        if dot_git.is_dir() {
            return read_git_head(&dot_git.join("HEAD"));
        }
        if dot_git.is_file() {
            if let Some(path) = read_gitdir_file(&dot_git, &current) {
                return read_git_head(&path.join("HEAD"));
            }
        }
        if !current.pop() {
            break;
        }
    }

    "非 Git repo".to_string()
}

fn read_gitdir_file(path: &Path, base: &Path) -> Option<PathBuf> {
    let content = fs::read_to_string(path).ok()?;
    let gitdir = content.strip_prefix("gitdir:")?.trim();
    let path = PathBuf::from(gitdir);
    Some(if path.is_absolute() {
        path
    } else {
        base.join(path)
    })
}

fn read_git_head(path: &Path) -> String {
    let head = match fs::read_to_string(path) {
        Ok(head) => head,
        Err(_) => return "未知".to_string(),
    };
    let head = head.trim();

    head.strip_prefix("ref: refs/heads/")
        .or_else(|| head.strip_prefix("refs/heads/"))
        .map(str::to_string)
        .unwrap_or_else(|| "Detached HEAD".to_string())
}

fn disk_usage(path: &str) -> Option<String> {
    let path = CString::new(path).ok()?;
    let mut stats: libc::statfs = unsafe { mem::zeroed() };
    let ok = unsafe { libc::statfs(path.as_ptr(), &mut stats) == 0 };
    if !ok || stats.f_blocks == 0 {
        return None;
    }

    let block_size = stats.f_bsize as u64;
    let total = stats.f_blocks as u64 * block_size;
    let available = stats.f_bavail as u64 * block_size;
    let used = total.saturating_sub(available);
    let fs_type = c_string_from_bytes(unsafe {
        std::slice::from_raw_parts(stats.f_fstypename.as_ptr(), stats.f_fstypename.len())
    })
    .map(|value| match value.as_str() {
        "apfs" => "APFS".to_string(),
        _ => value,
    })
    .unwrap_or_else(|| "未知".to_string());

    Some(format!("{} · {}", format_used_total(used, total), fs_type))
}

fn c_string_from_bytes(bytes: &[i8]) -> Option<String> {
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let text: Vec<u8> = bytes[..end].iter().map(|byte| *byte as u8).collect();
    std::str::from_utf8(&text).ok().map(|text| text.to_string())
}

fn format_used_total(used: u64, total: u64) -> String {
    if total == 0 {
        return "未知".to_string();
    }

    let percent = (used as f64 / total as f64 * 100.0).round() as u64;
    format!("{:.1} / {:.1} GiB ({percent}%)", gib(used), gib(total))
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / 1024.0 / 1024.0 / 1024.0
}

fn compact_path(path: &str, max_chars: usize) -> String {
    let home = env::var("HOME").ok();
    let path = match home.as_deref() {
        Some(home) if path == home => "~".to_string(),
        Some(home) if path.starts_with(&format!("{home}/")) => path.replacen(home, "~", 1),
        _ => path.to_string(),
    };

    if path.chars().count() <= max_chars {
        return path;
    }

    let keep = max_chars.saturating_sub(1);
    let tail: String = path
        .chars()
        .rev()
        .take(keep)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

fn used_memory_bytes() -> Option<u64> {
    let host = unsafe { mach_host_self() };
    let mut page_size: libc::vm_size_t = 0;
    if unsafe { host_page_size(host, &mut page_size) } != KERN_SUCCESS {
        return None;
    }

    let mut stats = VmStatistics64::default();
    let mut count = (mem::size_of::<VmStatistics64>() / mem::size_of::<libc::c_int>()) as u32;
    let result = unsafe {
        host_statistics64(
            host,
            HOST_VM_INFO64,
            &mut stats as *mut VmStatistics64 as *mut libc::c_int,
            &mut count,
        )
    };

    if result != KERN_SUCCESS {
        return None;
    }

    let used_pages = used_pages(&stats);

    Some(used_pages as u64 * page_size as u64)
}

fn used_pages(stats: &VmStatistics64) -> u32 {
    stats
        .active_count
        .saturating_add(stats.wire_count)
        .saturating_add(stats.compressor_page_count)
}

fn sysctl_string(name: &str) -> Option<String> {
    let c_name = CString::new(name).ok()?;
    let mut len = 0usize;
    let probe = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            ptr::null_mut(),
            &mut len,
            ptr::null_mut(),
            0,
        )
    };
    if probe != 0 || len == 0 {
        return None;
    }

    let mut buf = vec![0u8; len];
    let read = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            buf.as_mut_ptr() as *mut libc::c_void,
            &mut len,
            ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }

    buf.truncate(len);
    while buf.last() == Some(&0) {
        buf.pop();
    }

    let value = String::from_utf8_lossy(&buf).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn sysctl_u64(name: &str) -> Option<u64> {
    let c_name = CString::new(name).ok()?;
    let mut value = 0u64;
    let mut len = mem::size_of::<u64>();
    let result = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            &mut value as *mut u64 as *mut libc::c_void,
            &mut len,
            ptr::null_mut(),
            0,
        )
    };

    (result == 0).then_some(value)
}

fn sysctl_timeval(name: &str) -> Option<libc::timeval> {
    let c_name = CString::new(name).ok()?;
    let mut value = libc::timeval {
        tv_sec: 0,
        tv_usec: 0,
    };
    let mut len = mem::size_of::<libc::timeval>();
    let result = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            &mut value as *mut libc::timeval as *mut libc::c_void,
            &mut len,
            ptr::null_mut(),
            0,
        )
    };

    (result == 0).then_some(value)
}

fn sysctl_xsw_usage() -> Option<XswUsage> {
    let c_name = CString::new("vm.swapusage").ok()?;
    let mut value = XswUsage::default();
    let mut len = mem::size_of::<XswUsage>();
    let result = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            &mut value as *mut XswUsage as *mut libc::c_void,
            &mut len,
            ptr::null_mut(),
            0,
        )
    };

    (result == 0).then_some(value)
}

fn clean_unknown(value: Option<String>, fallback: &str) -> String {
    value.unwrap_or_else(|| fallback.to_string())
}

#[allow(non_camel_case_types)]
type kern_return_t = libc::c_int;
#[allow(non_camel_case_types)]
type mach_port_t = libc::c_uint;
#[allow(non_camel_case_types)]
type host_flavor_t = libc::c_int;
#[allow(non_camel_case_types)]
type mach_msg_type_number_t = libc::c_uint;

const KERN_SUCCESS: kern_return_t = 0;
const HOST_VM_INFO64: host_flavor_t = 4;

#[repr(C)]
#[derive(Default)]
struct VmStatistics64 {
    free_count: u32,
    active_count: u32,
    inactive_count: u32,
    wire_count: u32,
    zero_fill_count: u64,
    reactivations: u64,
    pageins: u64,
    pageouts: u64,
    faults: u64,
    cow_faults: u64,
    lookups: u64,
    hits: u64,
    purges: u64,
    purgeable_count: u32,
    speculative_count: u32,
    decompressions: u64,
    compressions: u64,
    swapins: u64,
    swapouts: u64,
    compressor_page_count: u32,
    throttled_count: u32,
    external_page_count: u32,
    internal_page_count: u32,
    total_uncompressed_pages_in_compressor: u64,
}

#[repr(C)]
#[derive(Default)]
struct XswUsage {
    xsu_total: u64,
    xsu_avail: u64,
    xsu_used: u64,
    xsu_pagesize: u32,
    xsu_encrypted: libc::c_int,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
    fn CGDisplayPixelsWide(display: u32) -> usize;
    fn CGDisplayPixelsHigh(display: u32) -> usize;
    fn CGDisplayCopyDisplayMode(display: u32) -> CFTypeRef;
    fn CGDisplayModeGetPixelWidth(mode: CFTypeRef) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: CFTypeRef) -> usize;
    fn CGDisplayModeGetRefreshRate(mode: CFTypeRef) -> f64;
}

extern "C" {
    fn mach_host_self() -> mach_port_t;
    fn host_page_size(host: mach_port_t, size: *mut libc::vm_size_t) -> kern_return_t;
    fn host_statistics64(
        host: mach_port_t,
        flavor: host_flavor_t,
        info: *mut libc::c_int,
        count: *mut mach_msg_type_number_t,
    ) -> kern_return_t;
}

type CFTypeRef = *const libc::c_void;
type CFStringRef = *const libc::c_void;
type CFArrayRef = *const libc::c_void;
type CFDictionaryRef = *const libc::c_void;
type CFIndex = isize;
type CFTypeID = usize;
type Boolean = u8;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: i32 = 3;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFArrayGetCount(array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, index: CFIndex) -> CFTypeRef;
    fn CFDictionaryGetValue(dictionary: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    fn CFStringCreateWithCString(
        alloc: CFTypeRef,
        c_str: *const libc::c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        value: CFStringRef,
        buffer: *mut libc::c_char,
        buffer_size: CFIndex,
        encoding: u32,
    ) -> Boolean;
    fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    fn CFStringGetTypeID() -> CFTypeID;
    fn CFNumberGetTypeID() -> CFTypeID;
    fn CFNumberGetValue(number: CFTypeRef, number_type: i32, value: *mut libc::c_void) -> Boolean;
    fn CFBooleanGetTypeID() -> CFTypeID;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> Boolean;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSCopyPowerSourcesList(blob: CFTypeRef) -> CFArrayRef;
    fn IOPSGetPowerSourceDescription(blob: CFTypeRef, source: CFTypeRef) -> CFDictionaryRef;
}

fn power_source_iokit() -> Option<String> {
    unsafe {
        let blob = IOPSCopyPowerSourcesInfo();
        if blob.is_null() {
            return None;
        }

        let list = IOPSCopyPowerSourcesList(blob);
        if list.is_null() {
            CFRelease(blob);
            return None;
        }

        let count = CFArrayGetCount(list);
        if count <= 0 {
            CFRelease(list);
            CFRelease(blob);
            return Some("AC Power".to_string());
        }

        let source = CFArrayGetValueAtIndex(list, 0);
        let description = IOPSGetPowerSourceDescription(blob, source);
        let result = if description.is_null() {
            None
        } else {
            describe_power_source(description)
        };

        CFRelease(list);
        CFRelease(blob);
        result
    }
}

unsafe fn describe_power_source(description: CFDictionaryRef) -> Option<String> {
    let state = cf_dictionary_string(description, "Power Source State");
    let current = cf_dictionary_i32(description, "Current Capacity");
    let max = cf_dictionary_i32(description, "Max Capacity");
    let charging = cf_dictionary_bool(description, "Is Charging").unwrap_or(false);

    match (current, max) {
        (Some(current), Some(max)) if max > 0 => {
            let percent = (current as f64 / max as f64 * 100.0).round() as i32;
            if state.as_deref() == Some("Battery Power") {
                if charging {
                    Some(format!("Battery {percent}% charging"))
                } else {
                    Some(format!("Battery {percent}%"))
                }
            } else {
                state
                    .filter(|s| s != "AC Power")
                    .or(Some("AC Power".to_string()))
            }
        }
        _ => state.filter(|s| !s.is_empty()).or(Some("未知".to_string())),
    }
}

unsafe fn cf_dictionary_value(dictionary: CFDictionaryRef, key: &str) -> Option<CFTypeRef> {
    let key = CString::new(key).ok()?;
    let cf_key = CFStringCreateWithCString(ptr::null(), key.as_ptr(), K_CF_STRING_ENCODING_UTF8);
    if cf_key.is_null() {
        return None;
    }

    let value = CFDictionaryGetValue(dictionary, cf_key);
    CFRelease(cf_key);

    (!value.is_null()).then_some(value)
}

unsafe fn cf_dictionary_string(dictionary: CFDictionaryRef, key: &str) -> Option<String> {
    let value = cf_dictionary_value(dictionary, key)?;
    if CFGetTypeID(value) != CFStringGetTypeID() {
        return None;
    }

    let mut buf = [0i8; 128];
    let ok = CFStringGetCString(
        value,
        buf.as_mut_ptr(),
        buf.len() as CFIndex,
        K_CF_STRING_ENCODING_UTF8,
    ) != 0;

    ok.then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
}

unsafe fn cf_dictionary_i32(dictionary: CFDictionaryRef, key: &str) -> Option<i32> {
    let value = cf_dictionary_value(dictionary, key)?;
    if CFGetTypeID(value) != CFNumberGetTypeID() {
        return None;
    }

    let mut out = 0i32;
    let ok = CFNumberGetValue(
        value,
        K_CF_NUMBER_SINT32_TYPE,
        &mut out as *mut i32 as *mut libc::c_void,
    ) != 0;

    ok.then_some(out)
}

unsafe fn cf_dictionary_bool(dictionary: CFDictionaryRef, key: &str) -> Option<bool> {
    let value = cf_dictionary_value(dictionary, key)?;
    if CFGetTypeID(value) != CFBooleanGetTypeID() {
        return None;
    }

    Some(CFBooleanGetValue(value) != 0)
}
