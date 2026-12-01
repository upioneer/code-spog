use code_spog::app::{App, AppScreen};
use code_spog::clipboard::{
    encode_rgba_to_png_file, ensure_git_info_exclude, run_clipboard_cleanup, CleanupTrigger,
};
use code_spog::config::{AppConfig, AppPaths, CleanupPolicy, KeymapPreset};
use code_spog::discovery::{
    discover_projects, filter_projects, missing_parent_folders, ProjectGroup,
};
use code_spog::harness::{
    resolve_default_harness_for_project, split_shell_args, ArgumentPreset, HarnessRegistry,
    InstalledHarness, ResolvedCommand,
};
use code_spog::keybind::{Action, KeyInputOutcome, KeybindEngine};
use code_spog::path_env::PathCheckStatus;
use code_spog::session::{PtyEvent, SessionPool, SessionSpawnSpec};
use code_spog::theme::{MuxTokenOverrides, Theme, ThemeEngine};
use code_spog::tui::AppEvent;
use code_spog::ui::arg_builder::ArgumentBuilderState;
use code_spog::ui::dir_picker::{DirectoryPickerState, DirectoryPickerTarget};
use code_spog::ui::modals::{filtered_palette, ActiveModal, UpdateModalPhase};
use code_spog::ui::onboarding::OnboardingStep;
use code_spog::ui::workspace_view::SidebarFocus;
use code_spog::ui::workspace_wizard::WorkspaceWizardStep;
use code_spog::updater::{UpdateEvent, UpdateReport};
use code_spog::workspace::{
    LayoutNode, LayoutRecipe, SnapshotNode, SplitDirection, Tab, TabSnapshot, WorkspaceManager,
    WorkspaceSnapshot,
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
        return_to_settings: false,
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

    // Argument Builder + harnesses.toml saved preset round-trip
    assert_eq!(
        split_shell_args("-c --dangerously-skip-permissions --model \"foo bar\""),
        vec!["-c", "--dangerously-skip-permissions", "--model", "foo bar"]
    );
    let mut reg = HarnessRegistry::default();
    assert!(reg.upsert_saved_preset(
        "agy",
        ArgumentPreset {
            name: "Continue Skip".to_string(),
            args: vec![
                "--continue".to_string(),
                "--dangerously-skip-permissions".to_string(),
            ],
            description: "Continue and skip permissions".to_string(),
        }
    ));
    reg.save(&app.paths).unwrap();
    let reloaded_reg = HarnessRegistry::load_or_create(&app.paths).unwrap();
    let agy_def = reloaded_reg.find("agy").unwrap();
    assert_eq!(
        agy_def.resolve_preset_args("Continue Skip"),
        vec![
            "--continue".to_string(),
            "--dangerously-skip-permissions".to_string()
        ]
    );

    let builder = ArgumentBuilderState::from_harness(
        agy_def,
        &agy_def.resolve_preset_args("Continue Skip"),
        None,
    );
    assert_eq!(
        builder.command_preview(),
        "agy --continue --dangerously-skip-permissions"
    );
    app.modal = Some(ActiveModal::ArgumentBuilder(Box::new(builder)));
    terminal.draw(|f| app.render(f)).unwrap();
}

fn buffer_text(terminal: &Terminal<TestBackend>, width: u16, height: u16) -> String {
    let buf = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..height {
        for x in 0..width {
            out.push_str(buf.get(x, y).symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn integration_ota_update_banner_modal_and_palette() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().join("spog_ota"));
    let cfg = AppConfig {
        onboarding_complete: true,
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    let update_tx = app.update_sender();

    // Command palette includes self_update command
    let palette_matches = filtered_palette("update");
    assert!(palette_matches.iter().any(|(id, _)| *id == "self_update"));

    // Receiving an UpdateEvent::Available populates banners in Cockpit & Workspace
    update_tx
        .send(UpdateEvent::Available("9.9.9".to_string()))
        .unwrap();
    app.handle_app_event(AppEvent::Tick);
    assert_eq!(app.update_available.as_deref(), Some("9.9.9"));

    let mut terminal = Terminal::new(TestBackend::new(120, 32)).unwrap();

    app.screen = AppScreen::Cockpit;
    terminal.draw(|f| app.render(f)).unwrap();
    let cockpit_text = buffer_text(&terminal, 120, 32);
    assert!(cockpit_text.contains("[Update v9.9.9 (U)]"));

    app.screen = AppScreen::Workspace;
    terminal.draw(|f| app.render(f)).unwrap();
    let ws_text = buffer_text(&terminal, 120, 32);
    assert!(ws_text.contains("[Update v9.9.9]"));

    // Pressing U in Cockpit kicks off the SelfUpdate Downloading modal
    app.screen = AppScreen::Cockpit;
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::SelfUpdate {
            phase: UpdateModalPhase::Downloading { .. }
        })
    ));
    terminal.draw(|f| app.render(f)).unwrap();
    let downloading_text = buffer_text(&terminal, 120, 32);
    assert!(downloading_text.contains("Downloading and installing in-place update payload"));

    // Receiving ApplyResult(Ok(updated)) clears update_available, moves to Complete, and Enter quits
    update_tx
        .send(UpdateEvent::ApplyResult(Ok(UpdateReport {
            updated: true,
            from_version: "0.1.0".to_string(),
            to_version: "9.9.9".to_string(),
            sibling_synced: Some(dir.path().join("spog.exe")),
            sibling_warning: None,
        })))
        .unwrap();
    app.handle_app_event(AppEvent::Tick);
    assert!(app.update_available.is_none());
    assert!(matches!(
        app.modal,
        Some(ActiveModal::SelfUpdate {
            phase: UpdateModalPhase::Complete { .. }
        })
    ));
    terminal.draw(|f| app.render(f)).unwrap();
    let complete_text = buffer_text(&terminal, 120, 32);
    assert!(complete_text.contains("v0.1.0 -> v9.9.9"));
    assert!(complete_text.contains("Synced sibling binary"));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert!(app.should_quit);
}

