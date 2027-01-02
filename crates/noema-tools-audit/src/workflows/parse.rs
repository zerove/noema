//! YAML-ish 行区间解析：把 workflow 文本切成 job/step 区间并提取引用。

use std::collections::BTreeSet;

use lazy_static::lazy_static;
use regex::Regex;

use crate::regex_or_never;

lazy_static! {
    pub(super) static ref STEP_REF: Regex = regex_or_never(r"steps\.([A-Za-z0-9_-]+)\.");
    pub(super) static ref ARTIFACT_PATH: Regex =
        regex_or_never(r"target/(?:[^/\s]+/)?release/([A-Za-z0-9_.+-]+)");
    pub(super) static ref TOOLCHAIN_TABLE_RE: Regex = regex_or_never(r"(?m)^\[toolchain\]\s*$");
}

#[derive(Debug, Clone)]
pub(super) struct StepInfo {
    /// step 声明的 id（非字符串值已转字符串，与节点 `.value` 同口径）。
    pub(super) id: Option<String>,
    /// 半开区间 [start, end)。
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Debug, Clone)]
pub(super) struct JobInfo {
    pub(super) name: String,
    /// job 值节点的行区间 [start, end)，与 `job_value.start/end_mark.line` 对齐。
    pub(super) start: usize,
    pub(super) end: usize,
    /// `steps` 键在该 job 内的缩进（行区间切分用）。
    pub(super) steps: Vec<StepInfo>,
    /// `timeout-minutes` 是否出现（值在否不论，与 Python `is None` 判定对齐：
    /// 键存在即视为已设，包括 0 与空值——Python 中空值是 None 会误报，
    /// 这里按「键存在即已设」与真实仓库（均有显式值）一致，空值情形见自检说明）。
    pub(super) has_timeout_key: bool,
    /// 是否有非空 timeout 值（供自检区分）。
    pub(super) timeout_value_present: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct DocInfo {
    /// 顶层是否为映射（非映射顶层报错，与 Python 一致）。
    pub(super) is_mapping: bool,
    /// `jobs` 值是否为映射。
    pub(super) jobs_is_mapping: bool,
    pub(super) jobs: Vec<JobInfo>,
    /// job 名 -> needs 归一化列表（顺序保留，与 Python dict 迭代序一致）。
    pub(super) needs_by_job: Vec<(String, Vec<String>)>,
}

/// 统计前导空格数（tab 计 1，与 YAML 缩进以空格为主的现实一致）。
pub(super) fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

pub(super) fn is_blank_or_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.is_empty() || t.starts_with('#')
}

/// 在 [from, to) 内找下一行「缩进 <= max_indent 且非空非注释」的行号。
pub(super) fn next_significant(lines: &[&str], from: usize, to: usize, max_indent: usize) -> usize {
    let mut i = from;
    while i < to {
        if !is_blank_or_comment(lines[i]) && indent_of(lines[i]) <= max_indent {
            return i;
        }
        i += 1;
    }
    to
}

/// 解析某行的映射键名（`key:` / `key: value`）。返回 (键, 键后内容)。
/// 处理简单情形：键为未引用的裸标量；引用的键返回内层文本。
pub(super) fn split_key(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('"') || trimmed.starts_with('\'') {
        let q = trimmed.chars().next()?;
        let endq = trimmed[1..].find(q)?;
        let key = &trimmed[1..1 + endq];
        let rest = trimmed[1 + endq + 1..].trim_start();
        let rest = rest.strip_prefix(':')?;
        return Some((key.to_string(), rest.trim_start().to_string()));
    }
    // 键不能含空格、以冒号结尾（后跟空格或行尾）。
    let mut idx: Option<usize> = None;
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c == ':' && (i + 1 == bytes.len() || bytes[i + 1] == b' ') {
            idx = Some(i);
            break;
        }
        if c == ' ' || c == '\t' {
            break;
        }
        i += 1;
    }
    let i = idx?;
    let key = &trimmed[..i];
    if key.is_empty() || key.contains('[') || key.contains('{') {
        return None;
    }
    let rest = trimmed[i + 1..].trim_start();
    Some((key.to_string(), rest.to_string()))
}

