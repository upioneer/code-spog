use code_spog::app::{App, AppScreen};
use code_spog::clipboard::{
    encode_rgba_to_png_file, ensure_git_info_exclude, run_clipboard_cleanup, CleanupTrigger,
};
use code_spog::config::{AppConfig, AppPaths, CleanupPolicy, KeymapPreset};
use code_spog::discovery::{discover_projects, filter_projects, missing_parent_folders};
use code_spog::harness::{
    resolve_default_harness_for_project, HarnessRegistry, InstalledHarness, ResolvedCommand,
};
use code_spog::keybind::{Action, KeyInputOutcome, KeybindEngine};
use code_spog::session::PtyEvent;
use code_spog::theme::{MuxTokenOverrides, Theme, ThemeEngine};
use code_spog::ui::dir_picker::{DirectoryPickerState, DirectoryPickerTarget};
use code_spog::ui::modals::ActiveModal;
use code_spog::workspace::{
    LayoutNode, SnapshotNode, SplitDirection, Tab, TabSnapshot, WorkspaceManager, WorkspaceSnapshot,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::Terminal;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;
use tokio::sync::mpsc;

#[test]
fn integration_theme_carryover_and_standalone_fallback() {
    let dir = tempdir().unwrap();
    let prefs_path = dir.path().join("prefs.json");
    fs::write(&prefs_path, r#"{"theme_idx": 8, "custom_themes": []}"#).unwrap();

    // Index 8 in built_ins() is "ocean".
    let synced = ThemeEngine::resolve(
        None,
        true,
        &[],
        &MuxTokenOverrides::default(),
        Some(&prefs_path),
    );
    assert_eq!(synced.base.name, "ocean");
    assert!(synced.synced_from_scaffold);

    // Standalone fallback when code-scaffold is absent.
    let missing = dir.path().join("missing.json");
    let standalone = ThemeEngine::resolve(
        None,
        true,
        &[],
        &MuxTokenOverrides::default(),
        Some(&missing),
    );
    assert_eq!(standalone.base.name, "default");
    assert!(!standalone.synced_from_scaffold);
    assert_eq!(Theme::built_ins().len(), 27);
}

#[test]
fn integration_config_discovery_harness_and_workspace_snapshot() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().join("spog_home"));
    paths.ensure_dirs().unwrap();

    let parent = dir.path().join("projects");
    let p1 = parent.join("my-agent-app");
    fs::create_dir_all(p1.join(".skills")).unwrap();
    fs::write(
        p1.join(".skills").join(".lockfile.json"),
        r#"{"lockfileVersion":1,"scaffoldVersion":"7.53.0","skills":[{"slug":"ratatui"}]}"#,
    )
    .unwrap();

    let cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![parent],
        default_harness: Some("opencode".to_string()),
        ..Default::default()
    };
    cfg.save(&paths).unwrap();
    let reloaded = AppConfig::load(&paths).unwrap();
    assert_eq!(reloaded.default_harness.as_deref(), Some("opencode"));

    let projects = discover_projects(&reloaded);
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].scaffold_badge.as_ref().unwrap().skill_count, 1);
    assert_eq!(filter_projects(&projects, "agent").len(), 1);

    let reg = HarnessRegistry::load_or_create(&paths).unwrap();
    let installed = vec![InstalledHarness {
        def: reg.find("opencode").unwrap().clone(),
        resolved: ResolvedCommand {
            program: PathBuf::from("opencode"),
            prefix_args: vec![],
            resolved_path: PathBuf::from("opencode"),
        },
    }];
    let (h, preset, _) = resolve_default_harness_for_project(&p1, &reloaded, &installed).unwrap();
    assert_eq!(h.def.id, "opencode");
    assert_eq!(preset, "Default");

    let mut node = LayoutNode::Leaf {
        session_id: "s1".to_string(),
    };
    node.split_leaf("s1", SplitDirection::Vertical, 70, "s2".to_string());
    let rects = node.compute_rects(Rect::new(0, 0, 100, 30));
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[0].1.width, 70);
    assert_eq!(rects[1].1.width, 30);

    let snap = WorkspaceSnapshot {
        name: "Test".to_string(),
        active_tab_idx: 0,
        tabs: vec![TabSnapshot {
            title: "my-agent-app".to_string(),
            root: SnapshotNode::Leaf { session_idx: 0 },
            focused_session_idx: 0,
        }],
        parked_session_indices: vec![],
        sessions: vec![],
    };
    assert_eq!(snap.tabs.len(), 1);
    let _ = WorkspaceManager::list_named_workspaces(&paths);
}

