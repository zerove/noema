//! OpenAPI paths 分块集合（按递归深度上限分块，每块含顶层包装键 `paths`）。

mod paths_chunk_1;
mod paths_chunk_2;
mod paths_chunk_3;
mod paths_chunk_4;
mod paths_chunk_5;

pub(super) use self::paths_chunk_1::paths_chunk_1;
pub(super) use self::paths_chunk_2::paths_chunk_2;
pub(super) use self::paths_chunk_3::paths_chunk_3;
pub(super) use self::paths_chunk_4::paths_chunk_4;
pub(super) use self::paths_chunk_5::paths_chunk_5;