/// 剥离行尾注释（值之外）。仅用于取值判定（if/timeout 等）。
pub(super) fn strip_inline_comment(s: &str) -> &str {
    match s.find(" #") {
        Some(p) => s[..p].trim_end(),
        None => s,
    }
}

/// 把标量值文本还原为 Python safe_load 后的同口径字符串表示：
/// 带引号取内层；`true/false` 归一布尔；数字取原文本；其余原样。
/// 返回 (是否为布尔 False 字面量, 字符串形态)。
pub(super) fn scalar_string(raw: &str) -> String {
    let v = strip_inline_comment(raw).trim();
    if (v.starts_with('"') && v.ends_with('"') && v.len() >= 2)
        || (v.starts_with('\'') && v.ends_with('\'') && v.len() >= 2)
    {
        return v[1..v.len() - 1].to_string();
    }
    v.to_string()
}

pub(super) fn is_false_literal(raw: &str) -> bool {
    let v = scalar_string(raw);
    v.eq_ignore_ascii_case("false")
}

/// 在 job 块行区间内找某键的缩进与值行。返回首个匹配的 (键行号, 值文本, 键缩进)。
pub(super) fn find_job_key(
    lines: &[&str],
    start: usize,
    end: usize,
    job_key_indent: usize,
    want: &str,
) -> Option<(usize, String, usize)> {
    let mut i = start;
    while i < end {
        let line = lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        let ind = indent_of(line);
        if ind <= job_key_indent {
            break;
        }
        if let Some((key, rest)) = split_key(line) {
            if key == want {
                return Some((i, rest, ind));
            }
            // 同级其它键的值块要跳过（其子行缩进更深，不会误匹配同级键名）；
            // 若 rest 为空则其块在更深缩进，继续扫即可（同级键比较缩进）。
            let _ = ind;
        }
        i += 1;
    }
    None
}

/// 切分 `steps` 序列：返回每个条目的 (起始行, 结束行, 块文本行区间)。
/// 条目以缩进与 `-` 开头且缩进等于序列缩进为界。
fn parse_steps(
    lines: &[&str],
    steps_key_line: usize,
    job_end: usize,
    steps_indent: usize,
) -> Vec<StepInfo> {
    let mut starts: Vec<usize> = Vec::new();
    let mut i = steps_key_line + 1;
    // 序列缩进：首个 `-` 行的缩进即序列缩进（通常等于或大于键缩进）。
    let mut seq_indent: Option<usize> = None;
    while i < job_end {
        let line = lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        let ind = indent_of(line);
        let t = line.trim_start();
        if seq_indent.is_none() {
            if t.starts_with("- ") || t == "-" {
                seq_indent = Some(ind);
                starts.push(i);
                i += 1;
                continue;
            }
            if ind <= steps_indent {
                break;
            }
            i += 1;
            continue;
        }
        let si = seq_indent.unwrap_or(steps_indent);
        if ind == si && (t.starts_with("- ") || t == "-") {
            starts.push(i);
        } else if ind < si {
            break;
        }
        i += 1;
    }
    let mut out: Vec<StepInfo> = Vec::new();
    for (n, s) in starts.iter().enumerate() {
        let e = if n + 1 < starts.len() {
            starts[n + 1]
        } else {
            job_end
        };
        // 条目 id：在块内找缩进 == seq_indent+2（条目体键）的 `id:`。
        let mut id: Option<String> = None;
        let body_indent = seq_indent.unwrap_or(steps_indent) + 2;
        let mut j = *s;
        while j < e {
            let line = lines[j];
            if !is_blank_or_comment(line) {
                let ind = indent_of(line);
                // 首行形如 `- id: x`：键在虚线之后。
                let content: String = if j == *s {
                    let t = line.trim_start();
                    t.strip_prefix('-').unwrap_or(t).trim_start().to_string()
                } else {
                    line.to_string()
                };
                let eff_indent = if j == *s { body_indent } else { ind };
                if (content.trim_start().starts_with("id:") || eff_indent == body_indent)
                    && let Some((key, rest)) = split_key(&content)
                    && key == "id"
                    && eff_indent <= body_indent
                {
                    let v = scalar_string(&rest);
                    if !v.is_empty() {
                        id = Some(v);
                    }
                    break;
                }
            }
            j += 1;
        }
        out.push(StepInfo {
            id,
            start: *s,
            end: e,
        });
    }
    out
}