#[test]
fn integration_keybinds_clipboard_and_headless_app() {
    let mut engine = KeybindEngine::new(KeymapPreset::Prefix, &HashMap::new());
    let leader = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
    assert_eq!(
        engine.process_workspace_key(leader),
        KeyInputOutcome::PrefixArmed
    );
    assert_eq!(
        engine.process_workspace_key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE)),
        KeyInputOutcome::Action(Action::SmartPaste)
    );

    let dir = tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir_all(repo.join(".git").join("info")).unwrap();
    ensure_git_info_exclude(&repo, ".spog_clips/").unwrap();
    let png = dir
        .path()
        .join("clips")
        .join("clip_20261127_000000_000.png");
    encode_rgba_to_png_file(1, 1, &[255, 255, 255, 255], &png).unwrap();
    assert_eq!(
        run_clipboard_cleanup(
            &CleanupPolicy::OnExit,
            &dir.path().join("clips"),
            CleanupTrigger::Exit
        )
        .unwrap(),
        1
    );

    let paths = AppPaths::from_root(dir.path().join("app"));
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).unwrap();

    app.screen = AppScreen::Cockpit;
    terminal.draw(|f| app.render(f)).unwrap();
    let buf = terminal.backend().buffer();
    let mut row0 = String::new();
    for x in 0..100 {
        row0.push_str(buf.get(x, 1).symbol());
    }
    assert!(row0.contains("CODE SPOG"));
}