#[test]
fn integration_low_friction_wd_management() {
    let dir = tempdir().unwrap();
    let parent_dir = dir.path().join("workspace_root");
    let proj_one = parent_dir.join("proj-one");
    let extra_wd = dir.path().join("standalone-wd");
    let missing_wd = dir.path().join("ghost-wd");
    fs::create_dir_all(&proj_one).unwrap();
    fs::create_dir_all(&extra_wd).unwrap();

    let paths = AppPaths::from_root(dir.path().join("spog_wd"));
    let cfg = AppConfig {
        onboarding_complete: true,
        pinned_paths: vec![missing_wd.clone()],
        recent_projects: vec![extra_wd.clone()],
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();
    app.screen = AppScreen::Cockpit;

    // Palette search for "folder" exposes both new WD commands
    let matches = filtered_palette("folder");
    assert!(matches.iter().any(|(id, _)| *id == "manage_folders"));
    assert!(matches.iter().any(|(id, _)| *id == "open_folder"));

    // 1. Cockpit [F] opens ManageFolders directly without going through Settings; Esc closes back to Cockpit
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('f'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ManageFolders {
            section: 0,
            return_to_settings: false,
            ..
        })
    ));

    // Pasting a path inside ManageFolders (section 0) adds parent folder directly and persists
    app.handle_app_event(AppEvent::Paste(format!(
        "\"{}\"",
        parent_dir.to_string_lossy()
    )));
    assert_eq!(app.config.parent_folders.len(), 1);
    let mut terminal = Terminal::new(TestBackend::new(120, 32)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();

    // Tab switches to Pinned WDs (1), X prunes missing entries
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ManageFolders { section: 1, .. })
    ));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('x'),
        KeyModifiers::NONE,
    )));
    assert!(app.config.pinned_paths.is_empty());

    // Tab switches to Recent WDs (2), P promotes recent entry to Pinned
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ManageFolders { section: 2, .. })
    ));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('p'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.config.pinned_paths.len(), 1);

    // Esc returns directly to Cockpit (modal = None)
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());

    // Cockpit banner displays quick WD keys cleanly within 120 cols
    terminal.draw(|f| app.render(f)).unwrap();
    let cockpit_text = buffer_text(&terminal, 120, 32);
    assert!(cockpit_text.contains("[+ New Project]"));
    assert!(cockpit_text.contains("[Folders (F)]"));
    assert!(cockpit_text.contains("B: Browse"));

    // select_or_add_working_dir adds & focuses target directory in Cockpit; [S] toggles pin, [D] removes
    app.select_or_add_working_dir(proj_one.clone());
    assert_eq!(
        app.projects[app.cockpit.selected_project_idx].name,
        "proj-one"
    );
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('s'),
        KeyModifiers::NONE,
    )));
    assert!(app.config.pinned_paths.iter().any(|p| p == &proj_one));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('d'),
        KeyModifiers::NONE,
    )));
    assert!(!app.config.pinned_paths.iter().any(|p| p == &proj_one));

    // Cockpit [B] opens DirectoryPicker targeting CockpitOpenFolder
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('b'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(app.modal, Some(ActiveModal::DirectoryPicker(_))));
    if let Some(ActiveModal::DirectoryPicker(picker)) = &app.modal {
        assert_eq!(picker.target, DirectoryPickerTarget::CockpitOpenFolder);
    }

    // Config reloaded from disk preserves all mutations
    let reloaded = AppConfig::load(&paths).unwrap();
    assert_eq!(reloaded.parent_folders.len(), 1);
    assert_eq!(reloaded.pinned_paths.len(), 1);
}

#[test]
fn integration_onboarding_path_detection_step() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().join("spog_onboard"));
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();

    assert_eq!(app.screen, AppScreen::Onboarding);
    assert_eq!(app.onboarding.step, OnboardingStep::Folders);

    let mut terminal = Terminal::new(TestBackend::new(110, 32)).unwrap();

    // 1. Step 1 (Folders) shows padded logo + 3-stage breadcrumb + Folders instructions
    terminal.draw(|f| app.render(f)).unwrap();
    let step1_text = buffer_text(&terminal, 110, 32);
    let rows: Vec<&str> = step1_text.lines().collect();
    assert!(rows[0].trim().is_empty());
    assert!(rows[1].contains('█'));
    assert!(step1_text.contains("1. Setup"));
    assert!(step1_text.contains("2. Launcher"));
    assert!(step1_text.contains("3. Workspace"));
    assert!(step1_text.contains("Step 1 of 3: Project Folders"));

    // Advance Folders -> DefaultHarness -> Ready
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.onboarding.step, OnboardingStep::DefaultHarness);

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.onboarding.step, OnboardingStep::Ready);

    // 2. Step 3 (Ready): Not in PATH state
    app.onboarding.path_status = PathCheckStatus {
        exe_dir: Some(dir.path().to_path_buf()),
        in_path: false,
        added_in_session: false,
    };
    terminal.draw(|f| app.render(f)).unwrap();
    let missing_text = buffer_text(&terminal, 110, 32);
    assert!(missing_text.contains("Step 3 of 3: Ready to Launch"));
    assert!(missing_text.contains("not yet in your system PATH"));

    // 3. Step 3 (Ready): Detected in PATH state (including added_in_session feedback)
    app.onboarding.path_status = PathCheckStatus {
        exe_dir: Some(dir.path().to_path_buf()),
        in_path: true,
        added_in_session: true,
    };
    terminal.draw(|f| app.render(f)).unwrap();
    let ok_text = buffer_text(&terminal, 110, 32);
    assert!(ok_text.contains("[OK] System PATH detected"));

    // 4. Backspace navigates Ready -> DefaultHarness -> Folders
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Backspace,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.onboarding.step, OnboardingStep::DefaultHarness);

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Backspace,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.onboarding.step, OnboardingStep::Folders);
}

#[test]
fn integration_cockpit_full_path_subheaders_for_duplicate_wd_names() {
    let dir = tempdir().unwrap();
    let wd_a = dir.path().join("loc_a").join("Projects");
    let wd_b = dir.path().join("loc_b").join("Projects");
    fs::create_dir_all(wd_a.join("proj-alpha")).unwrap();
    fs::create_dir_all(wd_b.join("proj-beta")).unwrap();

    let paths = AppPaths::from_root(dir.path().join("spog_hdrs"));
    let cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![wd_b.clone(), wd_a.clone()],
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    assert_eq!(app.screen, AppScreen::Cockpit);
    assert_eq!(app.projects.len(), 2);

    let mut terminal = Terminal::new(TestBackend::new(160, 32)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let text = buffer_text(&terminal, 160, 32);

    let hdr_a = wd_a.to_string_lossy().replace("\\\\?\\", "");
    let hdr_b = wd_b.to_string_lossy().replace("\\\\?\\", "");
    assert!(text.contains(&hdr_a));
    assert!(text.contains(&hdr_b));
    assert!(text.contains("proj-alpha"));
    assert!(text.contains("proj-beta"));

    assert_eq!(app.cockpit.selected_project_idx, 0);
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_project_idx, 1);
    terminal.draw(|f| app.render(f)).unwrap();
}

