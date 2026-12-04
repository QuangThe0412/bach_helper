use crate::modules::encoding::detect_and_decode_text;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_MASTER_PACKAGE: &str = "mdware.common.batch.util.control";
pub const DEFAULT_STANDARD_PACKAGE: &str = "jp.co.vinculumjapan.mdware.gaibuif.util";
pub const MASTER_CLASS_NAME: &str = "TestChainBatch_mst";
pub const STANDARD_CLASS_NAME: &str = "TestChainBatch";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestChainInspection {
    pub project_path: String,
    pub is_master_project: bool,
    pub template_kind: String,
    pub detection_reason: String,
    pub src_root: String,
    pub master_src_root: String,
    pub standard_src_root: String,
    pub src_root_exists: bool,
    pub detected_package: String,
    pub master_package: String,
    pub standard_package: String,
    pub class_name: String,
    pub file_name: String,
    pub target_dir: String,
    pub target_file_path: String,
    pub file_exists: bool,
    pub master_file_exists: bool,
    pub standard_file_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTestChainResult {
    pub success: bool,
    pub created: bool,
    pub overwritten: bool,
    pub already_exists: bool,
    pub template_kind: String,
    pub package_name: String,
    pub class_name: String,
    pub file_name: String,
    pub file_path: String,
    pub target_dir: String,
    pub message: String,
}

fn format_win_path(p: &Path) -> String {
    let raw = p.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", stripped)
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw
    }
}

fn normalize_project_root(project_path: &str) -> PathBuf {
    let clean = project_path
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .replace('/', "\\");
    PathBuf::from(clean)
}

fn extract_xml_attr(tag: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pattern = format!("{}={}", attr, quote);
        if let Some(idx) = tag.find(&pattern) {
            let start = idx + pattern.len();
            if let Some(end) = tag[start..].find(quote) {
                return Some(tag[start..start + end].trim().to_string());
            }
        }
    }
    None
}

fn parse_classpath_src_dirs(base_proj: &Path) -> Vec<PathBuf> {
    let cp_file = base_proj.join(".classpath");
    let Ok(bytes) = fs::read(&cp_file) else {
        return Vec::new();
    };
    let (content, _) = detect_and_decode_text(&bytes);
    let mut dirs = Vec::new();
    let mut search_from = 0;

    while let Some(rel_start) = content[search_from..].find("<classpathentry") {
        let tag_start = search_from + rel_start;
        let Some(rel_end) = content[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + rel_end;
        let tag = &content[tag_start..=tag_end];
        search_from = tag_end + 1;

        let kind = extract_xml_attr(tag, "kind");
        let path_val = extract_xml_attr(tag, "path");
        if kind.as_deref() == Some("src") {
            if let Some(rel) = path_val {
                let rel_norm = rel.trim();
                if rel_norm.is_empty() || rel_norm.starts_with('/') {
                    continue;
                }
                let candidate = base_proj.join(rel_norm.replace('/', "\\"));
                if candidate.is_dir() && !dirs.iter().any(|d: &PathBuf| d == &candidate) {
                    dirs.push(candidate);
                }
            }
        }
    }

    // Prioritize main Java source folders over test/resource folders
    dirs.sort_by_key(|p| {
        let rel = p
            .strip_prefix(base_proj)
            .map(|r| r.to_string_lossy().replace('\\', "/").to_lowercase())
            .unwrap_or_default();
        if rel == "src/main/java" {
            0
        } else if rel == "src" {
            1
        } else if rel.contains("test") || rel.contains("resource") || rel.contains("conf") {
            3
        } else {
            2
        }
    });

    dirs
}

fn parse_build_xml_src_dir(base_proj: &Path) -> Option<PathBuf> {
    for xml_candidate in [
        base_proj.join("build").join("build.xml"),
        base_proj.join("build.xml"),
    ] {
        if !xml_candidate.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&xml_candidate) else {
            continue;
        };
        let (content, _) = detect_and_decode_text(&bytes);
        let xml_dir = xml_candidate.parent().unwrap_or(base_proj);
        let mut search_from = 0;

        while let Some(rel_start) = content[search_from..].find("<property") {
            let tag_start = search_from + rel_start;
            let Some(rel_end) = content[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + rel_end;
            let tag = &content[tag_start..=tag_end];
            search_from = tag_end + 1;

            let name = extract_xml_attr(tag, "name");
            let val = extract_xml_attr(tag, "value");
            if let (Some(n), Some(v)) = (name, val) {
                let n_low = n.to_lowercase();
                if (n_low == "src.dir" || n_low == "srcdir") && !v.contains("${") {
                    let joined = xml_dir.join(v.replace('/', "\\"));
                    if let Ok(canon) = fs::canonicalize(&joined) {
                        if canon.is_dir() {
                            return Some(canon);
                        }
                    } else if joined.is_dir() {
                        return Some(joined);
                    }
                }
            }
        }
    }
    None
}

fn resolve_java_source_roots(base_proj: &Path) -> (Vec<PathBuf>, bool) {
    let mut roots = parse_classpath_src_dirs(base_proj);

    if let Some(build_src) = parse_build_xml_src_dir(base_proj) {
        let key = format_win_path(&build_src).to_lowercase();
        if !roots
            .iter()
            .any(|r| format_win_path(r).to_lowercase() == key)
        {
            roots.push(build_src);
        }
    }

    for rel in [
        PathBuf::from("src").join("main").join("java"),
        PathBuf::from("src"),
        PathBuf::from("batch").join("src"),
        PathBuf::from("mdw_src"),
        PathBuf::from("java"),
    ] {
        let candidate = base_proj.join(rel);
        if candidate.is_dir() {
            let key = format_win_path(&candidate).to_lowercase();
            if !roots
                .iter()
                .any(|r| format_win_path(r).to_lowercase() == key)
            {
                roots.push(candidate);
            }
        }
    }

    if roots.is_empty() {
        (vec![base_proj.join("src")], false)
    } else {
        (roots, true)
    }
}

fn should_skip_walk_dir(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        ".git" | ".svn" | "target" | "bin" | "classes" | "lib" | "node_modules" | ".settings"
    )
}

