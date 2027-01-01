//! Dynamic LLM client, model routing, and request-context helpers.
//!
//! Extracted from `noema-tools-llm` to isolate the dynamic client hotspot.

#![allow(clippy::double_must_use)]

pub mod budget;
pub mod dynamic;
pub mod model_router;
#[cfg(test)]
pub(crate) mod test_support;

pub use budget::RequestContext;
pub use dynamic::DynamicLlmClient;
pub use model_router::{ModelConfig, ModelRouter, UsageRecord};
pub use noema_llm_traits::BudgetProvider;
