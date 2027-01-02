//! 编辑/修复载荷解析与公开 API 合并。

use std::path::{Path, PathBuf};

use crate::types::EditRequest;

use super::gates::truncate_chars;

/// 解析「复杂变更」的编辑列表。
///
/// 理想输入是裸数组 `[{path, old_string, new_string}, ...]`，但弱模型（本地 3B/8B）
/// 常给成：
/// - 单个对象 `{...}`（把数组当元素）；
/// - 包裹层 `{"edits": [...]}` / `{"changes": [...]}`；
/// - 前后带 ```json 代码围栏。
///
/// 这些都不该让一次修复直接失败 —— 解析层接受它们，语义不变。
pub(crate) fn parse_edit_requests(raw: &str) -> Result<Vec<EditRequest>, String> {
    let value = parse_json_payload(raw)?;

    let array = match value {
        serde_json::Value::Array(items) => items,
        obj @ serde_json::Value::Object(_) => {
            // 包裹层：取第一个数组值（edits/changes/...）
            let nested = obj.as_object().and_then(|m| m.values().find(|v| v.is_array()).cloned());
            match nested {
                Some(serde_json::Value::Array(items)) => items,
                // 无数组值：按单个 edit 处理
                _ => vec![obj],
            }
        },
        _ => return Err("expected a JSON array or object of edits".to_string()),
    };

    array
        .into_iter()
        .map(|item| {
            serde_json::from_value::<EditRequest>(item).map_err(|e| format!("invalid edit: {e}"))
        })
        .collect()
}

/// 去掉 ```json 围栏并解析 JSON。
fn parse_json_payload(raw: &str) -> Result<serde_json::Value, String> {
    let text = raw.trim();
    let text =
        text.strip_prefix("```json").or_else(|| text.strip_prefix("```")).map_or(text, |s| s);
    let text = text.strip_suffix("```").unwrap_or(text).trim();
    serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))
}

/// `{"path":..., "content":...}` —— 整文件重写请求。
#[derive(serde::Deserialize)]
struct FileRewrite {
    path: String,
    content: String,
}

/// 从响应中提取整文件重写请求（接受数组 / `{"files":[...]}` / 单个对象）。
fn collect_rewrites(value: &serde_json::Value) -> Vec<FileRewrite> {
    let items: Vec<&serde_json::Value> = match value {
        serde_json::Value::Array(items) => items.iter().collect(),
        serde_json::Value::Object(map) => match map.get("files") {
            Some(serde_json::Value::Array(items)) => items.iter().collect(),
            _ => vec![value],
        },
        _ => Vec::new(),
    };

    items
        .into_iter()
        .filter_map(
            |item| match serde_json::from_value::<FileRewrite>(item.clone()) {
                Ok(rw) => Some(rw),
                Err(e) => {
                    tracing::warn!(
                        target: "dev",
                        error = %e,
                        item = %item,
                        "整文件重写项解析失败，已跳过该项"
                    );
                    None
                },
            },
        )
        .collect()
}

/// 去掉模型包在**文件内容外面**的 markdown 围栏（```rust ... ```）。
///
/// 弱模型经常把「完整文件内容」也套进代码围栏；若原样落盘，围栏会变成源码，
/// 编译必然失败（S2 实测：`error: expected one of ! or ::, found keyword pub`）。
/// 只有首尾都是围栏时才剥离，避免破坏本来就以 ``` 开头的合法文件。
pub(crate) fn strip_code_fence(content: &str) -> String {
    let trimmed = content.trim();
    if !trimmed.starts_with("```") || !trimmed.ends_with("```") || trimmed.chars().count() < 6 {
        return content.to_string();
    }
    let rest = &trimmed[3..];
    let inner = match rest.find('\n') {
        Some(idx) => &rest[idx + 1..],
        None => rest,
    };
    let inner = inner.strip_suffix("```").unwrap_or(inner);
    format!("{}\n", inner.trim_end())
}

/// 提取一段内容里的**公开 API 声明行**（`pub fn` / `pub struct` / …）。
///
/// 用于「修复不得删除公开 API」的约束：闸门修复的目标是让命令通过，
/// 顺手删掉用户已有的公开函数不是目标（实测 3B 修复时把 `pub fn add` 删了，
/// 而 `cargo test` 依然通过 —— 闸门只检查被测行为）。
pub fn public_api_signatures(content: &str) -> Vec<String> {
    content
        .lines()
        .map(|line| line.trim())
        .filter(|line| {
            [
                "pub fn ",
                "pub struct ",
                "pub enum ",
                "pub trait ",
                "pub const ",
                "pub static ",
                "pub type ",
                "pub mod ",
                "pub union ",
            ]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        })
        .map(|line| {
            // 只取 `{` 之前的**签名**部分：函数体重新排版（单行改多行）不算
            // API 变更，否则修复只要重排格式就会被误判成删了公开 API。
            line.split('{').next().unwrap_or(line).trim().to_string()
        })
        .collect()
}

