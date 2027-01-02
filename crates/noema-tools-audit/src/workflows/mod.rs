/// noema-tools-audit 中工作流（GitHub Actions workflow）引用完整性审计的实现
/// （原 `scripts/audit_workflows.py`）。
///
/// 检查五类静默失效：无来源的 step（步骤）引用、重复 step id、前向引用、
/// 无来源的 needs（依赖）引用、未设 timeout-minutes（超时分钟）的 job；
/// 外加门禁脚本接线、`continue-on-error` 吞门禁、工具链来源一致性与产物名检查。
///
/// 位置模型：Python 版用 `yaml.compose` 节点标记（marker）拿行号；
/// 这里用行区间模型替代——按缩进切分顶层键、`jobs` 下的 job 块与 `steps` 列表，
/// 区间取「本节点首行到次节点首行（或文件末）」的半开区间，与节点标记的
/// `[start_line, end_line)` 语义对齐（`end_mark.line` 即下一节点首行）。
///
/// ## 子模块
/// - `parse`：YAML-ish 行区间解析与 step/needs 引用提取
/// - `checks`：引用/门禁/工具链/产物名检查
/// - `self_check`：内置自检样例
mod checks;
mod parse;
mod self_check;

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::Result as AnyResult;

use checks::{
    artifact_path_problems_at, audit_scripts_wired, check_text, discover_gate_scripts,
    gate_markers, swallowed_gates, toolchain_pin_problems,
};
use self_check::self_check;

const WORKFLOW_GLOBS: [&str; 2] = [".github/workflows/*.yml", ".github/workflows/*.yaml"];

