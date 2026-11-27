use crate::modules::encoding::{
    detect_and_decode_text, detect_xml_declared_encoding, encode_text, escape_properties_value,
    unescape_properties_value, TextEncoding,
};
use crate::modules::environment::decode_console_bytes;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

pub const WINDOWS_CMD_LINE_LIMIT: usize = 8191;
pub const WINDOWS_CMD_LINE_WARN: usize = 7600;
pub const WINDOWS_MAX_PATH_LIMIT: usize = 260;
pub const WINDOWS_MAX_PATH_WARN: usize = 235;

static PS_SCRIPT_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatFileInfo {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildLogEvent {
    pub tab_id: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildResult {
    pub success: bool,
    #[serde(default)]
    pub cancelled: bool,
    pub exit_code: Option<i32>,
    pub message: String,
    pub build_xml_dir: String,
    pub target: String,
    pub properties_file: Option<String>,
    pub base_directory: Option<String>,
    pub default_target_path: Option<String>,
    pub effective_target_path: Option<String>,
    pub is_default_target: bool,
    pub bat_folder: Option<String>,
    pub bat_files: Vec<BatFileInfo>,
    pub batch_log_name: Option<String>,
    pub app_log_name: Option<String>,
    pub log_file_path: Option<String>,
    pub app_log_file_path: Option<String>,
    pub log_folder_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostBuildInspection {
    pub properties_file: Option<String>,
    pub base_directory: Option<String>,
    pub default_target_path: Option<String>,
    pub effective_target_path: Option<String>,
    pub is_default_target: bool,
    pub bat_folder: Option<String>,
    pub bat_files: Vec<BatFileInfo>,
    pub batch_log_name: Option<String>,
    pub app_log_name: Option<String>,
    pub log_file_path: Option<String>,
    pub app_log_file_path: Option<String>,
    pub log_folder_path: Option<String>,
    #[serde(default)]
    pub has_tomcat_root: bool,
    #[serde(default)]
    pub tomcat_root_value: Option<String>,
    #[serde(default)]
    pub tomcat_root_suggested: Option<String>,
    #[serde(default)]
    pub has_deploy_dir_root: bool,
    #[serde(default)]
    pub deploy_dir_root_value: Option<String>,
    #[serde(default)]
    pub deploy_dir_root_suggested: Option<String>,
    #[serde(default)]
    pub empty_path_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevLogAppenderEntry {
    pub appender: String,
    pub key: String,
    pub file_path: String,
    pub file_name: String,
    pub needs_fix: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevProjectInspection {
    pub project_path: String,
    pub log4j_file: Option<String>,
    pub log4j_expected_path: Option<String>,
    pub log4j_needs_fix: bool,
    pub log4j_entries: Vec<DevLogAppenderEntry>,
    pub database_properties_file: Option<String>,
    pub database_properties_expected_path: Option<String>,
    pub propertie_location_file: Option<String>,
    pub propertie_location_expected_path: Option<String>,
    pub propertie_location_value: Option<String>,
    pub propertie_location_needs_fix: bool,
    pub set_batch_path_file: Option<String>,
    pub set_batch_path_expected_path: Option<String>,
    pub classes_dir: Option<String>,
    pub lib_dir: Option<String>,
    pub bat_folder: Option<String>,
    pub bat_folder_expected_path: Option<String>,
    pub bat_files: Vec<BatFileInfo>,
    pub batch_log_name: Option<String>,
    pub app_log_name: Option<String>,
    pub log_file_path: Option<String>,
    pub app_log_file_path: Option<String>,
    pub log_folder_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntTargetProperties {
    pub target_prop_name: String,
    pub build_classes_prop_name: String,
    pub default_target_path: String,
    pub env_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetPathValidation {
    pub is_valid: bool,
    pub is_default_target: bool,
    pub default_target_path: String,
    pub effective_target_path: String,
    pub batch_safe_target_path: String,
    pub effective_target_len: usize,
    pub batch_safe_target_len: usize,
    pub cmd_limit: usize,
    pub max_path_limit: usize,
    pub estimated_cmd_line_len: usize,
    pub estimated_longest_file_path_len: usize,
    pub max_safe_target_len: Option<usize>,
    pub offending_script: Option<String>,
    pub offending_line_number: Option<usize>,
    pub jar_reference_count: usize,
    pub severity: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub summary: String,
    #[serde(default)]
    pub empty_path_keys: Vec<String>,
    #[serde(default)]
    pub properties_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetTargetPathResult {
    pub custom_target_path: Option<String>,
    pub effective_target_path: String,
    pub default_target_path: String,
    pub is_default_target: bool,
    pub properties_updated: bool,
    pub properties_file: Option<String>,
    pub validation: TargetPathValidation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoConfigResult {
    pub success: bool,
    pub build_xml_updated: bool,
    pub build_xml_javac_path: Option<String>,
    pub resolved_java_home: Option<String>,
    pub properties_file: Option<String>,
    pub properties_updated: bool,
    pub batch_safe_project_path: String,
    pub changes: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatGroupStepResult {
    pub path: String,
    pub name: String,
    pub success: bool,
    #[serde(default)]
    pub cancelled: bool,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub error_message: Option<String>,
    pub screenshot_path: Option<String>,
    pub screenshot_saved: bool,
    pub screenshot_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatLaunchResult {
    pub launched: bool,
    pub screenshot_path: Option<String>,
    pub screenshot_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatExecutionFinishedEvent {
    pub tab_id: String,
    pub path: String,
    pub bat_name: String,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub error_message: Option<String>,
    pub screenshot_saved: bool,
    pub screenshot_path: Option<String>,
    pub screenshot_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearLogsResult {
    pub cleared_files: Vec<String>,
    pub failed_files: Vec<String>,
    pub log_dirs_checked: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct ActiveProcessEntry {
    pid: Option<u32>,
    cancelled: bool,
}

static ACTIVE_BUILDS: OnceLock<Mutex<HashMap<String, ActiveProcessEntry>>> = OnceLock::new();
static ACTIVE_GROUP_RUNS: OnceLock<Mutex<HashMap<String, ActiveProcessEntry>>> = OnceLock::new();

fn active_builds_map() -> &'static Mutex<HashMap<String, ActiveProcessEntry>> {
    ACTIVE_BUILDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn active_group_runs_map() -> &'static Mutex<HashMap<String, ActiveProcessEntry>> {
    ACTIVE_GROUP_RUNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn normalize_build_key(tab_id: &str) -> String {
    let trimmed = tab_id.trim();
    if trimmed.is_empty() {
        "__default__".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Terminate a process and its entire descendant tree without spawning a visible console window.
pub fn kill_process_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("taskkill.exe")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
}

pub(crate) struct ActiveBuildGuard {
    key: String,
}

impl Drop for ActiveBuildGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = active_builds_map().lock() {
            guard.remove(&self.key);
        }
    }
}

pub(crate) fn register_active_build(tab_id: &str) -> Result<ActiveBuildGuard, String> {
    let key = normalize_build_key(tab_id);
    let mut guard = active_builds_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.contains_key(&key) {
        return Err("A build is already running for this project tab.".to_string());
    }
    guard.insert(key.clone(), ActiveProcessEntry::default());
    Ok(ActiveBuildGuard { key })
}

pub(crate) fn attach_active_build_pid(tab_id: &str, pid: u32) -> bool {
    let key = normalize_build_key(tab_id);
    let mut guard = active_builds_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(key).or_default();
    entry.pid = Some(pid);
    entry.cancelled
}

pub(crate) fn is_active_build_cancelled(tab_id: &str) -> bool {
    let key = normalize_build_key(tab_id);
    let guard = active_builds_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard.get(&key).map(|e| e.cancelled).unwrap_or(false)
}

/// Request cancellation of an active Ant build for `tab_id` and kill its process tree.
pub fn cancel_ant_build(tab_id: &str) -> Result<bool, String> {
    let key = normalize_build_key(tab_id);
    let pid_to_kill = {
        let mut guard = active_builds_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(entry) = guard.get_mut(&key) else {
            return Ok(false);
        };
        entry.cancelled = true;
        entry.pid
    };
    if let Some(pid) = pid_to_kill {
        kill_process_tree(pid);
    }
    Ok(true)
}

fn prune_stale_group_runs(map: &mut HashMap<String, ActiveProcessEntry>) {
    if map.len() > 64 {
        map.retain(|_, v| v.pid.is_some());
    }
}

pub fn reset_group_run_session(run_id: &str) {
    let clean = run_id.trim();
    if clean.is_empty() {
        return;
    }
    let mut guard = active_group_runs_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard.remove(clean);
}

pub fn is_group_run_cancelled(run_id: Option<&str>) -> bool {
    let Some(clean) = run_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let guard = active_group_runs_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard.get(clean).map(|e| e.cancelled).unwrap_or(false)
}

/// Request stopping an active sequential batch group run and terminate its running process tree.
pub fn stop_bat_group_run(run_id: &str) -> Result<bool, String> {
    let clean = run_id.trim();
    if clean.is_empty() {
        return Ok(false);
    }
    let pid_to_kill = {
        let mut guard = active_group_runs_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        prune_stale_group_runs(&mut guard);
        let entry = guard.entry(clean.to_string()).or_default();
        entry.cancelled = true;
        entry.pid
    };
    if let Some(pid) = pid_to_kill {
        kill_process_tree(pid);
    }
    Ok(true)
}

struct ActiveGroupPidGuard {
    run_id: Option<String>,
}

impl Drop for ActiveGroupPidGuard {
    fn drop(&mut self) {
        if let Some(ref clean) = self.run_id {
            if let Ok(mut guard) = active_group_runs_map().lock() {
                if let Some(entry) = guard.get_mut(clean) {
                    entry.pid = None;
                }
            }
        }
    }
}

fn attach_group_step_pid(run_id: Option<&str>, pid: u32) -> ActiveGroupPidGuard {
    let clean_opt = run_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let already_cancelled = if let Some(ref clean) = clean_opt {
        let mut guard = active_group_runs_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        prune_stale_group_runs(&mut guard);
        let entry = guard.entry(clean.clone()).or_default();
        entry.pid = Some(pid);
        entry.cancelled
    } else {
        false
    };

    if already_cancelled {
        kill_process_tree(pid);
    }

    ActiveGroupPidGuard { run_id: clean_opt }
}

/// Find any OneDrive Desktop directories under USERPROFILE
fn find_onedrive_desktops() -> Vec<PathBuf> {
    let mut desktops = Vec::new();
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let up_path = Path::new(&user_profile);
        if let Ok(entries) = fs::read_dir(up_path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("OneDrive") {
                        let desk = p.join("Desktop");
                        if desk.is_dir() {
                            desktops.push(desk);
                        }
                    }
                }
            }
        }
    }
    desktops
}

/// Helper to locate build directory containing build.xml
pub fn find_build_dir(project_path: &str) -> Option<PathBuf> {
    let base = Path::new(project_path.trim().trim_matches('"'));
    let in_build = base.join("build").join("build.xml");
    if in_build.is_file() {
        return Some(base.join("build"));
    }
    let in_root = base.join("build.xml");
    if in_root.is_file() {
        return Some(base.to_path_buf());
    }
    None
}

/// Extract properties file name from target or build.xml
pub fn find_properties_for_target(build_dir: &Path, target: &str) -> Option<PathBuf> {
    let build_xml_path = build_dir.join("build.xml");
    if let Ok(bytes) = fs::read(&build_xml_path) {
        let (content, _) = detect_and_decode_text(&bytes);
        let mut in_target = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("<target") && trimmed.contains(&format!("name=\"{}\"", target)) {
                in_target = true;
            } else if in_target && trimmed.starts_with("</target>") {
                break;
            }

            if in_target {
                if let Some(prop_file) = extract_xml_attribute(trimmed, "file") {
                    if prop_file.ends_with(".properties") {
                        let candidate = build_dir.join(&prop_file);
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
            }
        }
    }

    let prefix = target
        .strip_suffix("-package")
        .or_else(|| target.strip_suffix("-pkg"))
        .unwrap_or(target);

    let candidates = vec![
        format!("{}.properties", target),
        format!("{}.properties", prefix),
        format!("{}.properties", prefix.replace('-', "_")),
    ];

    let check_folders = vec![
        build_dir.join("filters"),
        build_dir.join("filter"),
        build_dir.to_path_buf(),
        build_dir
            .parent()
            .map(|p| p.join("build/filters"))
            .unwrap_or_default(),
        build_dir
            .parent()
            .map(|p| p.join("filters"))
            .unwrap_or_default(),
    ];

    for folder in check_folders {
        if folder.is_dir() {
            for c in &candidates {
                let candidate_path = folder.join(c);
                if candidate_path.is_file() {
                    return Some(candidate_path);
                }
            }
        }
    }

    None
}

fn extract_xml_attribute(line: &str, attr: &str) -> Option<String> {
    let key = format!("{}=\"", attr);
    if let Some(idx) = line.find(&key) {
        let after = &line[idx + key.len()..];
        if let Some(end_idx) = after.find('"') {
            return Some(after[..end_idx].to_string());
        }
    }
    None
}

/// Validate a candidate JAVA_HOME directory (handles JDK root, bin folder, or java/javac exe paths).
pub fn validate_java_home_dir(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Empty JAVA_HOME path".to_string());
    }

    #[cfg(windows)]
    let normalized = trimmed.replace('/', "\\");
    #[cfg(not(windows))]
    let normalized = trimmed.to_string();

    let mut root = PathBuf::from(&normalized);
    if root.is_file() {
        let parent = root.parent().unwrap_or(&root).to_path_buf();
        if parent
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.eq_ignore_ascii_case("bin"))
            .unwrap_or(false)
        {
            root = parent.parent().unwrap_or(&parent).to_path_buf();
        } else {
            root = parent;
        }
    } else if root
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("bin"))
        .unwrap_or(false)
    {
        if let Some(p) = root.parent() {
            root = p.to_path_buf();
        }
    }

    if !root.is_dir() {
        return Err(format!("JDK directory does not exist: {}", root.display()));
    }

    #[cfg(windows)]
    let (java_name, javac_name) = ("java.exe", "javac.exe");
    #[cfg(not(windows))]
    let (java_name, javac_name) = ("java", "javac");

    let java_bin = root.join("bin").join(java_name);
    let javac_bin = root.join("bin").join(javac_name);

    if !java_bin.is_file() {
        return Err(format!(
            "Missing bin/{} in JDK directory: {}",
            java_name,
            root.display()
        ));
    }
    if !javac_bin.is_file() {
        return Err(format!(
            "Missing bin/{} compiler in JDK directory: {}",
            javac_name,
            root.display()
        ));
    }

    Ok(root)
}

/// Match property keys that represent a Java Home directory across all known Ant filter templates.
pub fn is_java_home_property_key(key: &str) -> bool {
    let k = key.trim().to_lowercase();
    k == "java_home"
        || k == "javahome"
        || k.contains("javahome")
        || k.contains("java_home")
        || k.contains("java.home")
        || k.ends_with(".jdk.home")
        || k.ends_with(".jdkhome")
}

/// Resolve effective JAVA_HOME directory prioritized by active app/system config and validated with javac.
pub fn resolve_active_java_home(java_home_opt: Option<&str>) -> Option<String> {
    // Sync process environment with persisted history.json & Windows HKCU\Environment first
    crate::modules::environment::apply_persisted_environment();

    if let Some(jh) = java_home_opt {
        if let Ok(valid) = validate_java_home_dir(jh) {
            return Some(valid.to_string_lossy().to_string());
        }
    }

    let settings = crate::modules::settings::load_settings();
    if let Some(ref persisted_jh) = settings.java_home {
        if let Ok(valid) = validate_java_home_dir(persisted_jh) {
            return Some(valid.to_string_lossy().to_string());
        }
    }

    if let Ok(env_jh) = std::env::var("JAVA_HOME") {
        if let Ok(valid) = validate_java_home_dir(&env_jh) {
            return Some(valid.to_string_lossy().to_string());
        }
    }

    // Check effective java executable resolved by PATH
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/c", "where java"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let text = decode_console_bytes(&out.stdout);
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.to_lowercase().contains("javapath") {
                        continue;
                    }
                    if let Ok(valid) = validate_java_home_dir(trimmed) {
                        return Some(valid.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    let scan = crate::modules::jdk_manager::scan_available_jdks();
    if let Some(rec) = scan
        .jdks
        .iter()
        .find(|j| j.is_recommended && j.javac_executable.is_some())
    {
        if let Ok(valid) = validate_java_home_dir(&rec.root_path) {
            return Some(valid.to_string_lossy().to_string());
        }
    }
    if let Some(any_jdk) = scan.jdks.iter().find(|j| j.javac_executable.is_some()) {
        if let Ok(valid) = validate_java_home_dir(&any_jdk.root_path) {
            return Some(valid.to_string_lossy().to_string());
        }
    }
    None
}

/// Convert path segments that contain spaces or non-ASCII characters to Windows 8.3 short names.
/// Pure-ASCII, space-free segments stay readable in full form.
pub fn to_batch_safe_path(path: &str) -> String {
    let clean = path.trim().trim_matches('"');
    if clean.is_empty() {
        return String::new();
    }

    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::path::Component;

        #[link(name = "kernel32")]
        extern "system" {
            fn GetShortPathNameW(
                lpszLongPath: *const u16,
                lpszShortPath: *mut u16,
                cchBuffer: u32,
            ) -> u32;
        }

        fn query_short_path(target: &Path) -> Option<PathBuf> {
            let wide: Vec<u16> = OsStr::new(target.as_os_str())
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            unsafe {
                let needed = GetShortPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0);
                if needed == 0 {
                    return None;
                }
                let mut buf = vec![0u16; needed as usize];
                let written = GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed);
                if written == 0 {
                    return None;
                }
                let end = buf.iter().position(|&c| c == 0).unwrap_or(written as usize);
                let s = String::from_utf16_lossy(&buf[..end]);
                if s.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(s))
                }
            }
        }

        let clean_win = clean.replace('/', "\\");
        let mut real_prefix = PathBuf::new();
        let mut safe_path = PathBuf::new();

        for comp in Path::new(&clean_win).components() {
            match comp {
                Component::Prefix(p) => {
                    real_prefix.push(p.as_os_str());
                    safe_path.push(p.as_os_str());
                }
                Component::RootDir => {
                    real_prefix.push(comp.as_os_str());
                    safe_path.push(comp.as_os_str());
                }
                Component::CurDir => {
                    real_prefix.push(".");
                    safe_path.push(".");
                }
                Component::ParentDir => {
                    real_prefix.push("..");
                    safe_path.push("..");
                }
                Component::Normal(seg) => {
                    real_prefix.push(seg);
                    let seg_str = seg.to_string_lossy();
                    if seg_str.is_ascii() && !seg_str.bytes().any(|b| b.is_ascii_whitespace()) {
                        safe_path.push(seg);
                    } else {
                        let short_probe = if safe_path.as_os_str().is_empty() {
                            real_prefix.clone()
                        } else {
                            safe_path.join(seg)
                        };
                        let resolved = query_short_path(&short_probe)
                            .or_else(|| query_short_path(&real_prefix));
                        if let Some(short_full) = resolved {
                            if let Some(short_seg) = short_full.file_name() {
                                let short_str = short_seg.to_string_lossy();
                                if short_str.is_ascii()
                                    && !short_str.bytes().any(|b| b.is_ascii_whitespace())
                                {
                                    safe_path.push(short_seg);
                                } else {
                                    safe_path.push(seg);
                                }
                            } else {
                                safe_path.push(seg);
                            }
                        } else {
                            safe_path.push(seg);
                        }
                    }
                }
            }
        }

        let out = safe_path.to_string_lossy().to_string();
        if out.is_empty() {
            clean_win
        } else {
            out
        }
    }

    #[cfg(not(windows))]
    {
        clean.to_string()
    }
}

/// Expand any Windows 8.3 short (`~1`) segments back to their full readable long path for display.
pub fn to_display_long_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "kernel32")]
        extern "system" {
            fn GetLongPathNameW(
                lpszShortPath: *const u16,
                lpszLongPath: *mut u16,
                cchBuffer: u32,
            ) -> u32;
        }

        let wide: Vec<u16> = OsStr::new(path.as_os_str())
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let needed = GetLongPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0);
            if needed == 0 {
                return path.to_path_buf();
            }
            let mut buf = vec![0u16; needed as usize];
            let written = GetLongPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed);
            if written == 0 {
                return path.to_path_buf();
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(written as usize);
            let s = String::from_utf16_lossy(&buf[..end]);
            if s.is_empty() {
                path.to_path_buf()
            } else {
                PathBuf::from(s)
            }
        }
    }

    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// Expand an existing or non-existent path by resolving its deepest existing ancestor to a long path.
pub fn resolve_long_path_best_effort(path: &Path) -> PathBuf {
    if path.exists() {
        return to_display_long_path(path);
    }

    let mut tail_parts: Vec<std::ffi::OsString> = Vec::new();
    let mut cursor = path;
    while !cursor.exists() {
        if let Some(name) = cursor.file_name() {
            tail_parts.push(name.to_os_string());
        } else {
            break;
        }
        if let Some(parent) = cursor.parent() {
            cursor = parent;
        } else {
            break;
        }
    }

    let mut base = if cursor.exists() {
        to_display_long_path(cursor)
    } else {
        cursor.to_path_buf()
    };

    for part in tail_parts.into_iter().rev() {
        base.push(part);
    }
    base
}

/// Check whether `candidate` resides inside `root` (or equals `root`), accounting for 8.3 short names.
pub fn is_path_within_dir(candidate: &Path, root: &Path) -> bool {
    let cand_long = resolve_long_path_best_effort(candidate);
    let root_long = resolve_long_path_best_effort(root);
    let cand_key = normalize_path_key(&cand_long);
    let root_key = normalize_path_key(&root_long);
    if root_key.is_empty() || cand_key.is_empty() {
        return false;
    }
    cand_key == root_key || cand_key.starts_with(&format!("{}\\", root_key))
}

/// Check and fix javac executable path in build.xml if invalid or mismatched (encoding-safe).
pub fn fix_build_xml_java_path(build_dir: &Path, active_java_home: &str) -> Option<String> {
    let valid_java_home = validate_java_home_dir(active_java_home).ok()?;
    let build_xml_path = build_dir.join("build.xml");
    let bytes = fs::read(&build_xml_path).ok()?;
    let (content, orig_encoding) = detect_and_decode_text(&bytes);
    let save_encoding = detect_xml_declared_encoding(&content, orig_encoding);

    let safe_java_home = to_batch_safe_path(&valid_java_home.to_string_lossy());
    let desired_javac = Path::new(&safe_java_home)
        .join("bin")
        .join("javac")
        .to_string_lossy()
        .to_string();

    let mut updated_lines = Vec::new();
    let mut changed_to: Option<String> = None;

    for line in content.lines() {
        let mut new_line = line.to_string();
        if let Some(cur_exe) = extract_xml_attribute(line, "executable") {
            if cur_exe.to_lowercase().contains("javac") {
                let cur_path = Path::new(&cur_exe);
                let cur_exists =
                    cur_path.is_file() || Path::new(&format!("{}.exe", cur_exe)).is_file();

                if !cur_exists || !cur_exe.eq_ignore_ascii_case(&desired_javac) {
                    let old_attr = format!("executable=\"{}\"", cur_exe);
                    let new_attr = format!("executable=\"{}\"", desired_javac);
                    new_line = line.replace(&old_attr, &new_attr);
                    changed_to = Some(desired_javac.clone());
                }
            }
        }
        updated_lines.push(new_line);
    }

    if changed_to.is_some() {
        let line_ending = if content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut final_text = updated_lines.join(line_ending);
        if content.ends_with('\n') {
            final_text.push_str(line_ending);
        }
        let encoded = encode_text(&final_text, save_encoding)
            .or_else(|_| encode_text(&final_text, TextEncoding::Utf8))
            .unwrap_or_else(|_| final_text.as_bytes().to_vec());
        let _ = fs::write(&build_xml_path, encoded);
    }

    changed_to
}

fn lexical_normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop = out
                    .components()
                    .last()
                    .map(|c| matches!(c, Component::Normal(_)))
                    .unwrap_or(false);
                if can_pop {
                    out.pop();
                }
            }
            Component::Normal(seg) => out.push(seg),
        }
    }
    out
}

fn format_display_windows_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    let is_drive_root = s.len() == 3 && s.as_bytes().get(1) == Some(&b':') && s.ends_with('\\');
    if is_drive_root {
        s
    } else if s.starts_with(r"\\") {
        let rest = s.trim_end_matches('\\');
        if rest.len() > 2 {
            rest.to_string()
        } else {
            s
        }
    } else {
        s.trim_end_matches('\\').to_string()
    }
}

/// Inspect `build.xml` to identify the target output property (`target.dir` / `TARGET_HOME`),
/// compiled classes property (`build.dir`), resolved default target path, and optional `env.dir`.
pub fn detect_ant_target_properties(
    project_path: &str,
    target: Option<&str>,
) -> AntTargetProperties {
    let clean_proj = project_path.trim().trim_matches('"').replace('/', "\\");
    let base_proj = Path::new(&clean_proj);
    let fallback_default =
        format_display_windows_path(&lexical_normalize_path(&base_proj.join("target")));

    let mut target_prop_name = "target.dir".to_string();
    let mut build_classes_prop_name = "build.dir".to_string();
    let mut default_target_path = fallback_default;
    let mut env_dir: Option<String> = None;

    if let Some(build_dir) = find_build_dir(&clean_proj) {
        let build_xml_path = build_dir.join("build.xml");
        if let Ok(bytes) = fs::read(&build_xml_path) {
            let (content, _) = detect_and_decode_text(&bytes);
            let mut in_any_target = false;
            let mut in_requested_target = false;
            let mut matched_target_prop = false;

            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("<!--") {
                    continue;
                }
                if trimmed.starts_with("<target") {
                    in_any_target = true;
                    if let Some(req_tgt) = target {
                        let t_clean = req_tgt.trim();
                        if !t_clean.is_empty()
                            && extract_xml_attribute(trimmed, "name")
                                .map(|n| n.eq_ignore_ascii_case(t_clean))
                                .unwrap_or(false)
                        {
                            in_requested_target = true;
                        }
                    }
                    continue;
                }
                if trimmed.starts_with("</target>") {
                    in_any_target = false;
                    in_requested_target = false;
                    continue;
                }

                if trimmed.contains("<property") {
                    if let (Some(name), Some(val)) = (
                        extract_xml_attribute(trimmed, "name"),
                        extract_xml_attribute(trimmed, "value"),
                    ) {
                        let name_trimmed = name.trim();
                        let name_lower = name_trimmed.to_lowercase();
                        let val_trimmed = val.trim();
                        let val_norm_slash = val_trimmed
                            .replace('\\', "/")
                            .trim_end_matches('/')
                            .to_string();
                        let val_lower = val_norm_slash.to_lowercase();

                        if !in_any_target {
                            let is_known_target_name = matches!(
                                name_lower.as_str(),
                                "target.dir"
                                    | "target_home"
                                    | "target.home"
                                    | "dist.dir"
                                    | "target.root"
                            );
                            let is_target_val = !matched_target_prop
                                && !name_lower.contains("build")
                                && !name_lower.contains("class")
                                && (val_lower == "target" || val_lower.ends_with("/target"));

                            if is_known_target_name || is_target_val {
                                target_prop_name = name_trimmed.to_string();
                                matched_target_prop = true;
                                if !val_trimmed.contains("${") && !val_trimmed.is_empty() {
                                    let val_win = val_trimmed.replace('/', "\\");
                                    let p = Path::new(&val_win);
                                    let resolved = if p.is_absolute() {
                                        lexical_normalize_path(p)
                                    } else {
                                        lexical_normalize_path(&build_dir.join(p))
                                    };
                                    default_target_path = format_display_windows_path(&resolved);
                                }
                            } else if name_lower == "build.dir"
                                || val_lower.ends_with("/target/classes")
                                || val_lower.contains("}/classes")
                            {
                                build_classes_prop_name = name_trimmed.to_string();
                            }
                        } else if in_requested_target && name_lower == "env.dir" {
                            let cleaned_env =
                                val_trimmed.replace('\\', "/").trim_matches('/').to_string();
                            if !cleaned_env.is_empty() {
                                env_dir = Some(cleaned_env);
                            }
                        }
                    }
                }
            }
        }
    }

    AntTargetProperties {
        target_prop_name,
        build_classes_prop_name,
        default_target_path,
        env_dir,
    }
}

