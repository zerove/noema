use super::*;
use tempfile::TempDir;

fn fresh_db() -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().expect("create temp dir");
    let path = dir.path().join("sessions.json");
    (dir, path)
}

mod basic;
mod checkpoint;
mod compress;
mod export;
