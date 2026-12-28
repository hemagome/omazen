// SPDX-License-Identifier: GPL-3.0-only
// See NOTICE for the required Omazen project attribution terms.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

const VERSION: &str = include_str!("../../../VERSION");

#[derive(Debug)]
struct RuntimePaths {
    home_dir: PathBuf,
    state_dir: PathBuf,
    palette_file: PathBuf,
    disabled_file: PathBuf,
    bridge_log: PathBuf,
    bridge_log_archive: PathBuf,
    active_colors: PathBuf,
    skip_theme_hook: bool,
    zen_config_dir: OnceCell<PathBuf>,
    zen_program_dir: PathBuf,
    os_release_file: PathBuf,
    hooks_dir: PathBuf,
    omarchy_state_dir: PathBuf,
    project_root: PathBuf,
    owned_dir: PathBuf,
    backup_dir: PathBuf,
    profile_manifest: PathBuf,
    program_manifest: PathBuf,
    hook_manifest: PathBuf,
    provider_mode_file: PathBuf,
    active_colors_file: PathBuf,
    data_dir: PathBuf,
    local_bin_dir: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
struct Palette {
    mode: String,
    accent: String,
    background: String,
    background_dark: String,
    background_light: String,
    foreground: String,
    foreground_muted: String,
    selection: String,
    border: String,
}

fn main() {
    if let Err(message) = run() {
        if !message.is_empty() {
            eprintln!("ERROR: {message}");
        }
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    validate_embedded_version()?;
    let mut arguments = env::args_os();
    let _program = arguments.next();
    let command = arguments.next().unwrap_or_else(|| OsString::from("help"));
    let trailing: Vec<OsString> = arguments.collect();

    match command.to_str() {
        Some("sync") => {
            require_no_arguments("sync", &trailing)?;
            sync_palette()
        }
        Some("status") => {
            require_no_arguments("status", &trailing)?;
            status()
        }
        Some("doctor") => {
            let json = match trailing.as_slice() {
                [] => false,
                [argument] if argument == OsStr::new("--json") => true,
                _ => return Err("doctor accepts no arguments or --json".to_owned()),
            };
            doctor(json)
        }
        Some("report") => report(&trailing),
        Some("disable") => {
            require_no_arguments("disable", &trailing)?;
            disable()
        }
        Some("enable") => {
            require_no_arguments("enable", &trailing)?;
            enable()
        }
        Some("set") => set_theme(&trailing),
        Some("setup") => {
            require_no_arguments("setup", &trailing)?;
            setup()
        }
        Some("uninstall") => {
            require_no_arguments("uninstall", &trailing)?;
            uninstall()
        }
        Some("help" | "-h" | "--help") => {
            print_usage(false);
            Ok(())
        }
        _ => {
            print_usage(true);
            Err(format!("unknown command: {}", command.to_string_lossy()))
        }
    }
}

fn require_no_arguments(command: &str, trailing: &[OsString]) -> Result<(), String> {
    if trailing.is_empty() {
        Ok(())
    } else {
        Err(format!("{command} takes no arguments"))
    }
}

fn print_usage(stderr: bool) {
    const USAGE: &str = concat!(
        "Usage: omazen <command> [arguments]\n",
        "\n",
        "Commands:\n",
        "  setup             Install or repair the Zen integration\n",
        "  sync              Regenerate the normalized palette from active colors.toml\n",
        "  set [theme]       Set an Omarchy theme, or sync the current theme\n",
        "  status            Show concise installation and runtime state\n",
        "  doctor            Run compatibility and installation diagnostics\n",
        "                    Use --json for machine-readable output\n",
        "  report            Create a sanitized support report\n",
        "                    Use --output PATH for a custom archive location\n",
        "  disable           Disable Omazen live without removing it\n",
        "  enable            Re-enable Omazen live\n",
        "  uninstall         Remove only files owned by Omazen\n",
        "  help              Show this help\n"
    );
    if stderr {
        eprint!("{USAGE}");
    } else {
        print!("{USAGE}");
    }
}

fn validate_embedded_version() -> Result<(), String> {
    let version = VERSION.trim_end();
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        Ok(())
    } else {
        Err("invalid embedded Omazen version".to_owned())
    }
}

fn nonempty_env(name: &str) -> Option<OsString> {
    env::var_os(name).filter(|value| !value.is_empty())
}

fn read_private_state_line(path: &Path) -> Option<OsString> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut line = OsString::new();
    let bytes = BufReader::new(file).split(b'\n').next()?.ok()?;
    if bytes.is_empty() {
        return None;
    }
    use std::os::unix::ffi::OsStringExt;
    line.push(OsString::from_vec(bytes));
    Some(line)
}

fn default_project_root() -> PathBuf {
    if let Ok(executable) = env::current_exe()
        && let Some(bin_directory) = executable.parent()
        && bin_directory.file_name() == Some(OsStr::new("bin"))
        && let Some(installed_root) = bin_directory.parent()
        && installed_root.join(".omazen-installed").is_file()
    {
        return installed_root.to_path_buf();
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn runtime_paths() -> Result<RuntimePaths, String> {
    let home_dir = nonempty_env("OMAZEN_HOME_DIR")
        .or_else(|| nonempty_env("HOME"))
        .ok_or_else(|| "HOME is not set".to_owned())?;
    let xdg_state = nonempty_env("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&home_dir).join(".local/state"));
    let state_dir = nonempty_env("OMAZEN_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| xdg_state.join("omazen"));
    let provider_mode_file = state_dir.join("provider-mode");
    let provider_mode = env::var_os("OMAZEN_SKIP_THEME_HOOK")
        .or_else(|| read_private_state_line(&provider_mode_file))
        .unwrap_or_else(|| OsString::from("0"));
    if provider_mode != OsStr::new("0") && provider_mode != OsStr::new("1") {
        return Err("OMAZEN_SKIP_THEME_HOOK must be 0 or 1".to_owned());
    }
    let active_colors_file = state_dir.join("active-colors");
    let active_colors = env::var_os("OMAZEN_ACTIVE_COLORS")
        .or_else(|| read_private_state_line(&active_colors_file))
        .map(PathBuf::from)
        .unwrap_or_else(|| xdg_state.join("omarchy/current/theme/colors.toml"));
    let zen_program_dir = nonempty_env("OMAZEN_ZEN_PROGRAM_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/opt/zen-browser-bin"));
    let os_release_file = nonempty_env("OMAZEN_OS_RELEASE_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/etc/os-release"));
    let hooks_dir = nonempty_env("OMAZEN_HOOKS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&home_dir).join(".config/omarchy/hooks"));
    let project_root = nonempty_env("OMAZEN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(default_project_root);
    let owned_dir = state_dir.join("owned");
    let backup_dir = state_dir.join("backups");
    let data_dir = nonempty_env("OMAZEN_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            nonempty_env("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&home_dir).join(".local/share"))
                .join("omazen")
        });
    let local_bin_dir = nonempty_env("OMAZEN_LOCAL_BIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            nonempty_env("XDG_BIN_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&home_dir).join(".local/bin"))
        });
    Ok(RuntimePaths {
        home_dir: PathBuf::from(home_dir),
        palette_file: state_dir.join("palette.json"),
        disabled_file: state_dir.join("disabled"),
        bridge_log: state_dir.join("bridge.log"),
        bridge_log_archive: state_dir.join("bridge.log.1"),
        state_dir: state_dir.clone(),
        active_colors,
        skip_theme_hook: provider_mode == OsStr::new("1"),
        zen_config_dir: OnceCell::new(),
        zen_program_dir,
        os_release_file,
        hooks_dir,
        omarchy_state_dir: xdg_state.join("omarchy"),
        project_root,
        profile_manifest: owned_dir.join("profile-files"),
        program_manifest: owned_dir.join("program-files"),
        hook_manifest: owned_dir.join("hook-files"),
        provider_mode_file: state_dir.join("provider-mode"),
        active_colors_file: state_dir.join("active-colors"),
        owned_dir,
        backup_dir,
        data_dir,
        local_bin_dir,
    })
}

fn status() -> Result<(), String> {
    let paths = runtime_paths()?;
    print!("{}", status_text(&paths));
    Ok(())
}

fn status_text(paths: &RuntimePaths) -> String {
    let platform = platform_summary(&paths.os_release_file);
    let zen_version =
        detect_zen_version(&paths.zen_program_dir).unwrap_or_else(|| "not detected".to_owned());
    let palette_state = if validate_palette_file(&paths.palette_file) {
        format!("valid ({})", paths.palette_file.display())
    } else if paths.palette_file.is_file() {
        format!("invalid ({})", paths.palette_file.display())
    } else {
        "missing".to_owned()
    };
    let enabled_state = if paths.disabled_file.exists() {
        "disabled"
    } else {
        "enabled"
    };
    let profile_count = zen_profiles(paths).len();
    let provider = if paths.skip_theme_hook {
        "external"
    } else {
        "omarchy-hook"
    };

    let mut output = String::new();
    use std::fmt::Write as _;
    writeln!(output, "Omazen: {}", VERSION.trim_end()).expect("writing to a String cannot fail");
    writeln!(output, "OS: {platform}").expect("writing to a String cannot fail");
    writeln!(output, "State: {enabled_state}").expect("writing to a String cannot fail");
    writeln!(output, "Palette provider: {provider}").expect("writing to a String cannot fail");
    writeln!(output, "Palette source: {}", paths.active_colors.display())
        .expect("writing to a String cannot fail");
    writeln!(output, "Zen: {zen_version}").expect("writing to a String cannot fail");
    writeln!(output, "Profiles detected: {profile_count}")
        .expect("writing to a String cannot fail");
    writeln!(output, "Palette: {palette_state}").expect("writing to a String cannot fail");
    if let Some(line) = last_line(&paths.bridge_log) {
        writeln!(output, "Bridge: {line}").expect("writing to a String cannot fail");
    } else {
        output.push_str("Bridge: no runtime log yet\n");
    }
    output
}