/// Resolve `(effective_target_dir, default_target_dir, is_default_target)`.
/// Falls back cleanly to `default_target_dir` when `custom_target_path` is empty or matches default.
pub fn resolve_effective_target_dir(
    project_path: &str,
    target: Option<&str>,
    custom_target_path: Option<&str>,
) -> (PathBuf, PathBuf, bool) {
    let ant_props = detect_ant_target_properties(project_path, target);
    let default_pb = lexical_normalize_path(Path::new(&ant_props.default_target_path));

    let Some(raw_custom) = custom_target_path else {
        return (default_pb.clone(), default_pb, true);
    };
    let trimmed = raw_custom.trim().trim_matches('"');
    if trimmed.is_empty() {
        return (default_pb.clone(), default_pb, true);
    }

    let custom_pb = lexical_normalize_path(Path::new(&trimmed.replace('/', "\\")));
    let custom_long = resolve_long_path_best_effort(&custom_pb);
    let default_long = resolve_long_path_best_effort(&default_pb);

    if paths_equal_ci(&custom_pb, &default_pb) || paths_equal_ci(&custom_long, &default_long) {
        (default_pb.clone(), default_pb, true)
    } else {
        (custom_pb, default_pb, false)
    }
}

fn find_source_set_batch_path(base_proj: &Path) -> Option<PathBuf> {
    let direct_candidates = [
        base_proj.join("batch").join("SetBatchPath.bat"),
        base_proj.join("batch").join("SetBatchPath.bat.filter"),
        base_proj
            .join("batch")
            .join("batfiles")
            .join("SetBatchPath.bat.filter"),
        base_proj
            .join("batch")
            .join("batfiles")
            .join("SetBatchPath.bat"),
    ];
    for c in direct_candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    let batch_dir = base_proj.join("batch");
    if batch_dir.is_dir() {
        for entry in walkdir::WalkDir::new(&batch_dir)
            .max_depth(4)
            .into_iter()
            .flatten()
        {
            if entry.file_type().is_file() {
                let lower = entry.file_name().to_string_lossy().to_lowercase();
                if lower == "setbatchpath.bat" || lower == "setbatchpath.bat.filter" {
                    return Some(entry.path().to_path_buf());
                }
            }
        }
    }
    None
}

fn expand_cmd_percent_vars(
    line: &str,
    vars: &std::collections::HashMap<String, String>,
    undefined_to_empty: bool,
) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '%') {
                if rel_end == 0 {
                    out.push('%');
                    i += 2;
                    continue;
                }
                let var_name: String = chars[i + 1..i + 1 + rel_end].iter().collect();
                if let Some(val) = vars.get(&var_name.to_lowercase()) {
                    out.push_str(val);
                } else if !undefined_to_empty {
                    out.push('%');
                    out.push_str(&var_name);
                    out.push('%');
                }
                i += rel_end + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    out
}

fn extract_windows_drive_prefix(path: &Path) -> Option<String> {
    use std::path::Component;
    for comp in path.components() {
        if let Component::Prefix(p) = comp {
            let s = p.as_os_str().to_string_lossy().to_string();
            if s.len() == 2 && s.ends_with(':') {
                return Some(format!("{}\\", s));
            }
        }
    }
    None
}

fn is_protected_windows_directory(cand: &Path) -> bool {
    let cand_norm = resolve_long_path_best_effort(cand);
    let mut protected: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\"),
        PathBuf::from(r"C:\Windows"),
        PathBuf::from(r"C:\Program Files"),
        PathBuf::from(r"C:\Program Files (x86)"),
        PathBuf::from(r"C:\Users"),
    ];
    for var in [
        "WINDIR",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
    ] {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                let p = PathBuf::from(v.trim());
                protected.push(p.clone());
                if var == "USERPROFILE" {
                    protected.push(p.join("Desktop"));
                    protected.push(p.join("Documents"));
                }
            }
        }
    }
    protected.iter().any(|p| paths_equal_ci(&cand_norm, p))
}

fn check_target_path_safety(
    effective_pb: &Path,
    effective_str: &str,
    batch_safe_target_path: &str,
    base_proj: &Path,
    is_default_target: bool,
    errors: &mut Vec<String>,
) {
    let trimmed = effective_str.trim();
    if trimmed.is_empty() {
        errors.push("Target build path cannot be empty.".to_string());
        return;
    }

    if !effective_pb.is_absolute() {
        errors.push(format!(
            "Target build path must be an absolute path (for example, C:\\bh_target\\project): '{}'.",
            effective_str
        ));
        return;
    }

    // Check normal path segments for illegal Windows filename chars or risky CMD metacharacters
    let mut seg_idx = 0usize;
    for comp in effective_pb.components() {
        if let std::path::Component::Normal(os_seg) = comp {
            let seg = os_seg.to_string_lossy();
            let bad_win_char = seg
                .chars()
                .find(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || c.is_control());
            if let Some(ch) = bad_win_char {
                errors.push(format!(
                    "Target build path contains invalid Windows filename character '{}' in '{}'.",
                    ch, seg
                ));
                break;
            }
            if !is_default_target {
                let bad_cmd_char = seg
                    .chars()
                    .find(|c| matches!(c, '&' | '^' | '%' | '!' | ';' | '='));
                if let Some(ch) = bad_cmd_char {
                    errors.push(format!(
                        "Custom target build path contains CMD shell metacharacter '{}' in '{}', which can break Ant/BAT argument parsing.",
                        ch, seg
                    ));
                    break;
                }
            }
            seg_idx += 1;
        }
    }

    if seg_idx == 0 {
        errors.push(format!(
            "Target build path cannot be a drive or share root ('{}') because Ant build runs <delete dir=\"${{target.dir}}\" />.",
            effective_str
        ));
    }

    if effective_pb.is_file() {
        errors.push(format!(
            "Target build path points to an existing file instead of a directory: '{}'.",
            effective_str
        ));
    }

    #[cfg(windows)]
    if let Some(drive_root) = extract_windows_drive_prefix(effective_pb) {
        if !Path::new(&drive_root).exists() {
            errors.push(format!(
                "Drive '{}' does not exist on this system.",
                drive_root
            ));
        }
    }

    if is_protected_windows_directory(effective_pb) {
        errors.push(format!(
            "Target build path '{}' points to a protected Windows/system directory and cannot be used as Ant target output.",
            effective_str
        ));
    }

    let proj_resolved = resolve_long_path_best_effort(base_proj);
    let eff_resolved = resolve_long_path_best_effort(effective_pb);
    if is_path_within_dir(&proj_resolved, &eff_resolved) {
        errors.push(format!(
            "Target build path '{}' cannot be the project root or an ancestor folder because Ant <delete> would erase project files.",
            effective_str
        ));
    }

    for protected_sub in ["src", "build", "batch"] {
        if is_path_within_dir(&eff_resolved, &proj_resolved.join(protected_sub)) {
            errors.push(format!(
                "Target build path '{}' cannot point inside source folder '{}'.",
                effective_str, protected_sub
            ));
        }
    }

    if !is_default_target
        && (batch_safe_target_path.contains(' ') || !batch_safe_target_path.is_ascii())
    {
        errors.push(format!(
            "Custom target build path '{}' contains spaces or non-ASCII characters (batch-safe: '{}'). Choose a short ASCII path without spaces (e.g. C:\\bh_target\\batch1) so unquoted %BATCH_HOME% paths in Windows .bat scripts execute safely.",
            effective_str, batch_safe_target_path
        ));
    }
}

fn strip_case_insensitive_suffix<'a>(s: &'a str, suffix: &str) -> &'a str {
    let s_len = s.len();
    let suf_len = suffix.len();
    if s_len >= suf_len
        && s.is_char_boundary(s_len - suf_len)
        && s[s_len - suf_len..].eq_ignore_ascii_case(suffix)
    {
        &s[..s_len - suf_len]
    } else {
        s
    }
}

fn estimate_longest_output_suffix(
    base_proj: &Path,
    env_dir: Option<&str>,
    artifact_id: &str,
) -> usize {
    let env_prefix_len = env_dir
        .map(|ed| ed.trim_matches('/'))
        .filter(|s| !s.is_empty())
        .map(|s| s.encode_utf16().count() + 1)
        .unwrap_or(0);

    let mut max_env_rel: usize = "batch/SetBatchPath.bat.filter"
        .len()
        .max("log/stclibApp.log".len());
    max_env_rel = max_env_rel.max(format!("{}.jar", artifact_id).encode_utf16().count());

    let batch_dir = base_proj.join("batch");
    if batch_dir.is_dir() {
        for entry in walkdir::WalkDir::new(&batch_dir).into_iter().flatten() {
            if entry.file_type().is_file() {
                if let Ok(rel) = entry.path().strip_prefix(&batch_dir) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    let lower = rel_str.to_lowercase();
                    if lower.starts_with("classes/")
                        || lower.starts_with("trush/")
                        || lower.starts_with("table_sql_oracle/")
                    {
                        continue;
                    }
                    let rel_len = if lower.starts_with("lib/") {
                        // Copied directly to <target>/<env_dir>/lib/<name>
                        rel_str.encode_utf16().count()
                    } else if lower.ends_with(".filter") {
                        "batch/".len()
                            + strip_case_insensitive_suffix(&rel_str, ".filter")
                                .encode_utf16()
                                .count()
                    } else {
                        "batch/".len() + rel_str.encode_utf16().count()
                    };
                    max_env_rel = max_env_rel.max(rel_len);
                }
            }
        }
    }

    // Compiled classes are written directly under ${build.dir} (target/classes), without env.dir
    let mut max_classes_rel: usize = 0;
    let src_dir = base_proj.join("src");
    if src_dir.is_dir() {
        for entry in walkdir::WalkDir::new(&src_dir).into_iter().flatten() {
            if entry.file_type().is_file() {
                let is_java = entry
                    .path()
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("java"))
                    .unwrap_or(false);
                if !is_java {
                    continue;
                }
                if let Ok(rel) = entry.path().strip_prefix(&src_dir) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    let lower = rel_str.to_lowercase();
                    let pkg_rel = if lower.starts_with("main/java/") {
                        &rel_str["main/java/".len()..]
                    } else if lower.starts_with("test/java/") {
                        &rel_str["test/java/".len()..]
                    } else {
                        &rel_str
                    };
                    let class_rel_len = strip_case_insensitive_suffix(pkg_rel, ".java")
                        .encode_utf16()
                        .count()
                        + ".class".len();
                    max_classes_rel = max_classes_rel.max("classes/".len() + class_rel_len);
                }
            }
        }
    }

    (max_env_rel + env_prefix_len).max(max_classes_rel)
}

/// Validate effective target build path BEFORE Ant runs, simulating Windows CMD `%VAR%` expansion
/// against `SetBatchPath.bat` / `.bat` scripts (8,191-char limit) and Windows `MAX_PATH` (260 chars).
pub fn validate_target_build_path(
    project_path: &str,
    target: &str,
    custom_target_path: Option<&str>,
    java_home: Option<&str>,
) -> TargetPathValidation {
    let clean_proj = project_path.trim().trim_matches('"').replace('/', "\\");
    let base_proj = Path::new(&clean_proj);
    let ant_props = detect_ant_target_properties(&clean_proj, Some(target));
    let (effective_pb, default_pb, is_default_target) =
        resolve_effective_target_dir(&clean_proj, Some(target), custom_target_path);

    let default_target_path = format_display_windows_path(&default_pb);
    let effective_target_path = format_display_windows_path(&effective_pb);

    let batch_safe_raw = to_batch_safe_path(&effective_target_path);
    let batch_safe_target_path = if batch_safe_raw.is_empty() {
        effective_target_path.replace('\\', "/")
    } else {
        batch_safe_raw
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string()
    };

    let effective_target_len = effective_target_path.encode_utf16().count();
    let batch_safe_target_len = batch_safe_target_path.encode_utf16().count();

    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    check_target_path_safety(
        &effective_pb,
        &effective_target_path,
        &batch_safe_target_path,
        base_proj,
        is_default_target,
        &mut errors,
    );

    let prop_file =
        find_build_dir(&clean_proj).and_then(|bd| find_properties_for_target(&bd, target));

    let effective_java_raw = resolve_active_java_home(java_home)
        .or_else(|| {
            prop_file
                .as_ref()
                .and_then(|p| extract_property_value(p, "filter.javahome.baseDirectory.value"))
        })
        .or_else(|| {
            prop_file
                .as_ref()
                .and_then(|p| extract_property_value(p, "filter.shellscript.javaHome.value"))
        })
        .unwrap_or_else(|| "C:/jdk-25.0.2".to_string());
    let batch_safe_java_raw = to_batch_safe_path(&effective_java_raw);
    let effective_java_slash = if batch_safe_java_raw.is_empty() {
        effective_java_raw
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string()
    } else {
        batch_safe_java_raw
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string()
    };

    let artifact_id = prop_file
        .as_ref()
        .and_then(|p| extract_property_value(p, "artifactId"))
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            base_proj
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "batch-app".to_string());

    let mut sim_vars: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    sim_vars.insert("java_home".to_string(), effective_java_slash.clone());
    sim_vars.insert("batch_home".to_string(), batch_safe_target_path.clone());
    sim_vars.insert("batchf_home".to_string(), batch_safe_target_path.clone());

    let mut jar_reference_count: usize = 0;
    let mut peak_set_line_len: usize = 0;
    let mut set_over_line: Option<(usize, usize)> = None;
    let mut set_batch_name: Option<String> = None;

    if let Some(set_path) = find_source_set_batch_path(base_proj) {
        set_batch_name = set_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        if let Ok(bytes) = fs::read(&set_path) {
            let (content, _) = detect_and_decode_text(&bytes);
            for (idx, raw_line) in content.lines().enumerate() {
                let trimmed = raw_line.trim();
                let lower = trimmed.to_lowercase();
                if trimmed.is_empty()
                    || lower == "rem"
                    || lower.starts_with("rem ")
                    || lower.starts_with("rem\t")
                    || trimmed.starts_with("::")
                {
                    continue;
                }

                let filtered = raw_line
                    .replace(
                        "@filter.shellscript.baseDirectory.value@",
                        &batch_safe_target_path,
                    )
                    .replace(
                        "@filter.javahome.baseDirectory.value@",
                        &effective_java_slash,
                    )
                    .replace("@filter.shellscript.javaHome.value@", &effective_java_slash)
                    .replace("@artifactId@", &artifact_id);

                if lower.contains("jreclasspath") && lower.contains("%batch_home%") {
                    jar_reference_count += filtered.to_lowercase().matches("%batch_home%").count();
                }

                let expanded = expand_cmd_percent_vars(&filtered, &sim_vars, true);
                let exp_len = expanded.chars().count();
                if exp_len > peak_set_line_len {
                    peak_set_line_len = exp_len;
                }
                if exp_len > WINDOWS_CMD_LINE_LIMIT && set_over_line.is_none() {
                    set_over_line = Some((idx + 1, exp_len));
                }

                let exp_trimmed = expanded.trim_start();
                if exp_trimmed.len() >= 4 && exp_trimmed[..3].eq_ignore_ascii_case("set") {
                    let after_set = &exp_trimmed[3..];
                    if after_set.starts_with(' ') || after_set.starts_with('\t') {
                        let assign = after_set.trim_start();
                        if let Some(eq_idx) = assign.find('=') {
                            let var_key = assign[..eq_idx].trim().to_lowercase();
                            let var_val = assign[eq_idx + 1..].to_string();
                            if !var_key.is_empty() {
                                sim_vars.insert(var_key, var_val);
                            }
                        }
                    }
                }
            }
        }
    }

    let mut peak_bat_line_len: usize = 0;
    let mut longest_bat_info: Option<(String, usize)> = None;
    let batch_dir = base_proj.join("batch");
    if batch_dir.is_dir() {
        for entry in walkdir::WalkDir::new(&batch_dir)
            .max_depth(4)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            let fname_lower = fname.to_lowercase();
            if !(fname_lower.ends_with(".bat") || fname_lower.ends_with(".bat.filter")) {
                continue;
            }
            if fname_lower.starts_with("setbatchpath.bat") {
                continue;
            }
            if let Ok(bytes) = fs::read(entry.path()) {
                let (content, _) = detect_and_decode_text(&bytes);
                let mut local_vars = sim_vars.clone();
                for (idx, raw_line) in content.lines().enumerate() {
                    let trimmed = raw_line.trim();
                    let lower = trimmed.to_lowercase();
                    if trimmed.is_empty()
                        || lower == "rem"
                        || lower.starts_with("rem ")
                        || lower.starts_with("rem\t")
                        || trimmed.starts_with("::")
                    {
                        continue;
                    }
                    let filtered = raw_line
                        .replace(
                            "@filter.shellscript.baseDirectory.value@",
                            &batch_safe_target_path,
                        )
                        .replace(
                            "@filter.javahome.baseDirectory.value@",
                            &effective_java_slash,
                        )
                        .replace("@filter.shellscript.javaHome.value@", &effective_java_slash)
                        .replace("@artifactId@", &artifact_id);
                    let expanded = expand_cmd_percent_vars(&filtered, &local_vars, true);
                    let exp_len = expanded.chars().count();
                    if exp_len > peak_bat_line_len {
                        peak_bat_line_len = exp_len;
                        longest_bat_info = Some((fname.clone(), idx + 1));
                    }
                    let exp_trimmed = expanded.trim_start();
                    if exp_trimmed.len() >= 4 && exp_trimmed[..3].eq_ignore_ascii_case("set") {
                        let after_set = &exp_trimmed[3..];
                        if after_set.starts_with(' ') || after_set.starts_with('\t') {
                            let assign = after_set.trim_start();
                            if let Some(eq_idx) = assign.find('=') {
                                let var_key = assign[..eq_idx].trim().to_lowercase();
                                let var_val = assign[eq_idx + 1..].to_string();
                                if !var_key.is_empty() {
                                    local_vars.insert(var_key, var_val);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let estimated_cmd_line_len = peak_set_line_len.max(peak_bat_line_len);
    let mut cmd_max_safe_target_len: Option<usize> = None;
    if jar_reference_count > 0 {
        let var_term = jar_reference_count.saturating_mul(batch_safe_target_len);
        if estimated_cmd_line_len >= var_term {
            let fixed_overhead = estimated_cmd_line_len - var_term;
            if WINDOWS_CMD_LINE_LIMIT > fixed_overhead {
                cmd_max_safe_target_len =
                    Some((WINDOWS_CMD_LINE_LIMIT - fixed_overhead) / jar_reference_count);
            } else {
                cmd_max_safe_target_len = Some(0);
            }
        }
    }

    let longest_rel_suffix =
        estimate_longest_output_suffix(base_proj, ant_props.env_dir.as_deref(), &artifact_id);
    let estimated_longest_file_path_len = effective_target_len + 1 + longest_rel_suffix;
    let max_path_safe_target_len =
        (WINDOWS_MAX_PATH_LIMIT - 1).saturating_sub(1 + longest_rel_suffix);

    let max_safe_target_len = match cmd_max_safe_target_len {
        Some(cmd_cap) => Some(cmd_cap.min(max_path_safe_target_len)),
        None => Some(max_path_safe_target_len),
    };

    let mut offending_script: Option<String> = None;
    let mut offending_line_number: Option<usize> = None;

    if estimated_cmd_line_len > WINDOWS_CMD_LINE_LIMIT {
        if let Some((line_no, line_len)) = set_over_line {
            offending_script = set_batch_name.clone();
            offending_line_number = Some(line_no);
            errors.push(format!(
                "Target path exceeds Windows CMD 8,191-character command line limit: {} expands %BATCH_HOME% across {} JAR entries (Line {} reaches {} chars; peak BAT invocation reaches {} chars > {} limit). Max safe Target Dir length is ~{} chars (current batch-safe length: {} chars).",
                set_batch_name.as_deref().unwrap_or("SetBatchPath.bat"),
                jar_reference_count,
                line_no,
                line_len,
                estimated_cmd_line_len,
                WINDOWS_CMD_LINE_LIMIT,
                max_safe_target_len.unwrap_or(0),
                batch_safe_target_len
            ));
        } else {
            if let Some((bname, bline)) = longest_bat_info {
                offending_script = Some(bname.clone());
                offending_line_number = Some(bline);
                errors.push(format!(
                    "Target path exceeds Windows CMD 8,191-character limit in '{}' line {} ({} chars > {} limit; {} %BATCH_HOME% JAR entries). Max safe Target Dir length is ~{} chars.",
                    bname,
                    bline,
                    estimated_cmd_line_len,
                    WINDOWS_CMD_LINE_LIMIT,
                    jar_reference_count,
                    max_safe_target_len.unwrap_or(0)
                ));
            } else {
                errors.push(format!(
                    "Target path produces a {} character CMD line (limit: {}). Choose a shorter Target Dir.",
                    estimated_cmd_line_len, WINDOWS_CMD_LINE_LIMIT
                ));
            }
        }
    } else if estimated_cmd_line_len >= WINDOWS_CMD_LINE_WARN {
        warnings.push(format!(
            "Estimated BAT command line is {} / {} chars ({} %BATCH_HOME% JAR entries). Consider a shorter Target Dir to keep safe headroom.",
            estimated_cmd_line_len, WINDOWS_CMD_LINE_LIMIT, jar_reference_count
        ));
    }

    if estimated_longest_file_path_len >= WINDOWS_MAX_PATH_LIMIT {
        errors.push(format!(
            "Longest generated file path under Target Dir would reach {} chars, exceeding Windows MAX_PATH (260 chars). Choose a Target Dir of at most {} chars.",
            estimated_longest_file_path_len, max_path_safe_target_len
        ));
    } else if estimated_longest_file_path_len >= WINDOWS_MAX_PATH_WARN {
        warnings.push(format!(
            "Longest generated output path approaches Windows MAX_PATH ({} / 260 chars).",
            estimated_longest_file_path_len
        ));
    }

    let empty_path_keys = prop_file
        .as_deref()
        .map(find_empty_properties_path_keys)
        .unwrap_or_default();
    if !empty_path_keys.is_empty() {
        let prop_name = prop_file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "target .properties".to_string());
        errors.push(format!(
            "Empty path key(s) in '{}': {}. Please fill them or run Auto Config before building.",
            prop_name,
            empty_path_keys.join(", ")
        ));
    }

    let is_valid = errors.is_empty();
    let severity = if !is_valid {
        "error".to_string()
    } else if !warnings.is_empty() {
        "warning".to_string()
    } else {
        "ok".to_string()
    };

    let summary = if !errors.is_empty() {
        errors.join("\n")
    } else if !warnings.is_empty() {
        warnings.join("\n")
    } else if estimated_cmd_line_len > 0 {
        format!(
            "Target path is safe (est. CMD line: {} / {} chars; max output path: {} / 260 chars).",
            estimated_cmd_line_len, WINDOWS_CMD_LINE_LIMIT, estimated_longest_file_path_len
        )
    } else {
        format!(
            "Target path is safe (max output path: {} / 260 chars).",
            estimated_longest_file_path_len
        )
    };

    TargetPathValidation {
        is_valid,
        is_default_target,
        default_target_path,
        effective_target_path,
        batch_safe_target_path,
        effective_target_len,
        batch_safe_target_len,
        cmd_limit: WINDOWS_CMD_LINE_LIMIT,
        max_path_limit: WINDOWS_MAX_PATH_LIMIT,
        estimated_cmd_line_len,
        estimated_longest_file_path_len,
        max_safe_target_len,
        offending_script,
        offending_line_number,
        jar_reference_count,
        severity,
        errors,
        warnings,
        summary,
        empty_path_keys,
        properties_file: prop_file.map(|p| format_display_windows_path(&p)),
    }
}

/// Return true if a `.properties` key represents a filesystem path / root / folder configuration.
pub fn is_path_property_key(key: &str) -> bool {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_lowercase();
    if matches!(
        lower.as_str(),
        "tomcatroot"
            | "deploydirroot"
            | "filter.shellscript.basedirectory.value"
            | "pom.log4j.path.value"
            | "filter.resources.propertieslocation"
            | "filter.common.errmailbatchpath.value"
            | "filter.common.errmailwebpath.value"
    ) || is_java_home_property_key(trimmed)
    {
        return true;
    }

    if lower.contains("contextpath")
        || lower.ends_with("context.path")
        || lower.contains("servletpath")
        || lower.contains("requestpath")
        || lower.contains("url")
        || lower.contains("uri")
    {
        return false;
    }

    let without_val = lower.strip_suffix(".value").unwrap_or(&lower);
    let base = without_val.trim_end_matches(|c: char| c.is_ascii_digit());
    let last_seg = base.rsplit(['.', '_']).next().unwrap_or(base);
    [
        "root",
        "dir",
        "dirroot",
        "directory",
        "folder",
        "home",
        "location",
        "path",
    ]
    .iter()
    .any(|suf| last_seg.ends_with(suf) || base.ends_with(suf))
}

/// Return whether a `.properties` key exists on any active (non-comment) line (case-insensitive).
pub fn property_key_exists(properties_file: &Path, target_key: &str) -> bool {
    let Ok(bytes) = fs::read(properties_file) else {
        return false;
    };
    let (text, _) = detect_and_decode_text(&bytes);
    text.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            return false;
        }
        trimmed
            .find('=')
            .map(|idx| trimmed[..idx].trim().eq_ignore_ascii_case(target_key))
            .unwrap_or(false)
    })
}

/// Inspect a `.properties` file and return all path-type keys whose assigned value is empty.
pub fn find_empty_properties_path_keys(properties_file: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(properties_file) else {
        return Vec::new();
    };
    let (text, _) = detect_and_decode_text(&bytes);
    let mut empty_keys = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        if let Some(idx) = trimmed.find('=') {
            let key = trimmed[..idx].trim();
            let val = trimmed[idx + 1..].trim();
            if is_path_property_key(key) && val.is_empty() {
                let lower = key.to_lowercase();
                if seen.insert(lower) {
                    empty_keys.push(key.to_string());
                }
            }
        }
    }
    empty_keys
}

fn format_forward_slash_dir(path: &Path) -> String {
    format_display_windows_path(path)
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string()
}

fn scan_dir_for_tomcat_candidates(parent_dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(parent_dir) else {
        return;
    };
    let mut matches: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            if !p.is_dir() {
                return false;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            (name.starts_with("apache-tomcat") || name.starts_with("tomcat"))
                && (p.join("bin").is_dir() || p.join("lib").is_dir() || p.join("conf").is_dir())
        })
        .collect();
    matches.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    out.extend(matches);
}