fn extract_java_package_decl(java_file: &Path) -> Option<String> {
    let bytes = fs::read(java_file).ok()?;
    let (content, _) = detect_and_decode_text(&bytes);
    for line in content.lines().take(40) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("package ") {
            if let Some(semi) = rest.find(';') {
                let pkg = rest[..semi].trim();
                if validate_java_package_name(pkg).is_ok() {
                    return Some(pkg.to_string());
                }
            }
        }
        if trimmed.starts_with("import ") || trimmed.starts_with("public ") || trimmed.starts_with("class ") {
            break;
        }
    }
    None
}

fn derive_package_from_relative_dir(src_root: &Path, dir: &Path) -> Option<String> {
    let rel = dir.strip_prefix(src_root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| c.as_os_str().to_str().map(str::to_string))
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let joined = parts.join(".");
    if validate_java_package_name(&joined).is_ok() {
        Some(joined)
    } else {
        None
    }
}

fn find_master_controller_package(src_roots: &[PathBuf]) -> Option<(PathBuf, String, String)> {
    // 1. Exact standard master directory: <src_root>/mdware/common/batch/util/control
    for root in src_roots {
        let exact_dir = root
            .join("mdware")
            .join("common")
            .join("batch")
            .join("util")
            .join("control");
        if exact_dir.is_dir() {
            let reason = format!(
                "Found master package directory 'mdware.common.batch.util.control' under {}",
                format_win_path(root)
            );
            return Some((root.clone(), DEFAULT_MASTER_PACKAGE.to_string(), reason));
        }
    }

    // 2. Search for BatchController.java inside mdware.* package
    for root in src_roots {
        if !root.is_dir() {
            continue;
        }
        let mut walker = walkdir::WalkDir::new(root).max_depth(8).into_iter();
        while let Some(entry_res) = walker.next() {
            let Ok(entry) = entry_res else {
                continue;
            };
            if entry.depth() > 0 && entry.file_type().is_dir() {
                let name = entry.file_name().to_string_lossy();
                if should_skip_walk_dir(&name) {
                    walker.skip_current_dir();
                    continue;
                }
            }
            if entry.file_type().is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("BatchController.java")
            {
                let pkg = extract_java_package_decl(entry.path()).or_else(|| {
                    entry
                        .path()
                        .parent()
                        .and_then(|p| derive_package_from_relative_dir(root, p))
                });
                if let Some(pkg_name) = pkg {
                    if pkg_name.starts_with("mdware.") {
                        let reason = format!(
                            "Found BatchController.java in master package '{}'",
                            pkg_name
                        );
                        return Some((root.clone(), pkg_name, reason));
                    }
                }
            }
        }
    }

    None
}

