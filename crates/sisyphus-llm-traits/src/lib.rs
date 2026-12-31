//! LLM trait contracts and execution-scoped usage tracking.

pub mod llm_traits;
pub mod usage_scope;

pub use llm_traits::{BudgetProvider, EmbeddingClient, LlmClient, LlmTokenUsage};
pub use usage_scope::{attach_scope, captured_scope, record_current, with_scope, UsageScope};