/// Auto-detect Tomcat installation directory from saved settings, ancestor folders, env vars, or standard drives.
pub fn detect_tomcat_root_for_project(project_path: &str) -> Option<String> {
    if let Some(saved) = crate::modules::settings::get_saved_tomcat_root() {
        let p = PathBuf::from(saved.replace('/', "\\"));
        if p.is_dir() {
            return Some(format_forward_slash_dir(&p));
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    let clean_proj = project_path.trim().trim_matches('"').replace('/', "\\");
    let mut cur_opt = Path::new(&clean_proj).parent();
    for _ in 0..3 {
        if let Some(anc) = cur_opt {
            scan_dir_for_tomcat_candidates(anc, &mut candidates);
            cur_opt = anc.parent();
        } else {
            break;
        }
    }

    for env_key in ["CATALINA_HOME", "TOMCAT_HOME", "TOMCAT_ROOT"] {
        if let Ok(val) = std::env::var(env_key) {
            let p = PathBuf::from(val.trim().trim_matches('"'));
            if p.is_dir() {
                candidates.push(p);
            }
        }
    }

    for base in [
        "C:\\",
        "D:\\",
        "C:\\Program Files\\Apache Software Foundation",
        "C:\\Program Files (x86)\\Apache Software Foundation",
    ] {
        scan_dir_for_tomcat_candidates(Path::new(base), &mut candidates);
    }

    candidates
        .into_iter()
        .find(|p| p.is_dir())
        .map(|p| format_forward_slash_dir(&p))
}

/// Auto-detect deploy root directory from saved settings, parent workspace folder, or standard eclipse workspace.
pub fn detect_deploy_dir_root_for_project(project_path: &str) -> Option<String> {
    if let Some(saved) = crate::modules::settings::get_saved_deploy_dir_root() {
        let p = PathBuf::from(saved.replace('/', "\\"));
        if p.is_dir() {
            return Some(format_forward_slash_dir(&p));
        }
    }

    let clean_proj = project_path.trim().trim_matches('"').replace('/', "\\");
    if let Some(parent) = Path::new(&clean_proj).parent() {
        if parent.is_dir() {
            return Some(format_forward_slash_dir(parent));
        }
    }

    let eclipse_ws = Path::new("C:\\eclipse\\workspace");
    if eclipse_ws.is_dir() {
        return Some(format_forward_slash_dir(eclipse_ws));
    }

    None
}

fn resolve_root_property_value(
    override_val: Option<&str>,
    current_val: &str,
    detector: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if let Some(ovr) = override_val
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
    {
        let clean = ovr.replace('\\', "/").trim_end_matches('/').to_string();
        return Some(escape_properties_value(&clean));
    }

    let cur_decoded = unescape_properties_value(current_val);
    let cur_trim = cur_decoded.trim();
    if !cur_trim.is_empty() && Path::new(&cur_trim.replace('/', "\\")).is_dir() {
        let clean = cur_trim.replace('\\', "/").trim_end_matches('/').to_string();
        return Some(escape_properties_value(&clean));
    }

    detector().map(|d| escape_properties_value(&d))
}

/// Check and fix project paths, optional custom target build path, and (optionally) Java Home keys
/// in the target's `.properties` file. Preserves default behavior when `custom_target_path` is `None`.
fn update_properties_file_paths(
    prop_file: &Path,
    project_path: &str,
    active_java_home: Option<&str>,
    custom_target_path: Option<&str>,
    update_java: bool,
) -> bool {
    update_properties_file_paths_with_roots(
        prop_file,
        project_path,
        active_java_home,
        custom_target_path,
        update_java,
        None,
        None,
    )
}

fn update_properties_file_paths_with_roots(
    prop_file: &Path,
    project_path: &str,
    active_java_home: Option<&str>,
    custom_target_path: Option<&str>,
    update_java: bool,
    tomcat_root_override: Option<&str>,
    deploy_dir_root_override: Option<&str>,
) -> bool {
    let bytes = match fs::read(prop_file) {
        Ok(b) => b,
        Err(_) => return false,
    };
    let (content, orig_encoding) = detect_and_decode_text(&bytes);

    let safe_proj_raw = to_batch_safe_path(project_path)
        .trim()
        .trim_matches('"')
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    let proj_slash = escape_properties_value(&safe_proj_raw);

    let effective_target_slash = match custom_target_path
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
    {
        Some(custom_raw) => {
            let safe_t = to_batch_safe_path(custom_raw)
                .trim()
                .trim_matches('"')
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_string();
            escape_properties_value(&safe_t)
        }
        None => format!("{}/target", proj_slash),
    };

    let java_slash = if update_java {
        active_java_home
            .and_then(|jh| validate_java_home_dir(jh).ok())
            .map(|valid_jh| {
                let safe_jh = to_batch_safe_path(&valid_jh.to_string_lossy())
                    .trim()
                    .trim_matches('"')
                    .replace('\\', "/")
                    .trim_end_matches('/')
                    .to_string();
                escape_properties_value(&safe_jh)
            })
    } else {
        None
    };

    // Detect old target root and old project root prefix from baseDirectory or pom.log4j.path.value
    let mut old_proj_prefix: Option<String> = None;
    let mut old_target_root: Option<String> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        if let Some(idx) = trimmed.find('=') {
            let key = trimmed[..idx].trim();
            let val_raw_un = unescape_properties_value(trimmed[idx + 1..].trim());
            let val = val_raw_un.replace('\\', "/");
            if key == "filter.shellscript.baseDirectory.value" {
                let clean_val = val.trim_end_matches('/');
                if !clean_val.is_empty() {
                    old_target_root = Some(clean_val.to_string());
                }
                if clean_val.to_lowercase().ends_with("/target") {
                    let prefix_len = clean_val.len() - "/target".len();
                    old_proj_prefix = Some(clean_val[..prefix_len].to_string());
                }
                break;
            } else if key == "pom.log4j.path.value" {
                let clean_val = val.trim_end_matches('/');
                if old_target_root.is_none() && clean_val.to_lowercase().ends_with("/log") {
                    let root_len = clean_val.len() - "/log".len();
                    old_target_root = Some(clean_val[..root_len].to_string());
                }
                let val_lower = val.to_lowercase();
                if old_proj_prefix.is_none() {
                    if let Some(t_idx) = val_lower.find("/target/") {
                        if val.is_char_boundary(t_idx) {
                            old_proj_prefix = Some(val[..t_idx].to_string());
                        }
                    }
                }
            }
        }
    }

    let mut changed = false;
    let mut updated_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            updated_lines.push(line.to_string());
            continue;
        }

        if let Some(idx) = line.find('=') {
            let key_raw = &line[..idx];
            let key = key_raw.trim();
            let val_raw = &line[idx + 1..];
            let val = val_raw.trim();

            let mut new_val: Option<String> = None;

            if update_java && is_java_home_property_key(key) {
                if let Some(ref js) = java_slash {
                    if val != js {
                        new_val = Some(js.clone());
                    }
                }
            } else if key.eq_ignore_ascii_case("tomcatRoot") {
                if update_java {
                    if let Some(resolved) = resolve_root_property_value(tomcat_root_override, val, || {
                        detect_tomcat_root_for_project(project_path)
                    }) {
                        if val != resolved {
                            new_val = Some(resolved);
                        }
                    }
                }
            } else if key.eq_ignore_ascii_case("deployDirRoot") {
                if update_java {
                    if let Some(resolved) =
                        resolve_root_property_value(deploy_dir_root_override, val, || {
                            detect_deploy_dir_root_for_project(project_path)
                        })
                    {
                        if val != resolved {
                            new_val = Some(resolved);
                        }
                    }
                }
            } else if key == "filter.shellscript.baseDirectory.value" {
                if val != effective_target_slash {
                    new_val = Some(effective_target_slash.clone());
                }
            } else if key == "pom.log4j.path.value" {
                let desired = format!("{}/log/", effective_target_slash);
                if val != desired {
                    new_val = Some(desired);
                }
            } else if key == "filter.resources.propertiesLocation" {
                let desired = format!("{}/batch/properties", effective_target_slash);
                if val != desired {
                    new_val = Some(desired);
                }
            } else if key == "filter.common.errmailBatchPath.value"
                || key == "filter.common.errmailWebPath.value"
            {
                let desired = format!("{}/batch/properties/mdware_xml", effective_target_slash);
                if val != desired {
                    new_val = Some(desired);
                }
            } else if !is_java_home_property_key(key) {
                let val_decoded = unescape_properties_value(val);
                let val_norm = val_decoded.replace('\\', "/");
                let val_lower = val_norm.to_lowercase();

                if let Some(ref old_t) = old_target_root {
                    let old_t_lower = old_t.to_lowercase();
                    if !old_t.is_empty()
                        && val_lower.starts_with(&old_t_lower)
                        && val_norm.is_char_boundary(old_t.len())
                    {
                        let rest = &val_norm[old_t.len()..];
                        if rest.is_empty() || rest.starts_with('/') {
                            let desired = format!(
                                "{}{}",
                                effective_target_slash,
                                escape_properties_value(rest)
                            );
                            if val != desired {
                                new_val = Some(desired);
                            }
                        }
                    }
                }

                if new_val.is_none() {
                    if let Some(t_idx) = val_lower.find("/target/") {
                        if val_norm.is_char_boundary(t_idx) {
                            let after_target = &val_norm[t_idx + "/target".len()..];
                            let suffix = escape_properties_value(after_target);
                            let desired = format!("{}{}", effective_target_slash, suffix);
                            if val != desired {
                                new_val = Some(desired);
                            }
                        }
                    } else if let Some(ref old_p) = old_proj_prefix {
                        if !old_p.is_empty() {
                            let old_lower = old_p.to_lowercase();
                            if val_lower.starts_with(&old_lower)
                                && val_norm.is_char_boundary(old_p.len())
                            {
                                let rest = &val_norm[old_p.len()..];
                                if rest.is_empty() || rest.starts_with('/') {
                                    let suffix = escape_properties_value(rest);
                                    let desired = format!("{}{}", proj_slash, suffix);
                                    if val != desired {
                                        new_val = Some(desired);
                                    }
                                }
                            } else if update_java && !val.is_ascii() {
                                let escaped = escape_properties_value(val);
                                if val != escaped {
                                    new_val = Some(escaped);
                                }
                            }
                        }
                    } else if update_java && !val.is_ascii() {
                        let escaped = escape_properties_value(val);
                        if val != escaped {
                            new_val = Some(escaped);
                        }
                    }
                }
            }

            if let Some(nv) = new_val {
                changed = true;
                updated_lines.push(format!("{}={}", key_raw, nv));
            } else {
                updated_lines.push(line.to_string());
            }
        } else {
            updated_lines.push(line.to_string());
        }
    }

    if changed {
        let line_ending = if content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut final_text = updated_lines.join(line_ending);
        if content.ends_with('\n') {
            final_text.push_str(line_ending);
        }
        let encoded = encode_text(&final_text, orig_encoding)
            .or_else(|_| encode_text(&final_text, TextEncoding::Utf8))
            .unwrap_or_else(|_| final_text.as_bytes().to_vec());
        let _ = fs::write(prop_file, encoded);
    }

    changed
}

/// Check and fix project paths & all Java Home keys in the target's .properties file.
/// Uses Windows 8.3 short paths for space/non-ASCII segments and `\uXXXX` escaping so Java's
/// `Properties.load(InputStream)` & Ant `<filterset>` never corrupt Japanese characters into `????`.
pub fn fix_properties_file_paths(
    prop_file: &Path,
    project_path: &str,
    active_java_home: Option<&str>,
) -> bool {
    update_properties_file_paths(prop_file, project_path, active_java_home, None, true)
}

/// Dynamically synchronize target-dependent path keys in a target `.properties` file
/// without modifying Java Home or unrelated properties.
pub fn sync_properties_target_path(
    prop_file: &Path,
    project_path: &str,
    custom_target_path: Option<&str>,
) -> bool {
    update_properties_file_paths(prop_file, project_path, None, custom_target_path, false)
}

/// Configure and persist custom target build path for a project, validate it, and sync `.properties`
/// when a non-default path is valid or when restoring default after a previous custom override.
pub fn configure_project_target_path(
    project_path: &str,
    target: Option<&str>,
    custom_target_path: Option<&str>,
    java_home: Option<&str>,
) -> Result<SetTargetPathResult, String> {
    let prev_custom = crate::modules::settings::get_project_target_path(project_path);
    let (effective_pb, default_pb, is_default) =
        resolve_effective_target_dir(project_path, target, custom_target_path);
    let default_target_path = format_display_windows_path(&default_pb);
    let effective_target_path = format_display_windows_path(&effective_pb);

    let persisted = crate::modules::settings::set_project_target_path(
        project_path,
        if is_default {
            None
        } else {
            Some(&effective_target_path)
        },
    )?;

    let validation = validate_target_build_path(
        project_path,
        target.unwrap_or(""),
        persisted.as_deref(),
        java_home,
    );

    let prop_path = find_build_dir(project_path).and_then(|bd| {
        target
            .filter(|t| !t.trim().is_empty())
            .and_then(|t| find_properties_for_target(&bd, t))
    });

    let mut properties_updated = false;
    if validation.is_valid && (!is_default || prev_custom.is_some()) {
        if let Some(ref pp) = prop_path {
            properties_updated =
                sync_properties_target_path(pp, project_path, persisted.as_deref());
        }
    }

    Ok(SetTargetPathResult {
        custom_target_path: persisted,
        effective_target_path,
        default_target_path,
        is_default_target: is_default,
        properties_updated,
        properties_file: prop_path.map(|p| p.to_string_lossy().to_string()),
        validation,
    })
}

/// Apply explicit Auto Config to build.xml javac path and target .properties paths
pub fn run_auto_config(
    project_path: &str,
    target: &str,
    java_home: Option<&str>,
) -> Result<AutoConfigResult, String> {
    run_auto_config_with_target(project_path, target, java_home, None)
}

/// Apply explicit Auto Config while preserving any configured custom target build path.
pub fn run_auto_config_with_target(
    project_path: &str,
    target: &str,
    java_home: Option<&str>,
    custom_target_path: Option<&str>,
) -> Result<AutoConfigResult, String> {
    run_auto_config_with_target_and_roots(
        project_path,
        target,
        java_home,
        custom_target_path,
        None,
        None,
    )
}

/// Apply explicit Auto Config supporting optional custom target path plus `tomcatRoot` and `deployDirRoot`.
pub fn run_auto_config_with_target_and_roots(
    project_path: &str,
    target: &str,
    java_home: Option<&str>,
    custom_target_path: Option<&str>,
    tomcat_root: Option<&str>,
    deploy_dir_root: Option<&str>,
) -> Result<AutoConfigResult, String> {
    let build_dir = find_build_dir(project_path).ok_or_else(|| {
        format!(
            "Cannot find build.xml in '{}' or its 'build' subfolder",
            project_path
        )
    })?;

    let (effective_pb, _, is_default_target) =
        resolve_effective_target_dir(project_path, Some(target), custom_target_path);
    let effective_target_str = format_display_windows_path(&effective_pb);

    let safe_proj = to_batch_safe_path(project_path)
        .trim()
        .trim_matches('"')
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    let custom_arg = if is_default_target {
        None
    } else {
        Some(effective_target_str.as_str())
    };
    let effective_target_slash = if is_default_target {
        format!("{}/target", safe_proj)
    } else {
        to_batch_safe_path(&effective_target_str)
            .trim()
            .trim_matches('"')
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string()
    };

    let active_java_home = resolve_active_java_home(java_home);
    let mut changes = Vec::new();
    let mut build_xml_updated = false;
    let mut build_xml_javac_path = None;

    if let Some(ref jh) = active_java_home {
        if let Some(fixed_javac) = fix_build_xml_java_path(&build_dir, jh) {
            build_xml_updated = true;
            build_xml_javac_path = Some(fixed_javac.clone());
            changes.push(format!("build.xml javac -> {}", fixed_javac));
        }
    }

    let prop_path = find_properties_for_target(&build_dir, target);
    let mut properties_updated = false;
    let prop_str = prop_path.as_ref().map(|p| p.to_string_lossy().to_string());

    if let Some(ref pp) = prop_path {
        let _ = crate::modules::settings::set_saved_tomcat_and_deploy_roots(
            tomcat_root,
            deploy_dir_root,
        );
        if update_properties_file_paths_with_roots(
            pp,
            project_path,
            active_java_home.as_deref(),
            custom_arg,
            true,
            tomcat_root,
            deploy_dir_root,
        ) {
            properties_updated = true;
            let prop_name = pp
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "properties".to_string());
            if let Some(ref jh) = active_java_home {
                let safe_jh = to_batch_safe_path(jh).replace('\\', "/");
                changes.push(format!(
                    "{} target -> {}, JavaHome -> {}",
                    prop_name, effective_target_slash, safe_jh
                ));
            } else {
                changes.push(format!(
                    "{} target -> {}",
                    prop_name, effective_target_slash
                ));
            }
            if property_key_exists(pp, "tomcatRoot") {
                if let Some(tv) = extract_property_value_case_insensitive(pp, "tomcatRoot") {
                    if !tv.trim().is_empty() {
                        let _ = crate::modules::settings::set_saved_tomcat_and_deploy_roots(
                            Some(&tv),
                            None,
                        );
                        changes.push(format!("{} tomcatRoot -> {}", prop_name, tv));
                    }
                }
            }
            if property_key_exists(pp, "deployDirRoot") {
                if let Some(dv) = extract_property_value_case_insensitive(pp, "deployDirRoot") {
                    if !dv.trim().is_empty() {
                        let _ = crate::modules::settings::set_saved_tomcat_and_deploy_roots(
                            None,
                            Some(&dv),
                        );
                        changes.push(format!("{} deployDirRoot -> {}", prop_name, dv));
                    }
                }
            }
        }
    }

    let message = if changes.is_empty() {
        "All configuration files are already up to date.".to_string()
    } else {
        format!("Applied configuration updates:\n- {}", changes.join("\n- "))
    };

    Ok(AutoConfigResult {
        success: true,
        build_xml_updated,
        build_xml_javac_path,
        resolved_java_home: active_java_home,
        properties_file: prop_str,
        properties_updated,
        batch_safe_project_path: safe_proj,
        changes,
        message,
    })
}

/// Read a key from a .properties file (handles Shift-JIS, UTF-8, and Java `\uXXXX` escapes).
pub fn extract_property_value(properties_file: &Path, target_key: &str) -> Option<String> {
    let bytes = fs::read(properties_file).ok()?;
    let (text, _) = detect_and_decode_text(&bytes);

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        if let Some(idx) = trimmed.find('=') {
            let key = trimmed[..idx].trim();
            let val = trimmed[idx + 1..].trim();
            if key == target_key {
                return Some(unescape_properties_value(val));
            }
        }
    }
    None
}

fn extract_property_value_case_insensitive(properties_file: &Path, target_key: &str) -> Option<String> {
    let bytes = fs::read(properties_file).ok()?;
    let (text, _) = detect_and_decode_text(&bytes);

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        if let Some(idx) = trimmed.find('=') {
            let key = trimmed[..idx].trim();
            let val = trimmed[idx + 1..].trim();
            if key.eq_ignore_ascii_case(target_key) {
                return Some(unescape_properties_value(val));
            }
        }
    }
    None
}

/// Read properties file and find key `filter.shellscript.baseDirectory.value=`
pub fn extract_base_directory(properties_file: &Path) -> Option<String> {
    extract_property_value(properties_file, "filter.shellscript.baseDirectory.value")
}

fn is_excluded_source_log_dir(dir: &Path, base_proj: &Path) -> bool {
    paths_equal_ci(dir, &base_proj.join("log"))
        || paths_equal_ci(dir, &base_proj.join("batch").join("log"))
}

/// Collect strict target log directories (never falls back to source <project>/log or <project>/batch/log)
pub fn resolve_target_log_dirs(
    project_path: &str,
    properties_file: Option<&Path>,
    base_dir_str: Option<&str>,
) -> Vec<PathBuf> {
    resolve_target_log_dirs_with_target(project_path, properties_file, base_dir_str, None)
}