fn report(arguments: &[OsString]) -> Result<(), String> {
    let requested_output = match arguments {
        [] => None,
        [flag, path] if flag == OsStr::new("--output") || flag == OsStr::new("-o") => {
            if path.is_empty() {
                return Err("report output path cannot be empty".to_owned());
            }
            Some(PathBuf::from(path))
        }
        _ => return Err("report accepts no arguments or --output PATH".to_owned()),
    };

    let output = requested_output
        .unwrap_or_else(|| PathBuf::from(format!("omazen-report-{}.tar.gz", report_timestamp())));
    let output = if output.is_absolute() {
        output
    } else {
        env::current_dir()
            .map(|directory| directory.join(output))
            .map_err(|error| error.to_string())?
    };
    if fs::symlink_metadata(&output).is_ok() {
        return Err(format!(
            "refusing to overwrite existing report: {}",
            output.display()
        ));
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    let paths = runtime_paths()?;
    let (doctor_success, doctor_stdout) = capture_self_command(&["doctor", "--json"])?;
    let doctor_json = if doctor_stdout.trim_start().starts_with('{') {
        doctor_stdout
    } else {
        format!(
            "{{\n  \"schema_version\": 1,\n  \"ok\": false,\n  \"error\": \"doctor did not produce JSON (exit status: {doctor_success})\"\n}}\n"
        )
    };
    let (_, status_stdout) = capture_self_command(&["status"])?;
    let status_text = if status_stdout.is_empty() {
        "status did not produce output\n".to_owned()
    } else {
        status_stdout
    };

    let timestamp = utc_timestamp();
    let report_id = format!("omazen-report-{}", report_timestamp());
    let temporary_root = create_report_temp_directory()?;
    let report_directory = temporary_root.join(&report_id);
    let result = (|| {
        fs::create_dir(&report_directory).map_err(|error| error.to_string())?;
        fs::set_permissions(&report_directory, fs::Permissions::from_mode(0o700))
            .map_err(|error| error.to_string())?;

        write_report_file(
            &report_directory.join("report-info.txt"),
            &format!(
                "Omazen sanitized support report\n\
schema_version: 1\n\
generated_at: {timestamp}\n\
doctor_exit_status: {doctor_success}\n\
sanitization: paths below the configured home directory are shown as $HOME\n\
contents: doctor.json, status.txt, versions.txt, bridge.log.fragment, installed-files.json\n"
            ),
        )?;
        write_report_file(
            &report_directory.join("doctor.json"),
            &sanitize_report_text(&doctor_json, &paths),
        )?;
        write_report_file(
            &report_directory.join("status.txt"),
            &sanitize_report_text(&status_text, &paths),
        )?;
        write_report_file(
            &report_directory.join("versions.txt"),
            &sanitize_report_text(&report_versions(&paths), &paths),
        )?;
        write_report_file(
            &report_directory.join("bridge.log.fragment"),
            &sanitize_report_text(&report_log_fragment(&paths), &paths),
        )?;
        write_report_file(
            &report_directory.join("installed-files.json"),
            &report_installed_hashes(&paths),
        )?;

        let tar_status = Command::new("tar")
            .arg("-czf")
            .arg(&output)
            .arg("-C")
            .arg(&temporary_root)
            .arg(&report_id)
            .status()
            .map_err(|error| {
                format!("could not create report archive with tar: {}", error.kind())
            })?;
        if !tar_status.success() {
            return Err("tar failed while creating the report archive".to_owned());
        }
        fs::set_permissions(&output, fs::Permissions::from_mode(0o600))
            .map_err(|error| error.to_string())?;
        Ok(())
    })();
    let cleanup_result = fs::remove_dir_all(&temporary_root);
    if result.is_err() {
        let _ = remove_if_exists(&output);
    }
    cleanup_result.map_err(|error| error.to_string())?;
    result?;

    println!(
        "Sanitized Omazen support report created: {}",
        output.display()
    );
    println!("Review the archive contents before attaching it to a public issue.");
    Ok(())
}

fn capture_self_command(arguments: &[&str]) -> Result<(bool, String), String> {
    let executable = env::current_exe().map_err(|error| error.to_string())?;
    let output = Command::new(executable)
        .args(arguments)
        .output()
        .map_err(|error| error.to_string())?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

fn create_report_temp_directory() -> Result<PathBuf, String> {
    let base = env::temp_dir();
    for attempt in 0..100_u32 {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = base.join(format!(
            "omazen-report.{}.{}.{attempt}",
            process::id(),
            nonce
        ));
        match fs::create_dir(&path) {
            Ok(()) => {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700))
                    .map_err(|error| error.to_string())?;
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("could not allocate a private temporary directory for the report".to_owned())
}

fn write_report_file(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text.as_bytes()).map_err(|error| error.to_string())?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|error| error.to_string())
}

fn report_timestamp() -> String {
    utc_timestamp()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect()
}

fn sanitize_report_text(text: &str, paths: &RuntimePaths) -> String {
    let home = paths.home_dir.to_string_lossy();
    if home.is_empty() || home == "/" {
        return sanitize_configured_paths(text.to_owned(), paths);
    }
    sanitize_configured_paths(text.replace(home.as_ref(), "$HOME"), paths)
}

fn sanitize_configured_paths(mut text: String, paths: &RuntimePaths) -> String {
    for (path, replacement) in [
        (paths.state_dir.as_path(), "$OMAZEN_STATE_DIR"),
        (&paths.active_colors, "$OMAZEN_ACTIVE_COLORS"),
        (paths.zen_config_dir(), "$ZEN_CONFIG_DIR"),
        (&paths.zen_program_dir, "$ZEN_PROGRAM_DIR"),
        (&paths.hooks_dir, "$OMAZEN_HOOKS_DIR"),
        (&paths.omarchy_state_dir, "$OMARCHY_STATE_DIR"),
        (&paths.project_root, "$OMAZEN_ROOT"),
        (&paths.data_dir, "$OMAZEN_DATA_DIR"),
        (&paths.local_bin_dir, "$OMAZEN_BIN_DIR"),
    ] {
        let raw = path.to_string_lossy();
        if raw.is_empty() || raw == "/" || raw == "/opt/zen-browser-bin" || raw == "/etc/os-release"
        {
            continue;
        }
        text = text.replace(raw.as_ref(), replacement);
    }
    for profile in zen_profiles(paths) {
        let raw = profile.to_string_lossy();
        if raw.is_empty() || raw == "/" {
            continue;
        }
        text = text.replace(raw.as_ref(), "$ZEN_PROFILE");
    }
    text
}

fn report_command_version(program: &str, arguments: &[&str]) -> String {
    let output = match Command::new(program).args(arguments).output() {
        Ok(output) => output,
        Err(error) => return format!("unavailable ({})", error.kind()),
    };
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    let text = text.trim();
    if text.is_empty() {
        return format!("unavailable (exit status: {})", output.status);
    }
    let bounded: String = text.chars().take(2048).collect();
    if output.status.success() {
        bounded
    } else {
        format!("{bounded} (exit status: {})", output.status)
    }
}

fn report_versions(paths: &RuntimePaths) -> String {
    let mut output = String::new();
    use std::fmt::Write as _;
    writeln!(output, "Omazen: {}", VERSION.trim_end()).expect("writing to a String cannot fail");
    writeln!(
        output,
        "Zen (application.ini): {}",
        detect_zen_version(&paths.zen_program_dir).unwrap_or_else(|| "not detected".to_owned())
    )
    .expect("writing to a String cannot fail");
    writeln!(
        output,
        "Platform: {}",
        platform_summary(&paths.os_release_file)
    )
    .expect("writing to a String cannot fail");
    writeln!(
        output,
        "Kernel: {}",
        report_command_version("uname", &["-srmo"])
    )
    .expect("writing to a String cannot fail");
    writeln!(
        output,
        "Omarchy CLI: {}",
        report_command_version("omarchy", &["--version"])
    )
    .expect("writing to a String cannot fail");
    writeln!(
        output,
        "Zen CLI: {}",
        report_command_version("zen-browser", &["--version"])
    )
    .expect("writing to a String cannot fail");
    writeln!(
        output,
        "zen-browser-bin package: {}",
        report_command_version("pacman", &["-Q", "zen-browser-bin"])
    )
    .expect("writing to a String cannot fail");
    writeln!(
        output,
        "inotifywait: {}",
        report_command_version("inotifywait", &["--version"])
    )
    .expect("writing to a String cannot fail");
    output
}

fn report_log_fragment(paths: &RuntimePaths) -> String {
    const MAX_LOG_LINES: usize = 200;
    let logs: Vec<PathBuf> = [&paths.bridge_log_archive, &paths.bridge_log]
        .into_iter()
        .filter(|path| path.is_file())
        .cloned()
        .collect();
    let contents = read_logs(&logs);
    let lines: Vec<_> = contents.iter().flat_map(|text| text.lines()).collect();
    if lines.is_empty() {
        return "No bridge log events were available.\n".to_owned();
    }
    let start = lines.len().saturating_sub(MAX_LOG_LINES);
    let mut output = lines[start..].join("\n");
    output.push('\n');
    output
}

#[derive(Debug)]
struct ReportHashEntry {
    category: String,
    path: PathBuf,
    expected: Option<String>,
    current: Option<String>,
    state: String,
}

fn report_installed_hashes(paths: &RuntimePaths) -> String {
    let mut entries = Vec::new();
    for (category, manifest) in [
        ("hook", &paths.hook_manifest),
        ("profile", &paths.profile_manifest),
        ("program", &paths.program_manifest),
    ] {
        for (path, expected) in manifest_entries(manifest) {
            add_report_hash(&mut entries, category, path, Some(expected));
        }
    }

    for path in [
        paths.zen_program_dir.join("config.js"),
        paths.zen_program_dir.join("defaults/pref/config-prefs.js"),
        paths.zen_program_dir.join("defaults/pref/omazen-prefs.js"),
    ] {
        add_report_hash(&mut entries, "program", path, None);
    }
    for profile in zen_profiles(paths) {
        for name in FX_FILES {
            add_report_hash(
                &mut entries,
                "profile",
                profile.join("chrome/utils").join(name),
                None,
            );
        }
        for relative in PROFILE_FILES {
            add_report_hash(
                &mut entries,
                "profile",
                profile.join("chrome/JS").join(relative),
                None,
            );
        }
        let version = VERSION.trim_end();
        for stylesheet in [
            format!("omazen-chrome-v{version}.css"),
            format!("omazen-content-v{version}.css"),
        ] {
            add_report_hash(
                &mut entries,
                "profile",
                profile.join("chrome/JS/Omazen").join(stylesheet),
                None,
            );
        }
    }
    if !paths.skip_theme_hook {
        add_report_hash(
            &mut entries,
            "hook",
            paths.hooks_dir.join("theme-set.d/theme-set"),
            None,
        );
    }
    for path in [
        paths.palette_file.clone(),
        paths.provider_mode_file.clone(),
        paths.active_colors_file.clone(),
    ] {
        add_report_hash(&mut entries, "state", path, None);
    }
    if let Ok(executable) = env::current_exe() {
        add_report_hash(&mut entries, "omazen", executable, None);
    }

    entries.sort_by(|left, right| {
        left.category
            .cmp(&right.category)
            .then_with(|| left.path.cmp(&right.path))
    });
    let mut output = String::from("[\n");
    for (index, entry) in entries.iter().enumerate() {
        if index > 0 {
            output.push_str(",\n");
        }
        let current = entry.current.as_deref().unwrap_or("");
        let expected = entry.expected.as_deref().unwrap_or("");
        use std::fmt::Write as _;
        write!(
            output,
            "  {{\"category\":\"{}\",\"path\":\"{}\",\"expected_sha256\":\"{}\",\"current_sha256\":\"{}\",\"state\":\"{}\"}}",
            json_escape(&entry.category),
            json_escape(&sanitize_report_text(&entry.path.to_string_lossy(), paths)),
            json_escape(expected),
            json_escape(current),
            json_escape(&entry.state),
        )
        .expect("writing to a String cannot fail");
    }
    output.push_str("\n]\n");
    output
}

fn add_report_hash(
    entries: &mut Vec<ReportHashEntry>,
    category: &str,
    path: PathBuf,
    expected: Option<String>,
) {
    if let Some(existing) = entries.iter_mut().find(|entry| entry.path == path) {
        if existing.expected.is_none() {
            existing.expected = expected;
            if existing.expected.is_some() {
                existing.state = report_hash_state(&existing.current, &existing.expected);
            }
        }
        return;
    }
    let (current, state) = report_hash_value(&path, expected.as_deref());
    entries.push(ReportHashEntry {
        category: category.to_owned(),
        path,
        expected,
        current,
        state,
    });
}

fn report_hash_value(path: &Path, expected: Option<&str>) -> (Option<String>, String) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return (None, "missing".to_owned());
    };
    if metadata.file_type().is_symlink() {
        return (None, "symlink".to_owned());
    }
    if !metadata.is_file() {
        return (None, "not-a-file".to_owned());
    }
    match sha256_file(path) {
        Ok(current) => {
            let state = match expected {
                Some(expected) if expected == current => "ok",
                Some(_) => "modified",
                None => "present",
            };
            (Some(current), state.to_owned())
        }
        Err(_) => (None, "unreadable".to_owned()),
    }
}

