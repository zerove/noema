//! workflow 语义检查：step/needs 引用、门禁接线、工具链与产物名。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::parse::{
    ARTIFACT_PATH, JobInfo, TOOLCHAIN_TABLE_RE, count_needs, count_step_references,
    duplicate_step_ids, find_job_key, forward_reference_orphans, indent_of, is_blank_or_comment,
    is_false_literal, jobs_without_timeout, orphan_needs, parse_doc, scalar_string, split_key,
    step_reference_orphans,
};

pub(super) const AUDIT_SCRIPT_DIR: &str = "scripts";
pub(super) const GATE_COMMANDS: [&str; 3] = ["check-jsonschema", "cargo deny", "cargo machete"];

pub(super) struct FileCheck {
    pub(super) n_refs: usize,
    pub(super) orphans: Vec<(usize, Option<String>, String)>,
    pub(super) dups: Vec<(String, String, usize)>,
    pub(super) fwd: Vec<(usize, String, String, String)>,
    pub(super) bad_needs: Vec<(String, String)>,
    pub(super) n_needs: usize,
    pub(super) no_timeout: Vec<String>,
}

pub(super) fn check_text(text: &str) -> Result<FileCheck, String> {
    let info = parse_doc(text);
    if !info.is_mapping {
        return Err("顶层不是映射，可能不是合法 workflow".to_string());
    }
    Ok(FileCheck {
        n_refs: count_step_references(text),
        orphans: step_reference_orphans(text, &info),
        dups: duplicate_step_ids(&info),
        fwd: forward_reference_orphans(text, &info),
        bad_needs: orphan_needs(&info),
        n_needs: count_needs(&info),
        no_timeout: jobs_without_timeout(&info),
    })
}

/// 门禁脚本接线检查：每个脚本必须出现在某 workflow 的 run 行中，
/// 且所在 job 的 if 不恒假。
pub(super) fn audit_scripts_wired(
    scripts: &[String],
    workflow_texts: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    let mut missing: Vec<(String, String)> = Vec::new();
    for script in scripts {
        let holders: Vec<&String> =
            workflow_texts.values().filter(|t| t.contains(script.as_str())).collect();
        if holders.is_empty() {
            missing.push((script.clone(), "没有任何 workflow 执行它".to_string()));
            continue;
        }
        let mut executed = false;
        let mut false_if_reported = false;
        for text in &holders {
            let info = parse_doc(text);
            let lines: Vec<&str> = text.split('\n').collect();
            for job in &info.jobs {
                // job 内是否有 run 行含脚本名：扫步区间内的行。
                let mut has_run = false;
                for step in &job.steps {
                    // 是否处于 run 块体内：run 键出现后其续行（含 |/> 块文本）都算 run 行。
                    let mut in_run_block = false;
                    for line in &lines[step.start..step.end.min(lines.len())] {
                        let t = line.trim_start();
                        let body = t.strip_prefix("- ").unwrap_or(t);
                        if let Some((key, rest)) = split_key(body)
                            && key == "run"
                        {
                            in_run_block = true;
                            if rest.contains(script.as_str()) {
                                has_run = true;
                                break;
                            }
                            continue;
                        }
                        if in_run_block && t.contains(script.as_str()) && !t.starts_with('#') {
                            has_run = true;
                            break;
                        }
                    }
                    if has_run {
                        break;
                    }
                }
                if !has_run {
                    continue;
                }
                // job 的 if 值。
                let job_key_ind = job_key_indent_at(&lines, job);
                let if_value = find_job_key(&lines, job.start, job.end, job_key_ind, "if");
                let is_false = match &if_value {
                    Some((_, rest, _)) => is_false_literal(rest),
                    None => false,
                };
                if is_false {
                    missing.push((
                        script.clone(),
                        format!("job `{}` 的 if 恒为假，脚本永不执行", job.name),
                    ));
                    false_if_reported = true;
                } else {
                    executed = true;
                }
            }
        }
        if !executed && !false_if_reported {
            missing.push((
                script.clone(),
                "仅在注释中提及，无任何 run 步骤真正执行它".to_string(),
            ));
        }
    }
    missing
}

pub(super) fn gate_markers(gate_scripts: &[String]) -> Vec<String> {
    let mut v = gate_scripts.to_vec();
    for c in GATE_COMMANDS {
        v.push(c.to_string());
    }
    v
}

fn is_truthy_true(raw: &str) -> bool {
    let v = scalar_string(raw);
    v.eq_ignore_ascii_case("true")
}