#[test]
fn integration_missing_paths_tab_close_and_picker_ui() {
    let dir = tempdir().unwrap();
    let existing_proj = dir.path().join("alive-app");
    fs::create_dir_all(&existing_proj).unwrap();
    let ghost_pinned = dir.path().join("deleted-pinned");
    let ghost_recent = dir.path().join("deleted-recent");
    let ghost_parent = dir.path().join("deleted-parent");

    let cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![ghost_parent.clone()],
        pinned_paths: vec![existing_proj, ghost_pinned.clone()],
        recent_projects: vec![ghost_recent.clone()],
        ..Default::default()
    };

    let missing_parents = missing_parent_folders(&cfg);
    assert_eq!(missing_parents, vec![ghost_parent]);

    let discovered = discover_projects(&cfg);
    assert_eq!(discovered.len(), 3);
    assert!(!discovered[0].missing);
    assert!(discovered[1].missing);
    assert_eq!(discovered[1].path, ghost_pinned);
    assert!(discovered[2].missing);
    assert_eq!(discovered[2].path, ghost_recent);

    // DirectChords tab/pane close keybindings
    let mut dc = KeybindEngine::new(KeymapPreset::DirectChords, &HashMap::new());
    assert_eq!(
        dc.process_workspace_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::ALT)),
        KeyInputOutcome::Action(Action::CloseTab)
    );
    assert_eq!(
        dc.process_workspace_key(KeyEvent::new(
            KeyCode::Char('X'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT
        )),
        KeyInputOutcome::Action(Action::ClosePane)
    );

    // Headless App: default sidebar open + persistence, missing badge, DirectoryPicker, ManageFolders, tab close & PTY exit handling
    let paths = AppPaths::from_root(dir.path().join("spog_app"));
    cfg.save(&paths).unwrap();
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();
    assert!(app.workspace_ui.sidebar_open);
    assert!(!app.workspace_ui.sidebar_focused);

    app.execute_action(Action::ToggleSidebar);
    assert!(!app.workspace_ui.sidebar_open);
    assert!(!app.config.sidebar_open);

    let (tx2, _rx2) = mpsc::unbounded_channel();
    let mut reloaded_app = App::load_or_init(paths.clone(), tx2).unwrap();
    assert!(!reloaded_app.workspace_ui.sidebar_open);

    // Mouse click on top-bar [Sidebar] button toggles and persists back to true.
    reloaded_app.screen = AppScreen::Workspace;
    let mut tmp_term = Terminal::new(TestBackend::new(110, 34)).unwrap();
    tmp_term.draw(|f| reloaded_app.render(f)).unwrap();
    let sb_rect = reloaded_app.workspace_ui.sidebar_button_rect.unwrap();
    reloaded_app.handle_app_event(code_spog::tui::AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: sb_rect.x,
        row: sb_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(reloaded_app.workspace_ui.sidebar_open);
    let (tx3, _rx3) = mpsc::unbounded_channel();
    let reloaded_again = App::load_or_init(paths, tx3).unwrap();
    assert!(reloaded_again.workspace_ui.sidebar_open);

    let backend = TestBackend::new(110, 34);
    let mut terminal = Terminal::new(backend).unwrap();

    // Cockpit renders [MISSING] badge
    app.screen = AppScreen::Cockpit;
    terminal.draw(|f| app.render(f)).unwrap();
    let cockpit_buf = terminal.backend().buffer();
    let mut cockpit_text = String::new();
    for y in 0..34 {
        for x in 0..110 {
            cockpit_text.push_str(cockpit_buf.get(x, y).symbol());
        }
    }
    assert!(cockpit_text.contains("[MISSING]"));

    // DirectoryPicker modal renders cleanly
    app.modal = Some(ActiveModal::DirectoryPicker(Box::new(
        DirectoryPickerState::open(
            "Add Parent Folder",
            dir.path(),
            DirectoryPickerTarget::OnboardingParentFolder,
        ),
    )));
    terminal.draw(|f| app.render(f)).unwrap();

    // ManageFolders modal renders cleanly
    app.modal = Some(ActiveModal::ManageFolders {
        section: 0,
        selected_idx: 0,
        status_msg: None,
    });
    terminal.draw(|f| app.render(f)).unwrap();

    // Workspace tab close & clean vs non-zero exit handling
    app.modal = None;
    app.screen = AppScreen::Workspace;
    app.workspaces.tabs.push(Tab {
        id: "tab-1".to_string(),
        title: "one".to_string(),
        root: LayoutNode::Leaf {
            session_id: "s-1".to_string(),
        },
        focused_session_id: "s-1".to_string(),
    });
    app.workspaces.tabs.push(Tab {
        id: "tab-2".to_string(),
        title: "two".to_string(),
        root: LayoutNode::Leaf {
            session_id: "s-2".to_string(),
        },
        focused_session_id: "s-2".to_string(),
    });
    app.workspaces.tabs.push(Tab {
        id: "tab-3".to_string(),
        title: "three".to_string(),
        root: LayoutNode::Leaf {
            session_id: "s-3".to_string(),
        },
        focused_session_id: "s-3".to_string(),
    });
    app.workspaces.active_tab_idx = 1;

    terminal.draw(|f| app.render(f)).unwrap();
    assert_eq!(app.workspace_ui.tab_close_rects.len(), 3);
    assert!(app.workspace_ui.cockpit_button_rect.is_some());

    // Close middle tab explicitly
    app.close_tab_at(1);
    assert_eq!(app.workspaces.tabs.len(), 2);
    assert_eq!(app.workspaces.tabs[1].title, "three");

    // Non-zero exit keeps tab open
    app.handle_pty_event(PtyEvent::Exited("s-3".to_string(), Some(1)));
    assert_eq!(app.workspaces.tabs.len(), 2);

    // Clean exit (0) auto-closes tab
    app.handle_pty_event(PtyEvent::Exited("s-3".to_string(), Some(0)));
    assert_eq!(app.workspaces.tabs.len(), 1);
    assert_eq!(app.workspaces.tabs[0].title, "one");
}
