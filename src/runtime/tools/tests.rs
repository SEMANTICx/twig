use super::*;

fn dir() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let d = std::env::temp_dir().join(format!(
        "twig-tools-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("note.txt"), "hello\nworld\n").unwrap();
    d
}

fn call(name: &str, args: Value) -> ToolCall {
    ToolCall {
        id: "t".into(),
        name: name.into(),
        args,
    }
}

#[test]
fn bash_runs_in_the_worktree() {
    let mut t = Tools::new(dir());
    assert!(t
        .run(&call("bash", json!({"command": "cat note.txt"})))
        .contains("hello"));
}

#[test]
fn read_is_confined() {
    let mut t = Tools::new(dir());
    assert!(t
        .run(&call("read", json!({"path": "note.txt"})))
        .contains("hello"));
    let escape = t.run(&call("read", json!({"path": "../../../etc/passwd"})));
    assert!(escape.starts_with("refused"), "{escape}");
}

#[test]
fn narrow_refuses_writes() {
    let mut t = Tools::new(dir());
    t.restrict_read_only();
    assert!(t
        .run(&call("bash", json!({"command": "echo hi"})))
        .starts_with("refused"));
}

#[test]
fn read_before_edit_progressive_matching_apply_patch_and_subdir_docs_work() {
    let d = dir();
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("sub/AGENTS.md"), "Keep sub module pure.\n").unwrap();
    std::fs::write(
        d.join("sub/calc.rs"),
        "fn run() {\n        let x = 1;   \n        let y = 2;\n}\n",
    )
    .unwrap();

    let mut t = Tools::new(&d);
    let unread_err = t.run(&call(
        "edit",
        json!({"path": "sub/calc.rs", "old_string": "let x = 1;", "new_string": "let x = 10;"}),
    ));
    assert!(unread_err.contains("has not been read"), "{unread_err}");

    let r1 = t.run(&call("read", json!({"path": "sub/calc.rs"})));
    assert!(
        r1.contains("| fn run() {") && r1.contains("   1:") && r1.contains("Keep sub module pure."),
        "{r1}"
    );
    let r2 = t.run(&call("read", json!({"path": "sub/calc.rs"})));
    assert!(
        !r2.contains("Keep sub module pure."),
        "subdir doc must emit only once"
    );

    let diff = t.run(&call(
        "edit",
        json!({
            "path": "sub/calc.rs",
            "old_string": "  let x = 1;\n  let y = 2;",
            "new_string": "  let x = 10;\n  let y = 20;"
        }),
    ));
    assert!(diff.contains("+        let x = 10;"), "{diff}");

    let patch = "\
*** Begin Patch
*** Update File: sub/calc.rs
@@
 fn run() {
-        let x = 10;
+        let x = 42;
         let y = 20;
*** Add File: sub/extra.txt
+hello patch
*** End Patch";
    let patch_out = t.run(&call("apply_patch", json!({"patch": patch})));
    assert!(
        patch_out.contains("+        let x = 42;") && patch_out.contains("created sub/extra.txt"),
        "{patch_out}"
    );

    std::fs::write(d.join("sub/extra.txt"), "changed externally\n").unwrap();
    let stale = t.run(&call(
        "edit",
        json!({"path": "sub/extra.txt", "old_string": "changed", "new_string": "updated"}),
    ));
    assert!(stale.contains("modified on disk"), "{stale}");

    let out_file = t.run(&call("outline", json!({"path": "sub/calc.rs"})));
    assert!(out_file.contains("1: fn run()"), "{out_file}");
    let out_dir = t.run(&call("outline", json!({"path": "sub"})));
    assert!(out_dir.contains("## sub/calc.rs"), "{out_dir}");
}

#[test]
fn stamp_recovery_rejects_externally_modified_files() {
    let d = dir();
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(
        d.join("src/engine.rs"),
        "pub fn compute_score(x: i32) -> i32 { x * 2 }\n",
    )
    .unwrap();
    let mut t = Tools::new(&d);

    let (stamp_before, _) = t.outcome_stamps("read", &json!({"path": "src/engine.rs"}));
    assert!(stamp_before.is_none());
    let _ = t.run(&call("read", json!({"path": "src/engine.rs"})));
    let stamp_arr = t
        .outcome_stamps("read", &json!({"path": "src/engine.rs"}))
        .0
        .unwrap();
    let orig_ns: u128 = stamp_arr[0].as_str().unwrap().parse().unwrap();
    let orig_len = stamp_arr[1].as_u64().unwrap();
    std::fs::write(d.join("src/engine.rs"), "// externally modified\n").unwrap();
    let mut t_resumed = Tools::new(&d);
    t_resumed.restore_read_stamps(&[json!({
        "kind": "tool.result",
        "tool": "read",
        "args": {"path": "src/engine.rs"},
        "exit_code": 0,
        "stamp": [orig_ns.to_string(), orig_len],
        "ts": (orig_ns / 1_000_000)
    })]);
    assert!(
        t_resumed
            .outcome_stamps("read", &json!({"path": "src/engine.rs"}))
            .0
            .is_none(),
        "externally modified file must not be marked already-read after recovery"
    );
    assert!(t
        .apply_git_patch(
            "diff --git a/link b/link\nnew file mode 120000\n--- /dev/null\n+++ b/link\n@@ -0,0 +1 @@\n+/etc/passwd\n",
            "evil"
        )
        .is_err());

    // `ask` validates question and normalizes structured payload.
    assert!(t.run(&call("ask", json!({"question": "   "}))).starts_with("invalid ask"));
    let ask_args = json!({"question": "Use strict mode?", "context": "src/lib.rs:10", "options": ["Yes", "No"]});
    let ack = t.run(&call("ask", ask_args.clone()));
    assert!(ack.contains("pausing turn"), "{ack}");
    let pending = normalize_ask_payload(&ask_args).expect("normalized ask");
    assert_eq!(pending["question"], "Use strict mode?");
    assert_eq!(pending["options"][0], "Yes");
}

#[test]
fn exec_ro_plan_ro_and_no_tools_stay_strictly_separated() {
    let d = std::env::temp_dir().join(format!("twig-ro-modes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();

    let mut t = Tools::new(&d);
    t.set_exec_read_only(true);
    assert!(t.is_read_only());
    assert_eq!(t.read_only_mask & PLAN_RO, 0);
    let ro_rem = t.dynamic_turn_reminders("").join("\n");
    assert!(ro_rem.contains("Read-only mode is active"), "{ro_rem}");
    assert!(!ro_rem.contains("kind=\"plan\""), "EXEC_RO must not emit Plan approval prompt");
    let refused = t.run(&call("write", json!({"path": "a.txt", "content": "hi"})));
    assert!(refused.contains("read-only"), "{refused}");

    t.apply_plan_mode(true);
    assert_ne!(t.read_only_mask & PLAN_RO, 0);
    let plan_rem = t.dynamic_turn_reminders("").join("\n");
    assert!(plan_rem.contains("kind=\"plan\""), "{plan_rem}");

    t.set_no_tools(true);
    assert!(t.is_no_tools());
    assert!(t.static_system_addendum().is_empty());
    assert!(t.dynamic_turn_reminders("").is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn bash_test_logs_fold_boilerplate_preserve_tracebacks_and_spill_artifact() {
    let d = std::env::temp_dir().join(format!("twig-clip-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut t = Tools::new(&d).with_artifacts_dir(d.join("arts"));

    let mut pass_log = String::from("Creating test database for alias 'default'...\n");
    for i in 0..220 {
        pass_log.push_str(&format!("test_case_{i:03} (suite.HttpTests) ... ok\n"));
    }
    pass_log.push_str("\nRan 220 tests in 1.42s\n\nOK\n");
    let folded_ok = t.clip_tool_output("bash", "c_pass", &pass_log, Some(0));
    assert!(folded_ok.len() < 2_200, "got len {}", folded_ok.len());
    assert!(folded_ok.contains("Ran 220 tests"));
    assert!(folded_ok.contains("artifact:tool-c_pass.txt"));
    assert!(d.join("arts/tool-c_pass.txt").is_file());

    let mut fail_log = String::from("Creating test database...\n");
    for i in 0..90 {
        fail_log.push_str(&format!("test_pre_{i:03} (suite.HttpTests) ... ok\n"));
    }
    fail_log.push_str("FAIL: test_rfc850_year (utils_tests.test_http.HttpDateTests)\nTraceback (most recent call last):\n  File \"tests/test_http.py\", line 330, in test_rfc850_year\n    self.assertEqual(parsed_year, 1994)\nAssertionError: 2094 != 1994\n");
    for i in 0..90 {
        fail_log.push_str(&format!("test_post_{i:03} (suite.HttpTests) ... ok\n"));
    }
    fail_log.push_str("\nRan 181 tests in 2.10s\nFAILED (failures=1)\n");
    let folded_err = t.clip_tool_output("bash", "c_fail", &fail_log, Some(1));
    assert!(folded_err.len() < 4_200, "got len {}", folded_err.len());
    assert!(folded_err.contains("AssertionError: 2094 != 1994"));
    assert!(folded_err.contains("FAILED (failures=1)"));
    assert!(folded_err.contains("artifact:tool-c_fail.txt"));

    t.set_auto_approve(true);
    let ask_out = t.run(&ToolCall {
        id: "ask1".into(),
        name: "ask_user".into(),
        args: serde_json::json!({"questions": [{"question": "Proceed?", "options": ["Yes", "No"]}]}),
    });
    assert!(ask_out.contains("Unattended --auto-approve mode"));

    // Verify FreeHand-inspired minimal mode + per-call bash timeout_secs & resource feedback
    t.set_minimal_mode(true);
    let min_schema = t.schema();
    let arr = min_schema.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["function"]["name"], "bash");
    assert!(arr[0]["function"]["parameters"]["properties"]["timeout_secs"].is_object());
    assert!(t.static_system_addendum().len() < 800);
    let min_out = t.run(&call(
        "bash",
        json!({"command": "printf 'freehand-ok'", "timeout_secs": 15}),
    ));
    assert!(
        min_out.contains("freehand-ok") && min_out.contains("[resource:"),
        "{min_out}"
    );

    // Verify editable transcript.json reload (preserving tail) + last_good HTTP 400 rollback
    let art_dir = d.join(".art_fh");
    let mut msgs = vec![
        json!({"role": "user", "content": "task"}),
        json!({"role": "assistant", "content": "old step"}),
        json!({"role": "user", "content": "old noise"}),
    ];
    crate::runtime::context::sync_editable_transcript(Some(&art_dir), &msgs, true);
    // Simulate current-turn tail appended while bash edits transcript.json on disk
    msgs.push(json!({"role": "assistant", "content": "pruning now"}));
    std::fs::write(
        art_dir.join("transcript.json"),
        serde_json::to_string_pretty(&json!({"items": [{"role": "user", "content": "task"}]})).unwrap(),
    )
    .unwrap();
    let reload_note = crate::runtime::context::reload_edited_transcript_if_dirty(Some(&art_dir), &mut msgs).unwrap();
    assert!(reload_note.contains("4 -> 1 items"), "{reload_note}");
    assert_eq!(msgs.len(), 2); // 1 edited + 1 preserved current-turn tail!
    assert_eq!(msgs[1]["content"], "pruning now");

    let rb_note = crate::runtime::context::rollback_to_last_good_transcript(
        Some(&art_dir),
        &mut msgs,
        "HTTP 400: tool_use_id mismatch",
    )
    .unwrap();
    assert!(rb_note.contains("rolled back to transcript.last_good.json"));
    assert_eq!(msgs.len(), 4); // 3 original last_good + 1 synthetic rollback notice

    // Verify local PNG auto-base64 encoding in transcript.json (and non-image rejection)
    let png_bytes: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
    std::fs::write(d.join("chart.png"), png_bytes).unwrap();
    std::fs::write(d.join("secret.txt"), b"not-an-image").unwrap();
    crate::runtime::freehand::sync_editable_transcript(Some(&art_dir), &msgs, true);
    std::fs::write(
        art_dir.join("transcript.json"),
        serde_json::to_string_pretty(&json!({
            "items": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": "inspect"},
                    {"type": "image_url", "image_url": {"url": "chart.png"}},
                    {"type": "image_url", "image_url": {"url": "secret.txt"}}
                ]
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let img_rep = crate::runtime::freehand::reload_edited_transcript_with_workdir(
        Some(&art_dir),
        Some(&d),
        &mut msgs,
    )
    .unwrap();
    assert_eq!(img_rep.images_encoded, 1);
    assert!(msgs[0]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    assert_eq!(msgs[0]["content"][2]["image_url"]["url"], "secret.txt");

    // Verify malformed transcript.json reverts disk file & reports validation feedback
    std::fs::write(art_dir.join("transcript.json"), "{broken json").unwrap();
    let bad_rep = crate::runtime::freehand::reload_edited_transcript_with_workdir(
        Some(&art_dir),
        Some(&d),
        &mut msgs,
    )
    .unwrap();
    assert!(bad_rep.note.contains("failed validation"), "{}", bad_rep.note);
    let restored_raw = std::fs::read_to_string(art_dir.join("transcript.json")).unwrap();
    assert!(serde_json::from_str::<Value>(&restored_raw).is_ok());

    // Verify DiD capability-tier classifier, custom .twig/commands/*.md, and CSV table parser
    assert!(crate::runtime::freehand::is_frontier_minimal_eligible("gpt-6-astra"));
    assert!(crate::runtime::freehand::is_frontier_minimal_eligible("claude-opus-5-5"));
    assert!(!crate::runtime::freehand::is_frontier_minimal_eligible("gpt-6-sol"));
    assert!(!crate::runtime::freehand::is_frontier_minimal_eligible("claude-sonnet-5-5"));
    assert!(!crate::runtime::freehand::is_frontier_minimal_eligible("cli:codex"));

    let cmd_dir = d.join(".twig").join("commands");
    std::fs::create_dir_all(&cmd_dir).unwrap();
    std::fs::write(
        cmd_dir.join("greet.md"),
        "---\ndescription: Quick greeting\n---\nHello $1 ($ARGUMENTS)",
    )
    .unwrap();
    let discovered = crate::runtime::freehand::discover_user_commands(&d);
    assert!(discovered.iter().any(|c| c["k"] == "/greet"));
    let expanded = crate::runtime::freehand::expand_user_command(&d, "/greet world now")
        .unwrap()
        .unwrap();
    assert_eq!(expanded, "Hello world (world now)");

    let csv_val = crate::runtime::freehand::parse_delimited_table("name,score\n\"a,b\",42\n", ',', 50, 10);
    assert_eq!(csv_val["headers"], json!(["name", "score"]));
    assert_eq!(csv_val["rows"][0], json!(["a,b", "42"]));
    let _ = std::fs::remove_dir_all(&d);
}