/// Target-aware log directory resolution supporting custom Target Build Paths.
pub fn resolve_target_log_dirs_with_target(
    project_path: &str,
    properties_file: Option<&Path>,
    base_dir_str: Option<&str>,
    custom_target_path: Option<&str>,
) -> Vec<PathBuf> {
    let clean_proj = project_path.trim().trim_matches('"').replace('/', "\\");
    let base_proj = Path::new(&clean_proj);
    let source_batch_dir = base_proj.join("batch");
    let (effective_target, _, is_default_target) =
        resolve_effective_target_dir(&clean_proj, None, custom_target_path);

    let mut raw_dirs: Vec<PathBuf> = Vec::new();
    raw_dirs.push(effective_target.join("log"));

    if let Some(prop_path) = properties_file {
        if let Some(log4j_dir) = extract_property_value(prop_path, "pom.log4j.path.value") {
            let clean_slash = log4j_dir.trim().replace('\\', "/");
            if !clean_slash.is_empty() {
                let candidate = PathBuf::from(clean_slash.replace('/', "\\"));
                let allowed = is_path_within_dir(&candidate, &effective_target)
                    || (is_default_target && is_path_within_dir(&candidate, base_proj));
                if allowed {
                    raw_dirs.push(candidate);
                }

                if clean_slash.contains("/Desktop/") {
                    if let Ok(user_profile) = std::env::var("USERPROFILE") {
                        let std_desk = format!(
                            "{}/Desktop",
                            user_profile.replace('\\', "/").trim_end_matches('/')
                        );
                        for od_desk in find_onedrive_desktops() {
                            let od_str = od_desk.to_string_lossy().replace('\\', "/");
                            let replaced =
                                clean_slash.replace(&std_desk, od_str.trim_end_matches('/'));
                            let od_candidate = PathBuf::from(replaced.replace('/', "\\"));
                            let od_allowed = is_path_within_dir(&od_candidate, &effective_target)
                                || (is_default_target
                                    && is_path_within_dir(&od_candidate, base_proj));
                            if od_allowed {
                                raw_dirs.push(od_candidate);
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(base_str) = base_dir_str {
        let clean_win = base_str.trim().replace('/', "\\");
        let clean_trimmed = clean_win.trim_end_matches('\\');
        if !clean_trimmed.is_empty() {
            let direct = PathBuf::from(clean_trimmed);
            let within = is_path_within_dir(&direct, &effective_target)
                || (is_default_target && is_path_within_dir(&direct, base_proj));
            if within
                && !paths_equal_ci(&direct, base_proj)
                && !paths_equal_ci(&direct, &source_batch_dir)
            {
                raw_dirs.push(direct.join("log"));
            }
        }
    }

    if is_default_target {
        raw_dirs.push(base_proj.join("target").join("log"));
    }

    let mut unique_dirs: Vec<PathBuf> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in raw_dirs {
        if is_excluded_source_log_dir(&dir, base_proj) {
            continue;
        }
        let expanded = resolve_long_path_best_effort(&dir);
        let key = normalize_path_key(&expanded);
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        unique_dirs.push(expanded);
    }

    unique_dirs
}

/// Resolve a specific log file strictly inside target log directories
pub fn resolve_log_file(
    project_path: &str,
    properties_file: Option<&Path>,
    base_dir_str: Option<&str>,
    file_name: &str,
) -> (Option<String>, Option<String>) {
    resolve_log_file_with_target(project_path, properties_file, base_dir_str, file_name, None)
}

/// Target-aware log file resolver supporting custom Target Build Paths.
pub fn resolve_log_file_with_target(
    project_path: &str,
    properties_file: Option<&Path>,
    base_dir_str: Option<&str>,
    file_name: &str,
    custom_target_path: Option<&str>,
) -> (Option<String>, Option<String>) {
    let candidate_dirs = resolve_target_log_dirs_with_target(
        project_path,
        properties_file,
        base_dir_str,
        custom_target_path,
    );

    let mut found_log_file: Option<String> = None;
    let mut found_log_dir: Option<String> = None;

    for dir in &candidate_dirs {
        let log_file = dir.join(file_name);
        if log_file.is_file() {
            found_log_file = Some(log_file.to_string_lossy().replace('/', "\\"));
            found_log_dir = Some(dir.to_string_lossy().replace('/', "\\"));
            break;
        }
        if found_log_dir.is_none() && dir.is_dir() {
            found_log_dir = Some(dir.to_string_lossy().replace('/', "\\"));
        }
    }

    (found_log_file, found_log_dir)
}

/// Resolve batchApp.log path and target log directory
pub fn resolve_batch_app_log(
    project_path: &str,
    properties_file: Option<&Path>,
    base_dir_str: Option<&str>,
) -> (Option<String>, Option<String>) {
    resolve_log_file(project_path, properties_file, base_dir_str, "batchApp.log")
}

fn parse_log4j_appender_filename(raw_val: &str) -> Option<String> {
    let trimmed = raw_val.trim();
    if trimmed.is_empty() {
        return None;
    }
    let tail = trimmed
        .rsplit(['@', '/', '\\', '}'])
        .find(|seg| !seg.trim().is_empty())
        .map(|s| s.trim())?;
    if tail.contains('.') && !tail.contains('*') {
        Some(tail.to_string())
    } else {
        None
    }
}

fn parse_log4j_config_entries(file_path: &Path) -> Vec<(String, String)> {
    let bytes = match fs::read(file_path) {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    let (content, _) = detect_and_decode_text(&bytes);
    let mut entries = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let Some(eq_idx) = trimmed.find('=') else {
            continue;
        };
        let key = trimmed[..eq_idx].trim();
        let val = trimmed[eq_idx + 1..].trim();
        let key_lower = key.to_lowercase();

        if let Some(rest) = key_lower.strip_prefix("log4j.appender.") {
            if let Some(dot_rel) = rest.find('.') {
                let suffix = &rest[dot_rel + 1..];
                if suffix == "file" {
                    let appender_orig =
                        &key["log4j.appender.".len().."log4j.appender.".len() + dot_rel];
                    if let Some(fname) = parse_log4j_appender_filename(val) {
                        entries.push((appender_orig.to_string(), fname));
                    }
                }
            }
        }
    }

    entries
}

/// Discover configured batch log and application log filenames from project log4j configs (no hardcoding).
pub fn discover_configured_log_files(
    project_path: &str,
    base_dir_str: Option<&str>,
) -> (Option<String>, Option<String>) {
    discover_configured_log_files_with_target(project_path, base_dir_str, None)
}

/// Target-aware log filename discovery from project log4j configurations.
pub fn discover_configured_log_files_with_target(
    project_path: &str,
    base_dir_str: Option<&str>,
    custom_target_path: Option<&str>,
) -> (Option<String>, Option<String>) {
    let clean_proj = project_path.trim().trim_matches('"').replace('/', "\\");
    if clean_proj.is_empty() {
        return (None, None);
    }
    let base_proj = Path::new(&clean_proj);
    let source_batch_dir = base_proj.join("batch");
    let (effective_target, _, is_default_target) =
        resolve_effective_target_dir(&clean_proj, None, custom_target_path);

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(base_str) = base_dir_str {
        let clean_base = base_str.trim().replace('/', "\\");
        let clean_trimmed = clean_base.trim_end_matches('\\');
        if !clean_trimmed.is_empty() {
            let bdir = PathBuf::from(clean_trimmed);
            let within = is_path_within_dir(&bdir, &effective_target)
                || (is_default_target && is_path_within_dir(&bdir, base_proj));
            if within
                && !paths_equal_ci(&bdir, base_proj)
                && !paths_equal_ci(&bdir, &source_batch_dir)
            {
                candidates.push(
                    bdir.join("batch")
                        .join("properties")
                        .join("stcliblog4j.properties"),
                );
                candidates.push(bdir.join("properties").join("stcliblog4j.properties"));
                candidates.push(bdir.join("stcliblog4j.properties"));
            }
        }
    }

    candidates.push(
        effective_target
            .join("batch")
            .join("properties")
            .join("stcliblog4j.properties"),
    );
    candidates.push(
        base_proj
            .join("batch")
            .join("properties")
            .join("stcliblog4j.properties.filter"),
    );
    candidates.push(
        base_proj
            .join("batch")
            .join("properties")
            .join("stcliblog4j.properties"),
    );

    for root_dir in [effective_target, base_proj.join("batch")] {
        if root_dir.is_dir() {
            for entry in walkdir::WalkDir::new(&root_dir)
                .max_depth(4)
                .into_iter()
                .flatten()
            {
                if entry.file_type().is_file() {
                    let fname_lower = entry.file_name().to_string_lossy().to_lowercase();
                    if fname_lower.contains("log4j")
                        && (fname_lower.ends_with(".properties")
                            || fname_lower.ends_with(".properties.filter"))
                    {
                        candidates.push(entry.path().to_path_buf());
                    }
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    for path in candidates {
        let key = normalize_path_key(&path);
        if !seen.insert(key) || !path.is_file() {
            continue;
        }
        let entries = parse_log4j_config_entries(&path);
        if entries.is_empty() {
            continue;
        }

        let (batch_log, app_log) = select_primary_batch_and_app_logs(&entries);
        return (batch_log, app_log);
    }

    (None, None)
}

fn select_primary_batch_and_app_logs(entries: &[(String, String)]) -> (Option<String>, Option<String>) {
    let batch_log = entries
        .iter()
        .find(|(app, _)| {
            let al = app.to_lowercase();
            al.contains("batch") && !al.contains("user")
        })
        .or_else(|| {
            entries.iter().find(|(_, fname)| {
                let fl = fname.to_lowercase();
                fl.contains("batch") && !fl.contains("user")
            })
        })
        .or_else(|| {
            entries.iter().find(|(app, fname)| {
                !app.to_lowercase().contains("app") && !fname.to_lowercase().contains("app")
            })
        })
        .map(|(_, fname)| fname.clone())
        .or_else(|| entries.first().map(|(_, fname)| fname.clone()));

    let app_log = entries
        .iter()
        .find(|(app, fname)| {
            let al = app.to_lowercase();
            al.contains("app") && !al.contains("batch") && Some(fname) != batch_log.as_ref()
        })
        .or_else(|| {
            entries.iter().find(|(_, fname)| {
                let fl = fname.to_lowercase();
                fl.contains("app") && !fl.contains("batch") && Some(fname) != batch_log.as_ref()
            })
        })
        .or_else(|| {
            entries
                .iter()
                .find(|(_, fname)| Some(fname) != batch_log.as_ref())
        })
        .map(|(_, fname)| fname.clone());

    (batch_log, app_log)
}

/// Extract executable path from a Windows shell `open\command` string.
pub fn extract_exe_from_shell_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(after_quote) = trimmed.strip_prefix('"') {
        if let Some(end_quote) = after_quote.find('"') {
            let candidate = after_quote[..end_quote].trim();
            if !candidate.is_empty() {
                return Some(candidate.to_string());
            }
        }
    }

    let lower = trimmed.to_lowercase();
    if let Some(exe_idx) = lower.find(".exe") {
        let candidate = trimmed[..exe_idx + 4].trim();
        if !candidate.is_empty() {
            return Some(candidate.to_string());
        }
    }

    trimmed
        .split_whitespace()
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

#[cfg(target_os = "windows")]
fn read_windows_registry_default_str(root_hkey: isize, subkey: &str) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hKey: isize,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            hKey: isize,
            lpValueName: *const u16,
            lpReserved: *mut u32,
            lpType: *mut u32,
            lpData: *mut u8,
            lpcbData: *mut u32,
        ) -> i32;
        fn RegCloseKey(hKey: isize) -> i32;
    }

    const KEY_READ: u32 = 0x20019;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    let subkey_w: Vec<u16> = OsStr::new(subkey)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey: isize = 0;
    let status = unsafe { RegOpenKeyExW(root_hkey, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != 0 || hkey == 0 {
        return None;
    }

    let mut val_type: u32 = 0;
    let mut data_len: u32 = 0;
    let q1 = unsafe {
        RegQueryValueExW(
            hkey,
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut val_type,
            std::ptr::null_mut(),
            &mut data_len,
        )
    };
    if q1 != 0 || data_len < 2 || (val_type != REG_SZ && val_type != REG_EXPAND_SZ) {
        unsafe { RegCloseKey(hkey) };
        return None;
    }

    let mut buf = vec![0u16; (data_len as usize).div_ceil(2)];
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut val_type,
            buf.as_mut_ptr() as *mut u8,
            &mut data_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if q2 != 0 {
        return None;
    }

    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if raw.is_empty() {
        None
    } else {
        Some(raw)
    }
}

#[cfg(target_os = "windows")]
fn collect_registered_exe_candidates(exe_name: &str, out: &mut Vec<PathBuf>) {
    const HKEY_CLASSES_ROOT: isize = -2147483648;
    const HKEY_CURRENT_USER: isize = -2147483647;
    const HKEY_LOCAL_MACHINE: isize = -2147483646;

    let app_paths_subkey = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{}",
        exe_name
    );
    let wow_subkey = format!(
        "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{}",
        exe_name
    );
    for (root, key) in [
        (HKEY_CURRENT_USER, app_paths_subkey.as_str()),
        (HKEY_LOCAL_MACHINE, app_paths_subkey.as_str()),
        (HKEY_LOCAL_MACHINE, wow_subkey.as_str()),
    ] {
        if let Some(val) = read_windows_registry_default_str(root, key) {
            if let Some(exe) = extract_exe_from_shell_command(&val) {
                out.push(PathBuf::from(exe));
            }
        }
    }

    let app_cmd_subkey = format!("Applications\\{}\\shell\\open\\command", exe_name);
    if let Some(val) = read_windows_registry_default_str(HKEY_CLASSES_ROOT, &app_cmd_subkey) {
        if let Some(exe) = extract_exe_from_shell_command(&val) {
            out.push(PathBuf::from(exe));
        }
    }
}

/// Select the highest-priority existing text editor executable across Sakura -> Notepad++ -> Notepad.
pub fn resolve_preferred_text_editor_from_candidates(
    sakura_candidates: &[PathBuf],
    npp_candidates: &[PathBuf],
    notepad_candidates: &[PathBuf],
) -> String {
    for group in [sakura_candidates, npp_candidates, notepad_candidates] {
        for cand in group {
            if cand.is_file() {
                return cand.to_string_lossy().to_string();
            }
        }
    }
    "notepad.exe".to_string()
}

/// Resolve preferred text editor executable on Windows: Sakura -> Notepad++ -> OS Notepad.
pub fn resolve_preferred_text_editor() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut sakura_candidates: Vec<PathBuf> = Vec::new();
        let mut npp_candidates: Vec<PathBuf> = Vec::new();
        let mut notepad_candidates: Vec<PathBuf> = Vec::new();

        collect_registered_exe_candidates("sakura.exe", &mut sakura_candidates);
        collect_registered_exe_candidates("notepad++.exe", &mut npp_candidates);

        if let Some(path_os) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_os) {
                sakura_candidates.push(dir.join("sakura.exe"));
                npp_candidates.push(dir.join("notepad++.exe"));
            }
        }

        let pf = std::env::var("ProgramFiles").ok();
        let pf86 = std::env::var("ProgramFiles(x86)").ok();
        let local_app = std::env::var("LOCALAPPDATA").ok();
        let user_prof = std::env::var("USERPROFILE").ok();

        for base in pf86.iter().chain(pf.iter()) {
            let bp = Path::new(base);
            sakura_candidates.push(bp.join("sakura").join("sakura.exe"));
            sakura_candidates.push(bp.join("SakuraEditor").join("sakura.exe"));
            npp_candidates.push(bp.join("Notepad++").join("notepad++.exe"));
        }
        if let Some(ref la) = local_app {
            let lap = Path::new(la);
            sakura_candidates.push(lap.join("Programs").join("sakura").join("sakura.exe"));
            sakura_candidates.push(lap.join("sakura").join("sakura.exe"));
            npp_candidates.push(lap.join("Programs").join("Notepad++").join("notepad++.exe"));
            npp_candidates.push(lap.join("Notepad++").join("notepad++.exe"));
        }
        if let Some(ref up) = user_prof {
            let upp = Path::new(up);
            sakura_candidates.push(upp.join("scoop").join("shims").join("sakura.exe"));
            sakura_candidates.push(
                upp.join("scoop")
                    .join("apps")
                    .join("sakura")
                    .join("current")
                    .join("sakura.exe"),
            );
            npp_candidates.push(upp.join("scoop").join("shims").join("notepad++.exe"));
            npp_candidates.push(
                upp.join("scoop")
                    .join("apps")
                    .join("notepadplusplus")
                    .join("current")
                    .join("notepad++.exe"),
            );
        }

        for root in ["C:\\", "D:\\"] {
            let rp = Path::new(root);
            sakura_candidates.push(rp.join("sakura").join("sakura.exe"));
            sakura_candidates.push(rp.join("tools").join("sakura").join("sakura.exe"));
            npp_candidates.push(rp.join("Notepad++").join("notepad++.exe"));
        }

        if let Ok(win_dir) = std::env::var("WINDIR") {
            let wp = Path::new(&win_dir);
            notepad_candidates.push(wp.join("System32").join("notepad.exe"));
            notepad_candidates.push(wp.join("notepad.exe"));
        }

        resolve_preferred_text_editor_from_candidates(
            &sakura_candidates,
            &npp_candidates,
            &notepad_candidates,
        )
    }

    #[cfg(not(target_os = "windows"))]
    {
        "notepad.exe".to_string()
    }
}

/// Return true for binary/image file extensions that should still open with the OS shell handler.
pub fn is_binary_os_default_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "bmp"
            | "webp"
            | "ico"
            | "svg"
            | "pdf"
            | "zip"
            | "7z"
            | "rar"
            | "xls"
            | "xlsx"
            | "doc"
            | "docx"
            | "exe"
            | "msi"
    )
}

/// Resolve the OS default application registered for `.txt` files (never executes `.bat`!).
pub fn resolve_default_txt_editor() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        Some(resolve_preferred_text_editor())
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Open a file purely as plain text using preferred editor priority (Sakura -> Notepad++ -> OS Notepad).
/// Never executes `.bat` scripts and never modifies original file bytes or encoding.
pub fn open_file_with_default_text_editor(path: &str) -> Result<String, String> {
    let clean = path.trim().trim_matches('"');
    #[cfg(target_os = "windows")]
    let target_str = clean.replace('/', "\\");
    #[cfg(not(target_os = "windows"))]
    let target_str = clean.to_string();

    let p = Path::new(&target_str);
    if !p.is_file() {
        return Err(format!("File does not exist: {}", target_str));
    }

    #[cfg(target_os = "windows")]
    {
        let editor = resolve_preferred_text_editor();
        Command::new(&editor)
            .arg(&target_str)
            .spawn()
            .map_err(|e| format!("Failed to launch text editor '{}': {}", editor, e))?;
        return Ok(target_str);
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-t", &target_str])
            .spawn()
            .map_err(|e| format!("Failed to open file in text editor: {}", e))?;
        return Ok(target_str);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(out) = Command::new("xdg-mime")
            .args(["query", "default", "text/plain"])
            .output()
        {
            if out.status.success() {
                let desktop = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !desktop.is_empty() {
                    if Command::new("gtk-launch")
                        .args([&desktop, &target_str])
                        .spawn()
                        .is_ok()
                    {
                        return Ok(target_str);
                    }
                }
            }
        }
        Command::new("xdg-open")
            .arg(&target_str)
            .spawn()
            .map_err(|e| format!("Failed to open text editor: {}", e))?;
        return Ok(target_str);
    }
}

/// Open any file (e.g. `.properties`, `.log`) using the OS default application (Unicode path safe).
pub fn open_file_with_os_default(path: &str) -> Result<String, String> {
    let clean = path.trim().trim_matches('"');
    #[cfg(target_os = "windows")]
    let target_str = clean.replace('/', "\\");
    #[cfg(not(target_os = "windows"))]
    let target_str = clean.to_string();

    let p = Path::new(&target_str);
    if !p.is_file() {
        return Err(format!("File does not exist: {}", target_str));
    }

    #[cfg(target_os = "windows")]
    {
        if !is_binary_os_default_extension(p) {
            return open_file_with_default_text_editor(&target_str);
        }

        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                lpOperation: *const u16,
                lpFile: *const u16,
                lpParameters: *const u16,
                lpDirectory: *const u16,
                nShowCmd: i32,
            ) -> isize;
        }

        const SW_SHOWNORMAL: i32 = 1;
        let op_w: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file_w: Vec<u16> = OsStr::new(&target_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let res = unsafe {
            ShellExecuteW(
                0,
                op_w.as_ptr(),
                file_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };

        if res > 32 {
            return Ok(target_str);
        }

        // Fallback when file extension (e.g. .properties) has no registered handler on Windows
        return open_file_with_default_text_editor(&target_str);
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&target_str)
            .spawn()
            .map_err(|e| format!("Failed to open file: {}", e))?;
        return Ok(target_str);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&target_str)
            .spawn()
            .map_err(|e| format!("Failed to open file: {}", e))?;
        return Ok(target_str);
    }
}

/// Strictly resolve and open a target log file (never falls back to source <project>/log)
pub fn open_target_log_file(
    project_path: Option<&str>,
    target: Option<&str>,
    log_folder_path: Option<&str>,
    file_name: &str,
) -> Result<String, String> {
    open_target_log_file_with_target(project_path, target, log_folder_path, file_name, None)
}

/// Target-aware log file opener supporting custom Target Build Paths.
pub fn open_target_log_file_with_target(
    project_path: Option<&str>,
    target: Option<&str>,
    log_folder_path: Option<&str>,
    file_name: &str,
    custom_target_path: Option<&str>,
) -> Result<String, String> {
    let clean_name = file_name.trim();
    if clean_name.is_empty() {
        return Err("Log file name cannot be empty.".to_string());
    }

    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    let proj_opt = project_path
        .map(|s| s.trim().trim_matches('"').replace('/', "\\"))
        .filter(|s| !s.is_empty());

    if let Some(ref proj_str) = proj_opt {
        let build_dir = find_build_dir(proj_str);
        let prop_file = build_dir
            .as_ref()
            .and_then(|bd| target.and_then(|t| find_properties_for_target(bd, t)));
        let base_dir = prop_file.as_ref().and_then(|p| extract_base_directory(p));
        candidate_dirs.extend(resolve_target_log_dirs_with_target(
            proj_str,
            prop_file.as_deref(),
            base_dir.as_deref(),
            custom_target_path,
        ));
    }

    if let Some(dir_str) = log_folder_path {
        let clean_dir = dir_str.trim().trim_matches('"').replace('/', "\\");
        if !clean_dir.is_empty() {
            let dir_path = PathBuf::from(&clean_dir);
            let excluded = proj_opt
                .as_deref()
                .map(|p| is_excluded_source_log_dir(&dir_path, Path::new(p)))
                .unwrap_or(false);
            if !excluded {
                candidate_dirs.push(dir_path);
            }
        }
    }

    // Deduplicate case-insensitively while preserving priority order
    let mut deduped: Vec<PathBuf> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in candidate_dirs {
        let key = normalize_path_key(&dir);
        if !key.is_empty() && seen.insert(key) {
            deduped.push(dir);
        }
    }

    if deduped.is_empty() {
        return Err(format!(
            "Log file not found: target\\log\\{}\nPlease select a project or run Build first.",
            clean_name
        ));
    }

    for dir in &deduped {
        let candidate = dir.join(clean_name);
        if candidate.is_file() {
            let win_path = candidate.to_string_lossy().replace('/', "\\");
            return open_file_with_os_default(&win_path);
        }
    }

    let expected_dir = deduped
        .iter()
        .find(|d| d.is_dir())
        .cloned()
        .or_else(|| {
            proj_opt.as_ref().map(|p| {
                let (eff, _, _) = resolve_effective_target_dir(p, target, custom_target_path);
                eff.join("log")
            })
        })
        .unwrap_or_else(|| deduped[0].clone());

    let expected_path = expected_dir
        .join(clean_name)
        .to_string_lossy()
        .replace('/', "\\");

    Err(format!("Log file not found:\n{}", expected_path))
}

/// Safely clear (truncate to 0 bytes) all target `.log` files for the selected project/target.
/// Never touches `.bat` scripts, app settings/history JSON files, or excluded source `<project>/log` folders.
pub fn clear_target_log_files(
    project_path: Option<&str>,
    target: Option<&str>,
    log_folder_path: Option<&str>,
    batch_log_name: Option<&str>,
    app_log_name: Option<&str>,
) -> Result<ClearLogsResult, String> {
    clear_target_log_files_with_target(
        project_path,
        target,
        log_folder_path,
        batch_log_name,
        app_log_name,
        None,
    )
}

/// Target-aware `.log` truncation helper supporting custom Target Build Paths.
pub fn clear_target_log_files_with_target(
    project_path: Option<&str>,
    target: Option<&str>,
    log_folder_path: Option<&str>,
    batch_log_name: Option<&str>,
    app_log_name: Option<&str>,
    custom_target_path: Option<&str>,
) -> Result<ClearLogsResult, String> {
    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    let proj_opt = project_path
        .map(|s| s.trim().trim_matches('"').replace('/', "\\"))
        .filter(|s| !s.is_empty());

    if let Some(ref proj_str) = proj_opt {
        let build_dir = find_build_dir(proj_str);
        let prop_file = build_dir
            .as_ref()
            .and_then(|bd| target.and_then(|t| find_properties_for_target(bd, t)));
        let base_dir = prop_file.as_ref().and_then(|p| extract_base_directory(p));
        candidate_dirs.extend(resolve_target_log_dirs_with_target(
            proj_str,
            prop_file.as_deref(),
            base_dir.as_deref(),
            custom_target_path,
        ));
    }

    if let Some(dir_str) = log_folder_path {
        let clean_dir = dir_str.trim().trim_matches('"').replace('/', "\\");
        if !clean_dir.is_empty() {
            let dir_path = PathBuf::from(&clean_dir);
            let excluded = proj_opt
                .as_deref()
                .map(|p| is_excluded_source_log_dir(&dir_path, Path::new(p)))
                .unwrap_or(false);
            let within_allowed = proj_opt
                .as_deref()
                .map(|p| {
                    let (eff, _, is_def) =
                        resolve_effective_target_dir(p, target, custom_target_path);
                    is_path_within_dir(&dir_path, &eff)
                        || (is_def && is_path_within_dir(&dir_path, Path::new(p)))
                })
                .unwrap_or(false);
            if !excluded && within_allowed {
                candidate_dirs.push(dir_path);
            }
        }
    }

    let mut deduped_dirs: Vec<PathBuf> = Vec::new();
    let mut seen_dirs = std::collections::HashSet::new();
    for dir in candidate_dirs {
        let expanded = resolve_long_path_best_effort(&dir);
        let key = normalize_path_key(&expanded);
        if !key.is_empty() && seen_dirs.insert(key) {
            deduped_dirs.push(expanded);
        }
    }

    truncate_log_files_in_dirs(deduped_dirs, batch_log_name, app_log_name)
}

fn truncate_log_files_in_dirs(
    deduped_dirs: Vec<PathBuf>,
    batch_log_name: Option<&str>,
    app_log_name: Option<&str>,
) -> Result<ClearLogsResult, String> {
    let mut log_dirs_checked: Vec<String> = Vec::new();
    let mut candidate_files: Vec<PathBuf> = Vec::new();
    let mut seen_files = std::collections::HashSet::new();

    for dir in &deduped_dirs {
        if !dir.is_dir() {
            continue;
        }
        log_dirs_checked.push(dir.to_string_lossy().replace('/', "\\"));

        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let is_log = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("log"))
                        .unwrap_or(false);
                    if is_log {
                        let key = normalize_path_key(&path);
                        if seen_files.insert(key) {
                            candidate_files.push(path);
                        }
                    }
                }
            }
        }

        for extra_name in [batch_log_name, app_log_name].into_iter().flatten() {
            let trimmed = extra_name.trim();
            if !trimmed.is_empty() {
                let extra_path = dir.join(trimmed);
                if extra_path.is_file() {
                    let key = normalize_path_key(&extra_path);
                    if seen_files.insert(key) {
                        candidate_files.push(extra_path);
                    }
                }
            }
        }
    }

    candidate_files.sort_by(|a, b| {
        a.to_string_lossy()
            .to_lowercase()
            .cmp(&b.to_string_lossy().to_lowercase())
    });

    let mut cleared_files = Vec::new();
    let mut failed_files = Vec::new();
    for file_path in candidate_files {
        let display = file_path.to_string_lossy().replace('/', "\\");
        match fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&file_path)
        {
            Ok(_) => cleared_files.push(display),
            Err(err) => failed_files.push(format!("{}: {}", display, err)),
        }
    }

    Ok(ClearLogsResult {
        cleared_files,
        failed_files,
        log_dirs_checked,
    })
}

fn should_skip_dev_walk_dir(dir_name: &str) -> bool {
    matches!(
        dir_name.to_lowercase().as_str(),
        "target" | ".git" | "node_modules" | "bin" | "classes"
    )
}

fn normalize_dev_project_root(project_path: &str) -> PathBuf {
    let clean = project_path.trim().trim_matches('"').replace('/', "\\");
    let raw = PathBuf::from(&clean);
    to_display_long_path(&raw)
}

fn dev_project_slash_root(base_proj: &Path) -> String {
    format_display_windows_path(base_proj)
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string()
}

/// Find `stcliblog4j.properties` for Dev mode (excludes `target/` and `.filter` templates).
pub fn find_dev_log4j_file(project_path: &str) -> Option<PathBuf> {
    let base_proj = normalize_dev_project_root(project_path);
    if !base_proj.is_dir() {
        return None;
    }

    let direct_candidates = [
        base_proj
            .join("batch")
            .join("properties")
            .join("stcliblog4j.properties"),
        base_proj.join("properties").join("stcliblog4j.properties"),
        base_proj.join("stcliblog4j.properties"),
    ];
    for c in direct_candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    let mut walker = walkdir::WalkDir::new(&base_proj).max_depth(5).into_iter();
    while let Some(entry_res) = walker.next() {
        let Ok(entry) = entry_res else {
            continue;
        };
        if entry.depth() > 0 && entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy();
            if should_skip_dev_walk_dir(&name) {
                walker.skip_current_dir();
                continue;
            }
        }
        if entry.file_type().is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("stcliblog4j.properties")
        {
            return Some(entry.path().to_path_buf());
        }
    }

    None
}

fn file_contains_ant_filter_token(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let (text, _) = detect_and_decode_text(&bytes);
    text.lines().any(|line| {
        let t = line.trim();
        !t.is_empty() && !t.starts_with('#') && t.contains('@')
    })
}

