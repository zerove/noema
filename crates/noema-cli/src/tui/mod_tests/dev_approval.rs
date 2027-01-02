use super::*;

// ── T2.1 MVP：dev 审批与中断（S3 接缝）──────────────────────

/// 构造一个 dev 运行句柄，并返回其审批应答接收端。
fn dev_handle_with_answer() -> (
    crate::tui::background::DevRunHandle,
    tokio::sync::mpsc::UnboundedReceiver<bool>,
) {
    let (answer_tx, answer_rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
    let (_result_tx, result_rx) = tokio::sync::oneshot::channel::<crate::tui::background::BgOp>();
    let (_ask_tx, asks) = tokio::sync::mpsc::unbounded_channel::<crate::tui::background::BgOp>();
    (
        crate::tui::background::DevRunHandle {
            result: result_rx,
            asks,
            answer: answer_tx,
            interrupt: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        },
        answer_rx,
    )
}

fn dev_app() -> App {
    let mut app = App::new(
        PathBuf::from("/tmp/opencode/t2_1_dev_app"),
        "addr".into(),
        "http://[::1]:8080".into(),
    );
    app.dialog = Some(dialog::Dialog::Dev {
        goal: String::new(),
    });
    app
}

#[tokio::test]
async fn test_dev_ask_y_approves_tool_call() {
    let mut app = dev_app();
    app.dev_status = "running".into();
    app.dev_ask = Some("builtin:bash_exec".into());
    let (handle, mut answer_rx) = dev_handle_with_answer();
    app.pending_dev = Some(handle);

    press(&mut app, KeyCode::Char('y'));

    assert!(app.dev_ask.is_none(), "应答后应清除待审批状态");
    assert_eq!(answer_rx.try_recv().ok(), Some(true), "y 应放行");
}

#[tokio::test]
async fn test_dev_ask_n_denies_tool_call() {
    let mut app = dev_app();
    app.dev_status = "running".into();
    app.dev_ask = Some("builtin:bash_exec".into());
    let (handle, mut answer_rx) = dev_handle_with_answer();
    app.pending_dev = Some(handle);

    press(&mut app, KeyCode::Char('n'));

    assert!(app.dev_ask.is_none(), "应答后应清除待审批状态");
    assert_eq!(answer_rx.try_recv().ok(), Some(false), "n 应拒绝");
}

#[tokio::test]
async fn test_dev_esc_denies_and_interrupts() {
    let mut app = dev_app();
    app.dev_status = "running".into();
    app.dev_ask = Some("builtin:bash_exec".into());
    let (handle, mut answer_rx) = dev_handle_with_answer();
    app.pending_dev = Some(handle);

    press(&mut app, KeyCode::Esc);

    assert_eq!(answer_rx.try_recv().ok(), Some(false), "Esc 应拒绝本次审批");
    assert_eq!(app.dev_status, "idle");
    assert_eq!(app.dev_focus, app::DevFocus::Resume);
    assert!(app.dev_resume, "中断后应提供恢复入口");
}

#[tokio::test]
async fn test_dev_esc_interrupts_running_agent() {
    let mut app = dev_app();
    app.dev_status = "running".into();
    let (handle, _answer_rx) = dev_handle_with_answer();
    app.pending_dev = Some(handle);

    press(&mut app, KeyCode::Esc);

    assert_eq!(app.dev_status, "idle");
    assert_eq!(app.dev_focus, app::DevFocus::Resume);
    assert!(app.dev_resume, "中断后应提供恢复入口");
    // 中断流程先置位中断标志、再释放句柄（见 dev_interrupt）：
    // 句柄释放后用户才能立即启动恢复运行。
    assert!(
        app.pending_dev.is_none(),
        "中断后应释放句柄，用户才能立即启动恢复运行"
    );
}

#[tokio::test]
async fn test_dev_ask_state_set_by_bg_op() {
    let mut app = dev_app();
    app.dev_status = "running".into();
    app.apply_bg_op(crate::tui::background::BgOp::DevAsk {
        tool_id: "builtin:file_write".into(),
    });
    assert_eq!(app.dev_ask.as_deref(), Some("builtin:file_write"));
}

// ── T2.2：TUI 工具调用审批弹窗 ──────────────────────────

#[tokio::test]
async fn test_tool_approval_modal_y_approves() {
    let mut app = App::new(
        PathBuf::from("/tmp/opencode/t2_2_approval"),
        "addr".into(),
        "http://[::1]:8080".into(),
    );
    let (request, mut wait) = crate::approval::ApprovalRequest::create("exec", "rm -rf /tmp/x");
    app.pending_tool_approval = Some(request);
    app.dialog = Some(dialog::Dialog::ToolApproval);

    press(&mut app, KeyCode::Char('y'));

    assert!(
        app.pending_tool_approval.is_none(),
        "应答后应清空待审批请求"
    );
    assert!(app.dialog.is_none(), "应答后应关闭弹窗");
    assert_eq!(wait.try_recv().ok(), Some(true), "y 应放行");
}

#[tokio::test]
async fn test_tool_approval_modal_n_denies() {
    let mut app = App::new(
        PathBuf::from("/tmp/opencode/t2_2_approval"),
        "addr".into(),
        "http://[::1]:8080".into(),
    );
    let (request, mut wait) = crate::approval::ApprovalRequest::create("exec", "rm -rf /tmp/x");
    app.pending_tool_approval = Some(request);
    app.dialog = Some(dialog::Dialog::ToolApproval);

    press(&mut app, KeyCode::Char('n'));

    assert!(app.pending_tool_approval.is_none());
    assert_eq!(wait.try_recv().ok(), Some(false), "n 应拒绝");
}

#[tokio::test]
async fn test_tool_approval_request_reaches_app_modal() {
    crate::approval::register();
    let mut app = App::new(
        PathBuf::from("/tmp/opencode/t2_2_approval"),
        "addr".into(),
        "http://[::1]:8080".into(),
    );

    // usage-scope: no-llm:non_llm_task
    let handle = tokio::spawn(async { crate::approval::request("exec", "ls -la").await });

    // 事件循环轮询：请求到达后应打开审批弹窗
    let mut opened = false;
    for _ in 0..50 {
        app.process_events();
        if app.pending_tool_approval.is_some() {
            opened = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(opened, "broker 请求应被 TUI 接收并弹窗");

    let request = app.pending_tool_approval.take().expect("待审批请求");
    assert_eq!(request.tool, "exec");
    assert_eq!(request.detail, "ls -la");
    request.respond(true);

    assert_eq!(handle.await.expect("任务应结束").ok(), Some(true));
}

#[tokio::test]
async fn test_dev_run_handle_is_released_after_result() {
    // 回归：句柄若不释放，dev 对话框的启动分支（要求 pending_dev 为空）
    // 会被永久挡住 —— 一次运行之后再也启动不了第二次。
    let mut app = dev_app();
    let (handle, _answer_rx) = dev_handle_with_answer();
    app.pending_dev = Some(handle);

    // 结果通道就绪：把 DevResult 放进去
    let (tx, rx) = tokio::sync::oneshot::channel::<crate::tui::background::BgOp>();
    tx.send(crate::tui::background::BgOp::DevResult {
        goal: "g".into(),
        report: "r".into(),
        success: true,
    })
    .ok();

    let mut app2 = dev_app();
    app2.pending_dev = Some(crate::tui::background::DevRunHandle {
        result: rx,
        asks: {
            let (atx, arx) = tokio::sync::mpsc::unbounded_channel();
            let _ = atx;
            arx
        },
        answer: {
            let (atx, _arx) = tokio::sync::mpsc::unbounded_channel();
            atx
        },
        interrupt: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    });
    app2.process_events();
    assert!(
        app2.pending_dev.is_none(),
        "运行结束后应释放句柄，否则无法再次启动 dev 运行"
    );
    assert_eq!(app2.dev_status, "done");
    let _ = app;
}

#[tokio::test]
async fn test_dev_interrupt_releases_handle_for_resume() {
    let mut app = dev_app();
    app.dev_status = "running".into();
    let (handle, _answer_rx) = dev_handle_with_answer();
    app.pending_dev = Some(handle);

    press(&mut app, KeyCode::Esc);

    assert!(
        app.pending_dev.is_none(),
        "中断后应释放句柄，用户才能立即启动恢复运行"
    );
    assert_eq!(app.dev_status, "idle");
    assert!(app.dev_resume);
}

// ── #03 异步渲染：脏标记与消息行数缓存 ──────────────────