#[test]
fn integration_multi_project_pair_workspaces_and_split() {
    let dir = tempdir().unwrap();
    let app_dir = dir.path().join("my-app");
    let web_dir = dir.path().join("my-app-web");
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&web_dir).unwrap();

    let paths = AppPaths::from_root(dir.path().join("spog_pair"));
    let cfg = AppConfig {
        onboarding_complete: true,
        pinned_paths: vec![app_dir.clone(), web_dir.clone()],
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();
    assert_eq!(app.screen, AppScreen::Cockpit);

    // 1. Switch recipe to Twin Agents [L], press [Tab] to enter Pane 2, and [Down] to pick my-app-web
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::TwinAgents);

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.editing_pane, 1);
    assert_eq!(app.cockpit.pane1_locked_dir, Some(app_dir.clone()));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.pane2.project_dir, Some(web_dir.clone()));

    let mut terminal = Terminal::new(TestBackend::new(140, 36)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let cockpit_text = buffer_text(&terminal, 140, 36);
    assert!(cockpit_text.contains("Split Layout (Global)"));
    assert!(cockpit_text.contains("Pane 1 - Left (50%)"));
    assert!(cockpit_text.contains("Pane 2 - Right (50%) [ACTIVE]"));
    assert!(cockpit_text.contains("Next Steps"));

    // Clicking Pane 1 and Pane 2 cards switches editing_pane before launch
    let p1_rect = app.cockpit.pane1_card_rect.unwrap();
    let p2_rect = app.cockpit.pane2_card_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: p1_rect.x + 2,
        row: p1_rect.y + 1,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.cockpit.editing_pane, 0);
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: p2_rect.x + 2,
        row: p2_rect.y + 1,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.cockpit.editing_pane, 1);

    // 2. [W] opens Workspaces Launcher; [N] -> "App + Web" -> [Enter] persists a 2-WD Split workspace
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('w'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspacesLauncher(_))
    ));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('n'),
        KeyModifiers::NONE,
    )));
    for ch in "App + Web".chars() {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char(ch),
            KeyModifiers::NONE,
        )));
    }
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));

    let saved = WorkspaceManager::list_named_workspaces(&paths);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].2.name, "App + Web");
    assert_eq!(saved[0].2.sessions.len(), 2);
    assert_eq!(saved[0].2.sessions[0].project_dir, app_dir);
    assert_eq!(saved[0].2.sessions[1].project_dir, web_dir);

    terminal.draw(|f| app.render(f)).unwrap();
    let ws_text = buffer_text(&terminal, 140, 36);
    assert!(ws_text.contains("App + Web"));
    assert!(ws_text.contains("my-app-web"));

    // 3. Command palette + SplitWithProject modal renders cleanly and flips direction on Tab
    let split_palette = filtered_palette("split");
    assert!(split_palette.iter().any(|(id, _)| *id == "split_v_project"));
    assert!(split_palette.iter().any(|(id, _)| *id == "split_h_project"));
    assert!(filtered_palette("workspace")
        .iter()
        .any(|(id, _)| *id == "workspaces"));

    app.modal = Some(ActiveModal::SplitWithProject(Box::default()));
    terminal.draw(|f| app.render(f)).unwrap();
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    if let Some(ActiveModal::SplitWithProject(s)) = &app.modal {
        assert_eq!(s.direction, SplitDirection::Horizontal);
    } else {
        panic!("expected SplitWithProject modal");
    }
    terminal.draw(|f| app.render(f)).unwrap();
}

#[test]
fn integration_split_ratio_orientation_and_live_workspace_resize() {
    let dir = tempdir().unwrap();
    let app_dir = dir.path().join("my-app");
    let web_dir = dir.path().join("my-app-web");
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&web_dir).unwrap();

    let paths = AppPaths::from_root(dir.path().join("spog_split_ratio"));
    let cfg = AppConfig {
        onboarding_complete: true,
        pinned_paths: vec![app_dir, web_dir],
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();
    assert_eq!(app.screen, AppScreen::Cockpit);
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);
    assert_eq!(app.cockpit.split_ratio, 50);
    assert_eq!(app.cockpit.split_direction, SplitDirection::Vertical);

    // Pressing '+' on Solo sets a helpful status hint without panicking.
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('+'),
        KeyModifiers::SHIFT,
    )));
    assert!(app.cockpit.status_msg.is_some());

    // [L] -> TwinAgents (50/50), '+' twice -> 60, '-' once -> 55
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::TwinAgents);
    assert_eq!(app.cockpit.split_ratio, 50);

    for _ in 0..2 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('+'),
            KeyModifiers::SHIFT,
        )));
    }
    assert_eq!(app.cockpit.split_ratio, 60);

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('-'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.split_ratio, 55);

    // Clamp at 80 and 20
    for _ in 0..10 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('='),
            KeyModifiers::NONE,
        )));
    }
    assert_eq!(app.cockpit.split_ratio, 80);

    for _ in 0..20 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('-'),
            KeyModifiers::NONE,
        )));
    }
    assert_eq!(app.cockpit.split_ratio, 20);

    // Four '+' steps from 20 -> 40
    for _ in 0..4 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('+'),
            KeyModifiers::SHIFT,
        )));
    }
    assert_eq!(app.cockpit.split_ratio, 40);

    // [V] toggles Vertical -> Horizontal -> Vertical -> Horizontal
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('v'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.split_direction, SplitDirection::Horizontal);
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('v'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.split_direction, SplitDirection::Vertical);
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('V'),
        KeyModifiers::SHIFT,
    )));
    assert_eq!(app.cockpit.split_direction, SplitDirection::Horizontal);

    // Inspector renders ratio bar and orientation cleanly
    let mut terminal = Terminal::new(TestBackend::new(140, 36)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let cockpit_text = buffer_text(&terminal, 140, 36);
    assert!(cockpit_text.contains("Split Ratio [-/+]: 40/60 [########------------]"));
    assert!(cockpit_text.contains("Orientation [V]: Horizontal (Top 40% / Bottom 60%)"));

    // Saving as Named Workspace preserves custom 40/60 ratio and Horizontal orientation
    app.save_cockpit_config_as_workspace("Custom Split")
        .unwrap();
    let saved = WorkspaceManager::list_named_workspaces(&paths);
    assert_eq!(saved.len(), 1);
    assert_eq!(
        saved[0].2.tabs[0].root,
        SnapshotNode::Split {
            direction: SplitDirection::Horizontal,
            ratio: 40,
            first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
            second: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
        }
    );

    // [L] to AgentPlusUtility resets ratio to 70
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    assert_eq!(
        app.cockpit.selected_recipe(),
        LayoutRecipe::AgentPlusUtility
    );
    assert_eq!(app.cockpit.split_ratio, 70);

    // Active Workspace live resize actions + command palette entries
    app.screen = AppScreen::Workspace;
    let mut root = LayoutNode::Leaf {
        session_id: "s-1".to_string(),
    };
    assert!(root.split_leaf("s-1", SplitDirection::Vertical, 50, "s-2".to_string()));
    app.workspaces.tabs.push(Tab {
        id: "tab-1".to_string(),
        title: "resize-test".to_string(),
        root,
        focused_session_id: "s-1".to_string(),
    });
    app.workspaces.active_tab_idx = 0;

    app.execute_action(Action::ResizePaneGrow);
    app.execute_action(Action::ResizePaneGrow);
    assert_eq!(
        app.workspaces.tabs[0].root,
        LayoutNode::Split {
            direction: SplitDirection::Vertical,
            ratio: 60,
            first: Box::new(LayoutNode::Leaf {
                session_id: "s-1".to_string(),
            }),
            second: Box::new(LayoutNode::Leaf {
                session_id: "s-2".to_string(),
            }),
        }
    );

    app.workspaces.tabs[0].focused_session_id = "s-2".to_string();
    app.execute_action(Action::ResizePaneGrow);
    assert_eq!(
        app.workspaces.tabs[0].root,
        LayoutNode::Split {
            direction: SplitDirection::Vertical,
            ratio: 55,
            first: Box::new(LayoutNode::Leaf {
                session_id: "s-1".to_string(),
            }),
            second: Box::new(LayoutNode::Leaf {
                session_id: "s-2".to_string(),
            }),
        }
    );

    let resize_cmds = filtered_palette("resize");
    assert!(resize_cmds.iter().any(|(id, _)| *id == "resize_grow"));
    assert!(resize_cmds.iter().any(|(id, _)| *id == "resize_shrink"));
}