fn report_hash_state(current: &Option<String>, expected: &Option<String>) -> String {
    match (current.as_deref(), expected.as_deref()) {
        (Some(current), Some(expected)) if current == expected => "ok".to_owned(),
        (Some(_), Some(_)) => "modified".to_owned(),
        (Some(_), None) => "present".to_owned(),
        (None, _) => "missing".to_owned(),
    }
}

#[derive(Debug)]
struct DoctorCheck {
    status: &'static str,
    message: String,
}

#[derive(Debug, Default)]
struct DoctorReport {
    checks: Vec<DoctorCheck>,
    failures: usize,
    warnings: usize,
    json: bool,
}

impl DoctorReport {
    fn record(&mut self, status: &'static str, message: String) {
        if status == "FAIL" {
            self.failures += 1;
        } else if status == "WARN" {
            self.warnings += 1;
        }
        if !self.json {
            use std::io::IsTerminal;
            let color = std::io::stdout().is_terminal()
                && env::var_os("TERM").is_some_and(|value| value != "dumb")
                && env::var_os("NO_COLOR").is_none();
            if color {
                let code = match status {
                    "PASS" => 32,
                    "WARN" => 33,
                    _ => 31,
                };
                println!("\x1b[{code}m[{status}]\x1b[0m {message}");
            } else {
                println!("[{status}] {message}");
            }
        }
        self.checks.push(DoctorCheck { status, message });
    }

    fn pass(&mut self, message: impl Into<String>) {
        self.record("PASS", message.into());
    }

    fn warn(&mut self, message: impl Into<String>) {
        self.record("WARN", message.into());
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.record("FAIL", message.into());
    }
}

fn doctor(json: bool) -> Result<(), String> {
    let paths = runtime_paths()?;
    let mut report = DoctorReport {
        json,
        ..DoctorReport::default()
    };
    let platform = platform_summary(&paths.os_release_file);
    if platform_supported(&paths.os_release_file) {
        report.pass(format!("supported platform: {platform}"));
    } else {
        report.fail(format!(
            "unsupported platform: {platform}; supported platform is Omarchy Quattro (4.x)"
        ));
    }

    if paths.zen_program_dir.is_dir() && paths.zen_program_dir.join("application.ini").is_file() {
        report.pass(format!(
            "native Zen installation: {}",
            paths.zen_program_dir.display()
        ));
    } else {
        report.fail("supported native Zen installation not found");
    }
    let zen_version = detect_zen_version(&paths.zen_program_dir);
    match zen_version.as_deref() {
        Some(version @ ("1.24b" | "1.24.2b" | "1.26b" | "1.28b")) => {
            report.pass(format!("Zen {version} (fully validated version)"))
        }
        Some(version) if version_at_least(version, "1.20") => report.warn(format!(
            "Zen {version} is a compatible candidate but has not been fully validated by this release"
        )),
        Some(version) => report.fail(format!(
            "Zen {version} is below the minimum candidate version 1.20"
        )),
        None => report.fail("Zen version could not be detected"),
    }

    if program_has_compatible_fx(&paths.zen_program_dir) {
        report.pass("fx-autoconfig program loader");
    } else {
        report.fail("fx-autoconfig program loader missing or conflicting");
    }
    doctor_exact_file(
        &mut report,
        "required experimental WindowActor preference",
        &paths.zen_program_dir.join("defaults/pref/omazen-prefs.js"),
        &paths.project_root.join("zen/omazen-prefs.js"),
        false,
    );

    let profiles = zen_profiles(&paths);
    for profile in &profiles {
        doctor_profile(&mut report, &paths, profile);
    }
    if profiles.is_empty() {
        report.fail("no Zen profiles detected");
    }

    let provider = if paths.skip_theme_hook {
        report.pass("external palette provider mode (Omarchy hook not required)");
        "external"
    } else {
        doctor_exact_file(
            &mut report,
            "Omarchy theme-set hook",
            &paths.hooks_dir.join("theme-set.d/theme-set"),
            &paths.project_root.join("hooks/theme-set"),
            true,
        );
        report.pass(format!(
            "active Omarchy theme: {}",
            read_private_state_line(&paths.omarchy_state_dir.join("current/theme.name"))
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| "unknown".to_owned())
        ));
        "omarchy-hook"
    };
    report.pass(format!(
        "active palette source: {}",
        paths.active_colors.display()
    ));

    let palette_result = palette_diagnosis(&paths);
    let palette_valid = palette_result.is_ok();
    if let Err(reason) = &palette_result {
        report.fail(format!(
            "normalized palette is missing, invalid, or stale: {} ({reason})",
            paths.palette_file.display()
        ));
    } else {
        report.pass("normalized palette is valid, canonical, and current");
    }
    let disabled = paths.disabled_file.exists();
    if disabled {
        report.warn("Omazen is disabled");
    } else {
        report.pass("Omazen is enabled");
    }

    let logs: Vec<PathBuf> = [&paths.bridge_log_archive, &paths.bridge_log]
        .into_iter()
        .filter(|path| path.is_file())
        .cloned()
        .collect();
    let contents = read_logs(&logs);
    let log_lines: Vec<_> = contents.iter().flat_map(|text| text.lines()).collect();
    let bridge_version =
        latest_field_line(&log_lines, "BRIDGE_LOADED version=", "version=").unwrap_or_default();
    let bridge_timestamp = log_lines
        .iter()
        .filter_map(|line| timestamp_prefix(line))
        .next_back()
        .unwrap_or_default();
    let bridge_age = timestamp_age_seconds(bridge_timestamp);
    if bridge_version == VERSION.trim_end() {
        report.pass(format!("bridge {bridge_version} has loaded in Zen"));
    } else if bridge_version.is_empty() {
        report.warn("bridge has not logged a successful load yet; initial normal restart may still be pending");
    } else {
        report.fail(format!(
            "loaded bridge version {bridge_version} does not match Omazen {}",
            VERSION.trim_end()
        ));
    }

    if disabled {
        report.pass("bridge palette application checks skipped while Omazen is disabled");
    } else if palette_valid {
        let palette_text = fs::read_to_string(&paths.palette_file).unwrap_or_default();
        let accent = palette_json_value(&palette_text, "accent").unwrap_or_default();
        let mode = palette_json_value(&palette_text, "mode").unwrap_or_default();
        match latest_event(&log_lines, "PALETTE_APPLIED") {
            Some(event)
                if event.get("accent").copied() == Some(accent.as_str())
                    && event.get("mode").copied() == Some(mode.as_str()) =>
            {
                report.pass(format!(
                    "bridge applied current palette accent={accent} mode={mode} profile={}",
                    event.get("profile").copied().unwrap_or("legacy")
                ));
            }
            Some(event) => report.fail(format!(
                "bridge palette is stale: applied accent={} mode={}; current accent={accent} mode={mode}",
                event.get("accent").copied().unwrap_or(""),
                event.get("mode").copied().unwrap_or("")
            )),
            None => report.warn("bridge has not logged a palette application for the current palette yet"),
        }
        match latest_event(&log_lines, "CHROME_CSS_APPLIED") {
            Some(event) if event.get("primary").copied() == Some(accent.as_str()) => {
                report.pass(format!(
                    "bridge CSS exposes current primary color {accent} profile={}",
                    event.get("profile").copied().unwrap_or("legacy")
                ));
            }
            Some(event) => report.fail(format!(
                "bridge CSS is stale: applied primary={}; current accent={accent}",
                event.get("primary").copied().unwrap_or("")
            )),
            None => report
                .warn("bridge has not logged a successful CSS probe for the current palette yet"),
        }
    } else {
        report.warn(
            "bridge palette application checks skipped because the normalized palette is invalid",
        );
    }

    if let Some(error) = current_bridge_error(&log_lines) {
        report.fail(format!("current bridge error: {error}"));
    } else {
        report.pass("no current bridge error recorded");
    }
    if bridge_timestamp.is_empty() {
        report.warn("bridge log has no runtime events yet");
    } else if let Some(age) = bridge_age {
        report.pass(format!(
            "bridge log last event: {bridge_timestamp} (age {age}s)"
        ));
    } else {
        report.pass(format!("bridge log last event: {bridge_timestamp}"));
    }
    if paths.home_dir.join(".var/app/app.zen_browser.zen").is_dir()
        || paths
            .home_dir
            .join(".var/app/io.github.zen_browser.zen")
            .is_dir()
    {
        report.warn("Flatpak Zen detected; Flatpak is outside this MVP because the sandbox blocks this backend");
    }

    if json {
        emit_doctor_json(
            &report,
            &paths,
            &platform,
            zen_version.as_deref().unwrap_or("unknown"),
            provider,
            &profiles,
            bridge_version,
            bridge_timestamp,
            bridge_age,
            &logs,
        );
    } else {
        println!(
            "\nDoctor: {} failure(s), {} warning(s)",
            report.failures, report.warnings
        );
    }
    if report.failures == 0 {
        Ok(())
    } else {
        Err(String::new())
    }
}