/// Find `propertie.location` for Dev mode (prefers root `propertie.location` and skips `@...@` templates).
pub fn find_dev_propertie_location_file(project_path: &str) -> Option<PathBuf> {
    let base_proj = normalize_dev_project_root(project_path);
    if !base_proj.is_dir() {
        return None;
    }

    let root_candidate = base_proj.join("propertie.location");
    if root_candidate.is_file() {
        return Some(root_candidate);
    }

    let mut walker = walkdir::WalkDir::new(&base_proj).max_depth(4).into_iter();
    while let Some(entry_res) = walker.next() {
        let Ok(entry) = entry_res else {
            continue;
        };
        if entry.depth() > 0 && entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy();
            if should_skip_dev_walk_dir(&name) {
                walker.skip_current_dir();
                continue;
            }
        }
        if entry.file_type().is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("propertie.location")
        {
            let candidate = entry.path().to_path_buf();
            if !file_contains_ant_filter_token(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

/// Find `SetBatchPath.bat` for Dev mode (excludes `target/`, `oraclebatch/`, and `.filter` templates).
pub fn find_dev_set_batch_path_file(project_path: &str) -> Option<PathBuf> {
    let base_proj = normalize_dev_project_root(project_path);
    if !base_proj.is_dir() {
        return None;
    }

    let direct_candidates = [
        base_proj.join("batch").join("SetBatchPath.bat"),
        base_proj
            .join("batch")
            .join("batfiles")
            .join("SetBatchPath.bat"),
        base_proj.join("SetBatchPath.bat"),
    ];
    for c in direct_candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    let mut walker = walkdir::WalkDir::new(&base_proj).max_depth(5).into_iter();
    while let Some(entry_res) = walker.next() {
        let Ok(entry) = entry_res else {
            continue;
        };
        if entry.depth() > 0 && entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy();
            if should_skip_dev_walk_dir(&name) || name.eq_ignore_ascii_case("oraclebatch") {
                walker.skip_current_dir();
                continue;
            }
        }
        if entry.file_type().is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("SetBatchPath.bat")
        {
            return Some(entry.path().to_path_buf());
        }
    }

    None
}

fn resolve_dev_classes_dir(base_proj: &Path) -> Option<PathBuf> {
    let classpath_file = base_proj.join(".classpath");
    if classpath_file.is_file() {
        if let Ok(bytes) = fs::read(&classpath_file) {
            let (text, _) = detect_and_decode_text(&bytes);
            for line in text.lines() {
                if line.contains("kind=\"output\"") {
                    if let Some(p_idx) = line.find("path=\"") {
                        let rest = &line[p_idx + "path=\"".len()..];
                        if let Some(end_q) = rest.find('"') {
                            let rel = rest[..end_q].trim().replace('/', "\\");
                            if !rel.is_empty() {
                                let candidate = base_proj.join(rel);
                                if candidate.is_dir() {
                                    return Some(candidate);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for candidate in [
        base_proj.join("batch").join("classes"),
        base_proj.join("bin"),
        base_proj.join("target").join("classes"),
    ] {
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

fn extract_dev_log_tail(unescaped_val: &str) -> Option<String> {
    let trimmed = unescaped_val.trim();
    if trimmed.is_empty() {
        return None;
    }
    let norm = trimmed.replace("\\\\", "/").replace('\\', "/");
    let lower = norm.to_lowercase();
    if let Some(pos) = lower.rfind("/log/") {
        let tail = norm[pos + "/log/".len()..].trim_start_matches('/');
        if !tail.is_empty() && !tail.contains('@') {
            return Some(tail.to_string());
        }
    }
    parse_log4j_appender_filename(trimmed)
}

fn parse_dev_log4j_entries(log4j_file: &Path, base_proj: &Path) -> Vec<DevLogAppenderEntry> {
    let Ok(bytes) = fs::read(log4j_file) else {
        return Vec::new();
    };
    let (content, _) = detect_and_decode_text(&bytes);
    let proj_slash = dev_project_slash_root(base_proj);
    let mut entries = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let Some(eq_idx) = trimmed.find('=') else {
            continue;
        };
        let key = trimmed[..eq_idx].trim();
        let raw_val = trimmed[eq_idx + 1..].trim();
        let key_lower = key.to_lowercase();

        if let Some(rest) = key_lower.strip_prefix("log4j.appender.") {
            if let Some(dot_rel) = rest.find('.') {
                if &rest[dot_rel + 1..] == "file" {
                    let appender =
                        key["log4j.appender.".len().."log4j.appender.".len() + dot_rel].to_string();
                    let decoded_val = unescape_properties_value(raw_val).replace("\\\\", "/");
                    let tail = extract_dev_log_tail(&decoded_val).unwrap_or_default();
                    let file_name = parse_log4j_appender_filename(&decoded_val)
                        .unwrap_or_else(|| tail.clone());
                    let needs_fix = if !tail.is_empty() && !raw_val.contains('@') {
                        let expected_display = format!("{}/log/{}", proj_slash, tail);
                        let expected_escaped = escape_properties_value(&expected_display);
                        raw_val != expected_escaped
                    } else {
                        false
                    };
                    entries.push(DevLogAppenderEntry {
                        appender,
                        key: key.to_string(),
                        file_path: decoded_val,
                        file_name,
                        needs_fix,
                    });
                }
            }
        }
    }

    entries
}

fn resolve_dev_expected_properties_dir(
    base_proj: &Path,
    log4j_file: Option<&Path>,
    db_file: Option<&Path>,
) -> PathBuf {
    log4j_file
        .and_then(|p| p.parent())
        .or_else(|| db_file.and_then(|p| p.parent()))
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| base_proj.join("batch").join("properties"))
}

fn read_propertie_location_value(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let (content, _) = detect_and_decode_text(&bytes);
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('!'))
        .map(str::to_string)
}

/// Inspect a project in Dev Mode (direct source config/logs/batfiles without `target/` build).
pub fn inspect_dev_project(project_path: &str) -> DevProjectInspection {
    let base_proj = normalize_dev_project_root(project_path);
    let proj_display = format_display_windows_path(&base_proj);

    let default_props_dir = base_proj.join("batch").join("properties");
    if !base_proj.is_dir() {
        return DevProjectInspection {
            project_path: proj_display,
            log4j_file: None,
            log4j_expected_path: Some(format_display_windows_path(
                &default_props_dir.join("stcliblog4j.properties"),
            )),
            log4j_needs_fix: false,
            log4j_entries: Vec::new(),
            database_properties_file: None,
            database_properties_expected_path: Some(format_display_windows_path(
                &default_props_dir.join("database.properties"),
            )),
            propertie_location_file: None,
            propertie_location_expected_path: Some(format_display_windows_path(
                &base_proj.join("propertie.location"),
            )),
            propertie_location_value: None,
            propertie_location_needs_fix: false,
            set_batch_path_file: None,
            set_batch_path_expected_path: Some(format_display_windows_path(
                &base_proj.join("batch").join("SetBatchPath.bat"),
            )),
            classes_dir: None,
            lib_dir: None,
            bat_folder: None,
            bat_folder_expected_path: Some(format_display_windows_path(
                &base_proj.join("batch").join("batfiles"),
            )),
            bat_files: Vec::new(),
            batch_log_name: None,
            app_log_name: None,
            log_file_path: None,
            app_log_file_path: None,
            log_folder_path: None,
        };
    }

    let log4j_pb = find_dev_log4j_file(&proj_display);
    let db_pb = crate::modules::db_manager::find_dev_database_properties(&proj_display);
    let prop_loc_pb = find_dev_propertie_location_file(&proj_display);
    let set_batch_pb = find_dev_set_batch_path_file(&proj_display);
    let classes_pb = resolve_dev_classes_dir(&base_proj);
    let lib_pb = [base_proj.join("batch").join("lib"), base_proj.join("lib")]
        .into_iter()
        .find(|d| d.is_dir());

    let log4j_entries = log4j_pb
        .as_deref()
        .map(|p| parse_dev_log4j_entries(p, &base_proj))
        .unwrap_or_default();
    let log4j_needs_fix = log4j_entries.iter().any(|e| e.needs_fix);

    let expected_props_dir = resolve_dev_expected_properties_dir(
        &base_proj,
        log4j_pb.as_deref(),
        db_pb.as_deref(),
    );
    let log4j_expected_path = Some(format_display_windows_path(
        &expected_props_dir.join("stcliblog4j.properties"),
    ));
    let database_properties_expected_path = Some(format_display_windows_path(
        &expected_props_dir.join("database.properties"),
    ));
    let propertie_location_expected_path = Some(format_display_windows_path(
        &base_proj.join("propertie.location"),
    ));
    let set_batch_path_expected_path = Some(format_display_windows_path(
        &base_proj.join("batch").join("SetBatchPath.bat"),
    ));
    let bat_folder_expected_path = Some(format_display_windows_path(
        &base_proj.join("batch").join("batfiles"),
    ));
    let expected_props_key = normalize_path_key(&expected_props_dir);
    let prop_loc_val = prop_loc_pb
        .as_deref()
        .and_then(read_propertie_location_value);
    let prop_loc_needs_fix = if prop_loc_pb.is_some() {
        match prop_loc_val {
            Some(ref cur) => {
                let cur_key = cur.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
                cur_key != expected_props_key
            }
            None => true,
        }
    } else {
        false
    };

    let bat_dir_opt = [
        base_proj.join("batch").join("batfiles"),
        base_proj.join("batfiles"),
        base_proj.join("batch"),
    ]
    .into_iter()
    .find(|d| d.is_dir());
    let (bat_folder, bat_files) = match bat_dir_opt {
        Some(dir) => {
            let files: Vec<BatFileInfo> = list_bat_files_in_dir(&dir)
                .into_iter()
                .filter(|f| !f.name.eq_ignore_ascii_case("SetBatchPath.bat"))
                .collect();
            (Some(format_display_windows_path(&dir)), files)
        }
        None => (None, Vec::new()),
    };

    let log_pairs: Vec<(String, String)> = log4j_entries
        .iter()
        .filter(|e| !e.file_name.is_empty())
        .map(|e| (e.appender.clone(), e.file_name.clone()))
        .collect();
    let (batch_log_name, app_log_name) = select_primary_batch_and_app_logs(&log_pairs);

    let resolve_entry_win_path = |fname_opt: Option<&str>| -> Option<String> {
        let fname = fname_opt?;
        let entry = log4j_entries
            .iter()
            .find(|e| e.file_name.eq_ignore_ascii_case(fname))?;
        let raw_win = entry.file_path.trim().replace('/', "\\");
        if raw_win.is_empty() {
            None
        } else {
            Some(raw_win)
        }
    };

    let log_file_path = resolve_entry_win_path(batch_log_name.as_deref());
    let app_log_file_path = resolve_entry_win_path(app_log_name.as_deref());
    let log_folder_path = log_file_path
        .as_deref()
        .or(app_log_file_path.as_deref())
        .and_then(|fp| Path::new(fp).parent())
        .map(|p| format_display_windows_path(p))
        .or_else(|| Some(format_display_windows_path(&base_proj.join("log"))));

    DevProjectInspection {
        project_path: proj_display,
        log4j_file: log4j_pb.as_deref().map(format_display_windows_path),
        log4j_expected_path,
        log4j_needs_fix,
        log4j_entries,
        database_properties_file: db_pb.as_deref().map(format_display_windows_path),
        database_properties_expected_path,
        propertie_location_file: prop_loc_pb.as_deref().map(format_display_windows_path),
        propertie_location_expected_path,
        propertie_location_value: prop_loc_val,
        propertie_location_needs_fix: prop_loc_needs_fix,
        set_batch_path_file: set_batch_pb.as_deref().map(format_display_windows_path),
        set_batch_path_expected_path,
        classes_dir: classes_pb.as_deref().map(format_display_windows_path),
        lib_dir: lib_pb.as_deref().map(format_display_windows_path),
        bat_folder,
        bat_folder_expected_path,
        bat_files,
        batch_log_name,
        app_log_name,
        log_file_path,
        app_log_file_path,
        log_folder_path,
    }
}

fn update_dev_log4j_file(log4j_file: &Path, base_proj: &Path) -> Result<bool, String> {
    let bytes = fs::read(log4j_file)
        .map_err(|e| format!("Failed to read {}: {}", log4j_file.display(), e))?;
    let (content, orig_encoding) = detect_and_decode_text(&bytes);
    let line_ending = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = content.ends_with('\n');
    let proj_slash = dev_project_slash_root(base_proj);

    let mut out_lines: Vec<String> = Vec::new();
    let mut changed = false;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with('!') {
            if let Some(eq_idx) = raw_line.find('=') {
                let lhs = &raw_line[..eq_idx];
                let rhs = &raw_line[eq_idx + 1..];
                let key_trim = lhs.trim();
                let key_lower = key_trim.to_lowercase();
                let rhs_trim = rhs.trim();

                if let Some(rest) = key_lower.strip_prefix("log4j.appender.") {
                    if let Some(dot_rel) = rest.find('.') {
                        if &rest[dot_rel + 1..] == "file" && !rhs_trim.contains('@') {
                            let decoded = unescape_properties_value(rhs_trim).replace("\\\\", "/");
                            if let Some(tail) = extract_dev_log_tail(&decoded) {
                                let target_display = format!("{}/log/{}", proj_slash, tail);
                                let target_escaped = escape_properties_value(&target_display);
                                if rhs_trim != target_escaped {
                                    let leading_eq_ws: String = rhs
                                        .chars()
                                        .take_while(|c| c.is_whitespace())
                                        .collect();
                                    let spacing = if leading_eq_ws.is_empty() {
                                        " "
                                    } else {
                                        leading_eq_ws.as_str()
                                    };
                                    out_lines.push(format!("{}={}{}", lhs, spacing, target_escaped));
                                    changed = true;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }
        out_lines.push(raw_line.to_string());
    }

    if !changed {
        return Ok(false);
    }

    let mut new_text = out_lines.join(line_ending);
    if trailing_newline {
        new_text.push_str(line_ending);
    }

    let encoded = match orig_encoding {
        TextEncoding::ShiftJis => {
            crate::modules::encoding::encode_shift_jis(&new_text)
                .or_else(|_| encode_text(&new_text, TextEncoding::Utf8))?
        }
        other => encode_text(&new_text, other)?,
    };
    fs::write(log4j_file, encoded)
        .map_err(|e| format!("Failed to update {}: {}", log4j_file.display(), e))?;
    Ok(true)
}

fn update_dev_propertie_location_file(
    prop_loc_file: &Path,
    expected_props_dir: &Path,
) -> Result<bool, String> {
    let bytes = fs::read(prop_loc_file)
        .map_err(|e| format!("Failed to read {}: {}", prop_loc_file.display(), e))?;
    let (content, orig_encoding) = detect_and_decode_text(&bytes);
    let line_ending = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let expected_win = format_display_windows_path(expected_props_dir);
    let expected_key = normalize_path_key(expected_props_dir);

    let mut out_lines: Vec<String> = Vec::new();
    let mut replaced = false;
    let mut changed = false;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if !replaced && !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with('!') {
            replaced = true;
            let cur_key = trimmed.replace('/', "\\").trim_end_matches('\\').to_lowercase();
            if cur_key != expected_key {
                changed = true;
                out_lines.push(expected_win.clone());
                continue;
            }
        }
        out_lines.push(raw_line.to_string());
    }

    if !replaced {
        changed = true;
        out_lines.push(expected_win);
    }

    if !changed {
        return Ok(false);
    }

    let mut new_text = out_lines.join(line_ending);
    if content.ends_with('\n') || out_lines.len() == 1 {
        new_text.push_str(line_ending);
    }

    let encoded = match orig_encoding {
        TextEncoding::ShiftJis => crate::modules::encoding::encode_shift_jis(&new_text)
            .or_else(|_| encode_text(&new_text, TextEncoding::Utf8))?,
        _ if !new_text.is_ascii() => crate::modules::encoding::encode_shift_jis(&new_text)
            .or_else(|_| encode_text(&new_text, orig_encoding))?,
        other => encode_text(&new_text, other)?,
    };
    fs::write(prop_loc_file, encoded)
        .map_err(|e| format!("Failed to update {}: {}", prop_loc_file.display(), e))?;
    Ok(true)
}

/// Apply Auto Config fixes for Dev Mode (`stcliblog4j.properties` log file paths & `propertie.location`).
pub fn run_dev_auto_config(
    project_path: &str,
    java_home: Option<&str>,
) -> Result<AutoConfigResult, String> {
    let base_proj = normalize_dev_project_root(project_path);
    if !base_proj.is_dir() {
        return Err(format!(
            "Project directory does not exist: {}",
            project_path
        ));
    }

    let proj_display = format_display_windows_path(&base_proj);
    let safe_proj = dev_project_slash_root(&base_proj);
    let active_java_home = resolve_active_java_home(java_home);

    let log4j_pb = find_dev_log4j_file(&proj_display);
    let db_pb = crate::modules::db_manager::find_dev_database_properties(&proj_display);
    let prop_loc_pb = find_dev_propertie_location_file(&proj_display);

    let mut changes: Vec<String> = Vec::new();
    let mut updated_any = false;

    if let Some(ref lp) = log4j_pb {
        if update_dev_log4j_file(lp, &base_proj)? {
            updated_any = true;
            changes.push(format!(
                "stcliblog4j.properties log paths -> {}/log/*.log",
                safe_proj
            ));
        }
        let log_dir = base_proj.join("log");
        if !log_dir.exists() {
            let _ = fs::create_dir_all(&log_dir);
        }
    }

    if let Some(ref plp) = prop_loc_pb {
        let expected_props_dir = resolve_dev_expected_properties_dir(
            &base_proj,
            log4j_pb.as_deref(),
            db_pb.as_deref(),
        );
        if update_dev_propertie_location_file(plp, &expected_props_dir)? {
            updated_any = true;
            changes.push(format!(
                "propertie.location -> {}",
                format_display_windows_path(&expected_props_dir)
            ));
        }
    }

    if log4j_pb.is_none() && prop_loc_pb.is_none() {
        return Err("No stcliblog4j.properties or propertie.location found in this Dev project.".to_string());
    }

    let message = if changes.is_empty() {
        "All Dev configuration files are already up to date.".to_string()
    } else {
        format!("Applied Dev configuration updates:\n- {}", changes.join("\n- "))
    };

    Ok(AutoConfigResult {
        success: true,
        build_xml_updated: false,
        build_xml_javac_path: None,
        resolved_java_home: active_java_home,
        properties_file: log4j_pb
            .or(prop_loc_pb)
            .map(|p| format_display_windows_path(&p)),
        properties_updated: updated_any,
        batch_safe_project_path: safe_proj,
        changes,
        message,
    })
}

/// Open a configured log file in Dev Mode (reads paths from `stcliblog4j.properties` and `<project>/log`).
pub fn open_dev_log_file(
    project_path: Option<&str>,
    log_folder_path: Option<&str>,
    file_name: &str,
) -> Result<String, String> {
    let clean_name = file_name.trim();
    if clean_name.is_empty() {
        return Err("Log file name cannot be empty.".to_string());
    }

    let Some(proj_raw) = project_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err("Please select a project directory first.".to_string());
    };

    let base_proj = normalize_dev_project_root(proj_raw);
    let insp = inspect_dev_project(&format_display_windows_path(&base_proj));

    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in &insp.log4j_entries {
        if entry.file_name.eq_ignore_ascii_case(clean_name) && !entry.file_path.is_empty() {
            candidates.push(PathBuf::from(entry.file_path.replace('/', "\\")));
        }
    }
    if let Some(folder) = log_folder_path.map(str::trim).filter(|s| !s.is_empty()) {
        candidates.push(PathBuf::from(folder.replace('/', "\\")).join(clean_name));
    }
    if let Some(ref insp_folder) = insp.log_folder_path {
        candidates.push(PathBuf::from(insp_folder.replace('/', "\\")).join(clean_name));
    }
    candidates.push(base_proj.join("log").join(clean_name));

    let mut deduped = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for c in candidates {
        let k = normalize_path_key(&c);
        if !k.is_empty() && seen.insert(k) {
            deduped.push(c);
        }
    }

    for c in &deduped {
        if c.is_file() {
            let win_path = c.to_string_lossy().replace('/', "\\");
            return open_file_with_os_default(&win_path);
        }
    }

    let expected = deduped
        .first()
        .map(|p| format_display_windows_path(p))
        .unwrap_or_else(|| format_display_windows_path(&base_proj.join("log").join(clean_name)));
    Err(format!(
        "Log file does not exist yet: {}\nRun a Dev batch job to generate logs.",
        expected
    ))
}

/// Truncate `.log` files for Dev Mode inside `<project>/log` and paths resolved from `stcliblog4j.properties`.
pub fn clear_dev_log_files(
    project_path: Option<&str>,
    log_folder_path: Option<&str>,
    batch_log_name: Option<&str>,
    app_log_name: Option<&str>,
) -> Result<ClearLogsResult, String> {
    let Some(proj_raw) = project_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err("Please select a project directory first.".to_string());
    };
    let base_proj = normalize_dev_project_root(proj_raw);
    let insp = inspect_dev_project(&format_display_windows_path(&base_proj));

    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    for entry in &insp.log4j_entries {
        let p = PathBuf::from(entry.file_path.replace('/', "\\"));
        if let Some(parent) = p.parent() {
            candidate_dirs.push(parent.to_path_buf());
        }
    }
    if let Some(folder) = log_folder_path.map(str::trim).filter(|s| !s.is_empty()) {
        candidate_dirs.push(PathBuf::from(folder.replace('/', "\\")));
    }
    if let Some(ref insp_folder) = insp.log_folder_path {
        candidate_dirs.push(PathBuf::from(insp_folder.replace('/', "\\")));
    }
    candidate_dirs.push(base_proj.join("log"));

    let mut deduped_dirs = Vec::new();
    let mut seen_dirs = std::collections::HashSet::new();
    for dir in candidate_dirs {
        let expanded = resolve_long_path_best_effort(&dir);
        let key = normalize_path_key(&expanded);
        if !key.is_empty() && seen_dirs.insert(key) {
            deduped_dirs.push(expanded);
        }
    }

    truncate_log_files_in_dirs(deduped_dirs, batch_log_name, app_log_name)
}

pub struct DevBatRunPrep {
    pub wrapper_bat: PathBuf,
    pub setpath_bat: PathBuf,
    pub argfile: Option<PathBuf>,
    pub temp_files: Vec<PathBuf>,
}

struct TempFilesGuard {
    files: Vec<PathBuf>,
}

impl Drop for TempFilesGuard {
    fn drop(&mut self) {
        for f in &self.files {
            let _ = fs::remove_file(f);
        }
    }
}

fn is_dev_mode(mode: Option<&str>) -> bool {
    mode.map(|m| m.trim().eq_ignore_ascii_case("dev"))
        .unwrap_or(false)
}

fn extract_jvm_flags_from_set_batch_path(content: &str) -> Vec<String> {
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.to_lowercase().starts_with("rem ") {
            continue;
        }
        let normalized_ws = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = normalized_ws.to_lowercase();
        if lower.starts_with("set execjava=") {
            let rhs = &normalized_ws["set execjava=".len()..];
            let mut flags = Vec::new();
            let mut skip_next = false;
            for tok in rhs.split_whitespace() {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if tok.eq_ignore_ascii_case("-classpath") || tok.eq_ignore_ascii_case("-cp") {
                    skip_next = true;
                    continue;
                }
                if tok.starts_with("-X")
                    || tok.starts_with("-D")
                    || tok.eq_ignore_ascii_case("-server")
                {
                    flags.push(tok.to_string());
                }
            }
            if !flags.is_empty() {
                return flags;
            }
        }
    }

    vec![
        "-Xms192m".to_string(),
        "-Xmx2048m".to_string(),
        "-Dfile.encoding=MS932".to_string(),
    ]
}

fn resolve_dev_classpath_entries(
    base_proj: &Path,
    safe_java: &str,
    set_batch_path: Option<&Path>,
) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push_entry = |p: &Path| {
        let safe = to_batch_safe_path(&p.to_string_lossy()).replace('\\', "/");
        if !safe.is_empty() {
            let key = safe.to_lowercase();
            if seen.insert(key) {
                entries.push(safe);
            }
        }
    };

    if let Some(classes_dir) = resolve_dev_classes_dir(base_proj) {
        push_entry(&classes_dir);
    }

    let mut jar_count = 0usize;
    if let Some(sbp) = set_batch_path {
        if let Ok(bytes) = fs::read(sbp) {
            let (content, _) = detect_and_decode_text(&bytes);
            for raw_line in content.lines() {
                let trimmed = raw_line.trim();
                let lower = trimmed.to_lowercase();
                if trimmed.is_empty() || lower.starts_with("rem ") {
                    continue;
                }
                for raw_tok in trimmed.split([';', '=']) {
                    let tok = raw_tok.trim().trim_matches('"');
                    let tok_lower = tok.to_lowercase();
                    if !tok_lower.ends_with(".jar")
                        || tok.contains('@')
                        || tok_lower.contains("jrt-fs.jar")
                    {
                        continue;
                    }
                    let norm_tok = tok.replace('/', "\\");
                    let jar_candidate = if let Some(lib_pos) = norm_tok.to_lowercase().find("\\lib\\") {
                        let rel_jar = &norm_tok[lib_pos + 1..];
                        [base_proj.join("batch").join(rel_jar), base_proj.join(rel_jar)]
                            .into_iter()
                            .find(|c| c.is_file())
                    } else if let Some(fname) = Path::new(&norm_tok).file_name() {
                        [
                            base_proj.join("batch").join("lib").join(fname),
                            base_proj.join("lib").join(fname),
                        ]
                        .into_iter()
                        .find(|c| c.is_file())
                    } else {
                        None
                    };
                    if let Some(jp) = jar_candidate {
                        push_entry(&jp);
                        jar_count += 1;
                    }
                }
            }
        }
    }

    if jar_count == 0 {
        let dot_classpath = base_proj.join(".classpath");
        if dot_classpath.is_file() {
            if let Ok(bytes) = fs::read(&dot_classpath) {
                let (content, _) = detect_and_decode_text(&bytes);
                for line in content.lines() {
                    if line.contains("kind=\"lib\"") {
                        if let Some(p_idx) = line.find("path=\"") {
                            let rest = &line[p_idx + "path=\"".len()..];
                            if let Some(end_q) = rest.find('"') {
                                let rel = rest[..end_q].trim().replace('/', "\\");
                                let candidate = base_proj.join(rel);
                                if candidate.is_file() {
                                    push_entry(&candidate);
                                    jar_count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if jar_count == 0 {
        for lib_dir in [base_proj.join("batch").join("lib"), base_proj.join("lib")] {
            if lib_dir.is_dir() {
                if let Ok(read_dir) = fs::read_dir(&lib_dir) {
                    let mut jars: Vec<PathBuf> = read_dir
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| {
                            p.is_file()
                                && p.extension()
                                    .and_then(|ex| ex.to_str())
                                    .map(|ex| ex.eq_ignore_ascii_case("jar"))
                                    .unwrap_or(false)
                        })
                        .collect();
                    jars.sort();
                    for jp in jars {
                        push_entry(&jp);
                    }
                }
                break;
            }
        }
    }

    let jrt_fs = PathBuf::from(safe_java).join("lib").join("jrt-fs.jar");
    if jrt_fs.is_file() {
        push_entry(&jrt_fs);
    }

    entries
}

/// Build temporary runtime `setPath` + transformed wrapper `.bat` in `%TEMP%` for Dev Mode execution.
/// Never modifies the original project `.bat` or `SetBatchPath.bat` files on disk.
pub fn prepare_dev_bat_wrapper(
    bat_path: &Path,
    project_path: &str,
    java_home: Option<&str>,
) -> Result<DevBatRunPrep, String> {
    let resolved_jh = resolve_active_java_home(java_home).ok_or_else(|| {
        "Java (JDK) is not configured. Please select a JDK in Footer -> Java before running Dev batch scripts."
            .to_string()
    })?;
    let base_proj = normalize_dev_project_root(project_path);
    if !base_proj.is_dir() {
        return Err(format!(
            "Dev project directory does not exist: {}",
            project_path
        ));
    }

    let safe_proj = to_batch_safe_path(&base_proj.to_string_lossy())
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\");
    let safe_java = to_batch_safe_path(&resolved_jh)
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\");

    let set_batch_path = find_dev_set_batch_path_file(&base_proj.to_string_lossy());
    let jvm_flags = match set_batch_path.as_deref().and_then(|p| fs::read(p).ok()) {
        Some(bytes) => {
            let (txt, _) = detect_and_decode_text(&bytes);
            extract_jvm_flags_from_set_batch_path(&txt)
        }
        None => vec![
            "-Xms192m".to_string(),
            "-Xmx2048m".to_string(),
            "-Dfile.encoding=MS932".to_string(),
        ],
    };

    let cp_entries = resolve_dev_classpath_entries(&base_proj, &safe_java, set_batch_path.as_deref());
    let cp_joined = cp_entries.join(";");

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = PS_SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_dir = std::env::temp_dir();

    let setpath_bat = temp_dir.join(format!(
        "bh_dev_setpath_{}_{}_{}.bat",
        std::process::id(),
        nanos,
        seq
    ));
    let wrapper_bat = temp_dir.join(format!(
        "bh_dev_run_{}_{}_{}.bat",
        std::process::id(),
        nanos,
        seq
    ));

    let jrt_fs = PathBuf::from(&safe_java).join("lib").join("jrt-fs.jar");
    let mut temp_files = Vec::new();
    let mut argfile_opt: Option<PathBuf> = None;

    let mut setpath_lines = vec![
        "@echo off".to_string(),
        format!("set JAVA_HOME={}", safe_java),
        format!("set BATCH_HOME={}", safe_proj),
        format!("set BATCHF_HOME={}", safe_proj),
    ];

    if jrt_fs.is_file() && !cp_joined.is_empty() {
        let argfile_path = temp_dir.join(format!(
            "bh_dev_cp_{}_{}_{}.argfile",
            std::process::id(),
            nanos,
            seq
        ));
        let arg_content = format!("-classpath\r\n\"{}\"\r\n", cp_joined);
        fs::write(&argfile_path, arg_content.as_bytes()).map_err(|e| {
            format!(
                "Failed to write Java argfile '{}': {}",
                argfile_path.display(),
                e
            )
        })?;
        let argfile_win = format_display_windows_path(&argfile_path);
        setpath_lines.push(format!("set JRECLASSPATH=\"{}\"", cp_joined));
        setpath_lines.push(format!(
            "set EXECJAVA=\"%JAVA_HOME%\\bin\\java\" {} \"@{}\"",
            jvm_flags.join(" "),
            argfile_win
        ));
        temp_files.push(argfile_path.clone());
        argfile_opt = Some(argfile_path);
    } else {
        setpath_lines.push(format!("set JRECLASSPATH=\"{}\"", cp_joined));
        setpath_lines.push(format!(
            "set EXECJAVA=\"%JAVA_HOME%\\bin\\java\" {} -classpath %JRECLASSPATH%",
            jvm_flags.join(" ")
        ));
    }

    setpath_lines.push("cd /d \"%BATCH_HOME%\"".to_string());
    let setpath_body = format!("{}\r\n", setpath_lines.join("\r\n"));
    let setpath_bytes = crate::modules::encoding::encode_shift_jis(&setpath_body)
        .unwrap_or_else(|_| setpath_body.into_bytes());
    fs::write(&setpath_bat, setpath_bytes).map_err(|e| {
        format!(
            "Failed to write Dev setPath script '{}': {}",
            setpath_bat.display(),
            e
        )
    })?;
    temp_files.push(setpath_bat.clone());

    let orig_bytes = fs::read(bat_path)
        .map_err(|e| format!("Failed to read batch file '{}': {}", bat_path.display(), e))?;
    let (orig_text, orig_encoding) = detect_and_decode_text(&orig_bytes);

    let setpath_win = format_display_windows_path(&setpath_bat);
    let setpath_call_line = format!("CALL \"{}\"", setpath_win);

    let has_existing_setpath_call = orig_text.lines().any(|line| {
        let t = line.trim().to_lowercase();
        t.starts_with("call ") && t.contains("setbatchpath.bat")
    });

    let mut wrapped_lines: Vec<String> = Vec::new();
    let mut injected_top_setpath = false;

    for raw_line in orig_text.lines() {
        let mut line = raw_line
            .replace("@filter.shellscript.baseDirectory.value@", &safe_proj)
            .replace("@filter.shellscript.javaHome.value@", &safe_java)
            .replace("@filter.javahome.baseDirectory.value@", &safe_java);

        let trimmed_lower = line.trim().to_lowercase();
        if trimmed_lower.starts_with("call ") && trimmed_lower.contains("setbatchpath.bat") {
            line = setpath_call_line.clone();
            injected_top_setpath = true;
            wrapped_lines.push(line);
            continue;
        }

        if !has_existing_setpath_call && !injected_top_setpath {
            if trimmed_lower == "@echo off" || trimmed_lower == "echo off" {
                wrapped_lines.push(line);
                wrapped_lines.push(setpath_call_line.clone());
                injected_top_setpath = true;
                continue;
            }
            wrapped_lines.push(setpath_call_line.clone());
            injected_top_setpath = true;
        }

        wrapped_lines.push(line);
    }

    if !injected_top_setpath {
        wrapped_lines.insert(0, setpath_call_line);
    }

    let wrapper_text = format!("{}\r\n", wrapped_lines.join("\r\n"));
    let wrapper_bytes = match orig_encoding {
        TextEncoding::ShiftJis => crate::modules::encoding::encode_shift_jis(&wrapper_text)
            .unwrap_or_else(|_| wrapper_text.as_bytes().to_vec()),
        _ => crate::modules::encoding::encode_shift_jis(&wrapper_text)
            .unwrap_or_else(|_| wrapper_text.as_bytes().to_vec()),
    };
    fs::write(&wrapper_bat, wrapper_bytes).map_err(|e| {
        format!(
            "Failed to write Dev wrapper script '{}': {}",
            wrapper_bat.display(),
            e
        )
    })?;
    temp_files.push(wrapper_bat.clone());

    Ok(DevBatRunPrep {
        wrapper_bat,
        setpath_bat,
        argfile: argfile_opt,
        temp_files,
    })
}

fn normalize_path_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    s.trim_end_matches('\\').to_lowercase()
}

fn paths_equal_ci(a: &Path, b: &Path) -> bool {
    normalize_path_key(a) == normalize_path_key(b)
}

/// Scan a user-specified custom folder for .bat files
pub fn scan_custom_bat_folder(folder_path: &str) -> (Option<String>, Vec<BatFileInfo>) {
    let clean = folder_path.trim().trim_matches('"').replace('/', "\\");
    let base = Path::new(&clean);
    if !base.exists() {
        return (None, Vec::new());
    }
    if base.is_file() {
        if let Some(parent) = base.parent() {
            let display_dir = to_display_long_path(parent);
            let files = list_bat_files_in_dir(&display_dir);
            return (Some(display_dir.to_string_lossy().to_string()), files);
        }
    }

    let candidates = vec![
        base.to_path_buf(),
        base.join("batfiles"),
        base.join("batch").join("batfiles"),
        base.join("target").join("batch").join("batfiles"),
    ];

    for c in candidates {
        if c.is_dir() {
            let display_dir = to_display_long_path(&c);
            let files = list_bat_files_in_dir(&display_dir);
            if !files.is_empty() {
                return (Some(display_dir.to_string_lossy().to_string()), files);
            }
        }
    }

    let display_base = to_display_long_path(base);
    (Some(display_base.to_string_lossy().to_string()), Vec::new())
}

/// Find batch/batfiles strictly inside the built target folder (never fall back to source batch/batfiles).
/// Checks the selected project's own target folders first, rejects paths outside `project_path`,
/// and expands 8.3 short segments back to full readable Unicode paths when `project_path` is not short.
pub fn scan_bat_files(
    project_path: &str,
    base_dir_str: Option<&str>,
) -> (Option<PathBuf>, Vec<BatFileInfo>) {
    scan_bat_files_with_target(project_path, base_dir_str, None)
}

/// Target-aware `.bat` folder scanner supporting custom Target Build Paths.
/// When a custom target path is set, never falls back to stale `<project>/target` or source `batch/batfiles`.
pub fn scan_bat_files_with_target(
    project_path: &str,
    base_dir_str: Option<&str>,
    custom_target_path: Option<&str>,
) -> (Option<PathBuf>, Vec<BatFileInfo>) {
    let clean_proj_str = project_path.trim().trim_matches('"').replace('/', "\\");
    let base_proj = Path::new(&clean_proj_str);
    let source_batch_dir = base_proj.join("batch");
    let source_batfiles_dir = source_batch_dir.join("batfiles");
    let (effective_target, _, is_default_target) =
        resolve_effective_target_dir(&clean_proj_str, None, custom_target_path);
    let target_has_tilde = effective_target.to_string_lossy().contains('~');

    // Always prefer the active effective target folders first
    let mut candidate_folders: Vec<PathBuf> = vec![
        effective_target.join("batch").join("batfiles"),
        effective_target.join("batfiles"),
    ];

    // Only accept properties base_dir candidates that reside strictly inside the effective target (or project when default)
    if let Some(base_str) = base_dir_str {
        let base_norm = base_str.trim().replace('/', "\\");
        let clean_base = base_norm.trim_end_matches('\\');
        if !clean_base.is_empty() {
            let direct_path = PathBuf::from(clean_base);
            let within = is_path_within_dir(&direct_path, &effective_target)
                || (is_default_target && is_path_within_dir(&direct_path, base_proj));
            if within
                && !paths_equal_ci(&direct_path, base_proj)
                && !paths_equal_ci(&direct_path, &source_batch_dir)
            {
                candidate_folders.push(direct_path.join("batch").join("batfiles"));
                candidate_folders.push(direct_path.join("batfiles"));
            }

            if clean_base.to_lowercase().contains("\\desktop\\") {
                if let Ok(user_profile) = std::env::var("USERPROFILE") {
                    let std_desk = format!(
                        "{}\\Desktop",
                        user_profile.replace('/', "\\").trim_end_matches('\\')
                    );
                    if clean_base.len() >= std_desk.len()
                        && clean_base.is_char_boundary(std_desk.len())
                        && clean_base[..std_desk.len()].eq_ignore_ascii_case(&std_desk)
                    {
                        let suffix = &clean_base[std_desk.len()..];
                        for od_desk in find_onedrive_desktops() {
                            let od_str = od_desk.to_string_lossy().replace('/', "\\");
                            let replaced = format!("{}{}", od_str.trim_end_matches('\\'), suffix);
                            let p = PathBuf::from(replaced);
                            let p_within = is_path_within_dir(&p, &effective_target)
                                || (is_default_target && is_path_within_dir(&p, base_proj));
                            if p_within
                                && !paths_equal_ci(&p, base_proj)
                                && !paths_equal_ci(&p, &source_batch_dir)
                            {
                                candidate_folders.push(p.join("batch").join("batfiles"));
                                candidate_folders.push(p.join("batfiles"));
                            }
                        }
                    }
                }
            }
        }
    }

    for folder in candidate_folders {
        if paths_equal_ci(&folder, &source_batfiles_dir)
            || paths_equal_ci(&folder, &source_batch_dir)
        {
            continue;
        }
        if folder.is_dir() {
            let display_dir = if !target_has_tilde && folder.to_string_lossy().contains('~') {
                to_display_long_path(&folder)
            } else {
                folder
            };
            let files = list_bat_files_in_dir(&display_dir);
            if !files.is_empty() {
                return (Some(display_dir), files);
            }
        }
    }

    // Check nested directories inside effective target (e.g., <effective_target>/20-honban-psp/hansoku/batch/batfiles)
    if effective_target.is_dir() {
        for entry in walkdir::WalkDir::new(&effective_target)
            .max_depth(5)
            .into_iter()
            .flatten()
        {
            if entry.file_type().is_dir() {
                let is_batfiles = entry
                    .file_name()
                    .to_str()
                    .map(|s| s.eq_ignore_ascii_case("batfiles"))
                    .unwrap_or(false);
                if is_batfiles {
                    let dir_path = entry.path().to_path_buf();
                    let display_dir =
                        if !target_has_tilde && dir_path.to_string_lossy().contains('~') {
                            to_display_long_path(&dir_path)
                        } else {
                            dir_path
                        };
                    let files = list_bat_files_in_dir(&display_dir);
                    if !files.is_empty() {
                        return (Some(display_dir), files);
                    }
                }
            }
        }
    }

    (None, Vec::new())
}

fn list_bat_files_in_dir(dir: &Path) -> Vec<BatFileInfo> {
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.to_lowercase().ends_with(".bat") {
                    let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let modified_time = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .map(|t| {
                            let dt: ChronoLite = t.into();
                            dt.to_string()
                        })
                        .unwrap_or_else(|| "Unknown".to_string());

                    list.push(BatFileInfo {
                        name,
                        path: path.to_string_lossy().to_string(),
                        size_bytes,
                        modified_time,
                    });
                }
            }
        }
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

struct ChronoLite(u64);
impl From<std::time::SystemTime> for ChronoLite {
    fn from(t: std::time::SystemTime) -> Self {
        let secs = t
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        ChronoLite(secs)
    }
}
impl std::fmt::Display for ChronoLite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let secs = self.0;
        let days = secs / 86400;
        let day_secs = secs % 86400;
        let hours = day_secs / 3600;
        let mins = (day_secs % 3600) / 60;
        let s = day_secs % 60;

        let mut year = 1970;
        let mut d = days;
        loop {
            let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            let days_in_year = if leap { 366 } else { 365 };
            if d >= days_in_year {
                d -= days_in_year;
                year += 1;
            } else {
                break;
            }
        }
        let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
        let month_days = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        let mut month = 1;
        for &md in &month_days {
            if d >= md {
                d -= md;
                month += 1;
            } else {
                break;
            }
        }
        let day = d + 1;
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            year, month, day, hours, mins, s
        )
    }
}

/// Inspect target post-build or directly
pub fn inspect_target_files(project_path: &str, target: &str) -> PostBuildInspection {
    inspect_target_files_with_target(project_path, target, None)
}

/// Target-aware post-build inspection supporting custom Target Build Paths.
pub fn inspect_target_files_with_target(
    project_path: &str,
    target: &str,
    custom_target_path: Option<&str>,
) -> PostBuildInspection {
    let (effective_pb, default_pb, is_default_target) =
        resolve_effective_target_dir(project_path, Some(target), custom_target_path);
    let default_target_path = format_display_windows_path(&default_pb);
    let effective_target_path = format_display_windows_path(&effective_pb);
    let eff_arg = if is_default_target {
        None
    } else {
        Some(effective_target_path.as_str())
    };

    let build_dir = find_build_dir(project_path);
    let prop_file = build_dir
        .as_ref()
        .and_then(|bd| find_properties_for_target(bd, target));

    let base_dir = prop_file.as_ref().and_then(|p| extract_base_directory(p));
    let (bat_folder, bat_files) =
        scan_bat_files_with_target(project_path, base_dir.as_deref(), eff_arg);
    let (batch_log_name, app_log_name) =
        discover_configured_log_files_with_target(project_path, base_dir.as_deref(), eff_arg);

    let (log_file_path, batch_log_folder) = if let Some(ref b_name) = batch_log_name {
        resolve_log_file_with_target(
            project_path,
            prop_file.as_deref(),
            base_dir.as_deref(),
            b_name,
            eff_arg,
        )
    } else {
        (None, None)
    };

    let (app_log_file_path, app_log_folder) = if let Some(ref a_name) = app_log_name {
        resolve_log_file_with_target(
            project_path,
            prop_file.as_deref(),
            base_dir.as_deref(),
            a_name,
            eff_arg,
        )
    } else {
        (None, None)
    };

    let log_folder_path = batch_log_folder.or(app_log_folder).or_else(|| {
        resolve_target_log_dirs_with_target(
            project_path,
            prop_file.as_deref(),
            base_dir.as_deref(),
            eff_arg,
        )
        .into_iter()
        .find(|d| d.is_dir())
        .map(|d| d.to_string_lossy().replace('/', "\\"))
    });

    let has_tomcat_root = prop_file
        .as_deref()
        .map(|p| property_key_exists(p, "tomcatRoot"))
        .unwrap_or(false);
    let tomcat_root_value = prop_file
        .as_deref()
        .and_then(|p| extract_property_value_case_insensitive(p, "tomcatRoot"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let tomcat_root_suggested = if has_tomcat_root {
        detect_tomcat_root_for_project(project_path)
    } else {
        None
    };

    let has_deploy_dir_root = prop_file
        .as_deref()
        .map(|p| property_key_exists(p, "deployDirRoot"))
        .unwrap_or(false);
    let deploy_dir_root_value = prop_file
        .as_deref()
        .and_then(|p| extract_property_value_case_insensitive(p, "deployDirRoot"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let deploy_dir_root_suggested = if has_deploy_dir_root {
        detect_deploy_dir_root_for_project(project_path)
    } else {
        None
    };

    let empty_path_keys = prop_file
        .as_deref()
        .map(find_empty_properties_path_keys)
        .unwrap_or_default();

    PostBuildInspection {
        properties_file: prop_file.map(|p| p.to_string_lossy().to_string()),
        base_directory: base_dir,
        default_target_path: Some(default_target_path),
        effective_target_path: Some(effective_target_path),
        is_default_target,
        bat_folder: bat_folder.map(|p| p.to_string_lossy().to_string()),
        bat_files,
        batch_log_name,
        app_log_name,
        log_file_path,
        app_log_file_path,
        log_folder_path,
        has_tomcat_root,
        tomcat_root_value,
        tomcat_root_suggested,
        has_deploy_dir_root,
        deploy_dir_root_value,
        deploy_dir_root_suggested,
        empty_path_keys,
    }
}

/// Run pre-build target path validation, sync dynamic dependencies if a custom target path is set,
/// execute CMD `ant <target>`, and stream ALL logs in real-time (including Shift-JIS / CP932 lines).
pub fn run_ant_build(
    app: AppHandle,
    tab_id: String,
    project_path: String,
    target: String,
    ant_executable: Option<String>,
    java_home: Option<String>,
    custom_target_path: Option<String>,
) -> Result<BuildResult, String> {
    let _build_guard = register_active_build(&tab_id)?;

    let build_dir = find_build_dir(&project_path).ok_or_else(|| {
        format!(
            "Cannot find build.xml in '{}' or its 'build' subfolder",
            project_path
        )
    })?;

    let emit_line = |h: &AppHandle, t_id: &str, l: String| {
        let _ = h.emit(
            "build-output",
            BuildLogEvent {
                tab_id: t_id.to_string(),
                line: l,
            },
        );
    };

    let validation = validate_target_build_path(
        &project_path,
        &target,
        custom_target_path.as_deref(),
        java_home.as_deref(),
    );
    if !validation.is_valid {
        emit_line(
            &app,
            &tab_id,
            format!(
                "[PRE-BUILD BLOCKED] Target path validation failed for '{}':\n{}",
                validation.effective_target_path, validation.summary
            ),
        );
        return Err(format!(
            "Pre-build path validation failed:\n{}",
            validation.summary
        ));
    }

    let ant_props = detect_ant_target_properties(&project_path, Some(&target));

    // Resolve clean Ant command (prefer "ant" if available in PATH, just like manual CMD)
    let ant_exe = if let Some(exe) = ant_executable.filter(|s| !s.trim().is_empty()) {
        let clean = exe.trim().trim_matches('"').to_string();
        if clean.to_lowercase().contains("extracted_ant") {
            clean
        } else {
            "ant".to_string()
        }
    } else {
        "ant".to_string()
    };

    #[cfg(windows)]
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let mut command = Command::new("cmd.exe");
    command.arg("/c");
    command.arg(&ant_exe);

    if !validation.is_default_target {
        let eff_arg = validation.effective_target_path.as_str();
        if let Some(prop_path) = find_properties_for_target(&build_dir, &target) {
            if sync_properties_target_path(&prop_path, &project_path, Some(eff_arg)) {
                emit_line(
                    &app,
                    &tab_id,
                    format!(
                        "> Synced target path in {} -> {}",
                        prop_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "properties".to_string()),
                        validation.batch_safe_target_path
                    ),
                );
            }
        }

        let target_slash = validation.batch_safe_target_path.as_str();
        let target_prop_arg = format!("-D{}={}", ant_props.target_prop_name, target_slash);
        let classes_prop_arg = if !ant_props
            .build_classes_prop_name
            .eq_ignore_ascii_case(&ant_props.target_prop_name)
        {
            Some(format!(
                "-D{}={}/classes",
                ant_props.build_classes_prop_name, target_slash
            ))
        } else {
            None
        };

        command.env("TARGET_HOME", target_slash);

        #[cfg(windows)]
        {
            // Quote -Dname=val via raw_arg so ant.bat does not split on '=' under cmd.exe
            command.raw_arg(format!("\"{}\"", target_prop_arg));
            if let Some(ref c_arg) = classes_prop_arg {
                command.raw_arg(format!("\"{}\"", c_arg));
            }
        }
        #[cfg(not(windows))]
        {
            command.arg(&target_prop_arg);
            if let Some(ref c_arg) = classes_prop_arg {
                command.arg(c_arg);
            }
        }
        command.arg(&target);

        let extra_display = classes_prop_arg
            .as_deref()
            .map(|c| format!(" \"{}\"", c))
            .unwrap_or_default();
        emit_line(
            &app,
            &tab_id,
            format!(
                "> {} \"{}\" {} {}",
                ant_exe,
                target_prop_arg,
                extra_display.trim_start(),
                target
            )
            .replace("  ", " "),
        );
    } else {
        command.arg(&target);
        emit_line(&app, &tab_id, format!("> {} {}", ant_exe, target));
    }

    command.current_dir(&build_dir);
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    // Ensure ANT_OPTS sets -Dfile.encoding=MS932 if build.xml uses MS932
    // This prevents Java 18+ (JEP 400 UTF-8 default) from writing UTF-8 @argfiles when javac expects MS932
    if let Ok(xml_bytes) = fs::read(build_dir.join("build.xml")) {
        let (xml_str, _) = detect_and_decode_text(&xml_bytes);
        if xml_str.contains("MS932")
            || xml_str.contains("Shift-JIS")
            || xml_str.contains("Shift_JIS")
        {
            let existing_opts = std::env::var("ANT_OPTS").unwrap_or_default();
            if !existing_opts.contains("file.encoding") {
                let new_opts = if existing_opts.trim().is_empty() {
                    "-Dfile.encoding=MS932".to_string()
                } else {
                    format!("{} -Dfile.encoding=MS932", existing_opts.trim())
                };
                command.env("ANT_OPTS", new_opts);
            }
        }
    }

    if is_active_build_cancelled(&tab_id) {
        emit_line(&app, &tab_id, "[CANCELLED] Build was cancelled by user.".to_string());
        let inspection = inspect_target_files_with_target(
            &project_path,
            &target,
            if validation.is_default_target {
                None
            } else {
                Some(validation.effective_target_path.as_str())
            },
        );
        return Ok(BuildResult {
            success: false,
            cancelled: true,
            exit_code: None,
            message: "BUILD CANCELLED".to_string(),
            build_xml_dir: build_dir.to_string_lossy().to_string(),
            target,
            properties_file: inspection.properties_file,
            base_directory: inspection.base_directory,
            default_target_path: inspection.default_target_path,
            effective_target_path: inspection.effective_target_path,
            is_default_target: inspection.is_default_target,
            bat_folder: inspection.bat_folder,
            bat_files: inspection.bat_files,
            batch_log_name: inspection.batch_log_name,
            app_log_name: inspection.app_log_name,
            log_file_path: inspection.log_file_path,
            app_log_file_path: inspection.app_log_file_path,
            log_folder_path: inspection.log_folder_path,
        });
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("Failed to spawn build process: {}", e))?;

    let child_pid = child.id();
    if attach_active_build_pid(&tab_id, child_pid) {
        kill_process_tree(child_pid);
    }

    let stdout = child.stdout.take().ok_or("Failed to open stdout")?;
    let stderr = child.stderr.take().ok_or("Failed to open stderr")?;

    let app_handle_out = app.clone();
    let app_handle_err = app.clone();
    let tab_id_out = tab_id.clone();
    let tab_id_err = tab_id.clone();

    let (tx_line, rx_line) = std::sync::mpsc::channel::<String>();
    let tx_line_out = tx_line.clone();
    let tx_line_err = tx_line.clone();

    let out_thread = std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::with_capacity(512);
        while let Ok(n) = reader.read_until(b'\n', &mut buf) {
            if n == 0 {
                break;
            }
            let line = decode_console_bytes(&buf);
            let _ = app_handle_out.emit(
                "build-output",
                BuildLogEvent {
                    tab_id: tab_id_out.clone(),
                    line: line.clone(),
                },
            );
            let _ = tx_line_out.send(line);
            buf.clear();
        }
    });

    let err_thread = std::thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut buf = Vec::with_capacity(512);
        while let Ok(n) = reader.read_until(b'\n', &mut buf) {
            if n == 0 {
                break;
            }
            let line = decode_console_bytes(&buf);
            let _ = app_handle_err.emit(
                "build-output",
                BuildLogEvent {
                    tab_id: tab_id_err.clone(),
                    line: line.clone(),
                },
            );
            let _ = tx_line_err.send(line);
            buf.clear();
        }
    });

    let status = child
        .wait()
        .map_err(|e| format!("Process wait error: {}", e))?;
    let _ = out_thread.join();
    let _ = err_thread.join();

    drop(tx_line);

    let mut all_lines = Vec::new();
    while let Ok(line) = rx_line.recv() {
        all_lines.push(line);
    }

    let was_cancelled = is_active_build_cancelled(&tab_id);
    let exit_code = status.code().unwrap_or(-1);
    let has_build_successful = all_lines.iter().any(|l| l.contains("BUILD SUCCESSFUL"));
    let has_build_failed = all_lines.iter().any(|l| l.contains("BUILD FAILED"));

    let is_success = !was_cancelled && status.success() && has_build_successful && !has_build_failed;

    let result_msg = if was_cancelled {
        emit_line(&app, &tab_id, "[CANCELLED] Build was cancelled by user.".to_string());
        "BUILD CANCELLED".to_string()
    } else if is_success {
        "BUILD SUCCESSFUL".to_string()
    } else {
        "BUILD FAILED".to_string()
    };

    let inspection = inspect_target_files_with_target(
        &project_path,
        &target,
        if validation.is_default_target {
            None
        } else {
            Some(validation.effective_target_path.as_str())
        },
    );

    Ok(BuildResult {
        success: is_success,
        cancelled: was_cancelled,
        exit_code: Some(exit_code),
        message: result_msg,
        build_xml_dir: build_dir.to_string_lossy().to_string(),
        target,
        properties_file: inspection.properties_file,
        base_directory: inspection.base_directory,
        default_target_path: inspection.default_target_path,
        effective_target_path: inspection.effective_target_path,
        is_default_target: inspection.is_default_target,
        bat_folder: inspection.bat_folder,
        bat_files: inspection.bat_files,
        batch_log_name: inspection.batch_log_name,
        app_log_name: inspection.app_log_name,
        log_file_path: inspection.log_file_path,
        app_log_file_path: inspection.app_log_file_path,
        log_folder_path: inspection.log_folder_path,
    })
}

/// Encode a PowerShell script string as UTF-16LE Base64 for `-EncodedCommand`.
pub fn encode_utf16le_base64(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn ps_escape_single(s: &str) -> String {
    s.replace('\'', "''")
}

/// Generate a unique `.ps1` script path in `%TEMP%`.
pub fn allocate_temp_ps1_path(prefix: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = PS_SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "{}_{}_{}_{}.ps1",
        prefix,
        std::process::id(),
        nanos,
        seq
    ))
}

/// Write a PowerShell script as UTF-8 with BOM so PowerShell 5.1 preserves non-ASCII paths accurately.
pub fn write_ps1_with_bom(path: &Path, script: &str) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(3 + script.len());
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(script.as_bytes());
    fs::write(path, &bytes).map_err(|e| {
        format!(
            "Failed to write PowerShell runner '{}': {}",
            path.display(),
            e
        )
    })
}

/// Append self-cleanup statement so a launched `.ps1` file removes itself from `%TEMP%`.
pub fn append_ps1_self_cleanup(script: &str, ps1_path: &Path) -> String {
    append_ps1_cleanup_files(script, &[ps1_path.to_path_buf()])
}

pub fn append_ps1_cleanup_files(script: &str, paths: &[PathBuf]) -> String {
    let mut out = script.trim_end().to_string();
    for p in paths {
        let safe = ps_escape_single(&p.to_string_lossy());
        out.push_str(&format!(
            "\r\ntry {{ Remove-Item -LiteralPath '{}' -Force -ErrorAction SilentlyContinue }} catch {{}}",
            safe
        ));
    }
    out.push_str("\r\n");
    out
}

/// Spawn `conhost.exe powershell.exe <args...>` so `GetConsoleWindow()` resolves cleanly,
/// with `CREATE_NEW_CONSOLE` fallback to direct `powershell.exe` if `conhost.exe` fails to start.
pub fn spawn_conhost_powershell(
    parent: &Path,
    ps_args: &[&str],
) -> Result<std::process::Child, String> {
    let mut conhost_args = Vec::with_capacity(1 + ps_args.len());
    conhost_args.push("powershell.exe");
    conhost_args.extend_from_slice(ps_args);

    // Do NOT redirect conhost.exe stdio to NUL (Stdio::null()): conhost exits immediately when stdio handles are nulled.
    match Command::new("conhost.exe")
        .args(&conhost_args)
        .current_dir(parent)
        .spawn()
    {
        Ok(child) => Ok(child),
        Err(conhost_err) => {
            #[cfg(windows)]
            {
                const CREATE_NEW_CONSOLE: u32 = 0x00000010;
                Command::new("powershell.exe")
                    .args(ps_args)
                    .current_dir(parent)
                    .creation_flags(CREATE_NEW_CONSOLE)
                    .spawn()
                    .map_err(|ps_err| {
                        format!(
                            "Failed to launch PowerShell console (conhost: {}; powershell: {})",
                            conhost_err, ps_err
                        )
                    })
            }

            #[cfg(not(windows))]
            {
                let _ = conhost_err;
                Command::new("powershell")
                    .args(ps_args)
                    .current_dir(parent)
                    .spawn()
                    .map_err(|e| e.to_string())
            }
        }
    }
}

/// Shared Win32 C# interop + Per-Monitor DPI setup + clamped monitor-centered MoveWindow preamble.
fn build_ps_win32_preamble(
    file_name: &str,
    width: u32,
    height: u32,
    monitor_anchor: Option<(i32, i32)>,
) -> String {
    let safe_file = ps_escape_single(file_name);
    let monitor_lookup_stmt = match monitor_anchor {
        Some((ax, ay)) => format!(
            r#"        $__pt = New-Object Win32Cap+POINT
        $__pt.X = {ax}
        $__pt.Y = {ay}
        $hMon = [Win32Cap]::MonitorFromPoint($__pt, 2)"#,
            ax = ax,
            ay = ay
        ),
        None => r#"        $hMon = [Win32Cap]::MonitorFromWindow($hwnd, 1)"#.to_string(),
    };

    format!(
        r#"Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public class Win32Cap {{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {{
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }}

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT {{
        public int X;
        public int Y;
    }}

    [StructLayout(LayoutKind.Sequential)]
    public struct MONITORINFO {{
        public int cbSize;
        public RECT rcMonitor;
        public RECT rcWork;
        public uint dwFlags;
    }}

    [DllImport("kernel32.dll")]
    public static extern IntPtr GetConsoleWindow();

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int nWidth, int nHeight, bool bRepaint);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();

    [DllImport("user32.dll")]
    public static extern IntPtr SetProcessDpiAwarenessContext(IntPtr dpiContext);

    [DllImport("user32.dll")]
    public static extern IntPtr MonitorFromPoint(POINT pt, uint dwFlags);

    [DllImport("user32.dll")]
    public static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);

    [DllImport("user32.dll")]
    public static extern bool GetMonitorInfoW(IntPtr hMonitor, ref MONITORINFO lpmi);

    [DllImport("dwmapi.dll")]
    public static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out RECT pvAttribute, int cbAttribute);
}}
'@
try {{ [Win32Cap]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null }} catch {{ try {{ [Win32Cap]::SetProcessDPIAware() | Out-Null }} catch {{}} }}
$Host.UI.RawUI.WindowTitle = '{safe_file}'
try {{
    $hwnd = [Win32Cap]::GetConsoleWindow()
    if ($hwnd -eq [IntPtr]::Zero) {{
        try {{ $hwnd = (Get-Process -Id $PID).MainWindowHandle }} catch {{}}
    }}
    if ($hwnd -ne [IntPtr]::Zero) {{
        $maxSize = $Host.UI.RawUI.MaxPhysicalWindowSize
        $buf = $Host.UI.RawUI.BufferSize
        $buf.Width = [Math]::Max($buf.Width, [Math]::Max($maxSize.Width, 300))
        $buf.Height = [Math]::Max($buf.Height, 3000)
        $Host.UI.RawUI.BufferSize = $buf

{monitor_lookup_stmt}
        $mi = New-Object Win32Cap+MONITORINFO
        $mi.cbSize = [System.Runtime.InteropServices.Marshal]::SizeOf($mi)
        $gotMi = ($hMon -ne [IntPtr]::Zero) -and ([Win32Cap]::GetMonitorInfoW($hMon, [ref]$mi))
        if ($gotMi -and ($mi.rcWork.Right - $mi.rcWork.Left) -gt 0 -and ($mi.rcWork.Bottom - $mi.rcWork.Top) -gt 0) {{
            $workLeft = $mi.rcWork.Left
            $workTop = $mi.rcWork.Top
            $workRight = $mi.rcWork.Right
            $workBottom = $mi.rcWork.Bottom
        }} else {{
            $primaryWa = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
            $workLeft = $primaryWa.Left
            $workTop = $primaryWa.Top
            $workRight = $primaryWa.Right
            $workBottom = $primaryWa.Bottom
        }}

        $workW = [Math]::Max(320, $workRight - $workLeft)
        $workH = [Math]::Max(240, $workBottom - $workTop)
        $targetW = [Math]::Min([Math]::Max(320, {width}), $workW)
        $targetH = [Math]::Min([Math]::Max(240, {height}), $workH)
        $x = $workLeft + [Math]::Max(0, [int](($workW - $targetW) / 2))
        $y = $workTop + [Math]::Max(0, [int](($workH - $targetH) / 2))
        [Win32Cap]::MoveWindow($hwnd, $x, $y, $targetW, $targetH, $true) | Out-Null
        Start-Sleep -Milliseconds 100

        $winSize = $Host.UI.RawUI.WindowSize
        $newBuf = $Host.UI.RawUI.BufferSize
        $newBuf.Width = $winSize.Width
        $newBuf.Height = [Math]::Max($newBuf.Height, $winSize.Height)
        $Host.UI.RawUI.BufferSize = $newBuf

        # Second pass: re-center using exact cell-snapped outer pixel size so no edge crosses monitor bounds
        $actRect = New-Object Win32Cap+RECT
        if ([Win32Cap]::GetWindowRect($hwnd, [ref]$actRect)) {{
            $actW = [Math]::Max(1, $actRect.Right - $actRect.Left)
            $actH = [Math]::Max(1, $actRect.Bottom - $actRect.Top)
            $cx = $workLeft + [int](($workW - $actW) / 2)
            $cy = $workTop + [int](($workH - $actH) / 2)
            $cx = [Math]::Max($workLeft, [Math]::Min($cx, $workRight - $actW))
            $cy = [Math]::Max($workTop, [Math]::Min($cy, $workBottom - $actH))
            [Win32Cap]::MoveWindow($hwnd, $cx, $cy, $actW, $actH, $true) | Out-Null
            Start-Sleep -Milliseconds 50
        }}
    }}
}} catch {{}}
"#,
        safe_file = safe_file,
        monitor_lookup_stmt = monitor_lookup_stmt,
        width = width,
        height = height
    )
}

fn ps_write_status_stmt(st_path: &str, expr: &str) -> String {
    let safe_st = ps_escape_single(st_path);
    format!(
        "try {{ [System.IO.File]::WriteAllText('{safe_st}', {expr}, (New-Object System.Text.UTF8Encoding($false))) }} catch {{}}",
        safe_st = safe_st,
        expr = expr
    )
}

/// Shared PowerShell bitmap capture block (clipboard copy + deterministic PNG overwrite save).
fn build_ps_capture_block(
    save_clipboard: bool,
    save_image_path: Option<&str>,
    status_file_path: Option<&str>,
) -> String {
    let clipboard_stmt = if save_clipboard {
        r#"
                for ($i = 0; $i -lt 3; $i++) {
                    try {
                        [System.Windows.Forms.Clipboard]::SetImage($finalBmp)
                        break
                    } catch {
                        Start-Sleep -Milliseconds 100
                    }
                }
"#
    } else {
        ""
    };

    let save_file_stmt = if let Some(png_path) = save_image_path {
        let safe_png = ps_escape_single(png_path);
        let status_write = status_file_path
            .map(|st| {
                format!(
                    "\n                    {}\n",
                    ps_write_status_stmt(st, "'OK'")
                )
            })
            .unwrap_or_default();
        let status_err_write = status_file_path
            .map(|st| {
                format!(
                    "\n                    {}\n",
                    ps_write_status_stmt(st, "('ERR:' + $__bh_shot_err)")
                )
            })
            .unwrap_or_default();

        format!(
            r#"
                try {{
                    $__bh_png_path = '{safe_png}'
                    $__bh_png_dir = [System.IO.Path]::GetDirectoryName($__bh_png_path)
                    if ($__bh_png_dir) {{
                        [System.IO.Directory]::CreateDirectory($__bh_png_dir) | Out-Null
                    }}
                    $__bh_fs = New-Object System.IO.FileStream($__bh_png_path, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite)
                    try {{
                        $finalBmp.Save($__bh_fs, [System.Drawing.Imaging.ImageFormat]::Png)
                        $__bh_fs.Flush()
                    }} finally {{
                        $__bh_fs.Dispose()
                    }}
                    if ([System.IO.File]::Exists($__bh_png_path) -and (Get-Item -LiteralPath $__bh_png_path).Length -gt 0) {{
                        $__bh_shot_ok = $true
                        {status_write}
                    }} else {{
                        $__bh_shot_ok = $false
                        $__bh_shot_err = 'Screenshot PNG file was empty or missing after save.'
                        {status_err_write}
                    }}
                }} catch {{
                    $__bh_shot_ok = $false
                    $__bh_shot_err = $_.Exception.Message
                    if (-not $__bh_shot_err) {{ $__bh_shot_err = [string]$_ }}
                    {status_err_write}
                }}
"#,
            safe_png = safe_png,
            status_write = status_write,
            status_err_write = status_err_write
        )
    } else {
        String::new()
    };

    let no_bmp_status_write = match (save_image_path, status_file_path) {
        (Some(_), Some(st_path)) => {
            let err_stmt = ps_write_status_stmt(st_path, "('ERR:' + $__bh_shot_err)");
            format!(
                r#"
    if (-not $__bh_shot_ok -and [string]::IsNullOrEmpty($__bh_shot_err)) {{
        $__bh_shot_err = 'Failed to capture console window bitmap.'
    }}
    if (-not $__bh_shot_ok) {{
        {err_stmt}
    }}
"#,
                err_stmt = err_stmt
            )
        }
        (Some(_), None) => r#"
    if (-not $__bh_shot_ok -and [string]::IsNullOrEmpty($__bh_shot_err)) {
        $__bh_shot_err = 'Failed to capture console window bitmap.'
    }
"#
        .to_string(),
        _ => String::new(),
    };

    let catch_status_write = if let (Some(_), Some(st_path)) = (save_image_path, status_file_path) {
        format!(
            "\n    {}\n",
            ps_write_status_stmt(st_path, "('ERR:' + $__bh_shot_err)")
        )
    } else {
        String::new()
    };

    format!(
        r#"
$__bh_shot_ok = $false
$__bh_shot_err = ''
try {{
    Start-Sleep -Milliseconds 300
    $hwnd = [Win32Cap]::GetConsoleWindow()
    if ($hwnd -eq [IntPtr]::Zero) {{
        try {{ $hwnd = (Get-Process -Id $PID).MainWindowHandle }} catch {{}}
    }}
    if ($hwnd -ne [IntPtr]::Zero) {{
        if ([Win32Cap]::IsIconic($hwnd)) {{
            [Win32Cap]::ShowWindow($hwnd, 9) | Out-Null
            Start-Sleep -Milliseconds 150
        }}

        $winRect = New-Object Win32Cap+RECT
        [Win32Cap]::GetWindowRect($hwnd, [ref]$winRect) | Out-Null
        $fullW = $winRect.Right - $winRect.Left
        $fullH = $winRect.Bottom - $winRect.Top

        $dwmRect = New-Object Win32Cap+RECT
        $hr = [Win32Cap]::DwmGetWindowAttribute($hwnd, 9, [ref]$dwmRect, [System.Runtime.InteropServices.Marshal]::SizeOf($dwmRect))
        if ($hr -eq 0 -and ($dwmRect.Right - $dwmRect.Left) -gt 0 -and ($dwmRect.Bottom - $dwmRect.Top) -gt 0) {{
            $capRect = $dwmRect
        }} else {{
            $capRect = $winRect
        }}

        $capW = $capRect.Right - $capRect.Left
        $capH = $capRect.Bottom - $capRect.Top

        if ($fullW -gt 0 -and $fullH -gt 0 -and $capW -gt 0 -and $capH -gt 0) {{
            $finalBmp = $null
            foreach ($pwFlags in @(2, 0)) {{
                $tmpBmp = New-Object System.Drawing.Bitmap($fullW, $fullH)
                $tmpG = [System.Drawing.Graphics]::FromImage($tmpBmp)
                $hdc = $tmpG.GetHdc()
                $pwOk = $false
                try {{
                    $pwOk = [Win32Cap]::PrintWindow($hwnd, $hdc, [uint32]$pwFlags)
                }} finally {{
                    $tmpG.ReleaseHdc($hdc)
                    $tmpG.Dispose()
                }}

                if ($pwOk) {{
                    $cropX = [Math]::Max(0, $capRect.Left - $winRect.Left)
                    $cropY = [Math]::Max(0, $capRect.Top - $winRect.Top)
                    $cropW = [Math]::Min($capW, $fullW - $cropX)
                    $cropH = [Math]::Min($capH, $fullH - $cropY)
                    if ($cropW -gt 0 -and $cropH -gt 0) {{
                        $pts = @(
                            @([Math]::Min($fullW - 1, $cropX + 20), [Math]::Min($fullH - 1, $cropY + 12)),
                            @([Math]::Min($fullW - 1, $cropX + [int]($cropW / 2)), [Math]::Min($fullH - 1, $cropY + [int]($cropH / 2))),
                            @([Math]::Min($fullW - 1, $cropX + [int]($cropW / 3)), [Math]::Min($fullH - 1, $cropY + [int]($cropH / 3))),
                            @([Math]::Min($fullW - 1, $cropX + [int](($cropW * 2) / 3)), [Math]::Min($fullH - 1, $cropY + [int]($cropH / 2))),
                            @([Math]::Min($fullW - 1, $cropX + $cropW - 20), [Math]::Min($fullH - 1, $cropY + $cropH - 20))
                        )
                        $hasContent = $false
                        foreach ($pt in $pts) {{
                            $px = $tmpBmp.GetPixel([Math]::Max(0, $pt[0]), [Math]::Max(0, $pt[1]))
                            if ($px.A -ne 0 -or $px.R -ne 0 -or $px.G -ne 0 -or $px.B -ne 0) {{
                                $hasContent = $true
                                break
                            }}
                        }}
                        if ($hasContent) {{
                            $finalBmp = New-Object System.Drawing.Bitmap($cropW, $cropH)
                            $fg = [System.Drawing.Graphics]::FromImage($finalBmp)
                            $srcRect = New-Object System.Drawing.Rectangle($cropX, $cropY, $cropW, $cropH)
                            $dstRect = New-Object System.Drawing.Rectangle(0, 0, $cropW, $cropH)
                            $fg.DrawImage($tmpBmp, $dstRect, $srcRect, [System.Drawing.GraphicsUnit]::Pixel)
                            $fg.Dispose()
                        }}
                    }}
                }}
                $tmpBmp.Dispose()
                if ($null -ne $finalBmp) {{ break }}
            }}

            if ($null -eq $finalBmp) {{
                [Win32Cap]::SetForegroundWindow($hwnd) | Out-Null
                Start-Sleep -Milliseconds 150
                $finalBmp = New-Object System.Drawing.Bitmap($capW, $capH)
                $sg = [System.Drawing.Graphics]::FromImage($finalBmp)
                $sz = New-Object System.Drawing.Size($capW, $capH)
                $sg.CopyFromScreen($capRect.Left, $capRect.Top, 0, 0, $sz, [System.Drawing.CopyPixelOperation]::SourceCopy)
                $sg.Dispose()
            }}

            if ($null -ne $finalBmp) {{
                {clipboard_stmt}
                {save_file_stmt}
                $finalBmp.Dispose()
            }}
        }} else {{
            $__bh_shot_err = "Invalid window dimensions ($fullW x $fullH) for screenshot capture."
        }}
    }} else {{
        $__bh_shot_err = 'Console window handle (HWND) is unavailable for screenshot capture.'
    }}
    {no_bmp_status_write}
}} catch {{
    $__bh_shot_err = $_.Exception.Message
    if (-not $__bh_shot_err) {{ $__bh_shot_err = [string]$_ }}
    {catch_status_write}
}}
"#,
        clipboard_stmt = clipboard_stmt,
        save_file_stmt = save_file_stmt,
        no_bmp_status_write = no_bmp_status_write,
        catch_status_write = catch_status_write
    )
}

fn build_ps_meta_write_block(meta_file_path: &str) -> String {
    let safe_meta = ps_escape_single(meta_file_path);
    format!(
        r#"try {{
    $__metaObj = @{{
        completed = $true
        exit_code = $__bh_exit
        screenshot_saved = [bool]$__bh_shot_ok
        screenshot_error = if ($__bh_shot_ok -or [string]::IsNullOrEmpty($__bh_shot_err)) {{ $null }} else {{ $__bh_shot_err }}
    }}
    $__json = $__metaObj | ConvertTo-Json -Compress
    $__sb = New-Object System.Text.StringBuilder
    foreach ($__ch in $__json.ToCharArray()) {{
        $__code = [int][char]$__ch
        if ($__code -le 127) {{
            [void]$__sb.Append($__ch)
        }} else {{
            [void]$__sb.AppendFormat('\u{{0:x4}}', $__code)
        }}
    }}
    [System.IO.File]::WriteAllText('{safe_meta}', $__sb.ToString(), [System.Text.Encoding]::ASCII)
}} catch {{}}"#,
        safe_meta = safe_meta
    )
}

