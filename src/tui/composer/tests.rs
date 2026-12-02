use super::*;

#[test]
fn parse_slash_covers_all_codex_and_twig_commands() {
    assert_eq!(parse_slash("/plan", true), Some(SlashCommand::SetPlan(false)));
    assert_eq!(parse_slash("/plan on", false), Some(SlashCommand::SetPlan(true)));
    assert_eq!(parse_slash("/operator", false), Some(SlashCommand::SetOperator(None)));
    assert_eq!(parse_slash("/roles", false), Some(SlashCommand::ShowRoles));
    assert_eq!(
        parse_slash("/roles advisor gemini-4 xhigh", false),
        Some(SlashCommand::SetRole {
            role: "advisor".into(),
            model: Some("gemini-4".into()),
            effort: Some("xhigh".into()),
        })
    );
    assert_eq!(
        parse_slash("/dual-plan redesign auth", false),
        Some(SlashCommand::DualPlan("redesign auth".into()))
    );
    assert_eq!(
        parse_slash("/btw why is Lease flock?", false),
        Some(SlashCommand::SideQuestion("why is Lease flock?".into()))
    );
    assert_eq!(
        parse_slash("/walkthrough", false),
        Some(SlashCommand::RunWalkthrough(None))
    );
    assert_eq!(
        parse_slash("/walkthrough src/runtime", false),
        Some(SlashCommand::RunWalkthrough(Some("src/runtime".into())))
    );
    assert_eq!(
        parse_slash("/apply sub-123", false),
        Some(SlashCommand::ApplySession("sub-123".into()))
    );
    assert_eq!(parse_slash("/gc", false), Some(SlashCommand::GcSessions));
    assert_eq!(parse_slash("/effort", false), Some(SlashCommand::OpenEffortPicker));
    assert_eq!(
        parse_slash("/effort high", false),
        Some(SlashCommand::SetEffort("high".into()))
    );
    assert_eq!(parse_slash("/model", false), Some(SlashCommand::OpenModelPicker));
    assert_eq!(parse_slash("/new", false), Some(SlashCommand::NewSession));
    assert_eq!(parse_slash("/fork", false), Some(SlashCommand::ForkSession));
    assert_eq!(
        parse_slash("/rewind 2", false),
        Some(SlashCommand::RewindSession {
            turns: 2,
            restore_code: false,
            prefill: None,
        })
    );
    assert_eq!(
        parse_slash("/rewind 2 --code", false),
        Some(SlashCommand::RewindSession {
            turns: 2,
            restore_code: true,
            prefill: None,
        })
    );
    assert_eq!(parse_slash("/undo", false), Some(SlashCommand::UndoEdit));
    assert_eq!(
        parse_slash("/mcp", false),
        Some(SlashCommand::ManageMcp {
            action: "list".into(),
            server: None,
        })
    );
    assert_eq!(
        parse_slash("/mcp enable rea", false),
        Some(SlashCommand::ManageMcp {
            action: "enable".into(),
            server: Some("rea".into()),
        })
    );
    assert_eq!(
        parse_slash("/study auth module", false),
        Some(SlashCommand::SetStudy {
            enabled: Some(true),
            target: Some("auth module".into()),
        })
    );
    assert_eq!(parse_slash("/memory", false), Some(SlashCommand::EditMemory));
    assert_eq!(parse_slash("/init", false), Some(SlashCommand::InitProject));
    assert_eq!(parse_slash("/doctor", false), Some(SlashCommand::RunDoctor));
    assert_eq!(parse_slash("/archive", false), Some(SlashCommand::ArchiveSession));
    assert_eq!(parse_slash("/verify", false), Some(SlashCommand::VerifySession));
    assert_eq!(parse_slash("/export", false), Some(SlashCommand::ExportTranscript(None)));
    assert_eq!(
        parse_slash("/export out/chat.md", false),
        Some(SlashCommand::ExportTranscript(Some("out/chat.md".into())))
    );
    assert_eq!(
        parse_slash("/image shot.png", false),
        Some(SlashCommand::AttachImage(Some("shot.png".into())))
    );
    assert_eq!(
        parse_slash("/skills", false),
        Some(SlashCommand::ManageSkills {
            action: "list".into(),
            name: None,
            project: false,
        })
    );
    assert_eq!(
        parse_slash("/skills enable ponytail --project", false),
        Some(SlashCommand::ManageSkills {
            action: "enable".into(),
            name: Some("ponytail".into()),
            project: true,
        })
    );
    assert_eq!(
        parse_slash("/skills doctor", false),
        Some(SlashCommand::ManageSkills {
            action: "doctor".into(),
            name: None,
            project: false,
        })
    );
    assert_eq!(
        parse_slash("/pr --draft ship it", false),
        Some(SlashCommand::CreatePr(Some("--draft ship it".into())))
    );
    assert_eq!(
        parse_slash("/worktree feat-ui", false),
        Some(SlashCommand::ManageWorktree(Some("feat-ui".into())))
    );
    assert_eq!(
        parse_slash("/queue run benchmarks", false),
        Some(SlashCommand::QueueFollowUp(Some("run benchmarks".into())))
    );
    assert_eq!(
        parse_slash("/unqueue", false),
        Some(SlashCommand::QueueFollowUp(Some("clear".into())))
    );
    assert_eq!(
        parse_slash("/goal eliminate duplicate parsers", false),
        Some(SlashCommand::RunGoal("eliminate duplicate parsers".into()))
    );
    assert_eq!(
        parse_slash("/review", false),
        Some(SlashCommand::RunReview { fix: false })
    );
    assert_eq!(
        parse_slash("/review --fix", false),
        Some(SlashCommand::RunReview { fix: true })
    );
}

#[test]
fn composer_handles_multibyte_cjk_whitespace_without_panicking() {
    let mut comp = Composer::new(".");
    comp.repo_files = vec!["src/main.rs".into()];
    for c in "中文\u{3000}@main".chars() {
        comp.insert_char(c);
    }
    assert!(comp.has_popup());
    assert!(comp.accept_popup());
    assert_eq!(comp.text, "中文\u{3000}@src/main.rs ");
    comp.delete_word_back();
    assert_eq!(comp.text, "中文\u{3000}");
    comp.delete_word_back();
    assert_eq!(comp.text, "");
}