/// 比较新旧内容，返回**被删除**的公开 API 声明。
pub fn deleted_public_apis(old_content: &str, new_content: &str) -> Vec<String> {
    let new_set = public_api_signatures(new_content);
    public_api_signatures(old_content)
        .into_iter()
        .filter(|sig| !new_set.iter().any(|n| n == sig))
        .collect()
}

/// 应用一次修复响应：优先整文件重写，其次精确编辑。
///
/// 任一改写/编辑失败都返回 `Err` —— 闸门不能把「没改成」记成成功。
pub(crate) fn apply_repair_response(raw: &str, repair_context: &str) -> Result<String, String> {
    let value = parse_json_payload(raw)?;

    let rewrites = collect_rewrites(&value);
    if !rewrites.is_empty() {
        // 修复不得删除公开 API：先留快照，应用后比对，发现删除就回滚。
        let mut snapshots: Vec<(PathBuf, Option<String>)> = Vec::new();
        for rw in &rewrites {
            let path = PathBuf::from(&rw.path);
            let before = match std::fs::read_to_string(&path) {
                Ok(content) => Some(content),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    tracing::warn!(
                        target: "dev",
                        path = %path.display(),
                        error = %e,
                        "修复重写前快照读取失败，将按无原文继续（遗漏公开 API 的补回防线失效）"
                    );
                    None
                },
                Err(_) => None,
            };
            snapshots.push((path, before));
        }

        let mut summary = Vec::new();
        for rw in rewrites {
            let content = strip_code_fence(&rw.content);
            noema_tools_system::file::write(Path::new(&rw.path), &content)
                .map_err(|e| format!("rewrite failed for {}: {e}", rw.path))?;
            summary.push(format!("Rewrote {}", rw.path));
        }

        let restored = merge_back_missing_public_apis(&snapshots, repair_context);
        if !restored.is_empty() {
            summary.push(format!(
                "restored {} existing public API item(s) dropped by the repair: {}",
                restored.len(),
                restored.join(", ")
            ));
        }
        return Ok(summary.join("\n"));
    }

    let edits = parse_edit_requests(raw)?;
    if edits.is_empty() {
        return Err("repair response contained no edits".to_string());
    }
    let mut snapshots: Vec<(PathBuf, Option<String>)> = Vec::new();
    for edit in &edits {
        let path = PathBuf::from(&edit.path);
        let before = match std::fs::read_to_string(&path) {
            Ok(content) => Some(content),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!(
                    target: "dev",
                    path = %path.display(),
                    error = %e,
                    "修复编辑前快照读取失败，将按无原文继续（遗漏公开 API 的补回防线失效）"
                );
                None
            },
            Err(_) => None,
        };
        snapshots.push((path, before));
    }

    let mut summary = Vec::new();
    for edit in edits {
        noema_tools_system::file::edit(Path::new(&edit.path), &edit.old_string, &edit.new_string)
            .map_err(|e| format!("edit failed for {}: {e}", edit.path))?;
        summary.push(format!("Applied edit to {}", edit.path));
    }

    let restored = merge_back_missing_public_apis(&snapshots, repair_context);
    if !restored.is_empty() {
        summary.push(format!(
            "restored {} existing public API item(s) dropped by the repair: {}",
            restored.len(),
            restored.join(", ")
        ));
    }
    Ok(summary.join("\n"))
}