#[test]
fn integration_create_workspace_wizard_direct_from_cockpit() {
    let dir = tempdir().unwrap();
    let app_dir = dir.path().join("my-app");
    let web_dir = dir.path().join("my-app-web");
    let api_dir = dir.path().join("my-app-api");
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&web_dir).unwrap();
    fs::create_dir_all(&api_dir).unwrap();

    let paths = AppPaths::from_root(dir.path().join("spog_wiz"));
    let cfg = AppConfig {
        onboarding_complete: true,
        pinned_paths: vec![api_dir.clone(), app_dir.clone(), web_dir.clone()],
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();
    assert_eq!(app.screen, AppScreen::Cockpit);

    // Command palette includes create_workspace
    assert!(filtered_palette("create")
        .iter()
        .any(|(id, _)| *id == "create_workspace"));

    // 1. Ctrl+W from Cockpit opens Create Workspace Wizard directly on Step 1 (Name)
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('w'),
        KeyModifiers::CONTROL,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w)) if w.step == WorkspaceWizardStep::Name && !w.return_to_launcher
    ));

    for ch in "App + Web + Server".chars() {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char(ch),
            KeyModifiers::NONE,
        )));
    }
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w)) if w.step == WorkspaceWizardStep::Layout
    ));

    // 2. Step 2 (Layout): select ThreePaneMainLeft (Down x2) and set ratio to 60/40 (+ x2)
    for _ in 0..2 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Down,
            KeyModifiers::NONE,
        )));
    }
    for _ in 0..2 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('+'),
            KeyModifiers::SHIFT,
        )));
    }
    let mut terminal = Terminal::new(TestBackend::new(140, 38)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let layout_text = buffer_text(&terminal, 140, 38);
    assert!(layout_text.contains("3 Panes (Main Left + 2 Stacked)"));
    assert!(layout_text.contains("Left 60% / Right 40%"));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w))
            if w.step == WorkspaceWizardStep::Panes && w.panes.len() == 3
    ));

    // Clicking Wizard Pane tab rects switches active_pane cleanly
    terminal.draw(|f| app.render(f)).unwrap();
    let tab_rects = if let Some(ActiveModal::WorkspaceWizard(ref w)) = app.modal {
        assert_eq!(w.pane_tab_rects.len(), 3);
        w.pane_tab_rects.clone()
    } else {
        panic!("expected WorkspaceWizard");
    };
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: tab_rects[2].1.x + 1,
        row: tab_rects[2].1.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w)) if w.active_pane == 2
    ));
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: tab_rects[0].1.x + 1,
        row: tab_rects[0].1.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w)) if w.active_pane == 0
    ));

    // 3. Step 3 (Panes): edit extra args on Pane 1 and verify [B] DirectoryPicker roundtrip Esc
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('a'),
        KeyModifiers::NONE,
    )));
    for ch in "--continue".chars() {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char(ch),
            KeyModifiers::NONE,
        )));
    }
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('b'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(app.modal, Some(ActiveModal::DirectoryPicker(_))));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w))
            if w.step == WorkspaceWizardStep::Panes && w.panes[0].extra_args_input == "--continue"
    ));

    // Step through to Review and render cleanly
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w)) if w.step == WorkspaceWizardStep::Review
    ));
    terminal.draw(|f| app.render(f)).unwrap();
    let review_text = buffer_text(&terminal, 140, 38);
    assert!(review_text.contains("App + Web + Server"));
    assert!(review_text.contains("[Enter] Save & Launch Workspace Now"));
    assert!(review_text.contains("[S] Save Only"));

    // 4. [S] Save Only persists workspace directly without launching any PTY sessions
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('s'),
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());
    assert!(app.workspaces.tabs.is_empty());

    let saved = WorkspaceManager::list_named_workspaces(&paths);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].2.name, "App + Web + Server");
    assert_eq!(saved[0].2.sessions.len(), 3);
    assert_eq!(
        saved[0].2.sessions[0].extra_args,
        vec!["--continue".to_string()]
    );
    assert_eq!(
        saved[0].2.tabs[0].root,
        SnapshotNode::Split {
            direction: SplitDirection::Vertical,
            ratio: 60,
            first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
            second: Box::new(SnapshotNode::Split {
                direction: SplitDirection::Horizontal,
                ratio: 50,
                first: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
                second: Box::new(SnapshotNode::Leaf { session_idx: 2 }),
            }),
        }
    );

    // 5. Workspaces Launcher [W] -> [C] opens Wizard with return_to_launcher = true
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('w'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspacesLauncher(_))
    ));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('c'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspaceWizard(ref w)) if w.return_to_launcher
    ));
}

#[test]
fn integration_horizontal_split_20_80_geometry_and_scrollback() {
    let dir = tempdir().unwrap();
    let app_dir = dir.path().join("top-app");
    fs::create_dir_all(&app_dir).unwrap();

    let paths = AppPaths::from_root(dir.path().join("spog_scroll"));
    let cfg = AppConfig {
        onboarding_complete: true,
        sidebar_open: false,
        show_bottom_bar: true,
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    let shell_cmd = SessionPool::default_shell_cmd();

    for id in ["s-top", "s-bot"] {
        app.pool
            .spawn_session(SessionSpawnSpec {
                id: id.to_string(),
                title: id.to_string(),
                project_dir: app_dir.clone(),
                harness_id: "shell".to_string(),
                preset_name: "Default".to_string(),
                resolved_cmd: shell_cmd.clone(),
                args: vec![],
                extra_args: vec![],
                rows: 6,
                cols: 118,
            })
            .unwrap();
    }

    let mut root = LayoutNode::Leaf {
        session_id: "s-top".to_string(),
    };
    assert!(root.split_leaf("s-top", SplitDirection::Horizontal, 20, "s-bot".to_string()));
    app.workspaces.tabs.push(Tab {
        id: "tab-1".to_string(),
        title: "hsplit".to_string(),
        root,
        focused_session_id: "s-top".to_string(),
    });
    app.workspaces.active_tab_idx = 0;
    app.screen = AppScreen::Workspace;

    let mut terminal = Terminal::new(TestBackend::new(120, 43)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();

    // Top pane gets ~20% height (8 rows outer -> 6 inner) and bottom gets ~80% (32 rows outer -> 30 inner).
    assert_eq!(app.workspace_ui.pane_rects.len(), 2);
    let top_rect = app.workspace_ui.pane_rects[0].1;
    let bot_rect = app.workspace_ui.pane_rects[1].1;
    assert_eq!(app.workspace_ui.pane_rects[0].0, "s-top");
    assert!(
        top_rect.height < bot_rect.height,
        "expected top pane shorter than bottom on 20/80 horizontal split ({} vs {})",
        top_rect.height,
        bot_rect.height
    );
    assert_eq!(top_rect.height, 6);
    assert_eq!(bot_rect.height, 30);

    // Feed 50 numbered lines into the short top pane's VT parser.
    {
        let sess = app.pool.get("s-top").unwrap();
        let mut p = sess.parser.lock().unwrap();
        p.screen_mut().set_size(top_rect.height, top_rect.width);
        for i in 1..=50 {
            p.process(format!("line-{:02}\r\n", i).as_bytes());
        }
    }

    // At live tail, earliest lines are outside the 6-row viewport.
    terminal.draw(|f| app.render(f)).unwrap();
    let live_text = buffer_text(&terminal, 120, 43);
    assert!(!live_text.contains("line-01"));

    // ScrollUp mouse wheel over top pane enters scrollback and updates pane title + visible lines.
    for _ in 0..10 {
        app.handle_app_event(AppEvent::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: top_rect.x + 2,
            row: top_rect.y + 1,
            modifiers: KeyModifiers::NONE,
        }));
    }
    let scrolled_offset = app.pool.get("s-top").unwrap().scrollback_offset();
    assert!(scrolled_offset > 0);

    terminal.draw(|f| app.render(f)).unwrap();
    let scrolled_text = buffer_text(&terminal, 120, 43);
    assert!(scrolled_text.contains(&format!("[SCROLL +{}]", scrolled_offset)));

    // ScrollDown reduces offset toward 0; Shift+End resets cleanly back to live output.
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: top_rect.x + 2,
        row: top_rect.y + 1,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(app.pool.get("s-top").unwrap().scrollback_offset() < scrolled_offset);

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::End,
        KeyModifiers::SHIFT,
    )));
    assert_eq!(app.pool.get("s-top").unwrap().scrollback_offset(), 0);

    // Shift+PageUp scrolls the focused pane up from live view as well.
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::PageUp,
        KeyModifiers::SHIFT,
    )));
    assert!(app.pool.get("s-top").unwrap().scrollback_offset() > 0);

    app.pool.kill_all();
}