fn platform_supported(path: &Path) -> bool {
    os_release_value(path, "ID").as_deref() == Some("omarchy")
        && os_release_value(path, "VERSION_ID")
            .or_else(|| os_release_value(path, "BUILD_ID"))
            .and_then(|version| version.split('.').next().map(str::to_owned))
            .as_deref()
            == Some("4")
}

fn version_at_least(have: &str, wanted: &str) -> bool {
    fn parts(version: &str) -> Vec<u64> {
        version
            .trim_start_matches('v')
            .split(|character: char| !character.is_ascii_digit() && character != '.')
            .next()
            .unwrap_or("")
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    }
    parts(have) >= parts(wanted)
}

fn file_contains(path: &Path, needle: &str) -> bool {
    fs::read(path).ok().is_some_and(|bytes| {
        bytes
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    })
}

fn directory_contains(directory: &Path, needle: &str) -> bool {
    let Ok(entries) = fs::read_dir(directory) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && directory_contains(&path, needle) {
            return true;
        }
        if path.is_file() && file_contains(&path, needle) {
            return true;
        }
    }
    false
}

fn program_has_compatible_fx(program_dir: &Path) -> bool {
    file_contains(
        &program_dir.join("config.js"),
        "chrome://userchromejs/content/boot.sys.mjs",
    ) && directory_contains(
        &program_dir.join("defaults/pref"),
        "general.config.filename\", \"config.js\"",
    )
}

fn doctor_exact_file(
    report: &mut DoctorReport,
    label: &str,
    installed: &Path,
    expected: &Path,
    executable: bool,
) {
    let Ok(metadata) = fs::symlink_metadata(installed) else {
        report.fail(format!("{label} is missing: {}", installed.display()));
        return;
    };
    if metadata.file_type().is_symlink() {
        report.fail(format!(
            "{label} is a symbolic link: {}",
            installed.display()
        ));
        return;
    }
    if !metadata.is_file() {
        report.fail(format!("{label} is missing: {}", installed.display()));
        return;
    }
    if fs::read(installed).ok() != fs::read(expected).ok() {
        report.fail(format!(
            "{label} is modified or outdated: {}",
            installed.display()
        ));
        return;
    }
    let mode = metadata.permissions().mode();
    if mode & 0o022 != 0 {
        report.fail(format!(
            "{label} has unsafe group/world write permissions: {}",
            installed.display()
        ));
        return;
    }
    if executable && mode & 0o111 == 0 {
        report.fail(format!(
            "{label} is not executable: {}",
            installed.display()
        ));
        return;
    }
    report.pass(format!("{label} integrity: {}", installed.display()));
}

fn doctor_profile(report: &mut DoctorReport, paths: &RuntimePaths, profile: &Path) {
    const FX_FILES: &[&str] = &[
        "boot.sys.mjs",
        "chrome.manifest",
        "fs.sys.mjs",
        "module_loader.mjs",
        "uc_api.sys.mjs",
        "utils.sys.mjs",
    ];
    let compatible = FX_FILES
        .iter()
        .all(|name| profile.join("chrome/utils").join(name).is_file())
        && file_contains(
            &profile.join("chrome/utils/boot.sys.mjs"),
            "buildScriptActorDefinition",
        )
        && file_contains(
            &profile.join("chrome/utils/chrome.manifest"),
            "content userscripts",
        );
    if compatible {
        report.pass(format!(
            "fx-autoconfig profile runtime: {}",
            profile.display()
        ));
    } else {
        report.fail(format!(
            "fx-autoconfig profile runtime missing or incompatible: {}",
            profile.display()
        ));
    }
    for relative in [
        "omazen-bridge.uc.js",
        "Omazen/OmazenParent.sys.mjs",
        "Omazen/OmazenChild.sys.mjs",
        "Omazen/OmazenPalette.sys.mjs",
        "Omazen/OmazenWatcher.sys.mjs",
    ] {
        doctor_exact_file(
            report,
            &format!("profile file {relative}"),
            &profile.join("chrome/JS").join(relative),
            &paths.project_root.join("zen").join(relative),
            false,
        );
    }
}

fn palette_json_value(text: &str, key: &str) -> Option<String> {
    let prefix = format!("  \"{key}\": \"");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|value| value.split('"').next())
        .map(str::to_owned)
}

fn palette_diagnosis(paths: &RuntimePaths) -> Result<(), String> {
    if fs::symlink_metadata(&paths.palette_file)
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err(format!(
            "palette file is a symbolic link: {}",
            paths.palette_file.display()
        ));
    }
    if !paths.palette_file.is_file() {
        return Err(format!(
            "palette file is missing: {}",
            paths.palette_file.display()
        ));
    }
    if !validate_palette_file(&paths.palette_file) {
        return Err(format!(
            "palette JSON is invalid or non-canonical: {}",
            paths.palette_file.display()
        ));
    }
    let expected = parse_colors_file(&paths.active_colors).map_err(|_| {
        format!(
            "active colors file is missing or invalid: {}",
            paths.active_colors.display()
        )
    })?;
    let text = fs::read_to_string(&paths.palette_file).unwrap_or_default();
    for (key, wanted) in [
        ("mode", expected.mode.as_str()),
        ("accent", expected.accent.as_str()),
        ("background", expected.background.as_str()),
        ("background_dark", expected.background_dark.as_str()),
        ("background_light", expected.background_light.as_str()),
        ("foreground", expected.foreground.as_str()),
        ("foreground_muted", expected.foreground_muted.as_str()),
        ("selection", expected.selection.as_str()),
        ("border", expected.border.as_str()),
    ] {
        let actual = palette_json_value(&text, key).unwrap_or_default();
        if actual != wanted {
            return Err(format!("{key} mismatch: palette={actual}, active={wanted}"));
        }
    }
    Ok(())
}

fn read_logs(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect()
}

fn timestamp_prefix(line: &str) -> Option<&str> {
    let value = line.split_whitespace().next()?;
    (value.len() >= 20 && value.as_bytes().get(4) == Some(&b'-')).then_some(value)
}

fn latest_field_line<'a>(lines: &[&'a str], marker: &str, field: &str) -> Option<&'a str> {
    lines
        .iter()
        .filter(|line| line.contains(marker))
        .filter_map(|line| {
            line.split_whitespace()
                .find_map(|item| item.strip_prefix(field))
        })
        .next_back()
}

fn latest_event<'a>(lines: &[&'a str], marker: &str) -> Option<HashMap<&'a str, &'a str>> {
    let marker = format!("[INFO] {marker} ");
    let line = lines.iter().rfind(|line| line.contains(&marker))?;
    Some(
        line.split_whitespace()
            .filter_map(|item| item.split_once('='))
            .collect(),
    )
}

fn current_bridge_error<'a>(lines: &[&'a str]) -> Option<&'a str> {
    for &line in lines.iter().rev() {
        if line.contains("[ERROR]") {
            return Some(line);
        }
        if [
            "[INFO] BRIDGE_LOADED",
            "[INFO] PALETTE_APPLIED",
            "[INFO] CHROME_CSS_APPLIED",
            "[INFO] DISABLED",
        ]
        .iter()
        .any(|event| line.contains(event))
        {
            break;
        }
    }
    None
}

