//! OpenAPI schemas 分块集合（按递归深度上限与领域分块，每块含顶层包装键 `schemas`）。

mod schemas_chunk_1;
mod schemas_chunk_2;
mod schemas_chunk_3;
mod schemas_chunk_4;
mod schemas_chunk_5;
mod schemas_chunk_6;
mod schemas_chunk_7;
mod schemas_chunk_8;

pub(super) use self::schemas_chunk_1::schemas_chunk_1;
pub(super) use self::schemas_chunk_2::schemas_chunk_2;
pub(super) use self::schemas_chunk_3::schemas_chunk_3;
pub(super) use self::schemas_chunk_4::schemas_chunk_4;
pub(super) use self::schemas_chunk_5::schemas_chunk_5;
pub(super) use self::schemas_chunk_6::schemas_chunk_6;
pub(super) use self::schemas_chunk_7::schemas_chunk_7;
pub(super) use self::schemas_chunk_8::schemas_chunk_8;
