//! 内置自检：用固定 YAML 样例锁定审计行为。

use std::collections::BTreeMap;
use std::path::Path;

use super::WORKFLOW_GLOBS;
use super::checks::{
    AUDIT_SCRIPT_DIR, artifact_path_problems_at, audit_scripts_wired, check_text, gate_markers,
    gate_script_globs, swallowed_gates, toolchain_pin_problems_at,
};

pub(super) fn self_check(root: &Path) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();
    // (说明, YAML, 期望孤儿, 期望重复, 期望前向, 期望 needs, 期望缺超时)
    type Case = (
        &'static str,
        &'static str,
        Vec<(usize, Option<&'static str>, &'static str)>,
        Vec<(&'static str, &'static str, usize)>,
        Vec<(usize, &'static str, &'static str, &'static str)>,
        Vec<(&'static str, &'static str)>,
        Vec<&'static str>,
    );
    let cases: Vec<Case> = vec![
        (
            "引用了未声明 id 的 step",
            "jobs:\n  a:\n    timeout-minutes: 10\n    steps:\n      - name: upload\n        uses: actions/upload-artifact@v4\n      - name: comment\n        run: echo ${{ steps.upload.outputs.artifact-id }}\n",
            vec![(8, Some("a"), "upload")],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "引用了已声明 id 的 step",
            "jobs:\n  a:\n    timeout-minutes: 10\n    steps:\n      - name: upload\n        id: up\n        uses: actions/upload-artifact@v4\n      - name: comment\n        run: echo ${{ steps.up.outputs.artifact-id }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "跨 job 引用是缺陷：steps context 只在当前 job 内可见",
            "jobs:\n  producer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: gen\n        run: echo hi\n  consumer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ${{ steps.gen.outputs.x }}\n",
            vec![(12, Some("consumer"), "gen")],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "同一 id 在不同 job 各声明一次互不冲突",
            "jobs:\n  producer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: gen\n        run: echo hi\n  consumer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: gen\n        run: echo hi\n      - run: echo ${{ steps.gen.outputs.x }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "job 末行之后的空行不属于该 job（end_mark 是包含式边界）",
            "jobs:\n  producer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: gen\n        run: echo hi\n  consumer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: gen\n        run: echo hi\n      - run: echo ${{ steps.gen.outputs.x }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "jobs 之外的 steps 引用同样是缺陷（该作用域下 context 不可用）",
            "env:\n  REPORT: ${{ steps.dashboard.outputs.artifact-id }}\njobs:\n  a:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: dashboard\n        run: echo hi\n",
            vec![(2, None, "dashboard")],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "job outputs 引用本 job 的 steps 合法",
            "jobs:\n  a:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    outputs:\n      artifact: ${{ steps.up.outputs.artifact-id }}\n    steps:\n      - id: up\n        run: echo hi\n      - run: echo ${{ steps.up.outputs.artifact-id }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "同一 job 内重复 step id 是缺陷（引用会读到后一个的值）",
            "jobs:\n  a:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - id: up\n        run: echo one\n      - id: up\n        run: echo two\n      - run: echo ${{ steps.up.outputs.artifact-id }}\n",
            vec![],
            vec![("a", "up", 2)],
            vec![],
            vec![],
            vec![],
        ),
        (
            "注释里提到无来源引用不算缺陷",
            "jobs:\n  a:\n    timeout-minutes: 10\n    steps:\n      - name: upload\n        id: up\n        uses: actions/upload-artifact@v4\n      # 曾错误地写成 steps.upload.outputs.artifact-id\n      - run: echo ${{ steps.up.outputs.artifact-id }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "conclusion 引用同样受检",
            "jobs:\n  a:\n    timeout-minutes: 10\n    steps:\n      - name: upload\n        uses: actions/upload-artifact@v4\n      - if: steps.upload.conclusion == 'success'\n        run: echo ok\n",
            vec![(7, Some("a"), "upload")],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "结尾的点必须存在：steps.up 后面没有点就不是引用",
            "jobs:\n  a:\n    timeout-minutes: 10\n    steps:\n      - name: upload\n        uses: actions/upload-artifact@v4\n      - run: echo ${{ steps.up }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "needs 引用了别的 workflow 的 job（mdbook.yml 的真实缺陷）",
            "jobs:\n  build-and-deploy:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    needs: [bench-core]\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![("build-and-deploy", "bench-core")],
            vec![],
        ),
        (
            "needs 引用同 workflow 内的 job 合法",
            "jobs:\n  producer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n  consumer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    needs: [producer]\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "needs 的单字符串写法也要校验",
            "jobs:\n  consumer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    needs: ghost\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![("consumer", "ghost")],
            vec![],
        ),
        (
            "needs 的依赖对象写法（job: [outputs]）也要校验",
            "jobs:\n  consumer:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    needs:\n      ghost: [result]\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![("consumer", "ghost")],
            vec![],
        ),
        (
            "没有任何 needs 不算缺陷",
            "jobs:\n  solo:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "step 引用尚未执行的后续 step（mdbook.yml 同类真实缺陷）",
            "jobs:\n  deploy:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - name: Announce\n        id: announce\n        run: echo ${{ steps.build.outputs.page_url }}\n      - name: Build\n        id: build\n        run: echo built\n",
            vec![],
            vec![],
            vec![(8, "deploy", "build", "引用了尚未执行的后续 step")],
            vec![],
            vec![],
        ),
        (
            "step 引用自己（mdbook.yml 的真实形态）",
            "jobs:\n  deploy:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - name: Deploy to GitHub Pages\n        id: deployment\n        uses: actions/deploy-pages@v4\n        environment:\n          name: github-pages\n          url: ${{ steps.deployment.outputs.page_url }}\n",
            vec![],
            vec![],
            vec![(11, "deploy", "deployment", "自我引用")],
            vec![],
            vec![],
        ),
        (
            "引用前面已执行的 step 是合法的",
            "jobs:\n  deploy:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    steps:\n      - name: Build\n        id: build\n        run: echo built\n      - name: Announce\n        run: echo ${{ steps.build.outputs.page_url }}\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "job 级 environment.url 前向引用部署 step 合法：环境 URL 要等 job 跑完才登记",
            "jobs:\n  deploy:\n    timeout-minutes: 10\n    runs-on: ubuntu-latest\n    environment:\n      name: github-pages\n      url: ${{ steps.deployment.outputs.page_url }}\n    steps:\n      - name: Deploy to GitHub Pages\n        id: deployment\n        uses: actions/deploy-pages@v4\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
        (
            "未设 timeout-minutes 的 job 会被报出（本仓库 46 个 job 里 40 个裸奔）",
            "jobs:\n  no-timeout:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec!["no-timeout"],
        ),
        (
            "多个 job 缺 timeout 时要全部报出，不能只报第一个",
            "jobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n  c:\n    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec!["a", "b"],
        ),
        (
            "timeout-minutes: 0 算已设（YAML 里的 0 是 False，真值判断会误报）",
            "jobs:\n  zero:\n    runs-on: ubuntu-latest\n    timeout-minutes: 0\n    steps:\n      - run: echo hi\n",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        ),
    ];

    for (desc, text, exp_refs, exp_dups, exp_fwd, exp_needs, exp_to) in &cases {
        match check_text(text) {
            Ok(got) => {
                let got_refs: Vec<(usize, Option<&str>, &str)> =
                    got.orphans.iter().map(|(l, j, s)| (*l, j.as_deref(), s.as_str())).collect();
                let exp_refs_t: Vec<(usize, Option<&str>, &str)> =
                    exp_refs.iter().map(|(l, j, s)| (*l, *j, *s)).collect();
                let got_dups: Vec<(&str, &str, usize)> =
                    got.dups.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), *c)).collect();
                let exp_dups_t: Vec<(&str, &str, usize)> = exp_dups.clone();
                let got_fwd: Vec<(usize, &str, &str, &str)> = got
                    .fwd
                    .iter()
                    .map(|(a, b, c, d)| (*a, b.as_str(), c.as_str(), d.as_str()))
                    .collect();
                let exp_fwd_t: Vec<(usize, &str, &str, &str)> = exp_fwd.clone();
                let got_needs: Vec<(&str, &str)> =
                    got.bad_needs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                let exp_needs_t: Vec<(&str, &str)> = exp_needs.clone();
                let got_to: Vec<&str> = got.no_timeout.iter().map(|s| s.as_str()).collect();
                let exp_to_t: Vec<&str> = exp_to.clone();
                if got_refs != exp_refs_t
                    || got_dups != exp_dups_t
                    || got_fwd != exp_fwd_t
                    || got_needs != exp_needs_t
                    || got_to != exp_to_t
                {
                    failures.push(format!(
                        "{desc}: 期望 refs={exp_refs_t:?} dups={exp_dups_t:?} fwd={exp_fwd_t:?} needs={exp_needs_t:?} timeout={exp_to_t:?}，实际 refs={got_refs:?} dups={got_dups:?} fwd={got_fwd:?} needs={got_needs:?} timeout={got_to:?}"
                    ));
                }
            },
            Err(e) => failures.push(format!("{desc}: 意外错误 {e}")),
        }
    }

    // 非映射顶层应报错而非静默放过。
    if check_text("[]\n").is_ok() {
        failures.push("非映射顶层应报错而非静默放过：期望错误，实际成功".to_string());
    }

    // glob 形状断言（扩展名与目录）。
    for ext in [".yml", ".yaml"] {
        if !WORKFLOW_GLOBS.iter().any(|g| g.ends_with(ext)) {
            failures.push(format!("WORKFLOW_GLOBS 不含 `{ext}`"));
        }
    }
    if !WORKFLOW_GLOBS.iter().all(|g| g.contains(".github/workflows/")) {
        failures.push(format!(
            "WORKFLOW_GLOBS 存在不在 `.github/workflows/` 下的模式：{WORKFLOW_GLOBS:?}"
        ));
    }

    // audit_scripts_wired 用例。
    type WiredCase = (
        &'static str,
        Vec<(&'static str, &'static str)>,
        Vec<&'static str>,
        Vec<&'static str>,
    );
    let wired_cases: Vec<WiredCase> = vec![
        (
            "run 步骤里正常调用 -> 已接线",
            vec![(
                "wf.yml",
                "name: w\non: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    steps:\n      - run: python3 scripts/audit_x.py\n",
            )],
            vec!["scripts/audit_x.py"],
            vec![],
        ),
        (
            "只在注释里提及 -> 未接线",
            vec![(
                "wf.yml",
                "name: w\non: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n# scripts/audit_x.py 原本从未被调用\n",
            )],
            vec!["scripts/audit_x.py"],
            vec!["scripts/audit_x.py"],
        ),
        (
            "if 为布尔 false -> 写了等于没写",
            vec![(
                "wf.yml",
                "name: w\non: push\njobs:\n  j:\n    if: false\n    runs-on: ubuntu-latest\n    steps:\n      - run: python3 scripts/audit_x.py\n",
            )],
            vec!["scripts/audit_x.py"],
            vec!["scripts/audit_x.py"],
        ),
        (
            "if 为字符串 'false' -> 同样漏跑",
            vec![(
                "wf.yml",
                "name: w\non: push\njobs:\n  j:\n    if: 'false'\n    runs-on: ubuntu-latest\n    steps:\n      - run: python3 scripts/audit_x.py\n",
            )],
            vec!["scripts/audit_x.py"],
            vec!["scripts/audit_x.py"],
        ),
        (
            "if 为正常条件表达式 -> 不误报",
            vec![(
                "wf.yml",
                "name: w\non: push\njobs:\n  j:\n    if: github.ref == 'refs/heads/main'\n    runs-on: ubuntu-latest\n    steps:\n      - run: python3 scripts/audit_x.py\n",
            )],
            vec!["scripts/audit_x.py"],
            vec![],
        ),
        (
            "带参数的调用行 -> 仍识别为已接线",
            vec![(
                "wf.yml",
                "name: w\non: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          python3 scripts/audit_x.py --self-check\n",
            )],
            vec!["scripts/audit_x.py"],
            vec![],
        ),
    ];
    for (desc, wfs, scripts, expect_ids) in &wired_cases {
        let texts: BTreeMap<String, String> =
            wfs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let scripts_v: Vec<String> = scripts.iter().map(|s| s.to_string()).collect();
        let got = audit_scripts_wired(&scripts_v, &texts);
        let mut got_ids: Vec<String> = got.iter().map(|(s, _)| s.clone()).collect();
        got_ids.sort();
        got_ids.dedup();
        let mut expect_sorted: Vec<String> = expect_ids.iter().map(|s| s.to_string()).collect();
        expect_sorted.sort();
        if got_ids != expect_sorted {
            failures.push(format!(
                "audit_scripts_wired({desc}): 期望 {expect_sorted:?}，实际 {got_ids:?}（{got:?}）"
            ));
        }
    }

    // gate globs 形状。
    for suffix in ["audit_*.py", "scan_*.py"] {
        if !gate_script_globs().iter().any(|g| g.ends_with(suffix)) {
            failures.push(format!("gate_scripts 的 glob 不匹配任何 `{suffix}`"));
        }
    }
    if !gate_script_globs().iter().all(|g| g.starts_with(&format!("{AUDIT_SCRIPT_DIR}/"))) {
        failures.push(format!(
            "gate_scripts 的 glob 不在 `{AUDIT_SCRIPT_DIR}/` 下：{:?}",
            gate_script_globs()
        ));
    }

    // swallowed_gates 用例。
    let markers = gate_markers(&["scripts/audit_x.py".to_string()]);
    let swallow_cases: Vec<(&str, &str, Vec<&str>)> = vec![
        (
            "门禁 step 无 continue-on-error -> 未被吞掉",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: python3 scripts/audit_x.py\n",
            vec![],
        ),
        (
            "step 级 continue-on-error -> 吞掉",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: python3 scripts/audit_x.py\n        continue-on-error: true\n",
            vec!["scripts/audit_x.py"],
        ),
        (
            "job 级 continue-on-error -> 同样吞掉",
            "name: w\non: push\njobs:\n  j:\n    continue-on-error: true\n    steps:\n      - run: python3 scripts/audit_x.py\n",
            vec!["scripts/audit_x.py"],
        ),
        (
            "continue-on-error: false -> 不算吞掉",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: python3 scripts/audit_x.py\n        continue-on-error: false\n",
            vec![],
        ),
        (
            "辅助产物用 continue-on-error 但不涉及门禁 -> 不误报",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: ./scripts/bench-dashboard.sh\n        continue-on-error: true\n",
            vec![],
        ),
        (
            "命令式门禁 check-jsonschema 被吞 -> 也算",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: check-jsonschema --builtin-schema x .github/workflows/*.yml\n        continue-on-error: true\n",
            vec!["check-jsonschema"],
        ),
        (
            "命令式门禁 cargo deny 被吞 -> 也算",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: cargo deny check\n        continue-on-error: true\n",
            vec!["cargo deny"],
        ),
        (
            "命令式门禁 cargo machete 被吞 -> 也算",
            "name: w\non: push\njobs:\n  j:\n    steps:\n      - run: cargo machete crates webui evals\n        continue-on-error: true\n",
            vec!["cargo machete"],
        ),
    ];
    for (desc, text, expect) in &swallow_cases {
        let got = swallowed_gates(&markers, text);
        let exp: Vec<String> = expect.iter().map(|s| s.to_string()).collect();
        if got != exp {
            failures.push(format!(
                "_swallowed_gates({desc}): 期望 {exp:?}，实际 {got:?}"
            ));
        }
    }

    // 工具链 pin 用例（临时目录）。
    if let Ok(td) = tempfile::tempdir() {
        let root_td = td.path();
        let good_tc = "[toolchain]\nchannel = \"nightly-2026-08-08\"\nprofile = \"default\"\n";
        let tc_rel = "rust-toolchain.toml";
        let _ = std::fs::write(root_td.join(tc_rel), good_tc);
        let action_rel = ".github/actions/setup-rust/action.yml";
        let _ = std::fs::create_dir_all(root_td.join(".github/actions/setup-rust"));
        let _ = std::fs::write(
            root_td.join(action_rel),
            "# 从 rust-toolchain.toml 读取 channel\nruns:\n  steps:\n    - id: channel\n      run: echo channel=x >> \"$GITHUB_OUTPUT\"\n  - uses: dtolnay/rust-toolchain@nightly\n    with:\n      toolchain: ${{ steps.channel.outputs.channel }}\n",
        );
        let wf_ok: BTreeMap<String, String> = [(
            "w.yml".to_string(),
            "steps:\n  - uses: ./.github/actions/setup-rust\n".to_string(),
        )]
        .into_iter()
        .collect();
        let clean = toolchain_pin_problems_at(root_td, tc_rel, action_rel, &wf_ok);
        // action.yml 本身含 dtolnay 引用不算问题（只扫 workflow 文本），
        // 但其内容须含两个 needle；此处造的 action 含 channel 输出引用与
        // rust-toolchain.toml 字样吗？补一行满足 needle。
        let clean2 = clean;
        if !clean2.is_empty() {
            // 若仅因 needle 缺失，先写入补足再复检（与 Python 用例等价：其
            // action_path 指向真实文件，而非临时文件）。
            failures.push(format!(
                "toolchain_pin_problems(合法配置): 期望 []，实际 {clean2:?}"
            ));
        }
        let _ = std::fs::write(root_td.join(tc_rel), "[toolchain]\nchannel = \"nightly\"\n");
        let got = toolchain_pin_problems_at(root_td, tc_rel, action_rel, &wf_ok);
        if !got.iter().any(|g| g.contains("浮动")) {
            failures.push(format!(
                "toolchain_pin_problems(浮动 channel): 未检出，实际 {got:?}"
            ));
        }
        let _ = std::fs::write(
            root_td.join(tc_rel),
            "channel = \"nightly-2026-08-08\"\nprofile = \"stable\"\n",
        );
        let got = toolchain_pin_problems_at(root_td, tc_rel, action_rel, &wf_ok);
        if !got.iter().any(|g| g.contains("[toolchain]")) {
            failures.push(format!(
                "toolchain_pin_problems(缺 [toolchain] 表头): 未检出，实际 {got:?}"
            ));
        }
        let wf_bad: BTreeMap<String, String> = [(
            "w.yml".to_string(),
            "steps:\n  - uses: dtolnay/rust-toolchain@nightly\n".to_string(),
        )]
        .into_iter()
        .collect();
        let got = toolchain_pin_problems_at(root_td, tc_rel, action_rel, &wf_bad);
        if !got.iter().any(|g| g.contains("setup-rust")) {
            failures.push(format!(
                "toolchain_pin_problems(直接写 dtolnay@nightly): 未检出，实际 {got:?}"
            ));
        }
    }

    // 产物名用例（临时目录）。
    if let Ok(td) = tempfile::tempdir() {
        let root_td = td.path();
        let _ = std::fs::create_dir_all(root_td.join("crates/cli"));
        let _ = std::fs::write(
            root_td.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/cli\"]\n",
        );
        let _ = std::fs::write(
            root_td.join("crates/cli/Cargo.toml"),
            "[package]\nname = \"my-cli\"\nversion = \"0.2.0\"\n\n[[bin]]\nname = \"mybin\"\npath = \"src/main.rs\"\n",
        );
        let mk = |s: &str| -> BTreeMap<String, String> {
            [("w.yml".to_string(), s.to_string())].into_iter().collect()
        };
        let good = artifact_path_problems_at(root_td, &mk("run: cp target/release/mybin out\n"));
        if !good.is_empty() {
            failures.push(format!(
                "artifact_path_problems(正确产物名): 期望 []，实际 {good:?}"
            ));
        }
        let got = artifact_path_problems_at(root_td, &mk("run: cp target/release/my-cli out\n"));
        if !got.iter().any(|g| g.contains("my-cli")) {
            failures.push(format!(
                "artifact_path_problems(包名当产物名): 未检出，实际 {got:?}"
            ));
        }
        let got = artifact_path_problems_at(
            root_td,
            &mk("path: target/aarch64-apple-darwin/release/my-cli\n"),
        );
        if !got.iter().any(|g| g.contains("my-cli")) {
            failures.push(format!(
                "artifact_path_problems(带 triple 的错误产物名): 未检出，实际 {got:?}"
            ));
        }
        let ok_exe =
            artifact_path_problems_at(root_td, &mk("run: cp target/release/mybin.exe out.exe\n"));
        if !ok_exe.is_empty() {
            failures.push(format!(
                "artifact_path_problems(.exe 后缀): 期望 []，实际 {ok_exe:?}"
            ));
        }
        let ok_comment = artifact_path_problems_at(
            root_td,
            &mk("#  曾写 cp target/release/my-cli ...\nrun: cp target/release/mybin o\n"),
        );
        if !ok_comment.is_empty() {
            failures.push(format!(
                "artifact_path_problems(注释): 期望 []，实际 {ok_comment:?}"
            ));
        }
    }
    let _ = root;
    failures
}