fn is_master_project_name(base_proj: &Path) -> bool {
    let Some(folder_name) = base_proj.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = folder_name.to_lowercase();
    if lower.contains("master") {
        return true;
    }
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == "mst")
}

fn detect_standard_package(src_roots: &[PathBuf]) -> (PathBuf, String, String) {
    let default_root = src_roots
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("src"));

    let mut mdware_util_candidates: Vec<(PathBuf, String)> = Vec::new();
    let mut generic_util_candidates: Vec<(PathBuf, String)> = Vec::new();
    let mut mdware_subsystem_counts: HashMap<(String, PathBuf), usize> = HashMap::new();
    let mut all_packages: Vec<(PathBuf, String)> = Vec::new();

    for root in src_roots {
        if !root.is_dir() {
            continue;
        }
        let mut walker = walkdir::WalkDir::new(root).max_depth(10).into_iter();
        while let Some(entry_res) = walker.next() {
            let Ok(entry) = entry_res else {
                continue;
            };
            if entry.depth() > 0 && entry.file_type().is_dir() {
                let name = entry.file_name().to_string_lossy();
                if should_skip_walk_dir(&name) {
                    walker.skip_current_dir();
                    continue;
                }
                if name.eq_ignore_ascii_case("util") {
                    if let Some(pkg) = derive_package_from_relative_dir(root, entry.path()) {
                        if pkg.starts_with("jp.co.vinculumjapan.mdware.") {
                            if !mdware_util_candidates.iter().any(|(_, p)| p == &pkg) {
                                mdware_util_candidates.push((root.clone(), pkg));
                            }
                        } else if !pkg.starts_with("mdware.") {
                            if !generic_util_candidates.iter().any(|(_, p)| p == &pkg) {
                                generic_util_candidates.push((root.clone(), pkg));
                            }
                        }
                    }
                }
                continue;
            }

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

                let pkg_opt = extract_java_package_decl(entry.path()).or_else(|| {
                    entry
                        .path()
                        .parent()
                        .and_then(|p| derive_package_from_relative_dir(root, p))
                });
                let Some(pkg) = pkg_opt else {
                    continue;
                };

                if !pkg.starts_with("mdware.") {
                    all_packages.push((root.clone(), pkg.clone()));
                }

                if let Some(rest) = pkg.strip_prefix("jp.co.vinculumjapan.mdware.") {
                    if let Some(subsystem) = rest.split('.').next() {
                        if !subsystem.is_empty() {
                            *mdware_subsystem_counts
                                .entry((subsystem.to_string(), root.clone()))
                                .or_insert(0) += 1;
                        }
                    }
                    if pkg.ends_with(".util")
                        && !mdware_util_candidates.iter().any(|(_, p)| p == &pkg)
                    {
                        mdware_util_candidates.push((root.clone(), pkg));
                    }
                } else if pkg.ends_with(".util")
                    && !pkg.starts_with("mdware.")
                    && !generic_util_candidates.iter().any(|(_, p)| p == &pkg)
                {
                    generic_util_candidates.push((root.clone(), pkg));
                }
            }
        }
    }

    // Priority 1: Existing jp.co.vinculumjapan.mdware.<subsystem>.util package
    if !mdware_util_candidates.is_empty() {
        mdware_util_candidates.sort_by_key(|(_, pkg)| (pkg.split('.').count(), pkg.len()));
        let (root, pkg) = mdware_util_candidates.remove(0);
        let reason = format!("Matched existing project util package '{}'", pkg);
        return (root, pkg, reason);
    }

    // Priority 2: Infer jp.co.vinculumjapan.mdware.<subsystem>.util from most common subsystem
    if !mdware_subsystem_counts.is_empty() {
        let mut items: Vec<((String, PathBuf), usize)> = mdware_subsystem_counts.into_iter().collect();
        items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0 .0.cmp(&b.0 .0)));
        let ((subsystem, root), _) = items.remove(0);
        let pkg = format!("jp.co.vinculumjapan.mdware.{}.util", subsystem);
        let reason = format!(
            "Inferred util package '{}' from existing subsystem '{}'",
            pkg, subsystem
        );
        return (root, pkg, reason);
    }

    // Priority 3: Any existing *.util package
    if !generic_util_candidates.is_empty() {
        generic_util_candidates.sort_by_key(|(_, pkg)| (pkg.split('.').count(), pkg.len()));
        let (root, pkg) = generic_util_candidates.remove(0);
        let reason = format!("Matched existing util package '{}'", pkg);
        return (root, pkg, reason);
    }

    // Priority 4: Common package prefix of existing Java files + .util
    if !all_packages.is_empty() {
        let first_root = all_packages[0].0.clone();
        let mut common: Vec<&str> = all_packages[0].1.split('.').collect();
        for (_, pkg) in all_packages.iter().skip(1) {
            let segs: Vec<&str> = pkg.split('.').collect();
            let mut match_len = 0;
            while match_len < common.len() && match_len < segs.len() && common[match_len] == segs[match_len] {
                match_len += 1;
            }
            common.truncate(match_len);
            if common.len() < 2 {
                break;
            }
        }
        if common.len() >= 2 {
            let base_pkg = common.join(".");
            let pkg = if base_pkg.ends_with(".util") {
                base_pkg
            } else {
                format!("{}.util", base_pkg)
            };
            let reason = format!("Inferred package '{}' from existing Java sources", pkg);
            return (first_root, pkg, reason);
        }
    }

    // Priority 5: Default template package
    (
        default_root,
        DEFAULT_STANDARD_PACKAGE.to_string(),
        format!(
            "No existing Java packages found; using default package '{}'",
            DEFAULT_STANDARD_PACKAGE
        ),
    )
}