#[test]
fn integration_onboarding_quick_guide_checklist_and_cockpit_reopen() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().join("spog_guide"));
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();

    assert_eq!(app.screen, AppScreen::Onboarding);
    assert_eq!(app.onboarding.step, OnboardingStep::Folders);

    // Express 3-step progression: Folders -> DefaultHarness -> Ready
    for expected in [OnboardingStep::DefaultHarness, OnboardingStep::Ready] {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        )));
        assert_eq!(app.onboarding.step, expected);
    }

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();

    // Clicking [Quick Guide (?)] on Ready step opens interactive QuickGuide modal
    let guide_rect = app.onboarding.guide_btn_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: guide_rect.x + 1,
        row: guide_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::QuickGuide { selected_idx: 0 })
    ));

    terminal.draw(|f| app.render(f)).unwrap();
    let initial_text = buffer_text(&terminal, 120, 36);
    assert!(initial_text.contains("Topics (0/7 Reviewed)"));
    assert!(initial_text.contains("[ ] 1. Working Directories (WDs)"));

    // Space toggles topic 1 ([x]) and persists to config.toml
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char(' '),
        KeyModifiers::NONE,
    )));
    assert!(app.config.is_guide_topic_reviewed("working_dirs"));

    // Jumping with '2' + Enter marks topic 2 reviewed
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('2'),
        KeyModifiers::NONE,
    )));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    )));
    assert!(app.config.is_guide_topic_reviewed("harnesses"));

    // Pressing 'a' marks all 7 topics reviewed
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('a'),
        KeyModifiers::NONE,
    )));
    terminal.draw(|f| app.render(f)).unwrap();
    let all_text = buffer_text(&terminal, 120, 36);
    assert!(all_text.contains("Topics (7/7 Reviewed)"));
    assert!(all_text.contains("[x] 7. Updates, Themes & Settings"));

    // Esc closes QuickGuide back to Onboarding Ready, then 'l' finishes into Launcher
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.screen, AppScreen::Cockpit);
    assert!(app.config.onboarding_complete);

    let reloaded = AppConfig::load(&paths).unwrap();
    assert_eq!(reloaded.reviewed_guide_topics.len(), 7);

    // In Launcher, '?' opens QuickGuide modal cleanly and Esc closes it
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('?'),
        KeyModifiers::SHIFT,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::QuickGuide { selected_idx: 0 })
    ));
    terminal.draw(|f| app.render(f)).unwrap();
    let modal_text = buffer_text(&terminal, 120, 36);
    assert!(modal_text.contains("Code SPOG Quick Guide & Field Reference"));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());

    // Command palette exposes guide
    assert!(filtered_palette("guide")
        .iter()
        .any(|(id, _)| *id == "guide"));
}

#[test]
fn integration_cockpit_recent_cap_and_delete_management() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().to_path_buf());
    paths.ensure_dirs().unwrap();

    let mut dirs = Vec::new();
    for idx in 0..8 {
        let d = dir.path().join(format!("recent-repo-{idx}"));
        std::fs::create_dir_all(&d).unwrap();
        dirs.push(d);
    }

    let mut cfg = AppConfig {
        onboarding_complete: true,
        ..Default::default()
    };
    for d in &dirs {
        cfg.record_recent_project(d);
    }
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    assert_eq!(app.screen, AppScreen::Cockpit);
    assert_eq!(app.config.max_cockpit_recents, 5);
    assert_eq!(app.config.recent_projects.len(), 8);

    // 1. Cockpit renders only top 5 recents out of 8 stored, with clear header count
    let recent_count = app
        .projects
        .iter()
        .filter(|p| p.group == ProjectGroup::Recent)
        .count();
    assert_eq!(recent_count, 5);

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let cockpit_text = buffer_text(&terminal, 120, 36);
    assert!(cockpit_text.contains("RECENT (5 of 8 | [F] all, [D/Del] remove)"));

    // 2. Pressing Delete on top Recent item in Cockpit removes it from history without deleting folder on disk
    let top_recent = dirs[7].clone();
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Delete,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.config.recent_projects.len(), 7);
    assert!(top_recent.is_dir());
    let cockpit_recents_after_del: Vec<&str> = app
        .projects
        .iter()
        .filter(|p| p.group == ProjectGroup::Recent)
        .map(|p| p.name.as_str())
        .collect();
    // Next recent (recent-repo-2) rotates into the 5-slot Cockpit view
    assert_eq!(
        cockpit_recents_after_del,
        vec![
            "recent-repo-6",
            "recent-repo-5",
            "recent-repo-4",
            "recent-repo-3",
            "recent-repo-2"
        ]
    );

    // 3. Settings row 5 controls max_cockpit_recents (including 0 to hide RECENT in Cockpit)
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('o'),
        KeyModifiers::NONE,
    )));
    for _ in 0..5 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Down,
            KeyModifiers::NONE,
        )));
    }
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Settings { selected_row: 5 })
    ));

    // Left lowers limit to 4
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Left,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.config.max_cockpit_recents, 4);
    assert_eq!(
        app.projects
            .iter()
            .filter(|p| p.group == ProjectGroup::Recent)
            .count(),
        4
    );

    // Left 4 more times lowers limit to 0 (hides RECENT in Cockpit while retaining all 7 in recent_projects)
    for _ in 0..4 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Left,
            KeyModifiers::NONE,
        )));
    }
    assert_eq!(app.config.max_cockpit_recents, 0);
    assert_eq!(
        app.projects
            .iter()
            .filter(|p| p.group == ProjectGroup::Recent)
            .count(),
        0
    );
    assert_eq!(app.config.recent_projects.len(), 7);

    // Right increments limit back to 1
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Right,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.config.max_cockpit_recents, 1);

    // Esc closes Settings
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());

    // 4. [F] -> Recent WDs tab (section 2): Delete removes single entry, Ctrl+X clears all remaining
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('f'),
        KeyModifiers::NONE,
    )));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ManageFolders { section: 2, .. })
    ));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Delete,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.config.recent_projects.len(), 6);
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ManageFolders { section: 2, .. })
    ));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('x'),
        KeyModifiers::CONTROL,
    )));
    assert!(app.config.recent_projects.is_empty());
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ManageFolders { section: 2, .. })
    ));
    terminal.draw(|f| app.render(f)).unwrap();
    let empty_recents_text = buffer_text(&terminal, 120, 36);
    assert!(empty_recents_text.contains("no recent working directories"));
}

