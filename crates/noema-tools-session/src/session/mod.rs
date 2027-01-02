//! Session management for conversation history.
//!
//! Provides persistence, CRUD, compression, checkpointing, and export/import
//! of conversation sessions.
//!
//! ## Sub-modules
//! - [`types`]: Shared types (Message, Session, SessionStore, SessionCheckpoint, CompressStrategy).

pub mod types;

#[cfg(test)]
pub(crate) use types::{estimate_tokens, SessionStore};
pub use types::{CompressStrategy, Message, Session, SessionCheckpoint};

mod checkpoint;
mod compress;
mod crud;
mod export;

pub use checkpoint::{session_clear_checkpoint, session_load_checkpoint, session_save_checkpoint};
pub use compress::{session_compress, session_estimate_token_count};
pub use crud::{
    session_add_message, session_continue, session_continue_with_checkpoint, session_create,
    session_delete, session_fork, session_get, session_import, session_list, session_rename,
    session_undo, SessionContinueResult,
};
#[cfg(test)]
pub(crate) use export::LONG_MESSAGE_CHARS;
pub use export::{render_session_html, session_export, session_export_html};

#[cfg(test)]
#[path = "../session_tests/mod.rs"]
mod tests;