fn timestamp_age_seconds(timestamp: &str) -> Option<u64> {
    if timestamp.len() < 19 {
        return None;
    }
    let year = timestamp.get(0..4)?.parse::<i64>().ok()?;
    let month = timestamp.get(5..7)?.parse::<i64>().ok()?;
    let day = timestamp.get(8..10)?.parse::<i64>().ok()?;
    let hour = timestamp.get(11..13)?.parse::<i64>().ok()?;
    let minute = timestamp.get(14..16)?.parse::<i64>().ok()?;
    let second = timestamp.get(17..19)?.parse::<i64>().ok()?;
    let year_adjusted = year - i64::from(month <= 2);
    let era = year_adjusted.div_euclid(400);
    let year_of_era = year_adjusted - era * 400;
    let month_prime = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146097 + day_of_era - 719468;
    let event = days * 86400 + hour * 3600 + minute * 60 + second;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(now.saturating_sub(event) as u64)
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character < '\u{20}' => {
                use std::fmt::Write as _;
                write!(escaped, "\\u{:04x}", character as u32)
                    .expect("writing to a String cannot fail");
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

#[allow(clippy::too_many_arguments)]
fn emit_doctor_json(
    report: &DoctorReport,
    paths: &RuntimePaths,
    platform: &str,
    zen_version: &str,
    provider: &str,
    profiles: &[PathBuf],
    bridge_version: &str,
    bridge_timestamp: &str,
    bridge_age: Option<u64>,
    logs: &[PathBuf],
) {
    println!("{{");
    println!("  \"schema_version\": 1,");
    println!("  \"ok\": {},", report.failures == 0);
    println!("  \"omazen_version\": \"{}\",", VERSION.trim_end());
    println!("  \"platform\": \"{}\",", json_escape(platform));
    println!("  \"zen_version\": \"{}\",", json_escape(zen_version));
    println!("  \"provider\": \"{provider}\",");
    let theme = read_private_state_line(&paths.omarchy_state_dir.join("current/theme.name"))
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    println!("  \"theme\": \"{}\",", json_escape(&theme));
    println!(
        "  \"active_colors\": \"{}\",",
        json_escape(&paths.active_colors.to_string_lossy())
    );
    println!(
        "  \"palette_file\": \"{}\",",
        json_escape(&paths.palette_file.to_string_lossy())
    );
    println!("  \"profiles_detected\": {},", profiles.len());
    println!("  \"bridge_version\": \"{}\",", json_escape(bridge_version));
    println!(
        "  \"bridge_last_event\": \"{}\",",
        json_escape(bridge_timestamp)
    );
    match bridge_age {
        Some(age) => println!("  \"bridge_last_event_age_seconds\": {age},"),
        None => println!("  \"bridge_last_event_age_seconds\": null,"),
    }
    print!("  \"bridge_logs\": [");
    for (index, path) in logs.iter().enumerate() {
        if index > 0 {
            print!(", ");
        }
        print!("\"{}\"", json_escape(&path.to_string_lossy()));
    }
    println!("],");
    println!("  \"failures\": {},", report.failures);
    println!("  \"warnings\": {},", report.warnings);
    println!("  \"generated_at\": \"{}\",", utc_timestamp());
    print!("  \"checks\": [");
    for (index, check) in report.checks.iter().enumerate() {
        if index > 0 {
            print!(", ");
        }
        print!(
            "{{\"status\":\"{}\",\"message\":\"{}\"}}",
            check.status,
            json_escape(&check.message)
        );
    }
    println!("]");
    println!("}}");
}

fn utc_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86400);
    let day_seconds = seconds.rem_euclid(86400);
    let adjusted = days + 719468;
    let era = adjusted.div_euclid(146097);
    let day_of_era = adjusted - era * 146097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = day_seconds / 3600;
    let minute = day_seconds % 3600 / 60;
    let second = day_seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn os_release_value(path: &Path, wanted: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        if key != wanted {
            continue;
        }
        return Some(
            raw.strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .or_else(|| {
                    raw.strip_prefix('\'')
                        .and_then(|value| value.strip_suffix('\''))
                })
                .unwrap_or(raw)
                .to_owned(),
        );
    }
    None
}

fn platform_summary(path: &Path) -> String {
    let id = os_release_value(path, "ID").unwrap_or_else(|| "unknown".to_owned());
    let mut name = os_release_value(path, "PRETTY_NAME")
        .or_else(|| os_release_value(path, "NAME"))
        .unwrap_or_else(|| "unknown".to_owned());
    let version = os_release_value(path, "VERSION_ID")
        .or_else(|| os_release_value(path, "BUILD_ID"))
        .unwrap_or_else(|| "unknown".to_owned());
    if version != "unknown" && !name.contains(&version) {
        name.push(' ');
        name.push_str(&version);
    }
    format!("{name} ({id})")
}

fn detect_zen_version(program_dir: &Path) -> Option<String> {
    if let Some(version) = env::var_os("OMAZEN_ZEN_VERSION_OVERRIDE") {
        return Some(version.to_string_lossy().into_owned());
    }
    if let Ok(text) = fs::read_to_string(program_dir.join("application.ini")) {
        for line in text.lines() {
            if let Some(version) = line.strip_prefix("Version=") {
                return Some(version.to_owned());
            }
        }
    }
    let output = Command::new("zen-browser").arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()?
        .split_whitespace()
        .last()
        .map(str::to_owned)
}

impl RuntimePaths {
    // Resolve once per command, without probing browser files during palette sync.
    fn zen_config_dir(&self) -> &Path {
        self.zen_config_dir.get_or_init(|| {
            if let Some(dir) = nonempty_env("OMAZEN_ZEN_CONFIG_DIR") {
                return PathBuf::from(dir);
            }
            let standard = self.home_dir.join(".config/zen");
            let xdg = nonempty_env("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join("zen"));
            // Select a single registry. Never merge profiles from different installations.
            xdg.into_iter()
                .chain([standard.clone(), self.home_dir.join(".zen")])
                .find(|dir| dir.join("profiles.ini").is_file())
                .unwrap_or(standard)
        })
    }
}

fn zen_profiles(paths: &RuntimePaths) -> Vec<PathBuf> {
    if let Some(profile) = nonempty_env("OMAZEN_PROFILE") {
        let profile = PathBuf::from(profile);
        return profile
            .is_dir()
            .then(|| fs::canonicalize(&profile).unwrap_or(profile))
            .into_iter()
            .collect();
    }
    let config = paths.zen_config_dir();
    let Ok(text) = fs::read_to_string(config.join("profiles.ini")) else {
        return Vec::new();
    };
    let config_canonical = fs::canonicalize(config).unwrap_or_else(|_| config.to_path_buf());
    let mut profiles = Vec::new();
    let mut section = String::new();
    let mut relative = false;
    let mut profile_path: Option<String> = None;
    let mut emit = |section: &str, relative: bool, profile_path: &mut Option<String>| {
        let Some(raw) = profile_path.take() else {
            return;
        };
        if !section.starts_with("[Profile") || !section.ends_with(']') {
            return;
        }
        let candidate = if relative {
            config.join(raw)
        } else {
            PathBuf::from(raw)
        };
        if !candidate.is_dir() {
            return;
        }
        let canonical = fs::canonicalize(&candidate).unwrap_or(candidate);
        if relative && !canonical.starts_with(&config_canonical) {
            return;
        }
        profiles.push(canonical);
    };
    for line in text.lines() {
        if line.starts_with('[') {
            emit(&section, relative, &mut profile_path);
            section = line.to_owned();
            relative = false;
        } else if let Some(value) = line.strip_prefix("Path=") {
            profile_path = Some(value.to_owned());
        } else if line == "IsRelative=1" {
            relative = true;
        }
    }
    emit(&section, relative, &mut profile_path);
    profiles
}

fn last_line(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines().last().map(str::to_owned)
}

fn validate_palette_file(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    if bytes.len() > 2048 || !bytes.ends_with(b"\n") {
        return false;
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return false;
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != 12 || lines.first() != Some(&"{") || lines.last() != Some(&"}") {
        return false;
    }
    if !lines.contains(&"  \"schema_version\": 1,") {
        return false;
    }
    if !lines
        .iter()
        .any(|line| *line == "  \"mode\": \"dark\"," || *line == "  \"mode\": \"light\",")
    {
        return false;
    }
    let color_line = |key: &str, comma: bool| {
        let prefix = format!("  \"{key}\": \"#");
        lines.iter().any(|line| {
            line.starts_with(&prefix)
                && line.len() == prefix.len() + 6 + 1 + usize::from(comma)
                && line[prefix.len()..prefix.len() + 6]
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                && line.ends_with(if comma { "\"," } else { "\"" })
        })
    };
    for key in [
        "accent",
        "background",
        "background_dark",
        "background_light",
        "foreground",
        "foreground_muted",
        "selection",
    ] {
        if !color_line(key, true) {
            return false;
        }
    }
    color_line("border", false)
        && lines
            .iter()
            .filter(|line| line.starts_with("  \"") && line.contains("\":"))
            .count()
            == 10
}

fn sync_palette() -> Result<(), String> {
    let paths = runtime_paths()?;
    let palette = parse_colors_file(&paths.active_colors).map_err(|_| {
        format!(
            "invalid or missing Quattro palette: {}",
            paths.active_colors.display()
        )
    })?;
    ensure_state_dirs(&paths.state_dir).map_err(|error| error.to_string())?;
    write_palette_atomic(&paths.palette_file, &palette).map_err(|error| error.to_string())?;
    println!(
        "Palette synchronized atomically: {}",
        paths.palette_file.display()
    );
    Ok(())
}

fn disable() -> Result<(), String> {
    let paths = runtime_paths()?;
    ensure_state_dirs(&paths.state_dir).map_err(|error| error.to_string())?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&paths.disabled_file)
        .map_err(|error| error.to_string())?;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|error| error.to_string())?;
    println!("Omazen disabled. Open Zen windows will revert automatically.");
    Ok(())
}

fn enable() -> Result<(), String> {
    let paths = runtime_paths()?;
    sync_palette()?;
    match fs::remove_file(&paths.disabled_file) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    println!("Omazen enabled. Open Zen windows will update automatically.");
    Ok(())
}

fn set_theme(arguments: &[OsString]) -> Result<(), String> {
    if arguments.len() > 1 {
        return Err("set accepts zero arguments or one quoted theme name".to_owned());
    }
    if let Some(theme) = arguments.first() {
        let status = Command::new("omarchy")
            .args([OsStr::new("theme"), OsStr::new("set"), theme.as_os_str()])
            .status();
        match status {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err("required command not found: omarchy".to_owned());
            }
            Err(error) => return Err(error.to_string()),
            Ok(status) if !status.success() => return Err(String::new()),
            Ok(_) => {}
        }
    }
    sync_palette()
}