#[test]
fn integration_cockpit_pane_highlight_alignment_and_workspace_save_ui() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().to_path_buf());
    paths.ensure_dirs().unwrap();
    let parent = dir.path().join("workspace_root");
    let proj_a = parent.join("alpha");
    let proj_b = parent.join("beta");
    fs::create_dir_all(&proj_a).unwrap();
    fs::create_dir_all(&proj_b).unwrap();

    let cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![parent],
        sidebar_open: true,
        show_bottom_bar: true,
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    assert_eq!(app.screen, AppScreen::Cockpit);

    // Switch Cockpit recipe from Solo to TwinAgents
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.editing_pane, 0);

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let p1_text = buffer_text(&terminal, 120, 36);
    assert!(p1_text.contains("Projects (2) -> Pane 1 WD"));

    let p1_rect = app.cockpit.pane1_card_rect.unwrap();
    let p2_rect = app.cockpit.pane2_card_rect.unwrap();
    {
        let buf = terminal.backend().buffer();
        assert_eq!(buf.get(0, 7).fg, app.theme.mux.pane_border_inactive);
        assert_eq!(
            buf.get(p1_rect.x, p1_rect.y).fg,
            app.theme.mux.pane_border_active
        );
        assert_eq!(
            buf.get(p2_rect.x, p2_rect.y).fg,
            app.theme.mux.pane_border_inactive
        );
    }

    // Select Pane 2 via Tab -> border color aligns with active color; Projects border stays inactive
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.editing_pane, 1);
    assert!(app.cockpit.status_msg.is_none());

    terminal.draw(|f| app.render(f)).unwrap();
    let p2_text = buffer_text(&terminal, 120, 36);
    assert!(p2_text.contains("Projects (2) -> Pane 2 WD"));
    {
        let buf = terminal.backend().buffer();
        assert_eq!(buf.get(0, 7).fg, app.theme.mux.pane_border_inactive);
        assert_eq!(
            buf.get(p1_rect.x, p1_rect.y).fg,
            app.theme.mux.pane_border_inactive
        );
        assert_eq!(
            buf.get(p2_rect.x, p2_rect.y).fg,
            app.theme.mux.pane_border_active
        );
    }

    // Workspace view exposes [Save WS] top bar button, bottom hint, and Workspaces S: Save
    app.modal = None;
    app.screen = AppScreen::Workspace;
    app.workspace_ui.sidebar_open = true;
    app.workspaces.active_workspace_name = Some("my-ws".to_string());
    app.workspaces.tabs.push(Tab {
        id: "tab-1".to_string(),
        title: "alpha".to_string(),
        root: LayoutNode::Leaf {
            session_id: "s-1".to_string(),
        },
        focused_session_id: "s-1".to_string(),
    });
    terminal.draw(|f| app.render(f)).unwrap();

    let ws_text = buffer_text(&terminal, 120, 36);
    assert!(ws_text.contains("[Save WS]"));
    assert!(ws_text.contains("w Save"));
    assert!(ws_text.contains("Workspaces (S:Save)"));
    assert!(!ws_text.contains("M:Merge"));
    let save_rect = app.workspace_ui.save_ws_button_rect.unwrap();

    // Clicking [Save WS] opens SaveWorkspace pre-filled with active_workspace_name
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: save_rect.x + 1,
        row: save_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(
        &app.modal,
        Some(ActiveModal::SaveWorkspace { name_input }) if name_input == "my-ws"
    ));

    // Close modal, focus sidebar Workspaces section, and press 's' to trigger SaveWorkspace
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());
    app.workspace_ui.sidebar_focused = true;
    app.workspace_ui.sidebar_section = SidebarFocus::Workspaces;
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('s'),
        KeyModifiers::NONE,
    )));
    assert!(matches!(app.modal, Some(ActiveModal::SaveWorkspace { .. })));
}

#[test]
fn integration_cockpit_tab_preserves_pane1_and_pane2_harnesses() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().to_path_buf());
    paths.ensure_dirs().unwrap();
    let parent = dir.path().join("workspace_root");
    let proj_a = parent.join("alpha");
    let proj_b = parent.join("beta");
    fs::create_dir_all(&proj_a).unwrap();
    fs::create_dir_all(&proj_b).unwrap();

    let mut cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![parent],
        default_harness: Some("pwsh".to_string()),
        ..Default::default()
    };
    cfg.remember_project_harness(&proj_a, "pwsh", "Default", vec![]);
    cfg.remember_project_harness(&proj_b, "pwsh", "Default", vec![]);
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    app.installed_harnesses = ["pwsh", "agy", "opencode"]
        .into_iter()
        .map(|id| InstalledHarness {
            def: app.registry.find(id).unwrap().clone(),
            resolved: ResolvedCommand {
                program: PathBuf::from(id),
                prefix_args: vec![],
                resolved_path: PathBuf::from(id),
            },
        })
        .collect();
    app.cockpit.selected_harness_idx = 0; // pwsh
    app.cockpit.pane2.project_dir = Some(proj_b.clone());

    // Switch Cockpit recipe from Solo to TwinAgents
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::TwinAgents);
    assert_eq!(app.cockpit.editing_pane, 0);

    // Select "agy" (idx 1) and custom preset on Pane 1
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('h'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_harness_idx, 1);

    // Tab to Pane 2 (which already has proj_b set): MUST NOT overwrite Pane 1's "agy" selection
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.editing_pane, 1);
    assert_eq!(app.cockpit.selected_harness_idx, 1);

    // Customize Pane 2 to "opencode" (idx 2 from base agy + 1), then Tab back to Pane 1
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('h'),
        KeyModifiers::NONE,
    )));
    let p2_harness = app.cockpit.pane2.harness_idx;
    assert_eq!(p2_harness, Some(2));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.editing_pane, 0);
    assert_eq!(app.cockpit.selected_harness_idx, 1);
    assert_eq!(app.cockpit.pane2.harness_idx, Some(2));

    // Pinning/unpinning Pane 1 project must also keep "agy" intact
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('s'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_harness_idx, 1);

    // Tab to Pane 2 and switch recipe [L] back to Solo -> Pane 1 stays "agy"
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.editing_pane, 1);
    while app.cockpit.selected_recipe() != LayoutRecipe::Solo {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('l'),
            KeyModifiers::NONE,
        )));
    }
    assert_eq!(app.cockpit.editing_pane, 0);
    assert_eq!(app.cockpit.selected_harness_idx, 1);
}

