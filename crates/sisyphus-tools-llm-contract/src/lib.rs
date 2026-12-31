//! LLM contract types and test doubles for Sisyphus.
//!
//! Small, dependency-light crate containing the `LlmClient`-adjacent analysis
//! contract (`MetisAnalysis`) and reusable test doubles (`DummyLlmClient`,
//! `FixedResponseClient`). Extracted from `sisyphus-tools-llm` so consumers that
//! only need the contract do not depend on provider/dynamic/router stacks.

pub mod metis;

pub use metis::{
    analyse, Ambiguity, AmbiguitySeverity, DummyLlmClient, FixedResponseClient,
    ImplicitRequirement, LlmClient, MetisAnalysis, MetisError,
};

/// 测试/开发用伪嵌入客户端：由文本哈希生成正弦伪随机向量。
///
/// 注意：向量之间无语义相似性可言（仅同文本确定性相同），
/// 不得用于生产语义检索；生产环境应配置真实嵌入提供方。
pub struct DummyEmbeddingClient;

#[async_trait::async_trait]
impl sisyphus_llm_traits::EmbeddingClient for DummyEmbeddingClient {
    async fn embed(&self, text: &str) -> Result<Vec<f32>, sisyphus_types::TypesError> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let seed = hasher.finish();

        let vector = (0..128).map(|i| ((seed as f64 + i as f64).sin()) as f32).collect();
        Ok(vector)
    }
}