pub fn validate_java_package_name(pkg: &str) -> Result<(), String> {
    let trimmed = pkg.trim();
    if trimmed.is_empty() {
        return Err("Package name cannot be empty.".to_string());
    }

    const JAVA_KEYWORDS: &[&str] = &[
        "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class",
        "const", "continue", "default", "do", "double", "else", "enum", "extends", "final",
        "finally", "float", "for", "goto", "if", "implements", "import", "instanceof", "int",
        "interface", "long", "native", "new", "package", "private", "protected", "public",
        "return", "short", "static", "strictfp", "super", "switch", "synchronized", "this",
        "throw", "throws", "transient", "try", "void", "volatile", "while", "true", "false",
        "null",
    ];

    for seg in trimmed.split('.') {
        if seg.is_empty() {
            return Err(format!("Invalid Java package name '{}': empty segment.", trimmed));
        }
        let mut chars = seg.chars();
        let first = chars.next().unwrap();
        if !(first.is_ascii_alphabetic() || first == '_') {
            return Err(format!(
                "Invalid Java package segment '{}' in '{}'.",
                seg, trimmed
            ));
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!(
                "Invalid Java package segment '{}' in '{}'.",
                seg, trimmed
            ));
        }
        if JAVA_KEYWORDS.contains(&seg) {
            return Err(format!(
                "Package segment '{}' is a reserved Java keyword.",
                seg
            ));
        }
    }

    Ok(())
}

fn package_to_target_dir(src_root: &Path, package_name: &str) -> PathBuf {
    let mut dir = src_root.to_path_buf();
    for seg in package_name.trim().split('.') {
        if !seg.is_empty() {
            dir.push(seg);
        }
    }
    dir
}

pub fn render_master_template(package_name: &str) -> String {
    let pkg = package_name.trim();
    let controller_import = if pkg == DEFAULT_MASTER_PACKAGE {
        String::new()
    } else {
        format!("import {}.BatchController;\r\n\r\n", DEFAULT_MASTER_PACKAGE)
    };

    format!(
        "package {pkg};\r\n\
\r\n\
import java.util.ArrayList;\r\n\
import java.util.Iterator;\r\n\
import java.util.List;\r\n\
\r\n\
{controller_import}public class {MASTER_CLASS_NAME} {{\r\n\
\tpublic static void main(String[] args) {{\r\n\
\t\tString propertyDir = \"defaultroot/WEB-INF/properties\";\r\n\
\t\tString executeMode = \"release\";\r\n\
\t\tString databaseUse = \"use\";\r\n\
\t\tString batchJobID = null;\r\n\
\t\tString[] parameters = null;\r\n\
\t\tdatabaseUse = \"pool\";\r\n\
\r\n\
\t\tBatchController controller = new BatchController();\r\n\
\r\n\
\t\t// Always use connection pool for database processing\r\n\
\t\tcontroller.init(propertyDir, executeMode, databaseUse);\r\n\
\r\n\
\t\tList<String> jobs = getListJob();\r\n\
\t\tfor (Iterator<String> iterator = jobs.iterator(); iterator.hasNext(); ) {{\r\n\
\t\t\tString job = iterator.next();\r\n\
\t\t\tSystem.out.println(\"Job: \" + job);\r\n\
\t\t\tcontroller.callBatchProcess(job, parameters);\r\n\
\t\t}}\r\n\
\t}}\r\n\
\r\n\
\tprivate static List<String> getListJob() {{\r\n\
\t\tList<String> list = new ArrayList<String>();\r\n\
\t\tlist.add(\"MSTB910-010\");\r\n\
\t\treturn list;\r\n\
\t}}\r\n\
}}\r\n"
    )
}