#[test]
fn integration_per_project_cockpit_config_isolation_and_fallback_waterfall() {
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().to_path_buf());
    paths.ensure_dirs().unwrap();
    let parent = dir.path().join("workspace_root");
    let proj_a = parent.join("alpha");
    let proj_b = parent.join("beta");
    fs::create_dir_all(&proj_a).unwrap();
    fs::create_dir_all(&proj_b).unwrap();

    let cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![parent],
        default_harness: Some("agy".to_string()),
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths.clone(), tx).unwrap();
    // Put opencode (0), claude (1), agy (2) in deliberately non-alphabetical order
    let make = |id: &str| InstalledHarness {
        def: app.registry.find(id).unwrap().clone(),
        resolved: ResolvedCommand {
            program: PathBuf::from(id),
            prefix_args: vec![],
            resolved_path: PathBuf::from(id),
        },
    };
    app.installed_harnesses = vec![make("opencode"), make("claude"), make("agy")];

    // Move to beta then back to alpha so initial Cockpit state uses the test harnesses cleanly
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);
    assert_eq!(app.cockpit.selected_harness_idx, 2); // agy (onboarding default)
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Up,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_harness_idx, 2);

    // 1. Configure alpha: TwinAgents (L), ratio 20/80 (- x 6), Horizontal (V), Pane 1 = opencode (H)
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('l'),
        KeyModifiers::NONE,
    )));
    for _ in 0..6 {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('-'),
            KeyModifiers::NONE,
        )));
    }
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('v'),
        KeyModifiers::NONE,
    )));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('h'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::TwinAgents);
    assert_eq!(app.cockpit.split_ratio, 20);
    assert_eq!(app.cockpit.split_direction, SplitDirection::Horizontal);
    assert_eq!(app.cockpit.selected_harness_idx, 0); // opencode

    // Tab to Pane 2 on alpha, pick beta as 2nd WD (Down), pick claude (idx 1) via 'h' if needed, Tab back
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    // Set Pane 2 harness explicitly to claude (idx 1)
    while app.cockpit.pane2.harness_idx != Some(1) {
        app.handle_app_event(AppEvent::Key(KeyEvent::new(
            KeyCode::Char('h'),
            KeyModifiers::NONE,
        )));
    }
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_project_idx, 0); // back on alpha
    assert_eq!(app.cockpit.selected_harness_idx, 0); // opencode

    // 2. Scroll Down to unconfigured beta -> MUST NOT carry alpha's split; defaults to Solo + onboarding default (agy)
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_project_idx, 1);
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);
    assert_eq!(app.cockpit.split_ratio, 50);
    assert_eq!(app.cockpit.split_direction, SplitDirection::Vertical);
    assert!(app.cockpit.pane2.project_dir.is_none());
    assert!(app.cockpit.pane2.harness_idx.is_none());
    assert_eq!(app.cockpit.selected_harness_idx, 2); // agy

    // 3. Scroll Up back to alpha -> MUST restore alpha's exact split configuration
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Up,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_project_idx, 0);
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::TwinAgents);
    assert_eq!(app.cockpit.split_ratio, 20);
    assert_eq!(app.cockpit.split_direction, SplitDirection::Horizontal);
    assert_eq!(app.cockpit.selected_harness_idx, 0); // opencode
    assert_eq!(app.cockpit.pane2.project_dir, Some(proj_b.clone()));
    assert_eq!(app.cockpit.pane2.harness_idx, Some(1)); // claude

    // Verify full persistence in config.toml
    let reloaded_cfg = AppConfig::load(&paths).unwrap();
    let alpha_mem = reloaded_cfg.get_project_harness(&proj_a).unwrap();
    assert_eq!(alpha_mem.harness_id, "opencode");
    assert_eq!(alpha_mem.recipe, LayoutRecipe::TwinAgents);
    assert_eq!(alpha_mem.split_ratio, Some(20));
    assert_eq!(alpha_mem.split_direction, SplitDirection::Horizontal);
    let p2_mem = alpha_mem.pane2.as_ref().unwrap();
    assert_eq!(p2_mem.project_dir, Some(proj_b.clone()));
    assert_eq!(p2_mem.harness_id.as_deref(), Some("claude"));
    assert!(reloaded_cfg.get_project_harness(&proj_b).is_none());

    // 4. Skipped-onboarding fallback on unconfigured beta:
    // Clear onboarding default -> detected MRU wins over alphabetical
    app.config.default_harness = None;
    app.config.last_used_harness = None;
    app.detected_mru_harness = Some("opencode".to_string());
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);
    assert_eq!(app.cockpit.selected_harness_idx, 0); // opencode via MRU

    // No MRU detected -> alphabetical over installed harnesses (Antigravity / agy < Claude Code < OpenCode)
    app.detected_mru_harness = None;
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Up,
        KeyModifiers::NONE,
    )));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Down,
        KeyModifiers::NONE,
    )));
    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);
    assert_eq!(app.cockpit.selected_harness_idx, 2); // agy alphabetically first despite idx 2
}

