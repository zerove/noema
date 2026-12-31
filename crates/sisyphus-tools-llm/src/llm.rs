//! LLM client abstraction layer.
//!
//! Provides production-ready [`OpenAiLlmClient`] and a dynamic [`DynamicLlmClient`] that
//! reads configuration from a shared config store, with circuit breaker, model routing,
//! and budget tracking.
//!
//! ## Sub-modules
//! - [`budget`]: BudgetProvider trait and RequestContext.
//! - [`openai`]: Basic OpenAI-compatible LLM client.
//! - [`dynamic`]: Dynamic configuration-based LLM client.

pub mod budget;
pub mod dynamic;

pub use sisyphus_llm_traits::EmbeddingClient;
pub use sisyphus_tools_llm_contract::DummyEmbeddingClient;

pub use budget::RequestContext;
pub use dynamic::DynamicLlmClient;
pub use sisyphus_llm_traits::BudgetProvider;
pub use sisyphus_tools_openai::{OpenAiEmbeddingClient, OpenAiLlmClient};