/// 检查被 continue-on-error（继续出错）吞掉的门禁。
pub(super) fn swallowed_gates(scripts: &[String], text: &str) -> Vec<String> {
    let info = parse_doc(text);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut swallowed: Vec<String> = Vec::new();
    for job in &info.jobs {
        let job_key_indent = job_key_indent_at(&lines, job);
        let job_coe = find_job_key(
            &lines,
            job.start,
            job.end,
            job_key_indent,
            "continue-on-error",
        )
        .map(|(_, rest, _)| is_truthy_true(&rest))
        .unwrap_or(false);
        for step in &job.steps {
            let step_key = find_kv_in_range(&lines, step.start, step.end, "continue-on-error");
            let step_coe = step_key.map(|r| is_truthy_true(&r)).unwrap_or(false);
            if !step_coe && !job_coe {
                continue;
            }
            // run 行文本（块文本拼接以换行连接子串匹配即可）。
            let mut run_text = String::new();
            for line in &lines[step.start..step.end.min(lines.len())] {
                run_text.push_str(line);
                run_text.push('\n');
            }
            for script in scripts {
                if run_text.contains(script.as_str()) {
                    swallowed.push(script.clone());
                }
            }
        }
    }
    swallowed
}

fn job_key_indent_at(lines: &[&str], job: &JobInfo) -> usize {
    // job 键行在值区间之前一行附近；以值区间内首个键的缩进减 2 近似，
    // 更稳妥：从区间首行向上找缩进小于区间首行的键行。
    let mut i = job.start;
    while i > 0 {
        i -= 1;
        let line = lines[i];
        if !is_blank_or_comment(line) {
            return indent_of(line);
        }
    }
    0
}

fn find_kv_in_range(lines: &[&str], start: usize, end: usize, want: &str) -> Option<String> {
    let mut i = start;
    while i < end.min(lines.len()) {
        let line = lines[i];
        if !is_blank_or_comment(line) {
            let content = if i == start {
                line.trim_start()
                    .strip_prefix('-')
                    .unwrap_or(line.trim_start())
                    .trim_start()
                    .to_string()
            } else {
                line.to_string()
            };
            if let Some((key, rest)) = split_key(&content)
                && key == want
            {
                return Some(rest);
            }
        }
        i += 1;
    }
    None
}

pub(super) fn gate_script_globs() -> Vec<String> {
    vec![
        format!("{AUDIT_SCRIPT_DIR}/audit_*.py"),
        format!("{AUDIT_SCRIPT_DIR}/scan_*.py"),
    ]
}

pub(super) fn discover_gate_scripts(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for dir_name in ["scripts"] {
        let dir = root.join(dir_name);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                if (n.starts_with("audit_") || n.starts_with("scan_")) && n.ends_with(".py") {
                    Some(format!("{dir_name}/{n}"))
                } else {
                    None
                }
            })
            .collect();
        names.sort();
        out.extend(names);
    }
    out
}

pub(super) fn toolchain_pin_problems(
    root: &Path,
    wf_texts: &BTreeMap<String, String>,
) -> Vec<String> {
    toolchain_pin_problems_at(
        root,
        "rust-toolchain.toml",
        ".github/actions/setup-rust/action.yml",
        wf_texts,
    )
}