const PROFILE_FILES: &[&str] = &[
    "omazen-bridge.uc.js",
    "Omazen/OmazenParent.sys.mjs",
    "Omazen/OmazenChild.sys.mjs",
    "Omazen/OmazenPalette.sys.mjs",
    "Omazen/OmazenWatcher.sys.mjs",
];
const FX_FILES: &[&str] = &[
    "boot.sys.mjs",
    "chrome.manifest",
    "fs.sys.mjs",
    "module_loader.mjs",
    "uc_api.sys.mjs",
    "utils.sys.mjs",
];
const KNOWN_PREF_HASHES: &[&str] = &[
    "c00f815b495394c0336b8cc8e8b980f25330b4fa2e555bc6db242885d8dc46fd",
    "2baf2534230d8630230b7619755605d44c6b6f021d4a53562cf707476ff52777",
    "4e94ffefa49485d8866c394e890621e8b08d52f56b508d350bb5372e4d34a492",
];

fn setup() -> Result<(), String> {
    let paths = runtime_paths()?;
    check_supported_install(&paths)?;
    if !Path::new("/usr/bin/inotifywait").is_file() {
        eprintln!(
            "WARNING: inotifywait is unavailable; Zen will retain the 250 ms polling fallback"
        );
    }
    ensure_state_dirs(&paths.state_dir).map_err(|error| error.to_string())?;
    let version = detect_zen_version(&paths.zen_program_dir)
        .ok_or_else(|| "could not determine Zen version".to_owned())?;
    if !version_at_least(&version, "1.20") {
        return Err(format!(
            "Zen {version} is older than the minimum candidate version 1.20"
        ));
    }
    let profiles = zen_profiles(&paths);
    if profiles.is_empty() {
        return Err(format!(
            "no Zen profiles found in {}/profiles.ini",
            paths.zen_config_dir().display()
        ));
    }

    install_program_loader(&paths)?;
    for profile in &profiles {
        install_fx_profile_runtime(&paths, profile)?;
        install_profile_files(&paths, profile)?;
        cleanup_obsolete_styles(&paths, profile)?;
    }
    if paths.skip_theme_hook {
        println!("Skipping the Omarchy theme hook for an external palette provider.");
    } else {
        install_theme_hook(&paths)?;
    }
    sync_palette()?;
    persist_provider_config(&paths)?;
    remove_if_exists(&paths.disabled_file).map_err(|error| error.to_string())?;
    println!("Omazen setup complete for {} profile(s).", profiles.len());
    println!("Close Zen normally and open it once to activate the privileged loader.");
    println!(
        "Security note: profile chrome scripts can execute with browser privileges; see docs/security.md."
    );
    Ok(())
}

