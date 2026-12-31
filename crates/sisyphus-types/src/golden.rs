use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{SOPGraphConfig, TypesError};

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Golden Sop.
pub struct GoldenSop {
    pub goal: String,
    pub sop_config: SOPGraphConfig,
    pub success_metric: f64,
    pub timestamp: u64,
}

#[async_trait]
/// Golden Dataset.
pub trait GoldenDataset: Send + Sync {
    async fn enroll(
        &self,
        goal: &str,
        config: SOPGraphConfig,
        metric: f64,
    ) -> Result<(), TypesError>;
    async fn get_golden_sop(&self, goal: &str) -> Result<Option<GoldenSop>, TypesError>;
    async fn verify_no_regression(
        &self,
        goal: &str,
        candidate: &SOPGraphConfig,
        current_metric: f64,
    ) -> Result<bool, TypesError>;
}