pub fn render_standard_template(package_name: &str) -> String {
    let pkg = package_name.trim();
    format!(
        "package {pkg};\r\n\
\r\n\
import java.util.ArrayList;\r\n\
import java.util.List;\r\n\
\r\n\
import jp.co.vinculumjapan.swc.commons.dao.BatchController;\r\n\
\r\n\
public class {STANDARD_CLASS_NAME} {{\r\n\
\r\n\
    public static void main(String[] args) {{\r\n\
        List<String> batchList = getBatchList();\r\n\
        BatchController bc;\r\n\
\r\n\
        for (int i = 0; i < batchList.size(); i++) {{\r\n\
            String batch = batchList.get(i);\r\n\
            bc = new BatchController(new String[] {{ batch }});\r\n\
            bc.executeBatch(\"jp.co.vinculumjapan.swc.commons.dao.BatchDaoInvoker\");\r\n\
        }}\r\n\
    }}\r\n\
\r\n\
    private static List<String> getBatchList() {{\r\n\
        List<String> list = new ArrayList<String>();\r\n\
        list.add(\"GIBBXXXXX\");\r\n\
\r\n\
        return list;\r\n\
    }}\r\n\
}}\r\n"
    )
}

pub fn inspect_test_chain_target(project_path: &str) -> Result<TestChainInspection, String> {
    let base_proj = normalize_project_root(project_path);
    if !base_proj.is_dir() {
        return Err(format!(
            "Project directory does not exist: {}",
            format_win_path(&base_proj)
        ));
    }

    let (src_roots, src_root_exists) = resolve_java_source_roots(&base_proj);
    let primary_root = src_roots[0].clone();

    let master_ctrl = find_master_controller_package(&src_roots);
    let has_defaultroot_props = base_proj
        .join("defaultroot")
        .join("WEB-INF")
        .join("properties")
        .is_dir();
    let has_master_name = is_master_project_name(&base_proj);

    let (master_root, master_package, master_reason) = match master_ctrl {
        Some((r, p, reason)) => (r, p, Some(reason)),
        None => (primary_root.clone(), DEFAULT_MASTER_PACKAGE.to_string(), None),
    };

    let (standard_root, standard_package, standard_reason) = detect_standard_package(&src_roots);

    let (is_master_project, detection_reason) = if let Some(reason) = master_reason {
        (true, reason)
    } else if has_defaultroot_props {
        (
            true,
            "Detected 'defaultroot/WEB-INF/properties' (Master project layout)".to_string(),
        )
    } else if has_master_name {
        (
            true,
            format!(
                "Detected master project name '{}'",
                base_proj
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
            ),
        )
    } else {
        (false, standard_reason)
    };

    let template_kind = if is_master_project {
        "master".to_string()
    } else {
        "standard".to_string()
    };

    let active_root = if is_master_project {
        &master_root
    } else {
        &standard_root
    };
    let detected_package = if is_master_project {
        master_package.clone()
    } else {
        standard_package.clone()
    };
    let class_name = if is_master_project {
        MASTER_CLASS_NAME.to_string()
    } else {
        STANDARD_CLASS_NAME.to_string()
    };
    let file_name = format!("{}.java", class_name);

    let master_target_file = package_to_target_dir(&master_root, &master_package)
        .join(format!("{}.java", MASTER_CLASS_NAME));
    let standard_target_file = package_to_target_dir(&standard_root, &standard_package)
        .join(format!("{}.java", STANDARD_CLASS_NAME));

    let target_dir = package_to_target_dir(active_root, &detected_package);
    let target_file = target_dir.join(&file_name);

    Ok(TestChainInspection {
        project_path: format_win_path(&base_proj),
        is_master_project,
        template_kind,
        detection_reason,
        src_root: format_win_path(active_root),
        master_src_root: format_win_path(&master_root),
        standard_src_root: format_win_path(&standard_root),
        src_root_exists,
        detected_package,
        master_package,
        standard_package,
        class_name,
        file_name,
        target_dir: format_win_path(&target_dir),
        target_file_path: format_win_path(&target_file),
        file_exists: target_file.is_file(),
        master_file_exists: master_target_file.is_file(),
        standard_file_exists: standard_target_file.is_file(),
    })
}