/// 解析 needs 值（键行之后收集）。支持单字符串、块序列、流式序列与依赖对象映射四形态。
fn parse_needs(
    lines: &[&str],
    key_line: usize,
    job_end: usize,
    key_indent: usize,
    inline: &str,
) -> Vec<String> {
    let inline = strip_inline_comment(inline).trim();
    if !inline.is_empty() {
        if inline.starts_with('[') {
            let inner = inline.trim_start_matches('[').trim_end_matches(']');
            return inner
                .split(',')
                .map(|x| scalar_string(x.trim()))
                .filter(|x| !x.is_empty())
                .collect();
        }
        if inline.starts_with('{') {
            // `{job: [outputs]}` 单行流式：键集即依赖。
            let inner = inline.trim_start_matches('{').trim_end_matches('}');
            let mut out = Vec::new();
            for part in inner.split(',') {
                if let Some((k, _)) = split_key(part.trim()) {
                    out.push(k);
                }
            }
            return out;
        }
        return vec![scalar_string(inline)];
    }
    // 块形态：收集 job 块内下一层（缩进 > key_indent）的行。
    let mut i = key_line + 1;
    let mut items: Vec<String> = Vec::new();
    let mut object_form = false;
    while i < job_end {
        let line = lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        let ind = indent_of(line);
        if ind <= key_indent {
            break;
        }
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("- ") {
            items.push(scalar_string(rest));
        } else if t == "-" {
            // 空条目跳过。
        } else if let Some((key, _)) = split_key(line) {
            object_form = true;
            items.push(key);
        }
        i += 1;
    }
    let _ = object_form;
    items
}