/// Build PowerShell script to center/resize console, run `.\<file_name>`, capture optional screenshot, and report metadata.
pub fn build_powershell_run_script(
    parent_dir: &str,
    file_name: &str,
    setting: &crate::modules::app_config::UserSetting,
    save_image_path: Option<&str>,
    meta_file_path: Option<&str>,
) -> String {
    build_powershell_run_script_on_monitor(
        parent_dir,
        file_name,
        setting,
        save_image_path,
        meta_file_path,
        None,
    )
}

/// Monitor-aware PowerShell runner script builder for individual BAT execution.
pub fn build_powershell_run_script_on_monitor(
    parent_dir: &str,
    file_name: &str,
    setting: &crate::modules::app_config::UserSetting,
    save_image_path: Option<&str>,
    meta_file_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
) -> String {
    build_powershell_run_script_on_monitor_with_exec(
        parent_dir,
        file_name,
        None,
        setting,
        save_image_path,
        None,
        meta_file_path,
        monitor_anchor,
    )
}

fn build_powershell_run_script_on_monitor_with_exec(
    parent_dir: &str,
    file_name: &str,
    exec_path_override: Option<&Path>,
    setting: &crate::modules::app_config::UserSetting,
    save_image_path: Option<&str>,
    out_file_path: Option<&str>,
    meta_file_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
) -> String {
    let safe_dir = ps_escape_single(parent_dir);
    let safe_file = ps_escape_single(file_name);
    let exec_target = exec_path_override
        .map(|p| ps_escape_single(&p.to_string_lossy()))
        .unwrap_or_else(|| format!(".\\{}", safe_file));
    let preamble = build_ps_win32_preamble(
        file_name,
        setting.ps_window_width,
        setting.ps_window_height,
        monitor_anchor,
    );

    let need_capture = setting.auto_capture_clipboard || save_image_path.is_some();
    let capture_block = if need_capture {
        build_ps_capture_block(setting.auto_capture_clipboard, save_image_path, None)
    } else {
        "$__bh_shot_ok = $false\n$__bh_shot_err = ''".to_string()
    };

    let (exec_block, out_write_block) = if let Some(out_path) = out_file_path {
        let safe_out = ps_escape_single(out_path);
        (
            format!(
                r#"$__bh_lines = New-Object System.Collections.Generic.List[string]
try {{
    & '{exec_target}' 2>&1 | ForEach-Object {{
        $__s = $_.ToString()
        $__bh_lines.Add($__s)
        Write-Host $__s
    }}
    if ($null -ne $LASTEXITCODE) {{
        $__bh_exit = [int]$LASTEXITCODE
    }} elseif (-not $?) {{
        $__bh_exit = 1
    }}
}} catch {{
    $__errLine = $_.Exception.Message
    if ($__errLine) {{
        $__bh_lines.Add($__errLine)
        Write-Host $__errLine -ForegroundColor Red
    }}
    $__bh_exit = 1
}}"#,
                exec_target = exec_target
            ),
            format!(
                "try {{\n    [System.IO.File]::WriteAllLines('{safe_out}', $__bh_lines, (New-Object System.Text.UTF8Encoding($false)))\n}} catch {{}}",
                safe_out = safe_out
            ),
        )
    } else {
        (
            format!(
                r#"try {{
    & '{exec_target}'
    if ($null -ne $LASTEXITCODE) {{
        $__bh_exit = [int]$LASTEXITCODE
    }} elseif (-not $?) {{
        $__bh_exit = 1
    }}
}} catch {{
    $__bh_exit = 1
    Write-Host $_.Exception.Message -ForegroundColor Red
}}"#,
                exec_target = exec_target
            ),
            String::new(),
        )
    };

    let meta_block = meta_file_path
        .map(build_ps_meta_write_block)
        .unwrap_or_default();

    let prompt_hook = if need_capture || meta_file_path.is_some() {
        r#"$global:__bh_cap_done = $false
function global:prompt {
    $p = 'PS ' + (Get-Location).Path + '>'
    if (-not $global:__bh_cap_done) {
        $global:__bh_cap_done = $true
        return ' '
    }
    return ($p + ' ')
}"#
    } else {
        ""
    };

    format!(
        r#"{preamble}
Set-Location -LiteralPath '{safe_dir}'
Clear-Host
Write-Host ('PS ' + (Get-Location).Path + '> .\{safe_file}')
$__bh_exit = 0
$__bh_shot_ok = $false
$__bh_shot_err = ''
$global:LASTEXITCODE = 0
{exec_block}
Write-Host -NoNewline ('PS ' + (Get-Location).Path + '>')
{capture_block}
{out_write_block}
{meta_block}
{prompt_hook}
"#,
        preamble = preamble,
        safe_file = safe_file,
        safe_dir = safe_dir,
        exec_block = exec_block,
        capture_block = capture_block,
        out_write_block = out_write_block,
        meta_block = meta_block,
        prompt_hook = prompt_hook
    )
}

