//! 计划生成（LLM 提示、严格解析 + 宽松兜底）。

use crate::plan_parsing;
use crate::types::DevelopmentPlan;
use crate::Developer;

use super::gates::truncate_chars;

/// 计划请求末尾的精简 schema 提醒。
///
/// 放在尾部：长上下文被 provider 裁剪时（保留尾部），system prompt 里的完整
/// schema 会连同开头一起被裁掉，模型于是只回一句摘要而不是计划（实测）。
///
/// 刻意用**描述**而不是可照抄的示例模板 —— 带占位值的 JSON 样例会被弱模型
/// 直接抄进输出（实测它曾把 `"path": "..."` 原样写进计划）。
const PLAN_SCHEMA_REMINDER: &str =
    "Return ONLY one JSON object, no markdown and no extra keys, with fields: \
goal (string), overview (string), steps (array). Each step has: id (number), description (string), \
action (object with type + params), expected_outcome (string), verification (object with type), \
status (string \"Pending\"). action.type must be exactly one of: CreateFile, EditFile, RunCommand, ReadFile, ComplexChange.";

impl Developer {
    /// Plan.
    pub async fn plan(&self, goal: &str, project_context: &str) -> Result<DevelopmentPlan, String> {
        let system_prompt = r#"You are an autonomous development agent. 
Your goal is to decompose a natural-language goal into a structured development plan.
Analyze the goal and project context, then produce a JSON object representing a DevelopmentPlan.

The DevelopmentPlan must have:
- "goal": The original goal.
- "overview": A high-level summary of the approach.
- "steps": An array of DevStep objects.

Each DevStep must have:
- "id": Unique integer starting from 1.
- "description": What this step does.
- "action": A DevAction object.
- "expected_outcome": What success looks like for this step.
- "verification": A VerificationMethod object.
- "status": "Pending".

DevAction types:
- { "type": "CreateFile", "params": { "path": "...", "content": "..." } }
- { "type": "EditFile", "params": { "path": "...", "old_string": "...", "new_string": "..." } }
- { "type": "RunCommand", "params": { "command": "...", "dir": "..." } }
- { "type": "ReadFile", "params": { "path": "..." } }
- { "type": "ComplexChange", "params": { "description": "..." } }

VerificationMethod types:
- { "type": "CargoCheck" }
- { "type": "CargoTest" }
- { "type": "LspDiagnostics", "params": { "path": "..." } }
- { "type": "Command", "params": { "command": "..." } }
- { "type": "LlmReview", "params": { "criteria": "..." } }
- { "type": "None" }

Return ONLY the JSON object."#;

        let context_with_wisdom = if self.enable_wisdom {
            match noema_tools_system::wisdom::wisdom_inject().await {
                Ok(w) if !w.is_empty() => {
                    format!("{project_context}\n\nWisdom from past sessions:\n{w}")
                },
                _ => project_context.to_string(),
            }
        } else {
            project_context.to_string()
        };

        // 目标**前后都放**：
        // - 放前面：保持既有行为（弱模型对「第一句是目标」友好），短上下文场景
        //   不受影响；
        // - 放后面：provider 截断超长 prompt 时保留的是尾部（本地 ollama 实测
        //   从头部裁剪），目标写在最前面会被一起裁掉 —— 实测长上下文场景里
        //   模型因此把任务误解成「实现 helper_320」。
        //
        // 末尾再补一段**精简 schema 提醒**：长上下文时 system prompt 里的完整
        // schema 也会被裁掉，模型于是只回一句摘要而不是计划（实测）。
        let user_prompt = format!(
            "Goal: {goal}\n\nProject Context: {context_with_wisdom}\n\n\
Goal (repeat): {goal}\n\n{PLAN_SCHEMA_REMINDER}\n\nPlan this goal."
        );

        // First attempt
        let response =
            self.llm.chat(system_prompt, &user_prompt, true).await.map_err(|e| e.to_string())?;
        match serde_json::from_str::<DevelopmentPlan>(&response) {
            Ok(plan) => Ok(plan),
            Err(strict_err) => {
                // 先试宽松解析：漏字段/未知验证类型不该让整份计划作废
                // （实测弱模型经常缺 `goal`，或把动作类型当 verification）。
                match plan_parsing::parse_plan_lenient(&response, goal) {
                    Ok(plan) => {
                        tracing::warn!(
                            target: "dev",
                            error = %strict_err,
                            "计划未严格匹配 schema，已用宽松解析兜底"
                        );
                        return Ok(plan);
                    },
                    Err(lenient_err) => {
                        tracing::warn!(
                            target: "dev",
                            strict_error = %strict_err,
                            lenient_error = %lenient_err,
                            "严格与宽松解析都失败"
                        );
                    },
                }
                // 重试必须带上**原始任务**：只发报错信息时，弱模型会彻底丢失目标
                // （实测 3B 模型把「拆 add 到 src/math.rs」重试成「新建 Hello World 项目」，
                // 并真的执行了那个计划，覆盖掉用户仓库的 Cargo.toml）。
                let corrective_prompt = format!(
                    "{user_prompt}\n\n---\nYour previous response was not valid JSON for DevelopmentPlan.\nError: {strict_err}\nPrevious response (truncated): {}\n\nFix ONLY the schema error. `verification.type` must be exactly one of: CargoCheck, CargoTest, LspDiagnostics, Command, LlmReview, None. Action types (CreateFile / EditFile / RunCommand / ReadFile / ComplexChange) are NOT verification types.\nReturn ONLY the corrected JSON object for the SAME goal and project context above.",
                    truncate_chars(&response, 800)
                );
                let response = self
                    .llm
                    .chat(system_prompt, &corrective_prompt, true)
                    .await
                    .map_err(|e| e.to_string())?;
                match serde_json::from_str::<DevelopmentPlan>(&response) {
                    Ok(plan) => Ok(plan),
                    Err(e2) => match plan_parsing::parse_plan_lenient(&response, goal) {
                        Ok(plan) => {
                            tracing::warn!(
                                target: "dev",
                                error = %e2,
                                "重试后的计划未严格匹配 schema，已用宽松解析兜底"
                            );
                            Ok(plan)
                        },
                        Err(_) => Err(format!("Failed to parse DevelopmentPlan after retry: {e2}")),
                    },
                }
            },
        }
    }
}