fn check_supported_install(paths: &RuntimePaths) -> Result<(), String> {
    if !platform_supported(&paths.os_release_file) {
        return Err(format!(
            "unsupported platform: {}; Omazen requires Omarchy Quattro (4.x)",
            platform_summary(&paths.os_release_file)
        ));
    }
    if !paths.zen_program_dir.is_dir() {
        return Err(format!(
            "supported Zen program directory not found: {}",
            paths.zen_program_dir.display()
        ));
    }
    if !paths.zen_program_dir.join("application.ini").is_file() {
        return Err("Zen application.ini not found in supported installation".to_owned());
    }
    if env::var_os("OMAZEN_SKIP_PACKAGE_CHECK").as_deref() != Some(OsStr::new("1")) {
        let status = Command::new("pacman")
            .args(["-Q", "zen-browser-bin"])
            .status()
            .ok();
        if !status.is_some_and(|status| status.success()) {
            return Err("MVP supports the native zen-browser-bin package only".to_owned());
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let digest = hasher.finalize();
    let mut hexadecimal = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        write!(hexadecimal, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok(hexadecimal)
}

fn manifest_entries(path: &Path) -> Vec<(PathBuf, String)> {
    fs::read_to_string(path)
        .ok()
        .map(|text| {
            text.lines()
                .filter_map(|line| line.split_once('|'))
                .map(|(path, hash)| (PathBuf::from(path), hash.to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

fn manifest_hash(path: &Path, wanted: &Path) -> Option<String> {
    manifest_entries(path)
        .into_iter()
        .find_map(|(entry, hash)| (entry == wanted).then_some(hash))
}

fn record_owned_file(manifest: &Path, owned: &Path, hash: &str) -> Result<(), String> {
    let mut entries = manifest_entries(manifest);
    entries.retain(|(path, _)| path != owned);
    entries.push((owned.to_path_buf(), hash.to_owned()));
    let body: String = entries
        .iter()
        .map(|(path, hash)| format!("{}|{hash}\n", path.display()))
        .collect();
    write_private_atomic(manifest, body.as_bytes()).map_err(|error| error.to_string())
}

fn forget_owned_file(manifest: &Path, owned: &Path) -> Result<(), String> {
    if !manifest.is_file() {
        return Ok(());
    }
    let mut entries = manifest_entries(manifest);
    entries.retain(|(path, _)| path != owned);
    let body: String = entries
        .iter()
        .map(|(path, hash)| format!("{}|{hash}\n", path.display()))
        .collect();
    write_private_atomic(manifest, body.as_bytes()).map_err(|error| error.to_string())
}

fn write_private_atomic(destination: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = destination
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "destination has no parent"))?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".{}.{}.{:x}",
        destination
            .file_name()
            .unwrap_or_else(|| OsStr::new("state"))
            .to_string_lossy(),
        process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.flush()?;
        drop(file);
        fs::rename(&temporary, destination)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn backup_owned_file(paths: &RuntimePaths, source: &Path) -> Result<(), String> {
    if !source.is_file() {
        return Ok(());
    }
    let relative = source.strip_prefix("/").unwrap_or(source);
    let destination = paths.backup_dir.join(backup_stamp()).join(relative);
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::copy(source, &destination).map_err(|error| error.to_string())?;
    fs::set_permissions(
        &destination,
        fs::symlink_metadata(source)
            .map_err(|error| error.to_string())?
            .permissions(),
    )
    .map_err(|error| error.to_string())?;
    println!("Backed up owned file: {}", destination.display());
    Ok(())
}

fn backup_stamp() -> String {
    utc_timestamp().replace(['-', ':'], "")
}

fn install_user_file(
    paths: &RuntimePaths,
    source: &Path,
    destination: &Path,
    mode: u32,
    manifest: &Path,
) -> Result<(), String> {
    let source_hash = sha256_file(source).map_err(|error| error.to_string())?;
    if destination.is_file() {
        let destination_hash = sha256_file(destination).map_err(|error| error.to_string())?;
        if destination_hash == source_hash {
            println!("Reusing identical file: {}", destination.display());
            return Ok(());
        }
        if manifest_hash(&paths.profile_manifest, destination).is_none()
            && manifest_hash(&paths.hook_manifest, destination).is_none()
        {
            return Err(format!(
                "refusing to overwrite unowned file: {}",
                destination.display()
            ));
        }
        backup_owned_file(paths, destination)?;
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::copy(source, destination).map_err(|error| error.to_string())?;
    fs::set_permissions(destination, fs::Permissions::from_mode(mode))
        .map_err(|error| error.to_string())?;
    record_owned_file(manifest, destination, &source_hash)
}

fn install_program_file(
    paths: &RuntimePaths,
    source: &Path,
    destination: &Path,
    mode: u32,
) -> Result<(), String> {
    let source_hash = sha256_file(source).map_err(|error| error.to_string())?;
    if destination.is_file() {
        let destination_hash = sha256_file(destination).map_err(|error| error.to_string())?;
        if destination_hash == source_hash {
            println!("Reusing identical program file: {}", destination.display());
            return Ok(());
        }
        if manifest_hash(&paths.program_manifest, destination).is_none() {
            return Err(format!(
                "refusing to overwrite unowned program file: {}",
                destination.display()
            ));
        }
        backup_owned_file(paths, destination)?;
    }
    privileged_install(source, destination, mode)?;
    record_owned_file(&paths.program_manifest, destination, &source_hash)
}

fn privileged_install(source: &Path, destination: &Path, mode: u32) -> Result<(), String> {
    let testing = env::var_os("OMAZEN_TESTING").as_deref() == Some(OsStr::new("1"));
    let effective_root = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("Uid:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .map(|uid| uid == "0")
        })
        .unwrap_or(false);
    if testing || effective_root {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::copy(source, destination).map_err(|error| error.to_string())?;
        fs::set_permissions(destination, fs::Permissions::from_mode(mode))
            .map_err(|error| error.to_string())?;
        return Ok(());
    }
    use std::io::IsTerminal;
    let helper = if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        "sudo"
    } else {
        "pkexec"
    };
    let parent = destination
        .parent()
        .ok_or_else(|| "destination has no parent".to_owned())?;
    let mkdir = Command::new(helper)
        .args([OsStr::new("mkdir"), OsStr::new("-p"), parent.as_os_str()])
        .status()
        .map_err(|error| error.to_string())?;
    if !mkdir.success() {
        return Err(String::new());
    }
    let install = Command::new(helper)
        .arg("install")
        .arg("-m")
        .arg(format!("{mode:o}"))
        .arg(source)
        .arg(destination)
        .status()
        .map_err(|error| error.to_string())?;
    if install.success() {
        Ok(())
    } else {
        Err(String::new())
    }
}

fn install_program_loader(paths: &RuntimePaths) -> Result<(), String> {
    let config = paths.zen_program_dir.join("config.js");
    let prefs = paths.zen_program_dir.join("defaults/pref/config-prefs.js");
    let omazen_prefs = paths.zen_program_dir.join("defaults/pref/omazen-prefs.js");
    if program_has_compatible_fx(&paths.zen_program_dir) {
        println!("Reusing compatible fx-autoconfig program loader.");
    } else if config.is_file()
        || directory_contains(
            &paths.zen_program_dir.join("defaults/pref"),
            "general.config.filename",
        )
    {
        return Err(
            "Zen already has a different autoconfig setup; Omazen will not merge or overwrite it"
                .to_owned(),
        );
    } else {
        install_program_file(
            paths,
            &paths
                .project_root
                .join("vendor/fx-autoconfig/program/config.js"),
            &config,
            0o644,
        )?;
        install_program_file(
            paths,
            &paths
                .project_root
                .join("vendor/fx-autoconfig/program/defaults/pref/config-prefs.js"),
            &prefs,
            0o644,
        )?;
    }
    if omazen_prefs.is_file() && manifest_hash(&paths.program_manifest, &omazen_prefs).is_none() {
        let hash = sha256_file(&omazen_prefs).map_err(|error| error.to_string())?;
        if KNOWN_PREF_HASHES.contains(&hash.as_str()) {
            record_owned_file(&paths.program_manifest, &omazen_prefs, &hash)?;
            println!(
                "Adopted known Omazen preference file into ownership tracking: {}",
                omazen_prefs.display()
            );
        }
    }
    install_program_file(
        paths,
        &paths.project_root.join("zen/omazen-prefs.js"),
        &omazen_prefs,
        0o644,
    )
}

fn profile_has_compatible_fx(profile: &Path) -> bool {
    FX_FILES
        .iter()
        .all(|name| profile.join("chrome/utils").join(name).is_file())
        && file_contains(
            &profile.join("chrome/utils/boot.sys.mjs"),
            "buildScriptActorDefinition",
        )
        && file_contains(
            &profile.join("chrome/utils/chrome.manifest"),
            "content userscripts",
        )
}

fn install_fx_profile_runtime(paths: &RuntimePaths, profile: &Path) -> Result<(), String> {
    let source_dir = paths
        .project_root
        .join("vendor/fx-autoconfig/profile/chrome/utils");
    let destination_dir = profile.join("chrome/utils");
    if profile_has_compatible_fx(profile) {
        println!(
            "Reusing compatible fx-autoconfig profile runtime: {}",
            profile.display()
        );
        return Ok(());
    }
    let has_any = FX_FILES
        .iter()
        .any(|name| destination_dir.join(name).exists());
    if has_any {
        for name in FX_FILES {
            let destination = destination_dir.join(name);
            if !destination.exists() {
                continue;
            }
            let source_hash =
                sha256_file(&source_dir.join(name)).map_err(|error| error.to_string())?;
            let destination_hash = sha256_file(&destination).map_err(|error| error.to_string())?;
            if source_hash != destination_hash
                && manifest_hash(&paths.profile_manifest, &destination).is_none()
            {
                return Err(format!(
                    "partial or incompatible unowned fx-autoconfig runtime in profile: {}",
                    profile.display()
                ));
            }
        }
        println!(
            "Repairing partial fx-autoconfig profile runtime: {}",
            profile.display()
        );
    }
    for name in FX_FILES {
        install_user_file(
            paths,
            &source_dir.join(name),
            &destination_dir.join(name),
            0o644,
            &paths.profile_manifest,
        )?;
    }
    Ok(())
}

fn install_profile_files(paths: &RuntimePaths, profile: &Path) -> Result<(), String> {
    // Install what the bridge loads before the bridge itself, so a failed
    // update never leaves a new bridge pointing at missing versioned files.
    let version = VERSION.trim_end();
    install_user_file(
        paths,
        &paths.project_root.join("zen/Omazen/omazen-chrome.css"),
        &profile
            .join("chrome/JS/Omazen")
            .join(format!("omazen-chrome-v{version}.css")),
        0o644,
        &paths.profile_manifest,
    )?;
    install_user_file(
        paths,
        &paths.project_root.join("zen/Omazen/omazen-content.css"),
        &profile
            .join("chrome/JS/Omazen")
            .join(format!("omazen-content-v{version}.css")),
        0o644,
        &paths.profile_manifest,
    )?;
    // PROFILE_FILES lists the bridge first; reversed, the modules come first.
    for relative in PROFILE_FILES.iter().rev() {
        install_user_file(
            paths,
            &paths.project_root.join("zen").join(relative),
            &profile.join("chrome/JS").join(relative),
            0o644,
            &paths.profile_manifest,
        )?;
    }
    Ok(())
}

fn cleanup_obsolete_styles(paths: &RuntimePaths, profile: &Path) -> Result<(), String> {
    let directory = profile.join("chrome/JS/Omazen");
    let version = VERSION.trim_end();
    let current = [
        format!("omazen-chrome-v{version}.css"),
        format!("omazen-content-v{version}.css"),
    ];
    let Ok(entries) = fs::read_dir(&directory) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let style = name == "omazen-chrome.css"
            || name == "omazen-content.css"
            || (name.starts_with("omazen-chrome-v") && name.ends_with(".css"))
            || (name.starts_with("omazen-content-v") && name.ends_with(".css"));
        if !style || current.contains(&name) {
            continue;
        }
        if manifest_hash(&paths.profile_manifest, &path).is_some()
            && !remove_owned_file(&paths.profile_manifest, &path, false)?
        {
            eprintln!(
                "WARNING: obsolete stylesheet was modified and remains installed: {}",
                path.display()
            );
        }
    }
    Ok(())
}

fn install_theme_hook(paths: &RuntimePaths) -> Result<(), String> {
    let source = paths.project_root.join("hooks/theme-set");
    let destination = paths.hooks_dir.join("theme-set.d/theme-set");
    let source_hash = sha256_file(&source).map_err(|error| error.to_string())?;
    if destination.is_file() {
        let destination_hash = sha256_file(&destination).map_err(|error| error.to_string())?;
        if destination_hash == source_hash {
            println!("Reusing identical Omarchy hook: {}", destination.display());
            return Ok(());
        }
        if manifest_hash(&paths.hook_manifest, &destination).is_none() {
            return Err(format!(
                "refusing to overwrite unowned Omarchy hook: {}",
                destination.display()
            ));
        }
        backup_owned_file(paths, &destination)?;
    }
    if env::var_os("OMAZEN_TESTING").as_deref() == Some(OsStr::new("1")) {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::copy(&source, &destination).map_err(|error| error.to_string())?;
        fs::set_permissions(&destination, fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
    } else {
        let status = Command::new("omarchy")
            .args([
                OsStr::new("hook"),
                OsStr::new("install"),
                OsStr::new("theme-set"),
            ])
            .arg(&source)
            .status();
        match status {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err("required command not found: omarchy".to_owned());
            }
            Err(error) => return Err(error.to_string()),
            Ok(status) if !status.success() => return Err(String::new()),
            Ok(_) => {}
        }
    }
    record_owned_file(&paths.hook_manifest, &destination, &source_hash)
}

fn persist_provider_config(paths: &RuntimePaths) -> Result<(), String> {
    write_private_atomic(
        &paths.provider_mode_file,
        if paths.skip_theme_hook {
            b"1\n"
        } else {
            b"0\n"
        },
    )
    .map_err(|error| error.to_string())?;
    let mut active = paths.active_colors.as_os_str().as_encoded_bytes().to_vec();
    active.push(b'\n');
    write_private_atomic(&paths.active_colors_file, &active).map_err(|error| error.to_string())
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn remove_owned_file(manifest: &Path, path: &Path, program: bool) -> Result<bool, String> {
    let Some(expected) = manifest_hash(manifest, path) else {
        return Ok(true);
    };
    if path.exists() {
        let current = sha256_file(path).map_err(|error| error.to_string())?;
        if current != expected {
            eprintln!(
                "WARNING: leaving modified {}file in place: {}",
                if program { "program " } else { "owned " },
                path.display()
            );
            return Ok(false);
        }
        if program {
            privileged_remove(path)?;
        } else {
            fs::remove_file(path).map_err(|error| error.to_string())?;
        }
        println!("Removed: {}", path.display());
    }
    forget_owned_file(manifest, path)?;
    Ok(true)
}

fn privileged_remove(path: &Path) -> Result<(), String> {
    if env::var_os("OMAZEN_TESTING").as_deref() == Some(OsStr::new("1")) {
        return remove_if_exists(path).map_err(|error| error.to_string());
    }
    let effective_root = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("Uid:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .map(|uid| uid == "0")
        })
        .unwrap_or(false);
    if effective_root {
        return remove_if_exists(path).map_err(|error| error.to_string());
    }
    use std::io::IsTerminal;
    let helper = if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        "sudo"
    } else {
        "pkexec"
    };
    let status = Command::new(helper)
        .args([OsStr::new("rm"), OsStr::new("-f"), path.as_os_str()])
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(String::new())
    }
}

fn other_user_scripts_exist(paths: &RuntimePaths) -> bool {
    fn walk(directory: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let Ok(entries) = fs::read_dir(directory) else {
            return files;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(walk(&path));
            } else {
                files.push(path);
            }
        }
        files
    }
    for profile in zen_profiles(paths) {
        let root = profile.join("chrome/JS");
        for file in walk(&root) {
            let name = file.file_name().and_then(OsStr::to_str).unwrap_or("");
            let relevant =
                name.ends_with(".uc.js") || name.ends_with(".uc.mjs") || name.ends_with(".sys.mjs");
            if !relevant {
                continue;
            }
            let own_bridge = name == "omazen-bridge.uc.js";
            let own_module = file
                .strip_prefix(&root)
                .ok()
                .is_some_and(|relative| relative.starts_with("Omazen"));
            if !own_bridge && !own_module {
                return true;
            }
        }
    }
    false
}

fn uninstall() -> Result<(), String> {
    let paths = runtime_paths()?;
    let mut leftovers = false;
    for path in manifest_entries(&paths.hook_manifest)
        .into_iter()
        .map(|(path, _)| path)
        .rev()
    {
        if !remove_owned_file(&paths.hook_manifest, &path, false)? {
            leftovers = true;
        }
    }
    for path in manifest_entries(&paths.profile_manifest)
        .into_iter()
        .map(|(path, _)| path)
        .rev()
    {
        if !remove_owned_file(&paths.profile_manifest, &path, false)? {
            leftovers = true;
        }
    }
    for path in manifest_entries(&paths.program_manifest)
        .into_iter()
        .map(|(path, _)| path)
        .rev()
    {
        let shared_loader = (path == paths.zen_program_dir.join("config.js")
            || path == paths.zen_program_dir.join("defaults/pref/config-prefs.js"))
            && other_user_scripts_exist(&paths);
        if shared_loader {
            eprintln!(
                "WARNING: leaving shared fx-autoconfig program loader because other user scripts exist"
            );
            continue;
        }
        if !remove_owned_file(&paths.program_manifest, &path, true)? {
            leftovers = true;
        }
    }
    for profile in zen_profiles(&paths) {
        for directory in [
            profile.join("chrome/JS/Omazen"),
            profile.join("chrome/JS"),
            profile.join("chrome/utils"),
            profile.join("chrome"),
        ] {
            let _ = fs::remove_dir(&directory);
        }
    }
    let _ = fs::remove_dir(paths.hooks_dir.join("theme-set.d"));
    for state in [
        &paths.disabled_file,
        &paths.palette_file,
        &paths.bridge_log,
        &paths.bridge_log_archive,
        &paths.provider_mode_file,
        &paths.active_colors_file,
    ] {
        remove_if_exists(state).map_err(|error| error.to_string())?;
    }
    if leftovers {
        eprintln!(
            "WARNING: uninstall left modified or shared files in place; ownership records remain in {}",
            paths.owned_dir.display()
        );
        return Err(String::new());
    }
    for manifest in [
        &paths.hook_manifest,
        &paths.profile_manifest,
        &paths.program_manifest,
    ] {
        remove_if_exists(manifest).map_err(|error| error.to_string())?;
    }
    let _ = fs::remove_dir(&paths.owned_dir);
    let _ = fs::remove_dir(&paths.backup_dir);
    let _ = fs::remove_dir(&paths.state_dir);
    println!(
        "Omazen integration removed. Existing userChrome.css, userContent.css and user.js were not touched."
    );
    remove_installed_application_copy(&paths)
}

fn remove_installed_application_copy(paths: &RuntimePaths) -> Result<(), String> {
    if !paths.project_root.join(".omazen-installed").is_file() {
        return Ok(());
    }
    let root = fs::canonicalize(&paths.project_root).map_err(|error| error.to_string())?;
    let data = fs::canonicalize(&paths.data_dir).unwrap_or_else(|_| paths.data_dir.clone());
    if root != data {
        eprintln!(
            "WARNING: installed marker exists outside configured Omazen data directory; leaving application copy"
        );
        return Err(String::new());
    }
    let home = fs::canonicalize(&paths.home_dir).unwrap_or_else(|_| paths.home_dir.clone());
    if root == Path::new("/") || root == home {
        return Err("unsafe application removal target".to_owned());
    }
    let entry = paths.local_bin_dir.join("omazen");
    if fs::symlink_metadata(&entry)
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_symlink())
        && fs::canonicalize(&entry).ok() == fs::canonicalize(root.join("bin/omazen")).ok()
    {
        fs::remove_file(&entry).map_err(|error| error.to_string())?;
        println!("Removed: {}", entry.display());
    }
    fs::remove_dir_all(&root).map_err(|error| error.to_string())?;
    println!(
        "Removed installed Omazen application copy: {}",
        root.display()
    );
    Ok(())
}

fn ensure_state_dirs(state_dir: &Path) -> io::Result<()> {
    for directory in [
        state_dir.to_path_buf(),
        state_dir.join("owned"),
        state_dir.join("backups"),
    ] {
        fs::create_dir_all(&directory)?;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn parse_colors_file(path: &Path) -> Result<Palette, ()> {
    let file = File::open(path).map_err(|_| ())?;
    const COLORS: [&str; 7] = [
        "accent",
        "selection",
        "muted",
        "background",
        "dark_background",
        "lighter_background",
        "foreground",
    ];
    let mut values = HashMap::with_capacity(COLORS.len() + 2);
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).map_err(|_| ())? != 0 {
        if let Some((key, value)) = parse_assignment(&line)
            && (matches!(key, "mode" | "active_border_color") || COLORS.contains(&key))
        {
            values.insert(key.to_owned(), value.to_owned());
        }
        line.clear();
    }

    let mode = required(&values, "mode")?;
    if mode != "dark" && mode != "light" {
        return Err(());
    }
    for key in COLORS {
        if !is_color(required(&values, key)?) {
            return Err(());
        }
    }
    let muted = required(&values, "muted")?.to_ascii_lowercase();
    let border = values
        .get("active_border_color")
        .filter(|value| is_color(value))
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| muted.clone());
    Ok(Palette {
        mode: mode.to_owned(),
        accent: required(&values, "accent")?.to_ascii_lowercase(),
        background: required(&values, "background")?.to_ascii_lowercase(),
        background_dark: required(&values, "dark_background")?.to_ascii_lowercase(),
        background_light: required(&values, "lighter_background")?.to_ascii_lowercase(),
        foreground: required(&values, "foreground")?.to_ascii_lowercase(),
        foreground_muted: muted,
        selection: required(&values, "selection")?.to_ascii_lowercase(),
        border,
    })
}

fn required<'a>(values: &'a HashMap<String, String>, key: &str) -> Result<&'a str, ()> {
    values.get(key).map(String::as_str).ok_or(())
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c | b'\r' | b'\n')
}

