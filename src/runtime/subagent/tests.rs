use super::*;

#[test]
fn rejects_unbounded_or_empty_configuration_and_review_without_diff() {
    let base = SubagentConfig {
        concurrency: 1,
        timeout: Duration::from_secs(1),
        max_output_bytes: 128,
        network: false,
        ..SubagentConfig::for_repo("/tmp").unwrap()
    };
    let mut invalid = base.clone();
    invalid.concurrency = 0;
    assert!(SubagentPool::new(invalid).is_err());
    let pool = SubagentPool::new(base).unwrap();
    assert!(pool.fresh_review(" ", "test failed").is_err());
    let _slot = pool.acquire().unwrap();
    assert_eq!(
        pool.acquire().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let pool_wait = pool.clone();
    let waiter = std::thread::spawn(move || pool_wait.acquire_blocking().is_ok());
    std::thread::sleep(Duration::from_millis(25));
    drop(_slot);
    assert!(waiter.join().unwrap());
}

#[test]
fn detects_sensitive_diff_paths_and_parses_fenced_review_json() {
    assert!(diff_touches_sensitive_paths(
        "--- a/src/runtime/policy.rs\n+++ b/src/runtime/policy.rs\n@@ -1 +1 @@"
    ));
    assert!(!diff_touches_sensitive_paths(
        "--- a/src/tui/markdown.rs\n+++ b/src/tui/markdown.rs\n@@ -1 +1 @@"
    ));
    let fenced = "```json\n{\"approved\":false,\"summary\":\"bug\",\"blockers\":[{\"file\":\"a.rs\",\"trigger\":\"x=0\",\"issue\":\"div0\"}]}\n```";
    let parsed = extract_json_object(fenced).unwrap();
    assert_eq!(parsed["approved"], false);
    assert_eq!(parsed["blockers"].as_array().unwrap().len(), 1);

    let ro_cmd = build_cli_command(
        "cli:codex:o3",
        "review plan",
        Role::Advisor.read_only(),
        Some(Path::new("/tmp")),
        None,
    )
    .unwrap();
    let ro_args: Vec<String> = ro_cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(ro_args.contains(&"read-only".to_owned()));
    assert!(ro_args.contains(&"o3".to_owned()));

    let rw_cmd = build_cli_command(
        "cli:claude:sonnet",
        "fix bug",
        Role::Code.read_only(),
        Some(Path::new("/tmp")),
        None,
    )
    .unwrap();
    let rw_args: Vec<String> = rw_cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(rw_args.contains(&"--dangerously-skip-permissions".to_owned()));

    assert_eq!(
        summarize_child_progress_event(&json!({"ev": "turn.started", "turns_used": 2}), 0),
        Some(("thinking (t3)".into(), 3))
    );
    assert_eq!(
        summarize_child_progress_event(
            &json!({"ev": "tool.started", "tool": "read", "args": {"path": "src/runtime/subagent.rs"}}),
            3
        ),
        Some(("Read(runtime/subagent.rs)".into(), 3))
    );
    assert_eq!(
        summarize_child_progress_event(
            &json!({"ev": "tool.started", "tool": "outline", "args": {"path": "src/tui/mod.rs"}}),
            3
        ),
        Some(("Outline(tui/mod.rs)".into(), 3))
    );
    assert_eq!(
        summarize_child_progress_event(
            &json!({"ev": "tool.started", "tool": "bash", "args": {"command": "cargo test --lib"}}),
            3
        ),
        Some(("Bash(cargo test --lib)".into(), 3))
    );
    assert_eq!(
        summarize_child_progress_event(&json!({"ev": "token.delta", "text": "hello"}), 3),
        None
    );

    let sample_diff = "diff --git a/src/billing/proration.rs b/src/billing/proration.rs\n+++ b/src/billing/proration.rs\n@@ -1,2 +1,5 @@\n+pub fn computeProrationCredit(invoice_cents: i64) -> i64 {\n+    invoice_cents.max(0)\n+}\n";
    let (hollow_ok, hollow_sum, hollow_blks, _, hollow_g) = parse_reviewer_verdict(
        r#"{"approved":true,"summary":"Looks great, ship it!","blockers":[],"suggestions":[]}"#,
        Some(sample_diff),
    );
    assert_eq!(hollow_ok, Some(false));
    assert_eq!(hollow_blks.len(), 1);
    assert!(hollow_sum.unwrap().contains("diff-grounding failed"));
    assert_eq!(hollow_g.unwrap()["grounded"], false);

    let (real_ok, real_sum, real_blks, _, real_g) = parse_reviewer_verdict(
        r#"{"approved":true,"summary":"Checked proration.rs: computeProrationCredit clamps negative invoice_cents to 0.","blockers":[],"suggestions":[],"assumptions":["negative invoices clamp to 0 instead of erroring"],"unverified_edges":["currency rounding across multi-item invoices"]}"#,
        Some(sample_diff),
    );
    assert_eq!(real_ok, Some(true));
    assert!(real_blks.is_empty());
    let real_sum = real_sum.unwrap();
    assert!(real_sum.contains("Assumptions:"));
    assert!(real_sum.contains("Unverified edges:"));
    assert!(real_sum.contains("diff-grounded"));
    assert_eq!(real_g.unwrap()["grounded"], true);
}

#[test]
fn builds_structured_trajectory_digest_and_markdown_with_ask_and_tools() {
    let events = vec![
        json!({"ev": "turn.started", "turns_used": 0}),
        json!({"ev": "model.reasoning", "text": "Inspecting web Origin middleware first."}),
        json!({"ev": "tool.started", "id": "c1", "tool": "read", "args": {"path": "src/web/mod.rs"}}),
        json!({"ev": "tool.completed", "id": "c1", "bytes": 1820, "exit_code": 0, "preview": "1→//! Web cockpit"}),
        json!({"ev": "tool.started", "id": "c2", "tool": "bash", "args": {"command": "cargo test --lib web"}}),
        json!({"ev": "tool.output", "id": "c2", "text": "test web::tests::auth_ok ... ok\n"}),
        json!({"ev": "tool.completed", "id": "c2", "bytes": 32, "exit_code": 0}),
        json!({"ev": "turn.started", "turns_used": 1}),
        json!({"ev": "subagent.ask", "id": "c3", "question": {"question": "Reject missing Origin on loopback?", "options": ["Yes", "No"]}}),
    ];
    let q = json!({"question": "Reject missing Origin on loopback?", "options": ["Yes", "No"]});
    let (digest, md) = build_trajectory_report(
        "sub-test-1",
        "scout",
        "cli:codex",
        &events,
        "",
        Some(&q),
    );
    assert_eq!(digest["turns"], 2);
    assert_eq!(digest["tool_calls"], 2);
    let steps = digest["steps"].as_array().unwrap();
    assert!(
        steps.iter().any(|s| s.as_str().unwrap().contains("Read(web/mod.rs) -> ok")),
        "{steps:?}"
    );
    assert!(
        steps.iter().any(|s| s.as_str().unwrap().contains("Bash(cargo test --lib web) -> ok")),
        "{steps:?}"
    );
    assert!(
        steps.iter().any(|s| s.as_str().unwrap().contains("ask -> Reject missing Origin on loopback?")),
        "{steps:?}"
    );
    assert!(md.contains("# Subagent Trajectory (`sub-test-1`"), "{md}");
    assert!(md.contains("test web::tests::auth_ok ... ok"), "{md}");
    assert!(md.contains("Pending Question for Parent Agent"), "{md}");
}