pub(super) fn toolchain_pin_problems_at(
    root: &Path,
    tc_rel: &str,
    action_rel: &str,
    wf_texts: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let valid_profiles: [&str; 3] = ["complete", "default", "minimal"];
    let tc_path = root.join(tc_rel);
    if !tc_path.is_file() {
        problems.push(format!(
            "{tc_rel} 不存在：CI 与本地会各自解析到不同工具链（fmt 结果会漂移）"
        ));
    } else if let Ok(text) = std::fs::read_to_string(&tc_path) {
        let has_table = TOOLCHAIN_TABLE_RE.is_match(&text);
        if !has_table {
            problems.push(format!(
                "{tc_rel} 缺少 [toolchain] 表头：rustup 会报 missing field `toolchain`，CI 所有 cargo step 全红（本地因 RUSTUP_TOOLCHAIN 无感）"
            ));
        }
        match text.parse::<toml::Table>() {
            Ok(doc) => {
                if has_table {
                    let section = doc.get("toolchain").and_then(|v| v.as_table());
                    let channel = section
                        .and_then(|s| s.get("channel"))
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    // toml Value 的 to_string 对字符串带引号，取内部值。
                    let channel = channel.trim_matches('"').trim().to_string();
                    let channel = if channel.is_empty() {
                        String::new()
                    } else if channel == "nightly" || channel == "stable" || channel == "beta" {
                        channel.clone()
                    } else {
                        channel
                    };
                    if channel.is_empty() {
                        problems.push(format!("{tc_rel} 的 [toolchain] 没有 channel"));
                    } else if ["nightly", "stable", "beta"].contains(&channel.as_str()) {
                        problems.push(format!(
                            "{tc_rel} 的 channel 是浮动的 '{channel}'：rustfmt 换行启发式随 nightly 漂移，会让「本地 fmt 绿、CI fmt 红」。固定到具体日期（如 nightly-2026-08-08）"
                        ));
                    }
                    if let Some(profile) = section.and_then(|s| s.get("profile")) {
                        let p = profile.as_str().unwrap_or("");
                        if !p.is_empty() && !valid_profiles.contains(&p) {
                            problems.push(format!(
                                "{tc_rel} 的 profile='{p}' 非法（合法值只有 complete/default/minimal）"
                            ));
                        }
                    }
                }
            },
            Err(e) => problems.push(format!("{tc_rel} 无法被 TOML 解析：{e}")),
        }
    }

    let action_path = root.join(action_rel);
    if !action_path.is_file() {
        problems.push(format!(
            "{action_rel} 不存在：workflow 无处从 rust-toolchain.toml 取工具链"
        ));
    } else if let Ok(body) = std::fs::read_to_string(&action_path) {
        for (needle, why) in [
            (
                "rust-toolchain.toml",
                "未从 rust-toolchain.toml 读取 channel",
            ),
            (
                "steps.channel.outputs.channel",
                "未把读到的 channel 交给 dtolnay/rust-toolchain 安装",
            ),
        ] {
            if !body.contains(needle) {
                problems.push(format!("{action_rel} {why}"));
            }
        }
    }

    for (path, text) in wf_texts {
        for (line_no, line) in text.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            if line.contains("dtolnay/rust-toolchain@") {
                problems.push(format!(
                    "{path}:{}: 直接使用 dtolnay/rust-toolchain@...；应改为 `uses: ./.github/actions/setup-rust`（否则装的是浮动 nightly，与 rust-toolchain.toml 的 pin 不是同一个工具链）",
                    line_no + 1
                ));
            }
        }
    }
    problems
}

fn workspace_bin_names(root: &Path) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut manifests: Vec<PathBuf> = vec![root.join("Cargo.toml")];
    for pat in ["crates/*/Cargo.toml", "*/Cargo.toml"] {
        let dir_part = pat.split('/').next().unwrap_or("");
        let base = root.join(dir_part);
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("Cargo.toml"))
                .filter(|p| p.is_file())
                .collect();
            found.sort();
            manifests.extend(found);
        }
    }
    for path in manifests {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(doc) = text.parse::<toml::Table>() else {
            continue;
        };
        let pkg_name = doc
            .get("package")
            .and_then(|v| v.as_table())
            .and_then(|t| t.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let mut explicit: Vec<String> = Vec::new();
        if let Some(bin) = doc.get("bin") {
            match bin {
                toml::Value::Array(arr) => {
                    for b in arr {
                        if let Some(n) =
                            b.as_table().and_then(|t| t.get("name")).and_then(|v| v.as_str())
                        {
                            explicit.push(n.to_string());
                        }
                    }
                },
                toml::Value::Table(t) => {
                    if let (Some(n), Some(_)) = (t.get("name").and_then(|v| v.as_str()), Some(())) {
                        explicit.push(n.to_string());
                    }
                },
                _ => {},
            }
        }
        if !explicit.is_empty() {
            names.extend(explicit);
            continue;
        }
        let dir = path.parent().unwrap_or(Path::new(""));
        if let Some(pkg) = &pkg_name
            && dir.join("src/main.rs").is_file()
        {
            names.insert(pkg.clone());
        }
        let bindir = dir.join("src/bin");
        if let Ok(entries) = std::fs::read_dir(&bindir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e == "rs")
                    && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                {
                    names.insert(stem.to_string());
                }
            }
        }
    }
    names
}

pub(super) fn artifact_path_problems_at(
    root: &Path,
    texts: &BTreeMap<String, String>,
) -> Vec<String> {
    let bins = workspace_bin_names(root);
    if bins.is_empty() {
        return Vec::new();
    }
    let bins_list = bins.iter().cloned().collect::<Vec<_>>().join(", ");
    let mut problems = Vec::new();
    for (path, text) in texts {
        for (line_no, line) in text.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            for cap in ARTIFACT_PATH.captures_iter(line) {
                let Some(name) = cap.get(1).map(|m| m.as_str().to_string()) else {
                    continue;
                };
                let stem = name.strip_suffix(".exe").unwrap_or(&name).to_string();
                if bins.contains(&stem) {
                    continue;
                }
                problems.push(format!(
                    "{path}:{}: 引用了不存在的产物 `{name}`（cargo 的产物名是 target 名，不是包名；当前 workspace 的 bin：{}）",
                    line_no + 1,
                    if bins_list.is_empty() {
                        "（无）".to_string()
                    } else {
                        bins_list.clone()
                    }
                ));
            }
        }
    }
    problems
}