pub fn create_test_chain_file(
    project_path: &str,
    template_kind: Option<&str>,
    package_name: Option<&str>,
    overwrite: bool,
) -> Result<CreateTestChainResult, String> {
    let inspection = inspect_test_chain_target(project_path)?;

    let is_master = match template_kind.map(|s| s.trim().to_lowercase()).as_deref() {
        Some("master") => true,
        Some("standard") | Some("other") => false,
        _ => inspection.is_master_project,
    };

    let kind_str = if is_master { "master" } else { "standard" };
    let class_name = if is_master {
        MASTER_CLASS_NAME
    } else {
        STANDARD_CLASS_NAME
    };
    let file_name = format!("{}.java", class_name);

    let pkg = package_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if is_master {
                inspection.master_package.clone()
            } else {
                inspection.standard_package.clone()
            }
        });

    validate_java_package_name(&pkg)?;

    let src_root = if is_master {
        PathBuf::from(&inspection.master_src_root)
    } else {
        PathBuf::from(&inspection.standard_src_root)
    };

    let target_dir = package_to_target_dir(&src_root, &pkg);
    let target_file = target_dir.join(&file_name);
    let target_dir_str = format_win_path(&target_dir);
    let target_file_str = format_win_path(&target_file);

    let existed = target_file.is_file();
    if existed && !overwrite {
        return Ok(CreateTestChainResult {
            success: false,
            created: false,
            overwritten: false,
            already_exists: true,
            template_kind: kind_str.to_string(),
            package_name: pkg,
            class_name: class_name.to_string(),
            file_name,
            file_path: target_file_str.clone(),
            target_dir: target_dir_str,
            message: format!("File already exists: {}", target_file_str),
        });
    }

    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create package directory '{}': {}", target_dir_str, e))?;

    let content = if is_master {
        render_master_template(&pkg)
    } else {
        render_standard_template(&pkg)
    };

    fs::write(&target_file, content.as_bytes())
        .map_err(|e| format!("Failed to write '{}': {}", target_file_str, e))?;

    let action = if existed { "Overwrote" } else { "Created" };
    Ok(CreateTestChainResult {
        success: true,
        created: !existed,
        overwritten: existed,
        already_exists: false,
        template_kind: kind_str.to_string(),
        package_name: pkg,
        class_name: class_name.to_string(),
        file_name,
        file_path: target_file_str.clone(),
        target_dir: target_dir_str,
        message: format!("{} {}", action, target_file_str),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_project(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir()
            .join(format!("bh_tc_test_{}_{}", name, nanos))
            .join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_master_project_detection_and_creation() {
        let proj = make_temp_project("mdw_corepkgmaster-batch");
        let ctrl_dir = proj
            .join("src")
            .join("mdware")
            .join("common")
            .join("batch")
            .join("util")
            .join("control");
        fs::create_dir_all(&ctrl_dir).unwrap();
        fs::write(
            ctrl_dir.join("BatchController.java"),
            "package mdware.common.batch.util.control;\npublic class BatchController {}\n",
        )
        .unwrap();

        let insp = inspect_test_chain_target(proj.to_str().unwrap()).unwrap();
        assert!(insp.is_master_project);
        assert_eq!(insp.template_kind, "master");
        assert_eq!(insp.detected_package, "mdware.common.batch.util.control");
        assert_eq!(insp.file_name, "TestChainBatch_mst.java");
        assert!(!insp.file_exists);

        let created = create_test_chain_file(proj.to_str().unwrap(), None, None, false).unwrap();
        assert!(created.success);
        assert!(created.created);
        assert!(!created.overwritten);
        let generated_path = PathBuf::from(&created.file_path);
        assert!(generated_path.is_file());
        assert_eq!(generated_path, ctrl_dir.join("TestChainBatch_mst.java"));

        let content = fs::read_to_string(&generated_path).unwrap();
        assert!(content.starts_with("package mdware.common.batch.util.control;\r\n"));
        assert!(content.contains("public class TestChainBatch_mst"));
        assert!(content.contains("defaultroot/WEB-INF/properties"));
        assert!(content.contains("iterator.hasNext(); )"));

        // Overwrite guard when overwrite=false
        let dup = create_test_chain_file(proj.to_str().unwrap(), None, None, false).unwrap();
        assert!(!dup.success);
        assert!(dup.already_exists);

        // Overwrite succeeds when overwrite=true
        let ov = create_test_chain_file(proj.to_str().unwrap(), None, None, true).unwrap();
        assert!(ov.success);
        assert!(ov.overwritten);

        let _ = fs::remove_dir_all(proj.parent().unwrap());
    }

    #[test]
    fn test_standard_project_infers_subsystem_util_package() {
        let proj = make_temp_project("mdw_uriage-batch");
        let batch_dir = proj
            .join("src")
            .join("jp")
            .join("co")
            .join("vinculumjapan")
            .join("mdware")
            .join("uriage")
            .join("batch");
        fs::create_dir_all(&batch_dir).unwrap();
        fs::write(
            batch_dir.join("UriageJob.java"),
            "package jp.co.vinculumjapan.mdware.uriage.batch;\npublic class UriageJob {}\n",
        )
        .unwrap();

        let insp = inspect_test_chain_target(proj.to_str().unwrap()).unwrap();
        assert!(!insp.is_master_project);
        assert_eq!(insp.template_kind, "standard");
        assert_eq!(insp.detected_package, "jp.co.vinculumjapan.mdware.uriage.util");
        assert_eq!(insp.file_name, "TestChainBatch.java");

        let res = create_test_chain_file(proj.to_str().unwrap(), None, None, false).unwrap();
        assert!(res.success);
        let expected_path = proj
            .join("src")
            .join("jp")
            .join("co")
            .join("vinculumjapan")
            .join("mdware")
            .join("uriage")
            .join("util")
            .join("TestChainBatch.java");
        assert_eq!(PathBuf::from(&res.file_path), expected_path);
        assert!(expected_path.is_file());

        let content = fs::read_to_string(&expected_path).unwrap();
        assert!(content.starts_with("package jp.co.vinculumjapan.mdware.uriage.util;\r\n"));
        assert!(content.contains("import jp.co.vinculumjapan.swc.commons.dao.BatchController;"));
        assert!(content.contains("public class TestChainBatch"));

        let _ = fs::remove_dir_all(proj.parent().unwrap());
    }

    #[test]
    fn test_classpath_custom_source_root_and_existing_util_package() {
        let proj = make_temp_project("gaibuif_batch");
        let util_dir = proj
            .join("mdw_src")
            .join("jp")
            .join("co")
            .join("vinculumjapan")
            .join("mdware")
            .join("syohin")
            .join("util");
        fs::create_dir_all(&util_dir).unwrap();
        fs::write(
            proj.join(".classpath"),
            "<classpath><classpathentry kind=\"src\" path=\"mdw_src\"/></classpath>",
        )
        .unwrap();
        fs::write(
            util_dir.join("Helper.java"),
            "package jp.co.vinculumjapan.mdware.syohin.util;\npublic class Helper {}\n",
        )
        .unwrap();

        let insp = inspect_test_chain_target(proj.to_str().unwrap()).unwrap();
        assert!(!insp.is_master_project);
        assert_eq!(insp.detected_package, "jp.co.vinculumjapan.mdware.syohin.util");
        assert!(insp.src_root.ends_with("mdw_src"));

        let _ = fs::remove_dir_all(proj.parent().unwrap());
    }

    #[test]
    fn test_validate_java_package_name() {
        assert!(validate_java_package_name("mdware.common.batch.util.control").is_ok());
        assert!(validate_java_package_name("jp.co.vinculumjapan.mdware.gaibuif.util").is_ok());
        assert!(validate_java_package_name("").is_err());
        assert!(validate_java_package_name("a..b").is_err());
        assert!(validate_java_package_name("jp.123.util").is_err());
        assert!(validate_java_package_name("jp.class.util").is_err());
    }
}
