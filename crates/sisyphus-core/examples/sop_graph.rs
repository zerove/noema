//! 示例 2：构造 CompositeGraph（SOP 注册表），演示跨 SOP 依赖 + 拓扑序。
//!
//! 运行：
//!   cargo run -p sisyphus-core --example sop_graph
//!
//! 期望输出：
//!   [INFO] CompositeGraph with 3 SOPs: ["analyze", "ingest", "report"]
//!   [INFO] topological order: ["ingest", "analyze", "report"]

use sisyphus_sop_model::graph::{CompositeGraph, GraphDependency, SOPGraphConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. 创建空的 SOP 注册表
    let mut registry = CompositeGraph::new();

    // 2. 注册 3 个 SOP（空配置：每个含零节点）
    registry.add_graph("ingest", SOPGraphConfig::default());
    registry.add_graph("analyze", SOPGraphConfig::default());
    registry.add_graph("report", SOPGraphConfig::default());

    let mut sop_ids: Vec<&str> = registry.graphs.keys().map(String::as_str).collect();
    sop_ids.sort_unstable();
    eprintln!(
        "[INFO] CompositeGraph with {} SOPs: {sop_ids:?}",
        sop_ids.len()
    );

    // 3. 定义跨 SOP 依赖（ingest → analyze → report）
    registry.add_dependency(GraphDependency {
        source_sop_id: "ingest".to_string(),
        target_sop_id: "analyze".to_string(),
        mappings: vec![],
    });
    registry.add_dependency(GraphDependency {
        source_sop_id: "analyze".to_string(),
        target_sop_id: "report".to_string(),
        mappings: vec![],
    });
    eprintln!(
        "[INFO] added {} cross-SOP dependencies",
        registry.dependencies.len()
    );

    // 4. `add_dependency` 只登记边；拓扑序由 `DependencyResolver::resolve`
    //    计算（`execution_order` 字段不会被注册动作自动填充）。
    let order = sisyphus_core::dag::DependencyResolver::resolve(&registry)?;
    assert_eq!(order, vec!["ingest", "analyze", "report"]);
    // 解析结果可回填 `execution_order` 供后续持久化/消费方直接读取。
    registry.execution_order = order;
    eprintln!("[INFO] topological order: {:?}", registry.execution_order);

    // 5. 序列化为 JSON 便于查看完整结构
    let json = serde_json::to_string_pretty(&registry)?;
    println!("\n--- CompositeGraph (JSON) ---\n{json}");

    Ok(())
}