fn parse_assignment(line: &[u8]) -> Option<(&str, &str)> {
    let mut index = 0;
    while index < line.len() && is_space(line[index]) {
        index += 1;
    }
    if index == line.len() || line[index] == b'#' {
        return None;
    }
    let key_start = index;
    while index < line.len() && (line[index].is_ascii_alphanumeric() || line[index] == b'_') {
        index += 1;
    }
    if index == key_start {
        return None;
    }
    let key_end = index;
    while index < line.len() && is_space(line[index]) {
        index += 1;
    }
    if line.get(index) != Some(&b'=') {
        return None;
    }
    index += 1;
    while index < line.len() && is_space(line[index]) {
        index += 1;
    }
    if line.get(index) != Some(&b'"') {
        return None;
    }
    index += 1;
    let value_start = index;
    while index < line.len() && line[index] != b'"' {
        index += 1;
    }
    if index == line.len() {
        return None;
    }
    let value_end = index;
    index += 1;
    while index < line.len() && is_space(line[index]) {
        index += 1;
    }
    if index < line.len() && line[index] != b'#' {
        return None;
    }
    let key = str::from_utf8(&line[key_start..key_end]).ok()?;
    let value = str::from_utf8(&line[value_start..value_end]).ok()?;
    Some((key, value))
}

fn is_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

fn canonical_palette(palette: &Palette) -> String {
    format!(
        concat!(
            "{{\n",
            "  \"schema_version\": 1,\n",
            "  \"mode\": \"{}\",\n",
            "  \"accent\": \"{}\",\n",
            "  \"background\": \"{}\",\n",
            "  \"background_dark\": \"{}\",\n",
            "  \"background_light\": \"{}\",\n",
            "  \"foreground\": \"{}\",\n",
            "  \"foreground_muted\": \"{}\",\n",
            "  \"selection\": \"{}\",\n",
            "  \"border\": \"{}\"\n",
            "}}\n"
        ),
        palette.mode,
        palette.accent,
        palette.background,
        palette.background_dark,
        palette.background_light,
        palette.foreground,
        palette.foreground_muted,
        palette.selection,
        palette.border
    )
}

fn write_palette_atomic(destination: &Path, palette: &Palette) -> io::Result<()> {
    let parent = destination.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "palette destination has no parent",
        )
    })?;
    let mut attempt = 0_u32;
    let mut temporary_path;
    let mut temporary;
    loop {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        temporary_path = parent.join(format!(
            ".palette.json.{:x}{:x}{:x}",
            process::id(),
            nonce,
            attempt
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary_path)
        {
            Ok(file) => {
                temporary = file;
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => {
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
    let result = (|| {
        temporary.write_all(canonical_palette(palette).as_bytes())?;
        temporary.flush()?;
        drop(temporary);
        fs::rename(&temporary_path, destination)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary_path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Palette, canonical_palette, is_color, json_escape, parse_assignment, sha256_file};

    #[test]
    fn file_hash_matches_known_sha256_vectors() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("omazen-hash-test-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("input");
        let vectors = [
            (
                Vec::new(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                b"abc".to_vec(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                vec![b'a'; 1_000_000],
                "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
            ),
        ];
        let results: Vec<_> = vectors
            .iter()
            .map(|(input, _)| {
                std::fs::write(&path, input).unwrap();
                sha256_file(&path).unwrap()
            })
            .collect();
        std::fs::remove_dir_all(&directory).unwrap();
        for ((_, expected), actual) in vectors.iter().zip(results) {
            assert_eq!(&actual, expected);
        }
        assert_eq!(
            sha256_file(&path).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }

    #[test]
    fn latest_error_survives_only_until_recovery() {
        let mut lines = vec!["[ERROR] old", "[INFO] DISABLED", "[INFO] unrelated"];
        assert_eq!(super::current_bridge_error(&lines), None);
        lines.extend(["[ERROR] new", "[INFO] unrelated"]);
        assert_eq!(super::current_bridge_error(&lines), Some("[ERROR] new"));
    }

    #[test]
    fn assignment_contract() {
        assert_eq!(
            parse_assignment(b"  accent = \"#AABBCC\" # comment"),
            Some(("accent", "#AABBCC"))
        );
        assert_eq!(parse_assignment(b"accent = bare"), None);
        assert_eq!(parse_assignment(b"accent = \"#112233\" trailing"), None);
        assert_eq!(parse_assignment(b"# accent = \"#112233\""), None);
    }

    #[test]
    fn color_contract() {
        assert!(is_color("#Aa01fF"));
        assert!(!is_color("#12345"));
        assert!(!is_color("112233"));
    }

    #[test]
    fn json_escape_covers_all_control_characters() {
        assert_eq!(
            json_escape("\0\u{1f}\\\"\n\r\t"),
            "\\u0000\\u001f\\\\\\\"\\n\\r\\t"
        );
    }

    #[test]
    fn canonical_bytes_are_stable() {
        let palette = Palette {
            mode: "dark".to_owned(),
            accent: "#112233".to_owned(),
            background: "#223344".to_owned(),
            background_dark: "#000000".to_owned(),
            background_light: "#334455".to_owned(),
            foreground: "#eeeeee".to_owned(),
            foreground_muted: "#778899".to_owned(),
            selection: "#445566".to_owned(),
            border: "#778899".to_owned(),
        };
        assert_eq!(canonical_palette(&palette).lines().count(), 12);
        assert!(canonical_palette(&palette).ends_with("}\n"));
    }
}