/// Build sequential PowerShell script for Group Run All with Auto Save Image PNG capture.
pub fn build_powershell_group_step_script(
    parent_dir: &str,
    file_name: &str,
    setting: &crate::modules::app_config::UserSetting,
    save_image_path: &str,
    out_file_path: &str,
    meta_file_path: &str,
) -> String {
    build_powershell_group_step_script_on_monitor(
        parent_dir,
        file_name,
        setting,
        save_image_path,
        out_file_path,
        meta_file_path,
        None,
    )
}

/// Monitor-aware PowerShell script builder for sequential Group Run All steps.
pub fn build_powershell_group_step_script_on_monitor(
    parent_dir: &str,
    file_name: &str,
    setting: &crate::modules::app_config::UserSetting,
    save_image_path: &str,
    out_file_path: &str,
    meta_file_path: &str,
    monitor_anchor: Option<(i32, i32)>,
) -> String {
    build_powershell_group_step_script_on_monitor_with_exec(
        parent_dir,
        file_name,
        None,
        setting,
        save_image_path,
        out_file_path,
        meta_file_path,
        monitor_anchor,
    )
}

fn build_powershell_group_step_script_on_monitor_with_exec(
    parent_dir: &str,
    file_name: &str,
    exec_path_override: Option<&Path>,
    setting: &crate::modules::app_config::UserSetting,
    save_image_path: &str,
    out_file_path: &str,
    meta_file_path: &str,
    monitor_anchor: Option<(i32, i32)>,
) -> String {
    let safe_dir = ps_escape_single(parent_dir);
    let safe_file = ps_escape_single(file_name);
    let exec_target = exec_path_override
        .map(|p| ps_escape_single(&p.to_string_lossy()))
        .unwrap_or_else(|| format!(".\\{}", safe_file));
    let safe_out = ps_escape_single(out_file_path);
    let preamble = build_ps_win32_preamble(
        file_name,
        setting.ps_window_width,
        setting.ps_window_height,
        monitor_anchor,
    );
    let capture_block =
        build_ps_capture_block(setting.auto_capture_clipboard, Some(save_image_path), None);
    let meta_block = build_ps_meta_write_block(meta_file_path);

    format!(
        r#"{preamble}
Set-Location -LiteralPath '{safe_dir}'
Clear-Host
$__bh_lines = New-Object System.Collections.Generic.List[string]
Write-Host ('PS ' + (Get-Location).Path + '> .\{safe_file}')
$__bh_exit = 0
$global:LASTEXITCODE = 0
try {{
    & '{exec_target}' 2>&1 | ForEach-Object {{
        $__s = $_.ToString()
        $__bh_lines.Add($__s)
        Write-Host $__s
    }}
    if ($null -ne $LASTEXITCODE) {{
        $__bh_exit = [int]$LASTEXITCODE
    }} elseif (-not $?) {{
        $__bh_exit = 1
    }}
}} catch {{
    $__errLine = $_.Exception.Message
    if ($__errLine) {{ $__bh_lines.Add($__errLine) }}
    $__bh_exit = 1
}}
Write-Host -NoNewline ('PS ' + (Get-Location).Path + '>')
{capture_block}
try {{
    [System.IO.File]::WriteAllLines('{safe_out}', $__bh_lines, (New-Object System.Text.UTF8Encoding($false)))
}} catch {{}}
{meta_block}
"#,
        preamble = preamble,
        safe_dir = safe_dir,
        safe_file = safe_file,
        exec_target = exec_target,
        capture_block = capture_block,
        safe_out = safe_out,
        meta_block = meta_block
    )
}

#[derive(Debug, Deserialize)]
struct GroupPsMeta {
    #[serde(default)]
    completed: Option<bool>,
    exit_code: Option<i32>,
    screenshot_saved: bool,
    screenshot_error: Option<String>,
}

fn is_command_echo_prompt_line(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    // Skip PowerShell command prompt echo lines like `PS C:\dir> ...`
    if let Some(after_ps) = trimmed.strip_prefix("PS ") {
        let ab = after_ps.as_bytes();
        if ab.len() >= 3 && ab[0].is_ascii_alphabetic() && ab[1] == b':' && after_ps.contains('>') {
            return true;
        }
    }
    // Skip Windows CMD echoed command lines like `C:\path\to\dir>if errorlevel 1 echo ERROR`
    if bytes.len() >= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        if let Some(gt_idx) = trimmed.find('>') {
            let after_gt = trimmed[gt_idx + 1..].trim();
            if !after_gt.is_empty() {
                return true;
            }
        }
    }
    false
}

fn truncate_error_snippet(line: &str) -> String {
    let clean = line.trim();
    if clean.chars().count() <= 180 {
        return clean.to_string();
    }
    let prefix: String = clean.chars().take(177).collect();
    format!("{}...", prefix)
}

fn is_benign_error_summary_line(lower: &str) -> bool {
    lower.contains("0 error")
        || lower.contains("errors: 0")
        || lower.contains("errors=0")
        || lower.contains("error_count=0")
        || lower.contains("errorlevel=0")
        || lower.contains("no error")
        || lower.contains("without error")
}

