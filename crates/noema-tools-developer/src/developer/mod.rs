//! `Developer` 的实现按职责拆分到子模块。
//!
//! - `config`：构造器与审批闸；
//! - `plan`：计划生成（含尾部 schema 提醒）；
//! - `execute`：步骤执行、验证与修复；
//! - `checkpoint`：检查点原子读写；
//! - `develop`：主开发循环；
//! - `gates`：客观闸门、报告构建与格式化辅助；
//! - `parsing`：编辑/修复载荷解析与公开 API 合并。

mod checkpoint;
mod config;
mod develop;
mod execute;
pub(crate) mod gates;
pub(crate) mod parsing;
mod plan;
