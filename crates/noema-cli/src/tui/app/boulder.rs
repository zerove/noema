//! Boulder 状态持久化（保存 / 加载）。

use super::*;

impl App {
    pub(crate) fn save_boulder(&mut self) {
        if !self.boulder_dirty {
            return;
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs().to_string())
            .unwrap_or_else(|_| "0".to_string());

        let state = BoulderState {
            active_session_id: self.session_detail.as_ref().map(|s| s.id.clone()),
            active_view: self.view,
            session_scroll: self.session_detail_scroll,
            session_filter: self.session_filter.clone(),
            lsp_language: self.lsp_language.clone(),
            lsp_server: self.lsp_server.clone(),
            theme_mode: self.theme_mode,
            last_updated: now,
        };

        if let Some(parent) = self.boulder_path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                self.add_log(LogEntry::Error(format!(
                    "Failed to create boulder dir: {e}"
                )));
                return;
            }
        }

        let json = match serde_json::to_string_pretty(&state) {
            Ok(json) => json,
            Err(e) => {
                self.add_log(LogEntry::Error(format!(
                    "Failed to serialize boulder state: {e}"
                )));
                return;
            },
        };

        // 原子写：同目录临时文件写满后 rename 覆盖目标，
        // 失败时清理临时文件，目标文件保持不变（或不存在）。
        let file_name =
            self.boulder_path.file_name().and_then(|n| n.to_str()).unwrap_or("boulder.json");
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_else(|_| 0);
        let tmp_name = format!(".{file_name}.tmp-{}-{nanos}", std::process::id());
        let tmp_path = match self.boulder_path.parent() {
            Some(parent) => parent.join(tmp_name),
            None => PathBuf::from(tmp_name),
        };

        if let Err(e) = std::fs::write(&tmp_path, &json) {
            let _ = std::fs::remove_file(&tmp_path);
            self.add_log(LogEntry::Error(format!(
                "Failed to save boulder state: {e}"
            )));
            return;
        }
        if let Err(e) = std::fs::rename(&tmp_path, &self.boulder_path) {
            let _ = std::fs::remove_file(&tmp_path);
            self.add_log(LogEntry::Error(format!(
                "Failed to save boulder state: {e}"
            )));
            return;
        }
        self.boulder_dirty = false;
    }

    pub(crate) fn load_boulder(&mut self) {
        let Ok(content) = std::fs::read_to_string(&self.boulder_path) else {
            return; // First launch — no boulder yet
        };

        let Ok(state) = serde_json::from_str::<BoulderState>(&content) else {
            self.add_log(LogEntry::Warn("Boulder state corrupted, ignoring".into()));
            return;
        };

        self.view = state.active_view;
        self.session_filter = state.session_filter;
        self.session_detail_scroll = state.session_scroll;
        self.lsp_language = state.lsp_language;
        self.lsp_server = state.lsp_server;
        self.theme_mode = state.theme_mode;

        if let Some(id) = state.active_session_id {
            let db = self.data_dir.join("sessions.json");
            if let Ok(session) = crate::tools::session_get(&db, &id) {
                self.set_session_detail(Some(session));
            }
        }

        self.boulder_loaded = true;
    }
}