/// Detect abnormal runtime, CMD, or JVM errors inside captured batch execution output.
pub fn detect_abnormal_bat_output(stdout: &str, stderr: &str) -> Option<String> {
    const FATAL_SUBSTRINGS: &[&str] = &[
        "the input line is too long",
        "\u{5165}\u{529b}\u{884c}\u{304c}\u{9577}\u{3059}\u{304e}\u{307e}\u{3059}",
        "is not recognized as an internal or external command",
        "\u{5185}\u{90e8}\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{307e}\u{305f}\u{306f}\u{5916}\u{90e8}\u{30b3}\u{30de}\u{30f3}\u{30c9}",
        "the syntax of the command is incorrect",
        "\u{30b3}\u{30de}\u{30f3}\u{30c9}\u{306e}\u{69cb}\u{6587}\u{304c}\u{8aa4}\u{3063}\u{3066}\u{3044}\u{307e}\u{3059}",
        "the system cannot find the path specified",
        "\u{6307}\u{5b9a}\u{3055}\u{308c}\u{305f}\u{30d1}\u{30b9}\u{304c}\u{898b}\u{3064}\u{304b}\u{308a}\u{307e}\u{305b}\u{3093}",
        "the system cannot find the file specified",
        "\u{6307}\u{5b9a}\u{3055}\u{308c}\u{305f}\u{30d5}\u{30a1}\u{30a4}\u{30eb}\u{304c}\u{898b}\u{3064}\u{304b}\u{308a}\u{307e}\u{305b}\u{3093}",
        "the filename, directory name, or volume label syntax is incorrect",
        "cannot find the batch label specified",
        "was unexpected at this time",
        "the process cannot access the file because it is being used by another process",
        "terminate batch job",
        "\u{30d0}\u{30c3}\u{30c1} \u{30b8}\u{30e7}\u{30d6}\u{3092}\u{7d42}\u{4e86}\u{3057}\u{307e}\u{3059}\u{304b}",
        "error: could not find or load main class",
        "error: a jni error has occurred",
        "error: invalid or corrupt jarfile",
        "error: unable to access jarfile",
        "error occurred during initialization of vm",
        "unrecognized option:",
        "unrecognized vm option",
        "exception in thread \"",
        "caused by: java.",
        "caused by: javax.",
        "caused by: jakarta.",
        "caused by: org.",
        "caused by: com.",
        "caused by: jp.",
        "java.lang.noclassdeffounderror",
        "java.lang.classnotfoundexception",
        "java.lang.outofmemoryerror",
        "java.lang.stackoverflowerror",
        "java.lang.unsupportedclassversionerror",
        "java.lang.nullpointerexception",
        "java.lang.illegalargumentexception",
        "java.lang.illegalstateexception",
        "java.lang.runtimeexception",
        "java.sql.sqlexception",
        "org.postgresql.util.psqlexception",
        "com.microsoft.sqlserver.jdbc.sqlserverexception",
        "oracle.jdbc.oracledatabaseexception",
        "log4j:error",
        "build failed",
        "\u{7570}\u{5e38}\u{7d42}\u{4e86}",
    ];

    for raw_line in stdout.lines().chain(stderr.lines()) {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || is_command_echo_prompt_line(trimmed) {
            continue;
        }
        let lower = trimmed.to_lowercase();

        if lower == "access is denied."
            || lower == "\u{30a2}\u{30af}\u{30bb}\u{30b9}\u{304c}\u{62d2}\u{5426}\u{3055}\u{308c}\u{307e}\u{3057}\u{305f}\u{3002}"
        {
            return Some(truncate_error_snippet(trimmed));
        }

        if FATAL_SUBSTRINGS.iter().any(|pat| lower.contains(pat)) {
            return Some(truncate_error_snippet(trimmed));
        }

        if lower.contains("[fatal]")
            || lower.contains(" fatal ")
            || lower.starts_with("fatal:")
            || lower.starts_with("fatal ")
        {
            return Some(truncate_error_snippet(trimmed));
        }

        if lower.contains(" abend") || lower.starts_with("abend") {
            return Some(truncate_error_snippet(trimmed));
        }

        if (lower.contains("[error]")
            || lower.starts_with("error:")
            || lower.starts_with("error ")
            || lower.contains(" error "))
            && !is_benign_error_summary_line(&lower)
        {
            return Some(truncate_error_snippet(trimmed));
        }
    }

    None
}

/// Evaluate whether a batch run succeeded based on clean completion, exit code, and output inspection.
pub fn evaluate_bat_execution_outcome(
    completed_cleanly: bool,
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> (bool, Option<String>) {
    if !completed_cleanly {
        return (
            false,
            Some(
                "Batch execution interrupted or console window closed before completion."
                    .to_string(),
            ),
        );
    }

    let abnormal = detect_abnormal_bat_output(stdout, stderr);
    if exit_code != Some(0) {
        let base = format!(
            "Exited with code {}",
            exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".to_string())
        );
        return match abnormal {
            Some(detail) => (false, Some(format!("{} ({})", base, detail))),
            None => (false, Some(base)),
        };
    }

    if let Some(detail) = abnormal {
        return (
            false,
            Some(format!("Abnormal output detected: {}", detail)),
        );
    }

    (true, None)
}

/// Launch a `.bat` file in a dedicated Win32 console PowerShell window (`.\<file.bat>`).
pub fn execute_bat_in_powershell(
    app: Option<AppHandle>,
    tab_id: Option<&str>,
    path: &str,
    project_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
) -> Result<BatLaunchResult, String> {
    execute_bat_in_powershell_with_mode(app, tab_id, path, project_path, monitor_anchor, None, None)
}

/// Mode-aware individual `.bat` launcher supporting Dev Mode temporary `setPath` wrapper execution.
pub fn execute_bat_in_powershell_with_mode(
    app: Option<AppHandle>,
    tab_id: Option<&str>,
    path: &str,
    project_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
    mode: Option<&str>,
    java_home: Option<&str>,
) -> Result<BatLaunchResult, String> {
    let setting = crate::modules::app_config::load_user_setting();
    execute_bat_in_powershell_with_setting_and_mode(
        app,
        tab_id,
        path,
        project_path,
        &setting,
        monitor_anchor,
        mode,
        java_home,
    )
}

/// Parameterized `.bat` launcher for deterministic testing and live execution.
pub fn execute_bat_in_powershell_with_setting(
    app: Option<AppHandle>,
    tab_id: Option<&str>,
    path: &str,
    project_path: Option<&str>,
    setting: &crate::modules::app_config::UserSetting,
    monitor_anchor: Option<(i32, i32)>,
) -> Result<BatLaunchResult, String> {
    execute_bat_in_powershell_with_setting_and_mode(
        app,
        tab_id,
        path,
        project_path,
        setting,
        monitor_anchor,
        None,
        None,
    )
}

pub fn execute_bat_in_powershell_with_setting_and_mode(
    app: Option<AppHandle>,
    tab_id: Option<&str>,
    path: &str,
    project_path: Option<&str>,
    setting: &crate::modules::app_config::UserSetting,
    monitor_anchor: Option<(i32, i32)>,
    mode: Option<&str>,
    java_home: Option<&str>,
) -> Result<BatLaunchResult, String> {
    let clean_path = path.trim().trim_matches('"').replace('/', "\\");
    let p = Path::new(&clean_path);
    if !p.is_file() {
        return Err(format!("File does not exist: {}", clean_path));
    }
    let parent = p.parent().unwrap_or(p);
    let parent_str = parent.to_string_lossy().to_string();
    let file_name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "Invalid batch file name".to_string())?;

    let dev_prep = if is_dev_mode(mode) {
        let proj_str = project_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Please select a Dev project directory before running.".to_string())?;
        Some(prepare_dev_bat_wrapper(p, proj_str, java_home)?)
    } else {
        None
    };

    let mut planned_png: Option<String> = None;
    let mut screenshot_error: Option<String> = None;

    if setting.auto_save_image {
        let target_png = crate::modules::app_config::resolve_screenshot_output_path(
            setting,
            project_path,
            &clean_path,
        );
        let parent_dir = target_png.parent().unwrap_or_else(|| Path::new("."));
        match crate::modules::app_config::validate_writable_directory(parent_dir) {
            Ok(()) => {
                planned_png = Some(target_png.to_string_lossy().replace('/', "\\"));
            }
            Err(e) => {
                screenshot_error = Some(e);
            }
        }
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = PS_SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let out_file_path = std::env::temp_dir().join(format!(
        "bh_single_out_{}_{}_{}.txt",
        std::process::id(),
        nanos,
        seq
    ));
    let out_file_str = out_file_path.to_string_lossy().to_string();
    let meta_file_path = std::env::temp_dir().join(format!(
        "bh_single_meta_{}_{}_{}.json",
        std::process::id(),
        nanos,
        seq
    ));
    let meta_file_str = meta_file_path.to_string_lossy().to_string();

    let base_script = build_powershell_run_script_on_monitor_with_exec(
        &parent_str,
        &file_name,
        dev_prep.as_ref().map(|d| d.wrapper_bat.as_path()),
        setting,
        planned_png.as_deref(),
        Some(&out_file_str),
        Some(&meta_file_str),
        monitor_anchor,
    );
    let ps1_path = allocate_temp_ps1_path("bh_bat_run");
    let mut cleanup_paths = vec![ps1_path.clone()];
    let dev_temp_files = dev_prep.map(|d| d.temp_files).unwrap_or_default();
    cleanup_paths.extend(dev_temp_files.iter().cloned());
    let full_script = append_ps1_cleanup_files(&base_script, &cleanup_paths);
    if let Err(e) = write_ps1_with_bom(&ps1_path, &full_script) {
        for f in &dev_temp_files {
            let _ = fs::remove_file(f);
        }
        let _ = fs::remove_file(&out_file_path);
        let _ = fs::remove_file(&meta_file_path);
        return Err(e);
    }

    let ps1_str = ps1_path.to_string_lossy().to_string();
    let mut child = match spawn_conhost_powershell(
        parent,
        &[
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-NoExit",
            "-STA",
            "-File",
            &ps1_str,
        ],
    ) {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(&ps1_path);
            let _ = fs::remove_file(&out_file_path);
            let _ = fs::remove_file(&meta_file_path);
            for f in &dev_temp_files {
                let _ = fs::remove_file(f);
            }
            return Err(e);
        }
    };

    if let Some(app_handle) = app {
        let bat_name_clone = file_name.clone();
        let path_clone = clean_path.clone();
        let tab_id_clone = tab_id.unwrap_or_default().to_string();
        let planned_png_clone = planned_png.clone();
        let initial_shot_err = screenshot_error.clone();
        let auto_save_on = setting.auto_save_image;

        std::thread::spawn(move || {
            let _dev_cleanup = TempFilesGuard {
                files: dev_temp_files,
            };
            let max_wait = std::time::Duration::from_secs(600);
            let start = std::time::Instant::now();
            let mut exited_grace_checks = 0u8;

            while start.elapsed() < max_wait {
                if meta_file_path.is_file() {
                    if let Ok(raw) = fs::read_to_string(&meta_file_path) {
                        let captured_out = fs::read_to_string(&out_file_path)
                            .unwrap_or_default()
                            .trim_start_matches('\u{feff}')
                            .to_string();
                        let _ = fs::remove_file(&out_file_path);
                        let _ = fs::remove_file(&meta_file_path);
                        let clean_json = raw.trim_start_matches('\u{feff}').trim();
                        let parsed = serde_json::from_str::<GroupPsMeta>(clean_json).ok();
                        let completed_cleanly = parsed
                            .as_ref()
                            .map(|m| m.completed.unwrap_or(true))
                            .unwrap_or(false);
                        let exit_code = parsed.as_ref().and_then(|m| m.exit_code);
                        let (success, error_message) = evaluate_bat_execution_outcome(
                            completed_cleanly,
                            exit_code,
                            &captured_out,
                            "",
                        );

                        let (shot_saved, shot_err) = if let Some(ref png_dest) = planned_png_clone {
                            let file_non_empty =
                                fs::metadata(png_dest).map(|m| m.len() > 0).unwrap_or(false);
                            match parsed {
                                Some(ref m) => {
                                    let saved = m.screenshot_saved && file_non_empty;
                                    let err = m.screenshot_error.clone().or_else(|| {
                                        if auto_save_on && !saved {
                                            Some(
                                                "Screenshot capture did not produce a valid PNG file."
                                                    .to_string(),
                                            )
                                        } else {
                                            None
                                        }
                                    });
                                    (saved, err)
                                }
                                None => (
                                    file_non_empty,
                                    if !file_non_empty {
                                        Some("Screenshot metadata could not be parsed.".to_string())
                                    } else {
                                        None
                                    },
                                ),
                            }
                        } else {
                            (false, initial_shot_err.clone())
                        };

                        let _ = app_handle.emit_to(
                            "main",
                            "bat-execution-finished",
                            BatExecutionFinishedEvent {
                                tab_id: tab_id_clone,
                                path: path_clone,
                                bat_name: bat_name_clone,
                                success,
                                exit_code,
                                error_message,
                                screenshot_saved: shot_saved,
                                screenshot_path: planned_png_clone,
                                screenshot_error: shot_err,
                            },
                        );
                        return;
                    }
                }

                if let Ok(Some(exit_status)) = child.try_wait() {
                    exited_grace_checks += 1;
                    if exited_grace_checks >= 4 {
                        let captured_out = fs::read_to_string(&out_file_path)
                            .unwrap_or_default()
                            .trim_start_matches('\u{feff}')
                            .to_string();
                        let _ = fs::remove_file(&out_file_path);
                        let _ = fs::remove_file(&meta_file_path);
                        let exit_code = exit_status.code().filter(|&c| c != 0);
                        let (success, error_message) = evaluate_bat_execution_outcome(
                            false,
                            exit_code,
                            &captured_out,
                            "",
                        );
                        let shot_err = if planned_png_clone.is_some() {
                            Some("PowerShell runner closed before batch completion.".to_string())
                        } else {
                            initial_shot_err
                        };
                        let _ = app_handle.emit_to(
                            "main",
                            "bat-execution-finished",
                            BatExecutionFinishedEvent {
                                tab_id: tab_id_clone,
                                path: path_clone,
                                bat_name: bat_name_clone,
                                success,
                                exit_code,
                                error_message,
                                screenshot_saved: false,
                                screenshot_path: planned_png_clone,
                                screenshot_error: shot_err,
                            },
                        );
                        return;
                    }
                }

                std::thread::sleep(std::time::Duration::from_millis(200));
            }

            let _ = fs::remove_file(&out_file_path);
            let _ = fs::remove_file(&meta_file_path);
            let _ = app_handle.emit_to(
                "main",
                "bat-execution-finished",
                BatExecutionFinishedEvent {
                    tab_id: tab_id_clone,
                    path: path_clone,
                    bat_name: bat_name_clone,
                    success: false,
                    exit_code: None,
                    error_message: Some(
                        "Batch execution timed out waiting for completion.".to_string(),
                    ),
                    screenshot_saved: false,
                    screenshot_path: planned_png_clone,
                    screenshot_error: initial_shot_err,
                },
            );
        });
    } else {
        let _ = fs::remove_file(&out_file_path);
        let _ = fs::remove_file(&meta_file_path);
    }

    Ok(BatLaunchResult {
        launched: true,
        screenshot_path: planned_png,
        screenshot_error,
    })
}

fn make_cancelled_step_result(
    clean_path: String,
    name: String,
    duration_ms: u64,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
    screenshot_path: Option<String>,
) -> BatGroupStepResult {
    BatGroupStepResult {
        path: clean_path,
        name,
        success: false,
        cancelled: true,
        exit_code,
        duration_ms,
        stdout,
        stderr,
        error_message: Some("Cancelled by user".to_string()),
        screenshot_path,
        screenshot_saved: false,
        screenshot_error: None,
    }
}

fn run_hidden_bat_cmd(
    clean_path: &str,
    name: &str,
    exec_target_str: &str,
    parent: &Path,
    start: std::time::Instant,
    screenshot_path: Option<String>,
    screenshot_error: Option<String>,
    run_id: Option<&str>,
) -> BatGroupStepResult {
    if is_group_run_cancelled(run_id) {
        return make_cancelled_step_result(
            clean_path.to_string(),
            name.to_string(),
            start.elapsed().as_millis() as u64,
            None,
            String::new(),
            String::new(),
            screenshot_path,
        );
    }

    #[cfg(windows)]
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/c", exec_target_str]);
    cmd.current_dir(parent);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    match cmd.spawn() {
        Ok(mut child) => {
            let stdout_pipe = child.stdout.take();
            let stderr_pipe = child.stderr.take();
            let _pid_guard = attach_group_step_pid(run_id, child.id());

            let out_handle = std::thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut p) = stdout_pipe {
                    let _ = p.read_to_end(&mut buf);
                }
                buf
            });
            let err_handle = std::thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut p) = stderr_pipe {
                    let _ = p.read_to_end(&mut buf);
                }
                buf
            });

            let wait_res = child.wait();
            let out_bytes = out_handle.join().unwrap_or_default();
            let err_bytes = err_handle.join().unwrap_or_default();
            drop(_pid_guard);

            let (stdout, _) = detect_and_decode_text(&out_bytes);
            let (stderr, _) = detect_and_decode_text(&err_bytes);
            let wait_ok = wait_res.is_ok();
            let exit_code = wait_res.ok().and_then(|s| s.code());

            if is_group_run_cancelled(run_id) {
                return make_cancelled_step_result(
                    clean_path.to_string(),
                    name.to_string(),
                    start.elapsed().as_millis() as u64,
                    exit_code,
                    stdout,
                    stderr,
                    screenshot_path,
                );
            }

            let (success, error_message) =
                evaluate_bat_execution_outcome(wait_ok, exit_code, &stdout, &stderr);

            BatGroupStepResult {
                path: clean_path.to_string(),
                name: name.to_string(),
                success,
                cancelled: false,
                exit_code,
                duration_ms: start.elapsed().as_millis() as u64,
                stdout,
                stderr,
                error_message,
                screenshot_path,
                screenshot_saved: false,
                screenshot_error,
            }
        }
        Err(e) => {
            if is_group_run_cancelled(run_id) {
                return make_cancelled_step_result(
                    clean_path.to_string(),
                    name.to_string(),
                    start.elapsed().as_millis() as u64,
                    None,
                    String::new(),
                    String::new(),
                    screenshot_path,
                );
            }
            let err_msg = format!("Failed to execute '{}': {}", name, e);
            BatGroupStepResult {
                path: clean_path.to_string(),
                name: name.to_string(),
                success: false,
                cancelled: false,
                exit_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
                stdout: String::new(),
                stderr: String::new(),
                error_message: Some(err_msg),
                screenshot_path,
                screenshot_saved: false,
                screenshot_error,
            }
        }
    }
}

/// Execute a single `.bat` script sequentially and capture stdout/stderr/exit status (plus Auto Save Image if enabled).
pub fn execute_bat_group_step(
    path: &str,
    project_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
) -> BatGroupStepResult {
    execute_bat_group_step_cancellable(path, project_path, monitor_anchor, None)
}

/// Execute a single `.bat` script sequentially with optional group-run cancellation session tracking.
pub fn execute_bat_group_step_cancellable(
    path: &str,
    project_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
    run_id: Option<&str>,
) -> BatGroupStepResult {
    execute_bat_group_step_with_mode_cancellable(path, project_path, monitor_anchor, run_id, None, None)
}

/// Mode-aware sequential `.bat` step executor supporting Dev Mode temporary `setPath` wrappers.
pub fn execute_bat_group_step_with_mode_cancellable(
    path: &str,
    project_path: Option<&str>,
    monitor_anchor: Option<(i32, i32)>,
    run_id: Option<&str>,
    mode: Option<&str>,
    java_home: Option<&str>,
) -> BatGroupStepResult {
    let setting = crate::modules::app_config::load_user_setting();
    execute_bat_group_step_with_setting_on_monitor_and_mode_cancellable(
        path,
        project_path,
        &setting,
        monitor_anchor,
        run_id,
        mode,
        java_home,
    )
}

/// Core sequential `.bat` step executor parameterized by `UserSetting` for clean testability.
pub fn execute_bat_group_step_with_setting(
    path: &str,
    project_path: Option<&str>,
    setting: &crate::modules::app_config::UserSetting,
) -> BatGroupStepResult {
    execute_bat_group_step_with_setting_on_monitor_and_mode_cancellable(
        path,
        project_path,
        setting,
        None,
        None,
        None,
        None,
    )
}

/// Core sequential `.bat` step executor with optional multi-monitor anchor coordinate.
pub fn execute_bat_group_step_with_setting_on_monitor(
    path: &str,
    project_path: Option<&str>,
    setting: &crate::modules::app_config::UserSetting,
    monitor_anchor: Option<(i32, i32)>,
) -> BatGroupStepResult {
    execute_bat_group_step_with_setting_on_monitor_and_mode_cancellable(
        path,
        project_path,
        setting,
        monitor_anchor,
        None,
        None,
        None,
    )
}

/// Core sequential `.bat` step executor with optional multi-monitor anchor coordinate and `run_id` cancellation.
pub fn execute_bat_group_step_with_setting_on_monitor_cancellable(
    path: &str,
    project_path: Option<&str>,
    setting: &crate::modules::app_config::UserSetting,
    monitor_anchor: Option<(i32, i32)>,
    run_id: Option<&str>,
) -> BatGroupStepResult {
    execute_bat_group_step_with_setting_on_monitor_and_mode_cancellable(
        path,
        project_path,
        setting,
        monitor_anchor,
        run_id,
        None,
        None,
    )
}

/// Core sequential `.bat` step executor with full Dev/Prod mode, Java Home, multi-monitor, and `run_id` cancellation support.
pub fn execute_bat_group_step_with_setting_on_monitor_and_mode_cancellable(
    path: &str,
    project_path: Option<&str>,
    setting: &crate::modules::app_config::UserSetting,
    monitor_anchor: Option<(i32, i32)>,
    run_id: Option<&str>,
    mode: Option<&str>,
    java_home: Option<&str>,
) -> BatGroupStepResult {
    let start = std::time::Instant::now();
    let clean_path = path.trim().trim_matches('"').replace('/', "\\");
    let p = Path::new(&clean_path);
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| clean_path.clone());

    if is_group_run_cancelled(run_id) {
        return make_cancelled_step_result(
            clean_path,
            name,
            start.elapsed().as_millis() as u64,
            None,
            String::new(),
            String::new(),
            None,
        );
    }

    if !p.is_file() {
        return BatGroupStepResult {
            path: clean_path.clone(),
            name,
            success: false,
            cancelled: false,
            exit_code: None,
            duration_ms: start.elapsed().as_millis() as u64,
            stdout: String::new(),
            stderr: String::new(),
            error_message: Some(format!("File does not exist: {}", clean_path)),
            screenshot_path: None,
            screenshot_saved: false,
            screenshot_error: None,
        };
    }

    let parent = p.parent().unwrap_or(p);

    let dev_prep = if is_dev_mode(mode) {
        let proj_str = project_path.map(str::trim).unwrap_or("");
        if proj_str.is_empty() {
            return BatGroupStepResult {
                path: clean_path,
                name,
                success: false,
                cancelled: false,
                exit_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
                stdout: String::new(),
                stderr: String::new(),
                error_message: Some("Please select a Dev project directory first.".to_string()),
                screenshot_path: None,
                screenshot_saved: false,
                screenshot_error: None,
            };
        }
        match prepare_dev_bat_wrapper(p, proj_str, java_home) {
            Ok(prep) => Some(prep),
            Err(err_msg) => {
                return BatGroupStepResult {
                    path: clean_path,
                    name,
                    success: false,
                    cancelled: false,
                    exit_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                    stdout: String::new(),
                    stderr: String::new(),
                    error_message: Some(err_msg),
                    screenshot_path: None,
                    screenshot_saved: false,
                    screenshot_error: None,
                };
            }
        }
    } else {
        None
    };

    let _dev_temp_guard = dev_prep.as_ref().map(|d| TempFilesGuard {
        files: d.temp_files.clone(),
    });
    let exec_target_str = dev_prep
        .as_ref()
        .map(|d| format_display_windows_path(&d.wrapper_bat))
        .unwrap_or_else(|| name.clone());

    if !setting.auto_save_image || cfg!(not(windows)) {
        return run_hidden_bat_cmd(
            &clean_path,
            &name,
            &exec_target_str,
            parent,
            start,
            None,
            None,
            run_id,
        );
    }

    #[cfg(windows)]
    {
        let target_png = crate::modules::app_config::resolve_screenshot_output_path(
            setting,
            project_path,
            &clean_path,
        );
        let target_png_str = target_png.to_string_lossy().replace('/', "\\");
        let png_parent = target_png.parent().unwrap_or_else(|| Path::new("."));

        if let Err(dir_err) = crate::modules::app_config::validate_writable_directory(png_parent) {
            return run_hidden_bat_cmd(
                &clean_path,
                &name,
                &exec_target_str,
                parent,
                start,
                Some(target_png_str),
                Some(dir_err),
                run_id,
            );
        }

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir();
        let out_file = temp_dir.join(format!("bh_grp_out_{}_{}.txt", std::process::id(), nanos));
        let meta_file = temp_dir.join(format!("bh_grp_meta_{}_{}.json", std::process::id(), nanos));

        let parent_str = parent.to_string_lossy().to_string();
        let out_str = out_file.to_string_lossy().to_string();
        let meta_str = meta_file.to_string_lossy().to_string();

        let script = build_powershell_group_step_script_on_monitor_with_exec(
            &parent_str,
            &name,
            dev_prep.as_ref().map(|d| d.wrapper_bat.as_path()),
            setting,
            &target_png_str,
            &out_str,
            &meta_str,
            monitor_anchor,
        );
        let ps1_path = allocate_temp_ps1_path("bh_grp_run");
        if let Err(ps_err) = write_ps1_with_bom(&ps1_path, &script) {
            return run_hidden_bat_cmd(
                &clean_path,
                &name,
                &exec_target_str,
                parent,
                start,
                Some(target_png_str),
                Some(ps_err),
                run_id,
            );
        }
        let ps1_str = ps1_path.to_string_lossy().to_string();

        let child_res = spawn_conhost_powershell(
            parent,
            &[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-STA",
                "-File",
                &ps1_str,
            ],
        );

        match child_res {
            Ok(mut child) => {
                let _pid_guard = attach_group_step_pid(run_id, child.id());
                let wait_res = child.wait();
                drop(_pid_guard);

                let stdout = fs::read_to_string(&out_file)
                    .unwrap_or_default()
                    .trim_start_matches('\u{feff}')
                    .to_string();
                let meta_raw = fs::read_to_string(&meta_file)
                    .unwrap_or_default()
                    .trim_start_matches('\u{feff}')
                    .to_string();
                let _ = fs::remove_file(&ps1_path);
                let _ = fs::remove_file(&out_file);
                let _ = fs::remove_file(&meta_file);

                let meta = serde_json::from_str::<GroupPsMeta>(meta_raw.trim()).ok();
                let fallback_exit = wait_res.ok().and_then(|s| s.code());
                let completed_cleanly = meta
                    .as_ref()
                    .map(|m| m.completed.unwrap_or(true))
                    .unwrap_or(false);
                let exit_code = if completed_cleanly {
                    meta.as_ref().and_then(|m| m.exit_code)
                } else {
                    fallback_exit.filter(|&c| c != 0)
                };

                if is_group_run_cancelled(run_id) {
                    return make_cancelled_step_result(
                        clean_path,
                        name,
                        start.elapsed().as_millis() as u64,
                        exit_code,
                        stdout,
                        String::new(),
                        Some(target_png_str),
                    );
                }

                let (success, error_message) =
                    evaluate_bat_execution_outcome(completed_cleanly, exit_code, &stdout, "");

                let file_non_empty = fs::metadata(&target_png)
                    .map(|m| m.len() > 0)
                    .unwrap_or(false);
                let (shot_saved, shot_err) = match meta {
                    Some(m) => (
                        m.screenshot_saved && file_non_empty,
                        m.screenshot_error.or_else(|| {
                            if m.screenshot_saved && !file_non_empty {
                                Some(
                                    "Screenshot PNG file was missing or empty after execution."
                                        .to_string(),
                                )
                            } else {
                                None
                            }
                        }),
                    ),
                    None => (
                        file_non_empty,
                        if file_non_empty {
                            None
                        } else {
                            Some("Screenshot capture did not complete cleanly.".to_string())
                        },
                    ),
                };

                BatGroupStepResult {
                    path: clean_path,
                    name,
                    success,
                    cancelled: false,
                    exit_code,
                    duration_ms: start.elapsed().as_millis() as u64,
                    stdout,
                    stderr: String::new(),
                    error_message,
                    screenshot_path: Some(target_png_str),
                    screenshot_saved: shot_saved,
                    screenshot_error: shot_err,
                }
            }
            Err(e) => {
                let _ = fs::remove_file(&ps1_path);
                let _ = fs::remove_file(&out_file);
                let _ = fs::remove_file(&meta_file);
                run_hidden_bat_cmd(
                    &clean_path,
                    &name,
                    &exec_target_str,
                    parent,
                    start,
                    Some(target_png_str),
                    Some(format!(
                        "Failed to launch PowerShell screenshot runner: {}",
                        e
                    )),
                    run_id,
                )
            }
        }
    }
}
