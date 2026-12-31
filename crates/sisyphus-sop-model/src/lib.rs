pub mod asset;
pub mod execution;
pub mod graph;
pub mod graph_dsl;
pub mod node;
pub mod runtime;
pub mod skill;

pub use runtime::{CognitiveEvent, NotepadSnapshot, PluginDescriptor, SisyphusNotepad};

// Re-exports for ergonomic imports (P3-C migration target).
pub use execution::{
    CognitiveAction, CognitiveMetrics, CognitivePlan, CognitiveStep, CognitiveTraceSummary,
    CritiqueResult, EvolutionResponse, ExecutionContext, ExecutionEvent, ExecutionFeedback,
    ExecutionHistory, ExecutionTrace, FeedbackStatus, HistoryRecord, NodeOutput, PlanEdge,
    PluginManagerTrait, RuntimeSupervisor, StateStore, SupervisorDecision, TracePoint,
    VerificationCriteria,
};
pub use graph::{
    CompositeGraph, DataMapping, GraphDependency, MicroReflectionDecision, MicroReflector,
    NodeKind, SOPGraph, SOPGraphConfig, SOPNodeConfig, SopEvaluation, SopEvaluator,
};
pub use graph_dsl::parse_sop_dsl;
pub use node::{
    BranchSOPNode, CacheInvalidatable, ExecutionMeasurement, ExecutorRouter,
    HumanInterventionSOPNode, ReflectionPriority, RetrySOPNode, SOPNode, SubGraphSOPNode,
    TestExecutor, TestResult, TestSOPNode, ToolExecutor, ToolMetadata, VisualSOPNode, WasmSOPNode,
};
