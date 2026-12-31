//! Compatibility wrapper: provider implementations moved to `sisyphus-tools-llm-provider`.
//!
//! Keep this module path stable for existing callers (`sisyphus_tools_llm::provider::*`).

pub use sisyphus_tools_llm_provider::anthropic;
pub use sisyphus_tools_llm_provider::gemini;
pub use sisyphus_tools_llm_provider::openai;
pub use sisyphus_tools_llm_provider::registry;
pub use sisyphus_tools_llm_provider::types;

pub use sisyphus_tools_llm_provider::{
    build_provider_registry, AnthropicProvider, ChatMessage, ChatRole, GoogleGeminiProvider,
    LlmProvider, OpenAiCompatibleProvider, ProviderError, ProviderRegistry, ProviderResponse,
    RetryConfig,
};
