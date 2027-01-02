//! 命令面板条目与模糊匹配（纯数据/纯函数，便于单测）。

// ── 命令面板 ─────────────────────────────────────

#[derive(Clone)]
pub(crate) struct CmdPalEntry {
    pub(crate) label: &'static str,
    pub(crate) desc: &'static str,
    pub(crate) command: &'static str,
    pub(crate) shortcut: &'static str,
}

const COMMAND_PALETTE: &[CmdPalEntry] = &[
    CmdPalEntry {
        label: "Session List",
        desc: "Switch or manage sessions",
        command: ":sessions",
        shortcut: "Ctrl+L",
    },
    CmdPalEntry {
        label: "Model List",
        desc: "Switch AI model",
        command: ":model",
        shortcut: "Ctrl+M",
    },
    CmdPalEntry {
        label: "Agent List",
        desc: "Switch agent",
        command: ":agent",
        shortcut: "Ctrl+A",
    },
    CmdPalEntry {
        label: "Todos",
        desc: "Manage todo list",
        command: ":todos",
        shortcut: "",
    },
    CmdPalEntry {
        label: "LSP Diagnostics",
        desc: "View LSP diagnostics",
        command: ":lsp",
        shortcut: "",
    },
    CmdPalEntry {
        label: "SOP List",
        desc: "List & execute SOPs",
        command: ":sop",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Cognitive Trace",
        desc: "View cognitive decision chain",
        command: ":cogtrace",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Cognitive Summary",
        desc: "Cross-session cognitive health summary",
        command: ":cogsum",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Bridge Health",
        desc: "Probe /health/deep (启动健康度)",
        command: ":health",
        shortcut: "h",
    },
    CmdPalEntry {
        label: "Skill Market",
        desc: "Browse & install remote skills",
        command: ":skills",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Roadmap",
        desc: "View project roadmap",
        command: ":roadmap",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Bridge Status",
        desc: "Check bridge health",
        command: ":bridge status",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Help",
        desc: "Show keybindings & help",
        command: ":help",
        shortcut: "F1",
    },
    CmdPalEntry {
        label: "Dev Agent",
        desc: "Run autonomous development agent",
        command: ":dev",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Clear Log",
        desc: "Clear the log",
        command: "clear",
        shortcut: "",
    },
    CmdPalEntry {
        label: "Exit",
        desc: "Exit Noema",
        command: "exit",
        shortcut: "Ctrl+Q",
    },
    CmdPalEntry {
        label: "New Session",
        desc: "Create a new session",
        command: ":new",
        shortcut: "Ctrl+N",
    },
    CmdPalEntry {
        label: "Go Home",
        desc: "Return to Home screen",
        command: ":home",
        shortcut: "Ctrl+H",
    },
    CmdPalEntry {
        label: "Toggle Theme",
        desc: "Switch dark/light theme",
        command: ":theme",
        shortcut: "",
    },
];

pub(crate) fn matching_palette_entries(query: &str) -> Vec<&'static CmdPalEntry> {
    let q = query.to_lowercase();
    COMMAND_PALETTE
        .iter()
        .filter(|e| {
            q.is_empty()
                || e.label.to_lowercase().contains(&q)
                || e.desc.to_lowercase().contains(&q)
                || e.command.contains(&q)
        })
        .collect()
}