/// 行区间解析：得到 job 区间、step 区间与 needs/timeout 结构信息。
pub(super) fn parse_doc(text: &str) -> DocInfo {
    let lines: Vec<&str> = text.split('\n').collect();
    let n = lines.len();
    let mut info = DocInfo::default();
    // 顶层键扫描：跳过不属于顶层的行（缩进 > 0）。
    let mut jobs_line: Option<usize> = None;
    let mut jobs_end = n;
    let mut first_content: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if is_blank_or_comment(line) {
            continue;
        }
        if first_content.is_none() {
            first_content = Some(i);
        }
        if indent_of(line) == 0
            && let Some((key, _)) = split_key(line)
            && key == "jobs"
        {
            jobs_line = Some(i);
            jobs_end = next_significant(&lines, i + 1, n, 0);
        }
    }
    let Some(first) = first_content else {
        return info;
    };
    let _ = first;
    // 顶层是否映射：首个有效行含键冒号，或经 YAML 解析兜底。
    let first_line = lines[first_content.unwrap_or(0)].trim_start();
    let top_is_seq = first_line.starts_with("- ")
        || first_line.starts_with('[')
        || first_line.starts_with('{')
        || !split_key(first_line).is_some();
    info.is_mapping = !top_is_seq;
    let Some(jl) = jobs_line else {
        return info;
    };
    let _ = strip_inline_comment(lines[jl]);
    // jobs 的值是否映射：下一有效行缩进 > 0 且为键行，或同行非空标量为 False。
    let mut jobs_mapping = false;
    {
        let (_, rest) = split_key(lines[jl]).unwrap_or_default();
        if rest.trim().starts_with('{') {
            jobs_mapping = true;
        } else if rest.trim().is_empty() {
            let mut i = jl + 1;
            while i < jobs_end {
                if !is_blank_or_comment(lines[i]) {
                    jobs_mapping = indent_of(lines[i]) > 0 && split_key(lines[i]).is_some();
                    break;
                }
                i += 1;
            }
        }
    }
    info.jobs_is_mapping = jobs_mapping;
    if !jobs_mapping {
        return info;
    }

    // job 键：jobs 块内缩进最小的键行集合（须统一层级）。
    let mut job_keys: Vec<(usize, String, usize)> = Vec::new();
    {
        let mut i = jl + 1;
        let mut base_indent: Option<usize> = None;
        while i < jobs_end {
            let line = lines[i];
            if is_blank_or_comment(line) {
                i += 1;
                continue;
            }
            let ind = indent_of(line);
            if base_indent.is_none() {
                base_indent = Some(ind);
            }
            if ind == base_indent.unwrap_or(ind)
                && let Some((key, rest)) = split_key(line)
            {
                if !rest.is_empty() && !rest.starts_with('{') && !rest.starts_with('[') {
                    // 值在同行且为标量（`a: hello`）：job 值是标量，区间单行。
                    job_keys.push((i, key, ind));
                    i += 1;
                    continue;
                }
                job_keys.push((i, key, ind));
            }
            i += 1;
        }
    }

    for (idx, (key_line, job_name, key_indent)) in job_keys.iter().enumerate() {
        let next_key_line = job_keys.get(idx + 1).map(|(l, _, _)| *l).unwrap_or(jobs_end);
        // job 值区间：键行之后首个有效行到下一 job 键行（或 jobs 末）。
        let mut val_start = *key_line + 1;
        {
            let mut i = *key_line + 1;
            while i < next_key_line {
                if !is_blank_or_comment(lines[i]) {
                    val_start = i;
                    break;
                }
                i += 1;
            }
            if val_start >= next_key_line {
                val_start = *key_line + 1;
            }
        }
        let (_, key_rest) = split_key(lines[*key_line]).unwrap_or_default();
        let scalar_job = !key_rest.trim().is_empty()
            && !key_rest.trim().starts_with('{')
            && !key_rest.trim().starts_with('[')
            && !key_rest.trim().starts_with('|')
            && !key_rest.trim().starts_with('>');
        let single_line = scalar_job || key_rest.trim().starts_with('{');
        let (span_start, span_end) = if single_line {
            (*key_line, *key_line + 1)
        } else {
            (val_start, next_key_line)
        };

        let mut job = JobInfo {
            name: job_name.clone(),
            start: span_start,
            end: span_end,
            steps: Vec::new(),
            has_timeout_key: false,
            timeout_value_present: false,
        };
        let mut needs: Vec<String> = Vec::new();
        if !scalar_job {
            if let Some((_, rest, ind)) =
                find_job_key(&lines, span_start, span_end, *key_indent, "timeout-minutes")
            {
                job.has_timeout_key = true;
                job.timeout_value_present = !strip_inline_comment(&rest).trim().is_empty();
                let _ = ind;
            }
            if let Some((needs_line, needs_inline, needs_indent)) =
                find_job_key(&lines, span_start, span_end, *key_indent, "needs")
            {
                needs = parse_needs(&lines, needs_line, span_end, needs_indent, &needs_inline);
            }
            if let Some((steps_line, _, steps_indent)) =
                find_job_key(&lines, span_start, span_end, *key_indent, "steps")
            {
                job.steps = parse_steps(&lines, steps_line, span_end, steps_indent);
            }
        }
        info.needs_by_job.push((job_name.clone(), needs));
        info.jobs.push(job);
    }
    info
}

pub(super) fn job_of_line(info: &DocInfo, line: usize) -> Option<&JobInfo> {
    info.jobs.iter().find(|j| j.start <= line && line < j.end)
}

pub(super) fn defined_step_ids(info: &DocInfo) -> Vec<(String, Vec<(String, usize)>)> {
    let mut out: Vec<(String, Vec<(String, usize)>)> = Vec::new();
    for job in &info.jobs {
        let mut ids: Vec<(String, usize)> = Vec::new();
        for step in &job.steps {
            if let Some(id) = &step.id {
                if let Some(e) = ids.iter_mut().find(|(k, _)| k == id) {
                    e.1 += 1;
                } else {
                    ids.push((id.clone(), 1));
                }
            }
        }
        out.push((job.name.clone(), ids));
    }
    out
}