#[test]
fn integration_ux_stage_navigation_clickable_launcher_and_workspace_controls() {
    // 1. Zero-config discovery falls back to ProjectGroup::CurrentDir when no folders/recents exist
    let empty_cfg = AppConfig::default();
    let discovered = discover_projects(&empty_cfg);
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].group, ProjectGroup::CurrentDir);

    // 2. App initialized straight into Launcher renders 3-stage pill & local keybind bars
    let dir = tempdir().unwrap();
    let paths = AppPaths::from_root(dir.path().to_path_buf());
    paths.ensure_dirs().unwrap();
    let parent = dir.path().join("workspace_root");
    let proj_a = parent.join("alpha");
    fs::create_dir_all(&proj_a).unwrap();

    let cfg = AppConfig {
        onboarding_complete: true,
        parent_folders: vec![parent],
        ..Default::default()
    };
    cfg.save(&paths).unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, tx).unwrap();
    let shell_prog = if cfg!(windows) {
        PathBuf::from("cmd.exe")
    } else {
        PathBuf::from("sh")
    };
    app.installed_harnesses = vec![InstalledHarness {
        def: app.registry.harnesses[0].clone(),
        resolved: ResolvedCommand {
            program: shell_prog.clone(),
            prefix_args: vec![],
            resolved_path: shell_prog,
        },
    }];
    app.cockpit.selected_harness_idx = 0;

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let launcher_text = buffer_text(&terminal, 120, 36);
    assert!(launcher_text.contains("1. Setup"));
    assert!(launcher_text.contains("2. Launcher"));
    assert!(launcher_text.contains("3. Workspace"));
    assert!(launcher_text.contains("Projects: Up/Down Select"));
    assert!(launcher_text.contains("Config: H: Agent"));
    assert!(launcher_text.contains("[Folders (F)]"));
    assert!(launcher_text.contains("[Quit (Q)]"));

    // 3. Stage breadcrumb navigation: Launcher -> Setup -> Launcher
    let setup_rect = app.cockpit.setup_nav_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: setup_rect.x + 1,
        row: setup_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.screen, AppScreen::Onboarding);
    assert_eq!(app.onboarding.step, OnboardingStep::Folders);

    terminal.draw(|f| app.render(f)).unwrap();
    let back_to_launcher = app.onboarding.launcher_nav_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: back_to_launcher.x + 1,
        row: back_to_launcher.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.screen, AppScreen::Cockpit);

    // 4. Clickable [Folders (F)], [+ Split (L)], and [Launch (Enter)]
    terminal.draw(|f| app.render(f)).unwrap();
    let folders_rect = app.cockpit.folders_btn_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: folders_rect.x + 1,
        row: folders_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(app.modal, Some(ActiveModal::ManageFolders { .. })));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());

    assert_eq!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);
    let split_toggle_rect = app.cockpit.toggle_split_btn_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: split_toggle_rect.x + 1,
        row: split_toggle_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_ne!(app.cockpit.selected_recipe(), LayoutRecipe::Solo);

    // Reset back to Solo so launch spawns 1 clean shell pane
    app.cockpit.selected_recipe_idx = 0;
    terminal.draw(|f| app.render(f)).unwrap();
    let launch_rect = app.cockpit.launch_btn_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: launch_rect.x + 1,
        row: launch_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.screen, AppScreen::Workspace);
    assert!(app
        .workspace_ui
        .toast
        .as_deref()
        .is_some_and(|t| t.contains("Tip: Click top bar buttons")));

    // 5. Workspace renders Menu label + clickable controls on row 0 and tabs on row 1
    terminal.draw(|f| app.render(f)).unwrap();
    let ws_text = buffer_text(&terminal, 120, 36);
    assert!(ws_text.contains("Menu: Ctrl+Space"));
    assert!(ws_text.contains("[Split]"));
    assert!(ws_text.contains("[Launcher]"));
    assert!(ws_text.contains("[Workspace]"));
    assert!(ws_text.contains("[?]"));
    assert!(ws_text.contains("Tabs:"));
    assert_eq!(app.workspace_ui.sidebar_button_rect.unwrap().y, 0);
    assert_eq!(app.workspace_ui.cockpit_button_rect.unwrap().y, 0);
    assert_eq!(app.workspace_ui.tab_rects[0].1.y, 1);
    assert_eq!(app.workspace_ui.new_tab_button_rect.unwrap().y, 1);

    let help_rect = app.workspace_ui.help_button_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: help_rect.x + 1,
        row: help_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::QuickGuide { selected_idx: 0 })
    ));
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(app.modal.is_none());

    // 6. Click [Launcher] -> shows 3. Workspace (1 live) -> click back to Workspace
    let cockpit_rect = app.workspace_ui.cockpit_button_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: cockpit_rect.x + 1,
        row: cockpit_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.screen, AppScreen::Cockpit);

    terminal.draw(|f| app.render(f)).unwrap();
    let live_launcher_text = buffer_text(&terminal, 120, 36);
    assert!(live_launcher_text.contains("3. Workspace (1 live)"));

    let ws_nav_rect = app.cockpit.workspace_nav_rect.unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: ws_nav_rect.x + 1,
        row: ws_nav_rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.screen, AppScreen::Workspace);

    // 7. Workspaces sidebar shows A:Add only when a different saved workspace is highlighted
    app.workspaces
        .save_named_workspace(&app.paths, "ws-two", &app.pool)
        .unwrap();
    app.workspaces
        .save_named_workspace(&app.paths, "ws-one", &app.pool)
        .unwrap();
    app.workspaces.active_workspace_name = Some("ws-one".to_string());
    app.workspace_ui.sidebar_open = true;
    app.workspace_ui.sidebar_focused = true;
    app.workspace_ui.sidebar_section = SidebarFocus::Workspaces;

    let named = WorkspaceManager::list_named_workspaces(&app.paths);
    let ws1_idx = named
        .iter()
        .position(|(_, _, s)| s.name == "ws-one")
        .unwrap()
        + 1;
    let ws2_idx = named
        .iter()
        .position(|(_, _, s)| s.name == "ws-two")
        .unwrap()
        + 1;

    app.workspace_ui.selected_workspace_idx = ws1_idx;
    terminal.draw(|f| app.render(f)).unwrap();
    let self_selected_text = buffer_text(&terminal, 120, 36);
    assert!(self_selected_text.contains("[active]"));
    assert!(self_selected_text.contains("Workspaces (S:Save)"));
    assert!(!self_selected_text.contains("A:Add"));

    // Pressing 'a' on the currently active workspace is blocked
    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('a'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.workspaces.tabs.len(), 1);
    assert!(app
        .workspace_ui
        .toast
        .as_deref()
        .is_some_and(|t| t.contains("already active")));

    // Highlighting a different saved workspace reveals A:Add and appends its tabs
    app.workspace_ui.selected_workspace_idx = ws2_idx;
    terminal.draw(|f| app.render(f)).unwrap();
    let other_selected_text = buffer_text(&terminal, 120, 36);
    assert!(other_selected_text.contains("Workspaces (S:Save A:Add)"));

    app.handle_app_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('a'),
        KeyModifiers::NONE,
    )));
    assert_eq!(app.workspaces.tabs.len(), 2);
    assert_eq!(
        app.workspaces.active_workspace_name.as_deref(),
        Some("ws-one")
    );

    // 8. Sidebar rows & [Swap] button switch cleanly between saved workspaces by mouse
    app.workspace_ui.sidebar_open = true;
    app.workspace_ui.sidebar_focused = false;
    app.workspace_ui.selected_workspace_idx = 0;
    terminal.draw(|f| app.render(f)).unwrap();
    let ws2_row = app
        .workspace_ui
        .sidebar_workspace_row_rects
        .iter()
        .find(|(idx, _)| *idx == ws2_idx)
        .map(|(_, r)| *r)
        .unwrap();
    // Single click selects ws-two without replacing open tabs yet, and shows [Swap]/[Add]
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: ws2_row.x + 1,
        row: ws2_row.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(app.workspace_ui.sidebar_focused);
    assert_eq!(app.workspace_ui.sidebar_section, SidebarFocus::Workspaces);
    assert_eq!(app.workspace_ui.selected_workspace_idx, ws2_idx);
    assert_eq!(app.workspaces.tabs.len(), 2);

    terminal.draw(|f| app.render(f)).unwrap();
    let swap_btn = app.workspace_ui.sidebar_ws_swap_btn_rect.unwrap();
    assert!(app.workspace_ui.sidebar_ws_add_btn_rect.is_some());

    // Clicking [Swap] switches active workspace to ws-two
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: swap_btn.x + 1,
        row: swap_btn.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(
        app.workspaces.active_workspace_name.as_deref(),
        Some("ws-two")
    );
    assert_eq!(app.workspaces.tabs.len(), 1);
    assert!(app
        .workspace_ui
        .toast
        .as_deref()
        .is_some_and(|t| t.contains("Switched to workspace 'ws-two'")));

    // Clicking ws-one twice in sidebar swaps back to ws-one
    app.workspace_ui.sidebar_open = true;
    terminal.draw(|f| app.render(f)).unwrap();
    let ws1_row = app
        .workspace_ui
        .sidebar_workspace_row_rects
        .iter()
        .find(|(idx, _)| *idx == ws1_idx)
        .map(|(_, r)| *r)
        .unwrap();
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: ws1_row.x + 1,
        row: ws1_row.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(app.workspace_ui.selected_workspace_idx, ws1_idx);
    app.handle_app_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: ws1_row.x + 1,
        row: ws1_row.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(
        app.workspaces.active_workspace_name.as_deref(),
        Some("ws-one")
    );

    app.pool.kill_all();
}