fn audit_root() -> PathBuf {
    std::env::var("AUDIT_ROOT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

pub fn audit_workflows(run_self_check: bool) -> AnyResult<i32> {
    let root = audit_root();
    if run_self_check {
        let failures = self_check(&root);
        if failures.is_empty() {
            println!("✅ 自检通过");
            return Ok(0);
        }
        eprintln!("自检失败：");
        for f in &failures {
            eprintln!("  - {f}");
        }
        return Ok(2);
    }

    // 发现 workflow 文件（相对路径以便输出与 Python 的 relpath 一致）。
    let wf_dir = root.join(".github/workflows");
    let mut paths: Vec<PathBuf> = Vec::new();
    for ext in ["yml", "yaml"] {
        if let Ok(entries) = std::fs::read_dir(&wf_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e == ext) {
                    paths.push(p);
                }
            }
        }
    }
    paths.sort();
    // 相对路径（去掉 root 前缀）。
    let rels: Vec<String> = paths
        .iter()
        .map(|p| {
            p.strip_prefix(&root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| p.to_string_lossy().replace('\\', "/"))
        })
        .collect();
    if paths.is_empty() {
        eprintln!("未找到任何 workflow（{}）", WORKFLOW_GLOBS.join(" 或 "));
        return Ok(1);
    }

    let mut wf_texts: BTreeMap<String, String> = BTreeMap::new();
    for (p, rel) in paths.iter().zip(rels.iter()) {
        if let Ok(text) = std::fs::read_to_string(p) {
            wf_texts.insert(rel.clone(), text);
        }
    }

    let mut total_refs = 0usize;
    let mut total_needs = 0usize;
    let mut problems: Vec<String> = Vec::new();

    for (path, rel) in paths.iter().zip(rels.iter()) {
        let Some(text) = wf_texts.get(rel) else {
            continue;
        };
        let _ = path;
        match check_text(text) {
            Ok(got) => {
                total_refs += got.n_refs;
                total_needs += got.n_needs;
                if got.orphans.is_empty()
                    && got.dups.is_empty()
                    && got.fwd.is_empty()
                    && got.bad_needs.is_empty()
                    && got.no_timeout.is_empty()
                {
                    println!(
                        "✅ {rel}: {} 个 step 引用、{} 个 needs 引用全部有来源",
                        got.n_refs, got.n_needs
                    );
                } else {
                    for (line_no, job_name, step_id) in &got.orphans {
                        let where_ = match job_name {
                            None => "workflow 级".to_string(),
                            Some(j) => format!("job `{j}`"),
                        };
                        problems.push(format!(
                            "{rel}:{line_no}: {where_} 引用了无来源的 step `{step_id}`"
                        ));
                    }
                    for (job_name, step_id, count) in &got.dups {
                        problems.push(format!(
                            "{rel}: job `{job_name}` 内 step id `{step_id}` 重复 {count} 次"
                        ));
                    }
                    for (line_no, job_name, step_id, reason) in &got.fwd {
                        problems.push(format!(
                            "{rel}:{line_no}: job `{job_name}` 的 step `{step_id}` {reason}"
                        ));
                    }
                    for (src_job, missing) in &got.bad_needs {
                        problems.push(format!(
                            "{rel}: job `{src_job}` 的 needs 引用了不存在的 job `{missing}`"
                        ));
                    }
                    for job_name in &got.no_timeout {
                        problems.push(format!(
                            "{rel}: job `{job_name}` 未设 timeout-minutes，将占用 runner 至多 360 分钟"
                        ));
                    }
                }
            },
            Err(e) => problems.push(format!("{rel}: 解析失败 {e}")),
        }
    }

    let gate_scripts = discover_gate_scripts(&root);
    if !gate_scripts.is_empty() {
        for (script, why) in audit_scripts_wired(&gate_scripts, &wf_texts) {
            problems.push(format!("{script}: {why}"));
        }
        let markers = gate_markers(&gate_scripts);
        for rel in &rels {
            let Some(text) = wf_texts.get(rel) else {
                continue;
            };
            for script in swallowed_gates(&markers, text) {
                problems.push(format!(
                    "{script}: {rel} 所在 step 设了 continue-on-error，该门禁失败不会让 CI 变红"
                ));
            }
        }
    }

    for p in toolchain_pin_problems(&root, &wf_texts) {
        problems.push(p);
    }
    for p in artifact_path_problems_at(&root, &wf_texts) {
        problems.push(p);
    }

    if !problems.is_empty() {
        eprintln!();
        for p in &problems {
            eprintln!("❌ {p}");
        }
        eprintln!(
            "\n提示：steps context 只在**当前 job** 内可见（GitHub 文档：「steps that have an id specified and have already run in the current job」），且只为显式声明 id 的 step 暴露数据。无来源或跨 job 的引用会静默展开为空字符串——不会让 CI 变红，只会在渲染结果里表现为空链接或缺值。"
        );
        eprintln!(
            "同一 job 内重复的 step id 会让引用读到后一个 step 的结果；引用尚未执行的后续 step（含自我引用）则恒为空——steps context 只含已跑完的 step，两者都不会有提示。"
        );
        eprintln!(
            "needs 只能引用同一 workflow 内的 job，跨 workflow 引用会让整个 workflow 被判为 Invalid 而完全无法运行。"
        );
        eprintln!(
            "未设 timeout-minutes 的 job 不会报错也不会变红，但卡住时会静默占用 runner 达 GitHub 默认的 360 分钟上限，期间 PR 一直显示「检查进行中」。"
        );
        eprintln!(
            "工具链必须只有一个来源：workflow 一律 `uses: ./.github/actions/setup-rust`，它从 rust-toolchain.toml 读 channel 再交给 dtolnay/rust-toolchain 安装。直接写 `dtolnay/rust-toolchain@nightly` 装的是浮动 nightly，而 cargo 按仓库 pin 找 `nightly-YYYY-MM-DD` —— 两者不是同一个工具链，clippy/rustfmt/target 会全装在用不到的那一个上。"
        );
        return Ok(2);
    }

    println!(
        "\n✅ 共检查 {} 个 workflow，{} 个 step 引用与 {} 个 needs 引用全部有来源",
        paths.len(),
        total_refs,
        total_needs
    );
    Ok(0)
}