/// 从一条公开 API 声明里取出标识符名（`pub fn add(...)` → `add`）。
fn api_identifier(signature: &str) -> Option<String> {
    let rest = [
        "pub fn ",
        "pub struct ",
        "pub enum ",
        "pub trait ",
        "pub const ",
        "pub static ",
        "pub type ",
        "pub mod ",
        "pub union ",
    ]
    .iter()
    .find_map(|prefix| signature.strip_prefix(prefix))?;
    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// 收集工作区里的**测试文件**内容，作为闸门修复的额外上下文。
///
/// 测试文件才是「期望的 API 长什么样」的权威说明：实测 3B 模型在 s3 里把函数
/// 写成了模块声明（`pub mod multiply;`），因为它没看到测试里的
/// `use l3_s3::multiply;`（函数导入）。错误输出只点名了 `src/lib.rs`，测试文件
/// 没进上下文，于是模型无从判断该定义函数还是模块。
pub(super) fn gate_test_context() -> String {
    gate_test_context_in(std::path::Path::new("."))
}

/// `gate_test_context` 的可测版本：从 `root` 下找测试文件。
pub(crate) fn gate_test_context_in(root: &std::path::Path) -> String {
    let mut ctx = String::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in ["tests", "test", "src/tests"] {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    for path in files.iter().take(2) {
        if let Ok(content) = std::fs::read_to_string(path) {
            ctx.push_str(&format!(
                "--- {} (test expectations) ---\n{}\n",
                path.display(),
                truncate_chars(&content, 2000)
            ));
        }
    }
    if ctx.is_empty() {
        return String::new();
    }
    format!(
        "Test files (they define the expected API — a `use x::y;` import means a FUNCTION, not a module):\n{ctx}"
    )
}

/// 从旧内容里抽出某个公开 API 的**完整代码块**（按大括号配平）。
fn extract_api_block(content: &str, signature: &str) -> Option<String> {
    let lines: Vec<&str> = content.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim() == signature || line.trim().starts_with(signature))?;
    let mut depth = 0i32;
    let mut block = Vec::new();
    for line in &lines[start..] {
        block.push(*line);
        depth += line.matches('{').count() as i32;
        depth -= line.matches('}').count() as i32;
        if depth <= 0 {
            // 没有大括号的声明（`pub const X: u32 = 1;`）单行即完整
            break;
        }
    }
    Some(block.join("\n"))
}

/// 若新内容**遗漏**了既有公开 API，把它们从旧内容里**补回去**。
///
/// 返回 (合并后的内容, 补回的 API 列表)。
///
/// 背景：弱模型做「加一个函数」时习惯**整文件重写**，而重写常常只保留它新写
/// 的部分 —— 既有公开函数被顺手删掉。闸门只检查被测行为，发现不了（实测 s3 里
/// `pub fn add` 被删，`cargo test` 照样 PASS）。这里把遗漏的公开 API 补回，
/// 既保住用户的代码，也让任务能真正完成。
pub fn merge_missing_public_apis(before: &str, after: &str) -> (String, Vec<String>) {
    let deleted = deleted_public_apis(before, after);
    if deleted.is_empty() {
        return (after.to_string(), Vec::new());
    }
    let mut merged = after.to_string();
    if !merged.ends_with('\n') {
        merged.push('\n');
    }
    let mut restored = Vec::new();
    for signature in &deleted {
        if let Some(block) = extract_api_block(before, signature) {
            merged.push_str(&block);
            merged.push('\n');
            restored.push(signature.clone());
        }
    }
    (merged, restored)
}

/// 闸门修复若**遗漏**了既有公开 API → 把它补回去（闸门自己点名要删的除外）。
///
/// 闸门修复的目标是「让命令通过」，不是「重构用户的 API」。实测弱模型会在
/// 全文件重写时顺手删掉不相关的公开函数，而客观闸门（只检查被测行为）照样
/// 通过 —— 破坏就此静默发生。补回而不是拒绝：拒绝会让「加个函数」这类任务
/// 在弱模型下永远做不成（实测 s3）。
///
/// 例外：**闸门自己要求删掉**该 API 时允许删除（验证输出里点名了它）。
///
/// 返回补回了哪些 API（空 = 无事发生）。
pub(super) fn merge_back_missing_public_apis(
    snapshots: &[(PathBuf, Option<String>)],
    verification_output: &str,
) -> Vec<String> {
    let mut restored: Vec<String> = Vec::new();
    for (path, before) in snapshots {
        let Some(before) = before else { continue };
        let Ok(after) = std::fs::read_to_string(path) else {
            continue;
        };
        // 闸门点名要删的 API → 允许删（否则「删除某个函数」类任务永远做不成）。
        let requested: Vec<String> = deleted_public_apis(before, &after)
            .into_iter()
            .filter(|sig| {
                api_identifier(sig).map(|name| verification_output.contains(&name)).unwrap_or(false)
            })
            .collect();
        let (merged, mut added) = merge_missing_public_apis(before, &after);
        added.retain(|sig| !requested.contains(sig));
        if added.is_empty() {
            continue;
        }
        if noema_tools_system::file::write(path, &merged).is_ok() {
            restored.extend(added);
        }
    }
    restored
}
