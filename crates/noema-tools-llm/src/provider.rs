//! Compatibility wrapper: provider implementations moved to `noema-tools-llm-provider`.
//!
//! Keep this module path stable for existing callers (`noema_tools_llm::provider::*`).

pub use noema_tools_llm_provider::anthropic;
pub use noema_tools_llm_provider::gemini;
pub use noema_tools_llm_provider::openai;
pub use noema_tools_llm_provider::registry;
pub use noema_tools_llm_provider::types;

pub use noema_tools_llm_provider::{
    build_provider_registry, AnthropicProvider, ChatMessage, ChatRole, GoogleGeminiProvider,
    LlmProvider, OpenAiCompatibleProvider, ProviderError, ProviderRegistry, ProviderResponse,
    RetryConfig,
};