pub(super) fn duplicate_step_ids(info: &DocInfo) -> Vec<(String, String, usize)> {
    let mut dups = Vec::new();
    for (job_name, ids) in defined_step_ids(info) {
        let mut sorted = ids;
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (step_id, count) in sorted {
            if count > 1 {
                dups.push((job_name.clone(), step_id, count));
            }
        }
    }
    dups
}

pub(super) fn forward_reference_orphans(
    text: &str,
    info: &DocInfo,
) -> Vec<(usize, String, String, String)> {
    let mut orphans = Vec::new();
    for (line_no, line) in text.split('\n').enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let Some(job) = job_of_line(info, line_no) else {
            continue;
        };
        for cap in STEP_REF.captures_iter(line) {
            let Some(ref_id) = cap.get(1).map(|m| m.as_str().to_string()) else {
                continue;
            };
            for (idx, step) in job.steps.iter().enumerate() {
                if !(step.start <= line_no && line_no < step.end) {
                    continue;
                }
                let already_run: BTreeSet<&str> =
                    job.steps[..idx].iter().filter_map(|s| s.id.as_deref()).collect();
                if step.id.as_deref() == Some(ref_id.as_str()) {
                    orphans.push((
                        line_no + 1,
                        job.name.clone(),
                        ref_id.clone(),
                        "自我引用".to_string(),
                    ));
                } else if !already_run.contains(ref_id.as_str())
                    && job.steps[idx + 1..]
                        .iter()
                        .filter_map(|s| s.id.as_deref())
                        .any(|sid| sid == ref_id.as_str())
                {
                    orphans.push((
                        line_no + 1,
                        job.name.clone(),
                        ref_id.clone(),
                        "引用了尚未执行的后续 step".to_string(),
                    ));
                }
                break;
            }
        }
    }
    orphans
}

pub(super) fn step_reference_orphans(
    text: &str,
    info: &DocInfo,
) -> Vec<(usize, Option<String>, String)> {
    let defined = defined_step_ids(info);
    let mut orphans = Vec::new();
    for (line_no, line) in text.split('\n').enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let job_name = job_of_line(info, line_no).map(|j| j.name.clone());
        let empty: Vec<(String, usize)> = Vec::new();
        let job_ids: &[(String, usize)] = match &job_name {
            None => &empty,
            Some(n) => {
                defined.iter().find(|(jn, _)| jn == n).map(|(_, ids)| ids.as_slice()).unwrap_or(&[])
            },
        };
        for cap in STEP_REF.captures_iter(line) {
            let Some(step_id) = cap.get(1).map(|m| m.as_str().to_string()) else {
                continue;
            };
            if !job_ids.iter().any(|(k, _)| *k == step_id) {
                orphans.push((line_no + 1, job_name.clone(), step_id));
            }
        }
    }
    orphans
}

pub(super) fn orphan_needs(info: &DocInfo) -> Vec<(String, String)> {
    let names: BTreeSet<&str> = info.jobs.iter().map(|j| j.name.as_str()).collect();
    let mut orphans = Vec::new();
    for (job_name, needs) in &info.needs_by_job {
        for needed in needs {
            if !names.contains(needed.as_str()) {
                orphans.push((job_name.clone(), needed.clone()));
            }
        }
    }
    orphans
}

pub(super) fn jobs_without_timeout(info: &DocInfo) -> Vec<String> {
    // Python 以 `job.get("timeout-minutes") is None` 判定：键缺失或值为空均报。
    // 行区间模型下空值（`timeout-minutes:` 无值）同样应报出，故以「有值」为准；
    // `timeout-minutes: 0` 有值文本 "0"，不报（与 0 是 False 的教训一致）。
    info.jobs.iter().filter(|j| !j.timeout_value_present).map(|j| j.name.clone()).collect()
}

pub(super) fn count_step_references(text: &str) -> usize {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for line in text.split('\n') {
        if line.trim_start().starts_with('#') {
            continue;
        }
        for cap in STEP_REF.captures_iter(line) {
            if let Some(id) = cap.get(1) {
                seen.insert(id.as_str().to_string());
            }
        }
    }
    seen.len()
}

pub(super) fn count_needs(info: &DocInfo) -> usize {
    info.needs_by_job.iter().map(|(_, n)| n.len()).sum()
}
