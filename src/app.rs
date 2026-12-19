use crate::clipboard::{
    extract_clipboard_for_harness, run_clipboard_cleanup, CleanupTrigger, SmartPasteResult,
};
use crate::config::{
    normalize_project_key, AppConfig, AppPaths, ClipboardStorageMode, KeymapPreset, LandingScreen,
    Pane2Memory, ProjectHarnessMemory, MAX_STORED_RECENTS,
};
use crate::discovery::{
    discover_projects, filter_projects, missing_parent_folders, ProjectEntry, ProjectGroup,
};
use crate::harness::{
    default_agy_brain_dir, detect_most_recently_used_harness, first_alphabetical_installed_harness,
    probe_installed_harnesses, resolve_default_harness_for_project_with_mru,
    resolve_wd_scoped_resume_args, ArgumentPreset, FlagKind, HarnessRegistry, InstalledHarness,
};
use crate::keybind::{Action, KeyInputOutcome, KeybindEngine};
use crate::path_env::{add_dir_to_user_path, detect_current_exe_path_status, unix_install_command};
use crate::scaffold::{
    detect_code_scaffold, download_latest_code_scaffold, HandoffTracker, PendingHandoff,
};
use crate::session::{PtyEvent, SessionPool, SessionSpawnSpec};
use crate::theme::{ResolvedTheme, Theme, ThemeEngine};
use crate::tui::AppEvent;
use crate::ui::arg_builder::{ArgBuilderSection, ArgumentBuilderState};
use crate::ui::cockpit::{render_cockpit, CockpitState, Pane2Config};
use crate::ui::dir_picker::{
    clean_display_path, sanitize_user_path, DirectoryPickerFocus, DirectoryPickerState,
    DirectoryPickerTarget,
};
use crate::ui::guide::GUIDE_TOPICS;
use crate::ui::modals::{
    filtered_palette, render_modal, ActiveModal, ModalRenderCtx, UpdateModalPhase,
};
use crate::ui::onboarding::{
    combined_onboarding_folders, render_onboarding, OnboardingState, OnboardingStep,
};
use crate::ui::workspace_modals::{
    build_launcher_entries, LauncherEntry, SplitWithProjectState, WorkspacesLauncherState,
};
use crate::ui::workspace_view::{
    render_workspace, SidebarFocus, WorkspaceRenderCtx, WorkspaceUiState,
    WORKSPACE_TOP_CHROME_HEIGHT,
};
use crate::ui::workspace_wizard::{
    WizardLayoutTemplate, WorkspaceWizardState, WorkspaceWizardStep,
};
use crate::updater::UpdateEvent;
use crate::widgets::pty_view::{
    key_event_to_pty_bytes, mouse_event_to_pty_bytes, scrollbar_offset_for_row, url_at_cell,
};
use crate::workspace::{
    hydrate_layout_node, LayoutNode, LayoutRecipe, SessionSpecSnapshot, SnapshotNode,
    SplitDirection, Tab, TabSnapshot, WorkspaceManager, WorkspaceSnapshot, LAST_SESSION_NAME,
};
use anyhow::Result;
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use ratatui::Frame;
use std::fs;
use std::path::PathBuf;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppScreen {
    Onboarding,
    Cockpit,
    Workspace,
}

type CockpitLaunchSpecs = (
    SessionSpecSnapshot,
    Option<(SplitDirection, u16, SessionSpecSnapshot)>,
);

pub struct App {
    pub paths: AppPaths,
    pub config: AppConfig,
    pub registry: HarnessRegistry,
    pub installed_harnesses: Vec<InstalledHarness>,
    pub detected_mru_harness: Option<String>,
    pub all_themes: Vec<Theme>,
    pub theme: ResolvedTheme,
    pub projects: Vec<ProjectEntry>,
    pub pool: SessionPool,
    pub workspaces: WorkspaceManager,
    pub keybinds: KeybindEngine,
    pub handoffs: HandoffTracker,
    pub screen: AppScreen,
    pub onboarding: OnboardingState,
    pub cockpit: CockpitState,
    pub workspace_ui: WorkspaceUiState,
    pub modal: Option<ActiveModal>,
    pub workspace_tip_shown: bool,
    pub should_quit: bool,
    pub url_opener: fn(&str) -> Result<()>,
    pub viewport_size: Rect,
    pub update_available: Option<String>,
    update_tx: mpsc::UnboundedSender<UpdateEvent>,
    update_rx: mpsc::UnboundedReceiver<UpdateEvent>,
    scaffold_download_rx: Option<mpsc::UnboundedReceiver<Result<PathBuf, String>>>,
}

impl App {
    pub fn load_or_init(paths: AppPaths, pty_tx: mpsc::UnboundedSender<PtyEvent>) -> Result<Self> {
        paths.ensure_dirs()?;
        let config = AppConfig::load(&paths)?;
        let registry = HarnessRegistry::load_or_create(&paths)?;
        let installed_harnesses = probe_installed_harnesses(&registry);
        let detected_mru_harness =
            detect_most_recently_used_harness(&installed_harnesses).map(|h| h.def.id.clone());

        let all_themes =
            ThemeEngine::all_themes(config.theme_sync_code_scaffold, &config.custom_themes, None);
        let theme = ThemeEngine::resolve(
            config.theme.as_deref(),
            config.theme_sync_code_scaffold,
            &config.custom_themes,
            &config.theme_mux,
            None,
        );

        let _ = run_clipboard_cleanup(
            &config.clipboard.cleanup_policy,
            &paths.clips_dir,
            CleanupTrigger::Startup,
        );

        let projects = discover_projects(&config);
        let has_last_session = WorkspaceManager::load_last_session(&paths)
            .map(|s| !s.tabs.is_empty())
            .unwrap_or(false);

        let screen = if config.onboarding_complete {
            AppScreen::Cockpit
        } else {
            AppScreen::Onboarding
        };

        let keybinds = KeybindEngine::new(config.keymap_preset, &config.keybind_overrides);
        let cockpit = CockpitState {
            has_last_session,
            ..Default::default()
        };
        let default_onboarding_harness_idx = config
            .default_harness
            .as_deref()
            .or(config.last_used_harness.as_deref())
            .or(detected_mru_harness.as_deref())
            .and_then(|id| {
                installed_harnesses
                    .iter()
                    .position(|h| h.def.id.eq_ignore_ascii_case(id))
            })
            .or_else(|| {
                first_alphabetical_installed_harness(&installed_harnesses).and_then(|best| {
                    installed_harnesses
                        .iter()
                        .position(|h| h.def.id.eq_ignore_ascii_case(&best.def.id))
                })
            })
            .unwrap_or(0);
        let onboarding = OnboardingState {
            theme_idx: all_themes
                .iter()
                .position(|t| t.name == theme.base.name)
                .unwrap_or(1),
            harness_idx: default_onboarding_harness_idx,
            path_status: detect_current_exe_path_status(),
            ..Default::default()
        };

        let workspace_ui = WorkspaceUiState {
            sidebar_open: config.sidebar_open,
            sidebar_focused: false,
            ..Default::default()
        };

        let (update_tx, update_rx) = mpsc::unbounded_channel();

        let mut app = Self {
            paths,
            config,
            registry,
            installed_harnesses,
            detected_mru_harness,
            all_themes,
            theme,
            projects,
            pool: SessionPool::new(pty_tx),
            workspaces: WorkspaceManager::default(),
            keybinds,
            handoffs: HandoffTracker::default(),
            screen,
            onboarding,
            cockpit,
            workspace_ui,
            modal: None,
            workspace_tip_shown: false,
            should_quit: false,
            url_opener: open_url_external,
            viewport_size: Rect::new(0, 0, 120, 40),
            update_available: None,
            update_tx,
            update_rx,
            scaffold_download_rx: None,
        };
        app.sync_cockpit_inspector_for_selection();
        app.apply_startup_landing();
        Ok(app)
    }

    fn apply_startup_landing(&mut self) {
        if !self.config.onboarding_complete && self.config.landing_screen == LandingScreen::Launcher
        {
            return;
        }
        match self.config.landing_screen {
            LandingScreen::Setup => {
                self.onboarding.step = OnboardingStep::Folders;
                self.onboarding.path_status = detect_current_exe_path_status();
                self.onboarding.status_msg = None;
                self.screen = AppScreen::Onboarding;
            }
            LandingScreen::Launcher => {
                self.screen = AppScreen::Cockpit;
            }
            LandingScreen::Settings => {
                self.screen = AppScreen::Cockpit;
                self.modal = Some(ActiveModal::Settings { selected_row: 0 });
            }
            LandingScreen::Workspaces => {
                self.screen = AppScreen::Cockpit;
                self.modal = Some(ActiveModal::WorkspacesLauncher(Box::default()));
            }
            LandingScreen::Workspace => {
                let res = if self.cockpit.has_last_session {
                    self.resume_last_session()
                } else {
                    self.launch_selected_cockpit_project()
                };
                if let Err(err) = res {
                    self.screen = AppScreen::Cockpit;
                    self.cockpit.status_msg = Some(format!(
                        "Could not auto-open Workspace ({}); landed in Launcher.",
                        err
                    ));
                }
            }
        }
    }

    pub fn update_sender(&self) -> mpsc::UnboundedSender<UpdateEvent> {
        self.update_tx.clone()
    }

    pub fn render(&mut self, frame: &mut Frame<'_>) {
        let area = frame.size();
        // Cold start syncs panes against the default viewport before the
        // real terminal size is known; heal that (and any missed resize)
        // the moment a render observes a new size.
        let size_changed = self.viewport_size != area;
        self.viewport_size = area;
        match self.screen {
            AppScreen::Onboarding => {
                self.onboarding.live_session_count = self.pool.ordered_sessions().len();
                self.onboarding.update_available = self.update_available.clone();
                render_onboarding(
                    frame,
                    area,
                    &mut self.onboarding,
                    &self.config,
                    &self.installed_harnesses,
                    &self.all_themes,
                    &self.theme,
                );
            }
            AppScreen::Cockpit => {
                let query = self.cockpit.search_query.clone();
                let filtered = filter_projects(&self.projects, &query);
                let missing_parents = missing_parent_folders(&self.config);
                self.cockpit.total_recents = self.config.recent_projects.len();
                self.cockpit.live_session_count = self.pool.ordered_sessions().len();
                self.cockpit.has_parent_folders = !self.config.parent_folders.is_empty();
                render_cockpit(
                    frame,
                    area,
                    &mut self.cockpit,
                    &filtered,
                    &missing_parents,
                    &self.installed_harnesses,
                    &self.theme,
                );
            }
            AppScreen::Workspace => {
                let ctx = WorkspaceRenderCtx {
                    workspaces: &self.workspaces,
                    pool: &self.pool,
                    keybinds: &self.keybinds,
                    paths: &self.paths,
                    show_bottom_bar: self.config.show_bottom_bar,
                    update_available: self.update_available.as_deref(),
                    theme: &self.theme,
                };
                render_workspace(frame, area, &ctx, &mut self.workspace_ui);
            }
        }

        if let Some(modal) = &mut self.modal {
            let mctx = ModalRenderCtx {
                config: &self.config,
                paths: &self.paths,
                registry: &self.registry,
                installed: &self.installed_harnesses,
                projects: &self.projects,
                workspaces: &self.workspaces,
                update_available: self.update_available.as_deref(),
                path_in_env: self.onboarding.path_status.in_path,
                theme: &self.theme,
            };
            render_modal(frame, area, modal, &mctx);
        }

        if size_changed {
            self.sync_pane_sizes();
        }
    }

    pub fn handle_app_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Tick => self.handle_tick(),
            AppEvent::Key(key) => self.handle_key(key),
            AppEvent::Mouse(mouse) => self.handle_mouse(mouse),
            AppEvent::Paste(text) => self.handle_paste(text),
            AppEvent::Resize(w, h) => {
                self.viewport_size = Rect::new(0, 0, w, h);
                self.sync_pane_sizes();
            }
        }
    }

    pub fn handle_pty_event(&mut self, evt: PtyEvent) {
        if let PtyEvent::Exited(session_id, code) = evt {
            self.pool.mark_exited(&session_id, code);
            if let Some(handoff) = self.handoffs.take(&session_id) {
                if code == Some(0) {
                    self.projects = discover_projects(&self.config);
                    if let Err(err) = self.complete_greenfield_handoff(&session_id, handoff) {
                        self.workspace_ui.toast = Some(format!("Handoff error: {}", err));
                    }
                } else {
                    self.workspace_ui.toast = Some(format!(
                        "code-scaffold exited with code {:?}; keeping pane open",
                        code
                    ));
                }
            } else if code == Some(0) {
                self.workspaces.remove_session_references(&session_id);
                self.pool.kill_session(&session_id);
                self.sync_pane_sizes();
                self.persist_last_session();
                self.workspace_ui.toast = Some("Session exited cleanly; closed pane".to_string());
            } else {
                self.workspace_ui.toast = Some(format!(
                    "Session exited with code {:?}; press Ctrl+Space x to close",
                    code
                ));
            }
        }
    }

    fn complete_greenfield_handoff(
        &mut self,
        old_session_id: &str,
        handoff: PendingHandoff,
    ) -> Result<()> {
        let new_id = self.spawn_project_session(
            &handoff.project_dir,
            &handoff.target_harness_id,
            &handoff.target_preset,
            handoff.extra_args,
        )?;
        for tab in &mut self.workspaces.tabs {
            if tab.root.replace_session(old_session_id, &new_id)
                && tab.focused_session_id == old_session_id
            {
                tab.focused_session_id = new_id.clone();
            }
        }
        self.pool.kill_session(old_session_id);
        self.sync_pane_sizes();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!(
            "Scaffold complete! Launched {} in {}",
            handoff.target_harness_id,
            SessionPool::project_label(&handoff.project_dir)
        ));
        Ok(())
    }

    fn handle_tick(&mut self) {
        self.workspace_ui.spinner_tick = self.workspace_ui.spinner_tick.wrapping_add(1);
        self.pool.refresh_statuses();

        while let Ok(evt) = self.update_rx.try_recv() {
            match evt {
                UpdateEvent::Available(ver) => {
                    self.update_available = Some(ver.clone());
                    self.cockpit.update_available = Some(ver);
                }
                UpdateEvent::CheckResult(res) => match res {
                    Ok(Some(ver)) => {
                        self.update_available = Some(ver.clone());
                        self.cockpit.update_available = Some(ver.clone());
                        if matches!(
                            self.modal,
                            Some(ActiveModal::SelfUpdate {
                                phase: UpdateModalPhase::Checking
                            })
                        ) {
                            self.modal = Some(ActiveModal::SelfUpdate {
                                phase: UpdateModalPhase::Available { latest: ver },
                            });
                        }
                    }
                    Ok(None) => {
                        if matches!(
                            self.modal,
                            Some(ActiveModal::SelfUpdate {
                                phase: UpdateModalPhase::Checking
                            })
                        ) {
                            self.modal = Some(ActiveModal::SelfUpdate {
                                phase: UpdateModalPhase::UpToDate,
                            });
                        }
                    }
                    Err(err) => {
                        if matches!(
                            self.modal,
                            Some(ActiveModal::SelfUpdate {
                                phase: UpdateModalPhase::Checking
                            })
                        ) {
                            self.modal = Some(ActiveModal::SelfUpdate {
                                phase: UpdateModalPhase::Failed { error: err },
                            });
                        }
                    }
                },
                UpdateEvent::ApplyResult(res) => match res {
                    Ok(report) if report.updated => {
                        self.update_available = None;
                        self.cockpit.update_available = None;
                        let sibling_note = if let Some(warn) = report.sibling_warning {
                            Some(format!("Warning: {}", warn))
                        } else {
                            report
                                .sibling_synced
                                .map(|p| format!("Synced sibling binary: {}", p.display()))
                        };
                        self.modal = Some(ActiveModal::SelfUpdate {
                            phase: UpdateModalPhase::Complete {
                                from_version: report.from_version,
                                to_version: report.to_version,
                                sibling_note,
                            },
                        });
                    }
                    Ok(_) => {
                        self.update_available = None;
                        self.cockpit.update_available = None;
                        self.modal = Some(ActiveModal::SelfUpdate {
                            phase: UpdateModalPhase::UpToDate,
                        });
                    }
                    Err(err) => {
                        self.modal = Some(ActiveModal::SelfUpdate {
                            phase: UpdateModalPhase::Failed { error: err },
                        });
                    }
                },
            }
        }

        let mut download_result = None;
        if let Some(rx) = &mut self.scaffold_download_rx {
            if let Ok(res) = rx.try_recv() {
                download_result = Some(res);
            }
        }
        if let Some(res) = download_result {
            self.scaffold_download_rx = None;
            if let Some(ActiveModal::NewProject {
                scaffold_detected,
                launch_scaffold,
                downloading,
                status_msg,
                ..
            }) = &mut self.modal
            {
                *downloading = false;
                match res {
                    Ok(path) => {
                        *scaffold_detected = true;
                        *launch_scaffold = true;
                        *status_msg = Some(format!("Downloaded {}", path.display()));
                    }
                    Err(err) => {
                        *status_msg = Some(format!("Download failed: {}", err));
                    }
                }
            }
        }
    }

    fn handle_paste(&mut self, text: String) {
        let single_line = text.lines().next().unwrap_or("").trim().to_string();
        if let Some(ActiveModal::ManageFolders { section, .. }) = &self.modal {
            let sec = *section;
            let res = self.quick_add_wd_path(sec, &text);
            if let Some(ActiveModal::ManageFolders {
                selected_idx,
                status_msg,
                ..
            }) = &mut self.modal
            {
                match res {
                    Ok((new_idx, msg)) => {
                        *selected_idx = new_idx;
                        *status_msg = Some(msg);
                    }
                    Err(err) => {
                        *status_msg = Some(err);
                    }
                }
            }
            return;
        }
        if let Some(modal) = &mut self.modal {
            match modal {
                ActiveModal::DirectoryPicker(picker) => {
                    if picker.creating_folder {
                        picker.new_folder_name.push_str(&single_line);
                    } else {
                        picker.apply_path_text(&text);
                        picker.focus = DirectoryPickerFocus::PathBar;
                    }
                }
                ActiveModal::NewProject { name_input, .. } => {
                    name_input.push_str(&single_line);
                }
                ActiveModal::SaveWorkspace { name_input } => {
                    name_input.push_str(&single_line);
                }
                ActiveModal::WorkspacesLauncher(ws) => {
                    if ws.saving_cockpit {
                        ws.save_name_input.push_str(&single_line);
                    }
                }
                ActiveModal::WorkspaceWizard(wiz) => {
                    if wiz.step == WorkspaceWizardStep::Name {
                        wiz.name_input.push_str(&single_line);
                    } else if wiz.step == WorkspaceWizardStep::Panes && wiz.editing_extra_args {
                        let idx = wiz.active_pane.min(wiz.panes.len().saturating_sub(1));
                        if let Some(pane) = wiz.panes.get_mut(idx) {
                            if !pane.extra_args_input.is_empty() {
                                pane.extra_args_input.push(' ');
                            }
                            pane.extra_args_input.push_str(&single_line);
                        }
                    }
                }
                ActiveModal::CommandPalette {
                    query,
                    selected_idx,
                } => {
                    query.push_str(&single_line);
                    *selected_idx = 0;
                }
                ActiveModal::ArgumentBuilder(builder) => {
                    if builder.saving_preset {
                        builder.save_preset_name.push_str(&single_line);
                    } else if builder.editing_value {
                        if builder.is_extra_row_selected() {
                            if !builder.extra_args_input.is_empty() {
                                builder.extra_args_input.push(' ');
                            }
                            builder.extra_args_input.push_str(&single_line);
                        } else if let Some(row) = builder.flags.get_mut(builder.flag_idx) {
                            if row.option.kind == FlagKind::Value {
                                row.enabled = true;
                                row.value.push_str(&single_line);
                            }
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        if self.screen == AppScreen::Cockpit && self.cockpit.search_active {
            self.cockpit.search_query.push_str(&single_line);
            self.cockpit.selected_project_idx = 0;
            self.sync_active_cockpit_pane_for_selection();
            return;
        }

        if self.screen == AppScreen::Workspace {
            if let Some(session_id) = self.workspaces.focused_session_id().map(str::to_string) {
                let _ = self.pool.write_paste(&session_id, &text);
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if self.modal.is_some() {
            if key.kind == KeyEventKind::Press
                || matches!(key.code, KeyCode::Backspace | KeyCode::Char(_))
            {
                self.handle_modal_key(key);
            }
            return;
        }

        match self.screen {
            AppScreen::Onboarding => self.handle_onboarding_key(key),
            AppScreen::Cockpit => self.handle_cockpit_key(key),
            AppScreen::Workspace => self.handle_workspace_key(key),
        }
    }

    fn toggle_onboarding_folder_at(&mut self, idx: usize) {
        let rows = combined_onboarding_folders(&self.config, &self.onboarding.suggested_folders);
        let Some((path, checked)) = rows.get(idx).cloned() else {
            return;
        };
        let key = normalize_project_key(&path);
        if checked {
            self.config
                .parent_folders
                .retain(|p| !normalize_project_key(p).eq_ignore_ascii_case(&key));
            self.onboarding.status_msg = Some(format!("Unchecked {}", path.display()));
        } else {
            if !self
                .config
                .parent_folders
                .iter()
                .any(|p| normalize_project_key(p).eq_ignore_ascii_case(&key))
            {
                self.config.parent_folders.push(path.clone());
            }
            self.onboarding.status_msg = Some(format!("Selected {}", path.display()));
        }
    }

    fn advance_onboarding_step(&mut self) {
        if self.onboarding.step == OnboardingStep::DefaultHarness {
            if let Some(h) = self.installed_harnesses.get(self.onboarding.harness_idx) {
                self.config.default_harness = Some(h.def.id.clone());
            }
        }
        if let Some(next) = self.onboarding.step.next() {
            self.onboarding.step = next;
            self.onboarding.selected_idx = 0;
            self.onboarding.status_msg = None;
        } else {
            self.finish_onboarding();
        }
    }

    fn handle_onboarding_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return;
        }

        match key.code {
            KeyCode::Esc => {
                self.finish_onboarding();
            }
            KeyCode::Backspace => {
                if let Some(prev) = self.onboarding.step.prev() {
                    self.onboarding.step = prev;
                    self.onboarding.selected_idx = 0;
                    self.onboarding.status_msg = None;
                }
            }
            KeyCode::Char(' ') if self.onboarding.step == OnboardingStep::Folders => {
                self.toggle_onboarding_folder_at(self.onboarding.selected_idx);
            }
            KeyCode::Char('a') | KeyCode::Char('A')
                if self.onboarding.step == OnboardingStep::Folders =>
            {
                let seed = self
                    .config
                    .parent_folders
                    .last()
                    .or_else(|| self.onboarding.suggested_folders.first())
                    .cloned()
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                self.onboarding.status_msg = None;
                self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                    DirectoryPickerState::open(
                        "Add Parent Folder",
                        &seed,
                        DirectoryPickerTarget::OnboardingParentFolder,
                    ),
                )));
            }
            KeyCode::Char('d') | KeyCode::Char('D') | KeyCode::Delete
                if self.onboarding.step == OnboardingStep::Folders =>
            {
                let rows =
                    combined_onboarding_folders(&self.config, &self.onboarding.suggested_folders);
                if let Some((path, checked)) = rows.get(self.onboarding.selected_idx) {
                    if *checked {
                        let key = normalize_project_key(path);
                        self.config
                            .parent_folders
                            .retain(|p| !normalize_project_key(p).eq_ignore_ascii_case(&key));
                        self.onboarding.selected_idx =
                            self.onboarding.selected_idx.saturating_sub(1);
                        self.onboarding.status_msg = Some(format!("Removed {}", path.display()));
                    }
                }
            }
            KeyCode::Up => match self.onboarding.step {
                OnboardingStep::DefaultHarness => {
                    self.onboarding.harness_idx = self.onboarding.harness_idx.saturating_sub(1);
                }
                OnboardingStep::Folders => {
                    self.onboarding.selected_idx = self.onboarding.selected_idx.saturating_sub(1);
                }
                OnboardingStep::Ready => {}
            },
            KeyCode::Down => match self.onboarding.step {
                OnboardingStep::Folders => {
                    let count = combined_onboarding_folders(
                        &self.config,
                        &self.onboarding.suggested_folders,
                    )
                    .len();
                    if self.onboarding.selected_idx + 1 < count {
                        self.onboarding.selected_idx += 1;
                    }
                }
                OnboardingStep::DefaultHarness => {
                    if self.onboarding.harness_idx + 1 < self.installed_harnesses.len() {
                        self.onboarding.harness_idx += 1;
                    }
                }
                OnboardingStep::Ready => {}
            },
            KeyCode::Char('?') => {
                self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
            }
            KeyCode::Char('q') | KeyCode::Char('Q') => {
                self.should_quit = true;
            }
            KeyCode::Char('u') | KeyCode::Char('U') if self.update_available.is_some() => {
                self.start_in_place_update();
            }
            KeyCode::Char('p') | KeyCode::Char('P')
                if self.onboarding.step == OnboardingStep::Ready =>
            {
                let msg = self.handle_add_to_path_action();
                self.onboarding.status_msg = Some(msg);
            }
            KeyCode::Char('k') | KeyCode::Char('K')
                if self.onboarding.step == OnboardingStep::Ready =>
            {
                self.config.keymap_preset = match self.config.keymap_preset {
                    KeymapPreset::Prefix => KeymapPreset::DirectChords,
                    KeymapPreset::DirectChords => KeymapPreset::Prefix,
                };
                self.keybinds =
                    KeybindEngine::new(self.config.keymap_preset, &self.config.keybind_overrides);
            }
            KeyCode::Char('s') | KeyCode::Char('S')
                if self.onboarding.step == OnboardingStep::Ready =>
            {
                self.config.theme_sync_code_scaffold = !self.config.theme_sync_code_scaffold;
                self.refresh_theme();
            }
            KeyCode::Char('t') | KeyCode::Char('T') | KeyCode::Right
                if self.onboarding.step == OnboardingStep::Ready =>
            {
                self.cycle_theme(1);
            }
            KeyCode::Left if self.onboarding.step == OnboardingStep::Ready => {
                self.cycle_theme(-1);
            }
            KeyCode::Char('l') | KeyCode::Char('L')
                if self.onboarding.step == OnboardingStep::Ready =>
            {
                self.finish_onboarding();
            }
            KeyCode::Enter | KeyCode::Char('n') | KeyCode::Char('N') => {
                self.advance_onboarding_step();
            }
            _ => {}
        }
    }

    fn handle_guide_key(
        &mut self,
        selected_idx: &mut usize,
        key: KeyEvent,
        is_onboarding: bool,
    ) -> bool {
        let len = GUIDE_TOPICS.len();
        if len == 0 {
            return false;
        }
        *selected_idx = (*selected_idx).min(len - 1);

        match key.code {
            KeyCode::Up => {
                *selected_idx = selected_idx.saturating_sub(1);
                self.onboarding.status_msg = None;
            }
            KeyCode::Down => {
                if *selected_idx + 1 < len {
                    *selected_idx += 1;
                }
                self.onboarding.status_msg = None;
            }
            KeyCode::Char(c @ '1'..='7') => {
                let target = (c as usize) - ('1' as usize);
                if target < len {
                    *selected_idx = target;
                    self.onboarding.status_msg = None;
                }
            }
            KeyCode::Char(' ') => {
                let id = GUIDE_TOPICS[*selected_idx].id;
                let reviewed = self.config.toggle_guide_topic_reviewed(id);
                let _ = self.config.save(&self.paths);
                if is_onboarding {
                    self.onboarding.status_msg = Some(if reviewed {
                        format!(
                            "Marked '{}' as [x] reviewed.",
                            GUIDE_TOPICS[*selected_idx].title
                        )
                    } else {
                        format!("Unchecked '{}'.", GUIDE_TOPICS[*selected_idx].title)
                    });
                }
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                let all_done = GUIDE_TOPICS
                    .iter()
                    .all(|t| self.config.is_guide_topic_reviewed(t.id));
                if all_done {
                    self.config.reviewed_guide_topics.clear();
                } else {
                    for t in GUIDE_TOPICS {
                        self.config.mark_guide_topic_reviewed(t.id);
                    }
                }
                let _ = self.config.save(&self.paths);
                if is_onboarding {
                    self.onboarding.status_msg = Some(if all_done {
                        "Cleared all topic checkmarks.".to_string()
                    } else {
                        "All 7 Quick Guide topics marked [x]! Press [L] or [Enter] to Launch Cockpit."
                            .to_string()
                    });
                }
            }
            KeyCode::Enter => {
                let cur_id = GUIDE_TOPICS[*selected_idx].id;
                let was_reviewed = self.config.is_guide_topic_reviewed(cur_id);
                self.config.mark_guide_topic_reviewed(cur_id);
                let _ = self.config.save(&self.paths);
                if *selected_idx + 1 < len {
                    *selected_idx += 1;
                    if is_onboarding {
                        self.onboarding.status_msg = None;
                    }
                } else if is_onboarding {
                    if was_reviewed {
                        return true;
                    }
                    self.onboarding.status_msg = Some(
                        "End of guide! Press [Enter] again or [L] to enter Launch Cockpit."
                            .to_string(),
                    );
                }
            }
            _ => {}
        }
        false
    }

    fn handle_add_to_path_action(&mut self) -> String {
        if self.onboarding.path_status.in_path {
            return "Code SPOG is already detected in your PATH.".to_string();
        }
        let Some(dir) = self.onboarding.path_status.exe_dir.clone() else {
            return "Unable to determine executable directory.".to_string();
        };

        if cfg!(windows) {
            match add_dir_to_user_path(&dir) {
                Ok(added) => {
                    self.onboarding.path_status.in_path = true;
                    self.onboarding.path_status.added_in_session = added;
                    if added {
                        "Added to Windows User PATH! Open a new terminal to launch globally."
                            .to_string()
                    } else {
                        "Already present in Windows User PATH.".to_string()
                    }
                }
                Err(err) => format!("Failed to update User PATH: {}", err),
            }
        } else {
            let cmd = unix_install_command(&dir);
            match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(cmd)) {
                Ok(()) => "Copied install command to clipboard.".to_string(),
                Err(err) => format!("Clipboard unavailable: {}", err),
            }
        }
    }

    fn finish_onboarding(&mut self) {
        self.config.onboarding_complete = true;
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);
        self.cockpit.selected_project_idx = 0;
        self.sync_cockpit_inspector_for_selection();
        self.screen = AppScreen::Cockpit;
    }

    fn handle_cockpit_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N'))
        {
            self.open_new_project_modal();
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('w') | KeyCode::Char('W'))
        {
            self.open_workspace_wizard(false);
            return;
        }

        if self.cockpit.search_active {
            match key.code {
                KeyCode::Esc => {
                    self.cockpit.search_active = false;
                    self.cockpit.search_query.clear();
                    self.cockpit.selected_project_idx = 0;
                    self.sync_active_cockpit_pane_for_selection();
                }
                KeyCode::Enter => {
                    self.cockpit.search_active = false;
                }
                KeyCode::Backspace => {
                    self.cockpit.search_query.pop();
                    self.cockpit.selected_project_idx = 0;
                    self.sync_active_cockpit_pane_for_selection();
                }
                KeyCode::Char(c) => {
                    self.cockpit.search_query.push(c);
                    self.cockpit.selected_project_idx = 0;
                    self.sync_active_cockpit_pane_for_selection();
                }
                _ => {}
            }
            return;
        }

        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return;
        }

        let filtered_len = filter_projects(&self.projects, &self.cockpit.search_query).len();

        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => {
                self.should_quit = true;
            }
            KeyCode::Char('/') => {
                self.cockpit.search_active = true;
            }
            KeyCode::Up => {
                self.cockpit.selected_project_idx =
                    self.cockpit.selected_project_idx.saturating_sub(1);
                self.sync_active_cockpit_pane_for_selection();
            }
            KeyCode::Down => {
                if self.cockpit.selected_project_idx + 1 < filtered_len {
                    self.cockpit.selected_project_idx += 1;
                    self.sync_active_cockpit_pane_for_selection();
                }
            }
            KeyCode::Tab => {
                if self.cockpit.selected_recipe() == LayoutRecipe::Solo {
                    self.cockpit.status_msg =
                        Some("Switch Layout Recipe [L] from Solo to configure Pane 2.".to_string());
                } else {
                    let target = if self.cockpit.editing_pane == 0 { 1 } else { 0 };
                    self.set_cockpit_editing_pane(target);
                }
            }
            KeyCode::Char('l') | KeyCode::Char('L') => {
                self.cycle_cockpit_layout_recipe();
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                if self.cockpit.selected_recipe() == LayoutRecipe::Solo {
                    self.cockpit.status_msg = Some(
                        "Switch Layout Recipe [L] from Solo to adjust split ratio.".to_string(),
                    );
                } else {
                    self.cockpit.split_ratio = (self.cockpit.split_ratio + 5).min(80);
                    self.cockpit.status_msg = None;
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Char('-') | KeyCode::Char('_') => {
                if self.cockpit.selected_recipe() == LayoutRecipe::Solo {
                    self.cockpit.status_msg = Some(
                        "Switch Layout Recipe [L] from Solo to adjust split ratio.".to_string(),
                    );
                } else {
                    self.cockpit.split_ratio = self.cockpit.split_ratio.saturating_sub(5).max(20);
                    self.cockpit.status_msg = None;
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Char('v') | KeyCode::Char('V') => {
                if self.cockpit.selected_recipe() == LayoutRecipe::Solo {
                    self.cockpit.status_msg = Some(
                        "Switch Layout Recipe [L] from Solo to toggle split orientation."
                            .to_string(),
                    );
                } else {
                    self.cockpit.split_direction = match self.cockpit.split_direction {
                        SplitDirection::Vertical => SplitDirection::Horizontal,
                        SplitDirection::Horizontal => SplitDirection::Vertical,
                    };
                    self.cockpit.status_msg = None;
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Right => {
                if !self.installed_harnesses.is_empty() {
                    if self.cockpit.editing_pane == 1 {
                        let base = self
                            .cockpit
                            .pane2
                            .harness_idx
                            .unwrap_or(self.cockpit.selected_harness_idx);
                        let next = (base + 1) % self.installed_harnesses.len();
                        self.cockpit.pane2.harness_idx = Some(next);
                        self.cockpit.pane2.preset_idx = 0;
                        self.cockpit.pane2.custom_args = None;
                    } else {
                        self.cockpit.selected_harness_idx = (self.cockpit.selected_harness_idx + 1)
                            % self.installed_harnesses.len();
                        self.cockpit.selected_preset_idx = 0;
                        self.cockpit.custom_args = None;
                    }
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Left => {
                if !self.installed_harnesses.is_empty() {
                    if self.cockpit.editing_pane == 1 {
                        let base = self
                            .cockpit
                            .pane2
                            .harness_idx
                            .unwrap_or(self.cockpit.selected_harness_idx);
                        let prev = base
                            .checked_sub(1)
                            .unwrap_or(self.installed_harnesses.len() - 1);
                        self.cockpit.pane2.harness_idx = Some(prev);
                        self.cockpit.pane2.preset_idx = 0;
                        self.cockpit.pane2.custom_args = None;
                    } else {
                        self.cockpit.selected_harness_idx = self
                            .cockpit
                            .selected_harness_idx
                            .checked_sub(1)
                            .unwrap_or(self.installed_harnesses.len() - 1);
                        self.cockpit.selected_preset_idx = 0;
                        self.cockpit.custom_args = None;
                    }
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                if self.cockpit.editing_pane == 1 {
                    let h_idx = self
                        .cockpit
                        .pane2
                        .harness_idx
                        .unwrap_or(self.cockpit.selected_harness_idx);
                    self.cockpit.pane2.harness_idx = Some(h_idx);
                    if let Some(h) = self.installed_harnesses.get(h_idx) {
                        let len = h.def.all_presets().len().max(1);
                        self.cockpit.pane2.preset_idx = (self.cockpit.pane2.preset_idx + 1) % len;
                        self.cockpit.pane2.custom_args = None;
                    }
                    self.save_current_cockpit_project_config();
                } else if let Some(h) = self
                    .installed_harnesses
                    .get(self.cockpit.selected_harness_idx)
                {
                    let len = h.def.all_presets().len().max(1);
                    self.cockpit.selected_preset_idx = (self.cockpit.selected_preset_idx + 1) % len;
                    self.cockpit.custom_args = None;
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Char('x') | KeyCode::Char('X') => {
                if self.cockpit.selected_recipe() != LayoutRecipe::Solo {
                    self.cockpit.pane2 = Pane2Config::default();
                    self.cockpit.status_msg = Some("Reset Pane 2 to recipe default.".to_string());
                    self.save_current_cockpit_project_config();
                }
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                self.open_argument_builder();
            }
            KeyCode::Char('f') | KeyCode::Char('F') => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: 0,
                    return_to_settings: false,
                    status_msg: None,
                });
            }
            KeyCode::Char('b') | KeyCode::Char('B') => {
                if self.cockpit.editing_pane == 1 {
                    self.open_browse_wd_picker(DirectoryPickerTarget::CockpitSetPane2Dir);
                } else {
                    self.open_browse_wd_picker(DirectoryPickerTarget::CockpitOpenFolder);
                }
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                self.toggle_pin_selected_cockpit_project();
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                if self.update_available.is_some() {
                    self.start_in_place_update();
                } else {
                    self.open_update_check_modal();
                }
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                self.modal = Some(ActiveModal::Settings { selected_row: 0 });
            }
            KeyCode::Char('?') => {
                self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
            }
            KeyCode::Char('w') | KeyCode::Char('W') => {
                self.modal = Some(ActiveModal::WorkspacesLauncher(Box::default()));
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                if let Err(err) = self.resume_last_session() {
                    self.cockpit.status_msg = Some(format!("Resume failed: {}", err));
                }
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                self.recreate_selected_missing_project();
            }
            KeyCode::Char('e') | KeyCode::Char('E') => {
                self.relink_selected_missing_project();
            }
            KeyCode::Char('d') | KeyCode::Char('D') | KeyCode::Delete => {
                self.remove_selected_cockpit_project();
            }
            KeyCode::Enter => {
                if let Err(err) = self.launch_selected_cockpit_project() {
                    self.cockpit.status_msg = Some(format!("Launch failed: {}", err));
                }
            }
            _ => {}
        }
    }

    fn cycle_cockpit_layout_recipe(&mut self) {
        self.cockpit.selected_recipe_idx =
            (self.cockpit.selected_recipe_idx + 1) % LayoutRecipe::all().len();
        let next_recipe = self.cockpit.selected_recipe();
        if next_recipe == LayoutRecipe::Solo {
            if self.cockpit.editing_pane == 1 {
                self.cockpit.editing_pane = 0;
                if let Some(p1) = self.cockpit.pane1_locked_dir.take() {
                    let _ = self.focus_project_by_path(&p1);
                }
            }
            self.cockpit.split_ratio = 50;
            self.cockpit.pane2 = Pane2Config::default();
            self.cockpit.status_msg = None;
        } else {
            self.cockpit.split_ratio = next_recipe.default_ratio();
            self.cockpit.status_msg = None;
        }
        self.save_current_cockpit_project_config();
    }

    fn set_cockpit_editing_pane(&mut self, target_pane: usize) {
        if self.cockpit.selected_recipe() == LayoutRecipe::Solo {
            return;
        }
        if target_pane == 1 && self.cockpit.editing_pane != 1 {
            if let Some(p1) = self.selected_cockpit_project_clone() {
                self.cockpit.pane1_locked_dir = Some(p1.path);
            }
            self.cockpit.editing_pane = 1;
            if let Some(p2) = self.cockpit.pane2.project_dir.clone() {
                let _ = self.focus_project_by_path(&p2);
            }
            self.cockpit.status_msg = None;
        } else if target_pane == 0 && self.cockpit.editing_pane != 0 {
            self.cockpit.editing_pane = 0;
            if let Some(p1) = self.cockpit.pane1_locked_dir.take() {
                let _ = self.focus_project_by_path(&p1);
            }
            self.cockpit.status_msg = None;
        }
    }

    fn selected_cockpit_project_clone(&self) -> Option<ProjectEntry> {
        let filtered = filter_projects(&self.projects, &self.cockpit.search_query);
        filtered
            .get(
                self.cockpit
                    .selected_project_idx
                    .min(filtered.len().saturating_sub(1)),
            )
            .map(|p| (*p).clone())
    }

    fn recreate_selected_missing_project(&mut self) {
        let Some(proj) = self.selected_cockpit_project_clone() else {
            return;
        };
        if !proj.missing {
            return;
        }
        match fs::create_dir_all(&proj.path) {
            Ok(()) => {
                self.projects = discover_projects(&self.config);
                self.cockpit.status_msg =
                    Some(format!("Recreated directory {}", proj.path.display()));
            }
            Err(err) => {
                self.cockpit.status_msg = Some(format!("Failed to recreate dir: {}", err));
            }
        }
    }

    fn relink_selected_missing_project(&mut self) {
        let Some(proj) = self.selected_cockpit_project_clone() else {
            return;
        };
        if !proj.missing {
            return;
        }
        let old_path = proj.path.clone();
        self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
            DirectoryPickerState::open(
                format!("Relink Missing Project ({})", proj.name),
                &old_path,
                DirectoryPickerTarget::CockpitRelinkProject(old_path.clone()),
            ),
        )));
    }

    fn toggle_pin_selected_cockpit_project(&mut self) {
        let Some(proj) = self.selected_cockpit_project_clone() else {
            return;
        };
        let pinned = self.config.toggle_pinned_path(&proj.path);
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);
        let _ = self.focus_project_by_path(&proj.path);
        self.cockpit.status_msg = Some(if pinned {
            format!("Pinned WD: {}", proj.path.display())
        } else {
            format!("Unpinned WD: {}", proj.path.display())
        });
    }

    fn remove_selected_cockpit_project(&mut self) {
        let Some(proj) = self.selected_cockpit_project_clone() else {
            return;
        };
        if !proj.missing
            && matches!(
                proj.group,
                ProjectGroup::ParentFolder(_) | ProjectGroup::CurrentDir
            )
        {
            self.cockpit.status_msg = Some(
                "Discovered via parent or workspace folder; press [F] to manage parent folders"
                    .to_string(),
            );
            return;
        }
        let is_recent = matches!(proj.group, ProjectGroup::Recent);
        if is_recent {
            self.config.remove_recent_project(&proj.path);
        } else {
            let target_key = normalize_project_key(&proj.path);
            self.config
                .pinned_paths
                .retain(|p| !normalize_project_key(p).eq_ignore_ascii_case(&target_key));
            if proj.missing {
                self.config.remove_recent_project(&proj.path);
            }
        }
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);
        let filtered_len = filter_projects(&self.projects, &self.cockpit.search_query).len();
        self.cockpit.selected_project_idx = self
            .cockpit
            .selected_project_idx
            .min(filtered_len.saturating_sub(1));
        self.sync_cockpit_inspector_for_selection();
        self.cockpit.status_msg = Some(if is_recent {
            format!(
                "Removed recent WD {} (folder untouched on disk)",
                proj.path.display()
            )
        } else if proj.missing {
            format!("Removed missing path {}", proj.path.display())
        } else {
            format!("Removed WD {}", proj.path.display())
        });
    }

    /// Moves the Cockpit project list cursor to `dir` without modifying pane harness state.
    fn focus_project_by_path(&mut self, dir: &std::path::Path) -> bool {
        let key = normalize_project_key(dir);
        let filtered = filter_projects(&self.projects, &self.cockpit.search_query);
        if let Some(idx) = filtered
            .iter()
            .position(|p| normalize_project_key(&p.path).eq_ignore_ascii_case(&key))
        {
            self.cockpit.selected_project_idx = idx;
            true
        } else {
            false
        }
    }

    fn select_project_by_path(&mut self, dir: &std::path::Path) {
        if self.focus_project_by_path(dir) {
            self.sync_cockpit_inspector_for_selection();
        }
    }

    pub fn select_or_add_working_dir(&mut self, dir: PathBuf) {
        let cleaned = PathBuf::from(clean_display_path(&dir));
        self.config.record_recent_project(&cleaned);
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);
        self.cockpit.search_query.clear();
        self.cockpit.search_active = false;
        self.select_project_by_path(&cleaned);
        self.cockpit.status_msg = Some(format!(
            "Selected WD: {} (Enter to launch, S to pin)",
            cleaned.display()
        ));
    }

    fn open_browse_wd_picker(&mut self, target: DirectoryPickerTarget) {
        let seed = self
            .selected_cockpit_project_clone()
            .and_then(|p| {
                if p.path.is_dir() {
                    Some(p.path)
                } else {
                    p.path.parent().map(PathBuf::from)
                }
            })
            .or_else(|| self.config.parent_folders.first().cloned())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
            DirectoryPickerState::open("Browse / Open Working Directory", &seed, target),
        )));
    }

    fn quick_add_wd_path(&mut self, section: usize, raw: &str) -> Result<(usize, String), String> {
        let cleaned = sanitize_user_path(raw);
        if cleaned.as_os_str().is_empty() {
            return Err("No directory path provided.".to_string());
        }
        if !cleaned.is_dir() {
            return Err(format!(
                "Directory does not exist: {} (press A to create/browse)",
                cleaned.display()
            ));
        }
        let resolved = cleaned
            .canonicalize()
            .map(|p| PathBuf::from(clean_display_path(&p)))
            .unwrap_or(cleaned);

        if section == 0 {
            let added = self.config.add_parent_folder(&resolved);
            let _ = self.config.save(&self.paths);
            self.projects = discover_projects(&self.config);
            let idx = self
                .config
                .parent_folders
                .iter()
                .position(|p| {
                    normalize_project_key(p).eq_ignore_ascii_case(&normalize_project_key(&resolved))
                })
                .unwrap_or(self.config.parent_folders.len().saturating_sub(1));
            let msg = if added {
                format!("Added parent folder {}", resolved.display())
            } else {
                format!("Already listed: {}", resolved.display())
            };
            Ok((idx, msg))
        } else {
            let added = self.config.add_pinned_path(&resolved);
            let _ = self.config.save(&self.paths);
            self.projects = discover_projects(&self.config);
            let idx = if section == 1 {
                self.config
                    .pinned_paths
                    .iter()
                    .position(|p| {
                        normalize_project_key(p)
                            .eq_ignore_ascii_case(&normalize_project_key(&resolved))
                    })
                    .unwrap_or(self.config.pinned_paths.len().saturating_sub(1))
            } else {
                0
            };
            let msg = if added {
                format!("Pinned WD {}", resolved.display())
            } else {
                format!("Already pinned: {}", resolved.display())
            };
            Ok((idx, msg))
        }
    }

    fn handle_workspace_key(&mut self, key: KeyEvent) {
        if self.workspaces.tabs.is_empty() && key.kind == KeyEventKind::Press {
            match key.code {
                KeyCode::Char('c') | KeyCode::Char('C') => {
                    self.execute_action(Action::NewTab);
                    return;
                }
                KeyCode::Char('k') | KeyCode::Char('K') => {
                    self.execute_action(Action::OpenCockpit);
                    return;
                }
                KeyCode::Char('q') | KeyCode::Char('Q') => {
                    self.execute_action(Action::Quit);
                    return;
                }
                _ => {}
            }
        }

        if self.workspace_ui.sidebar_open
            && self.workspace_ui.sidebar_focused
            && self.handle_sidebar_key(key)
        {
            return;
        }

        if !self.keybinds.pass_through
            && !self.keybinds.prefix_armed
            && self.try_handle_pane_scroll_key(key)
        {
            return;
        }

        let outcome = self.keybinds.process_workspace_key(key);
        match outcome {
            KeyInputOutcome::Action(act) => self.execute_action(act),
            KeyInputOutcome::PrefixArmed => {
                self.workspace_ui.toast = Some(
                    "SplitV (|) | SplitH (_) | Tab (C) | Jump (1-9) | Save WS (W) | Sidebar (S) | Paste (V) | Palette (P) | Launcher (K) | Quit (Q)".to_string(),
                );
            }
            KeyInputOutcome::PrefixCancelled => {
                self.workspace_ui.toast = None;
            }
            KeyInputOutcome::ExitedPassThrough => {
                self.workspace_ui.toast = Some("Exited Pass-Through mode".to_string());
            }
            KeyInputOutcome::ForwardToPty => {
                self.workspace_ui.toast = None;
                if let Some(session_id) = self.workspaces.focused_session_id().map(str::to_string) {
                    let app_cursor = self
                        .pool
                        .get(&session_id)
                        .map(|s| s.app_cursor_enabled())
                        .unwrap_or(false);
                    let bytes = key_event_to_pty_bytes(key, app_cursor);
                    if !bytes.is_empty() {
                        if let Some(s) = self.pool.get(&session_id) {
                            s.reset_scrollback();
                        }
                        let _ = self.pool.write_input(&session_id, &bytes);
                    }
                }
            }
        }
    }

    fn try_handle_pane_scroll_key(&mut self, key: KeyEvent) -> bool {
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
            || !key.modifiers.contains(KeyModifiers::SHIFT)
        {
            return false;
        }
        if !matches!(key.code, KeyCode::PageUp | KeyCode::PageDown | KeyCode::End) {
            return false;
        }
        let Some(session_id) = self.workspaces.focused_session_id().map(str::to_string) else {
            return false;
        };
        let Some(session) = self.pool.get(&session_id) else {
            return false;
        };
        let (_, alt_screen, _) = session.mouse_scroll_context();
        if alt_screen {
            return false;
        }
        let step = self
            .workspace_ui
            .pane_rects
            .iter()
            .find(|(id, _)| id == &session_id)
            .map(|(_, r)| (r.height as usize / 2).max(3))
            .unwrap_or(10);
        match key.code {
            KeyCode::PageUp => {
                let offset = session.scroll_up(step);
                self.workspace_ui.toast =
                    Some(format!("Scrollback +{} lines (Shift+End to reset)", offset));
                true
            }
            KeyCode::PageDown => {
                let offset = session.scroll_down(step);
                self.workspace_ui.toast = if offset > 0 {
                    Some(format!("Scrollback +{} lines", offset))
                } else {
                    Some("Back at live output".to_string())
                };
                true
            }
            KeyCode::End if session.scrollback_offset() > 0 => {
                session.reset_scrollback();
                self.workspace_ui.toast = Some("Back at live output".to_string());
                true
            }
            _ => false,
        }
    }

    fn handle_sidebar_key(&mut self, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return false;
        }
        let sessions_len = self.pool.ordered_sessions().len();
        let ws_list = WorkspaceManager::list_named_workspaces(&self.paths);

        match key.code {
            KeyCode::Esc => {
                self.workspace_ui.sidebar_focused = false;
                true
            }
            KeyCode::Tab => {
                self.workspace_ui.sidebar_section = match self.workspace_ui.sidebar_section {
                    SidebarFocus::Sessions => SidebarFocus::Workspaces,
                    SidebarFocus::Workspaces => SidebarFocus::Sessions,
                };
                true
            }
            KeyCode::Up => {
                match self.workspace_ui.sidebar_section {
                    SidebarFocus::Sessions => {
                        self.workspace_ui.selected_session_idx =
                            self.workspace_ui.selected_session_idx.saturating_sub(1);
                    }
                    SidebarFocus::Workspaces => {
                        self.workspace_ui.selected_workspace_idx =
                            self.workspace_ui.selected_workspace_idx.saturating_sub(1);
                    }
                }
                true
            }
            KeyCode::Down => {
                match self.workspace_ui.sidebar_section {
                    SidebarFocus::Sessions => {
                        if self.workspace_ui.selected_session_idx + 1 < sessions_len {
                            self.workspace_ui.selected_session_idx += 1;
                        }
                    }
                    SidebarFocus::Workspaces => {
                        if self.workspace_ui.selected_workspace_idx < ws_list.len() {
                            self.workspace_ui.selected_workspace_idx += 1;
                        }
                    }
                }
                true
            }
            KeyCode::Enter => {
                match self.workspace_ui.sidebar_section {
                    SidebarFocus::Sessions => {
                        let idx = self.workspace_ui.selected_session_idx;
                        self.activate_sidebar_session(idx);
                    }
                    SidebarFocus::Workspaces => {
                        let idx = self.workspace_ui.selected_workspace_idx;
                        self.swap_to_sidebar_workspace(idx);
                    }
                }
                true
            }
            KeyCode::Char('a') | KeyCode::Char('A')
                if self.workspace_ui.sidebar_section == SidebarFocus::Workspaces =>
            {
                let idx = self.workspace_ui.selected_workspace_idx;
                self.add_sidebar_workspace(idx);
                true
            }
            KeyCode::Char('s') | KeyCode::Char('S')
                if self.workspace_ui.sidebar_section == SidebarFocus::Workspaces =>
            {
                self.execute_action(Action::SaveWorkspace);
                true
            }
            KeyCode::Char('p') | KeyCode::Char('P')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                let idx = self.workspace_ui.selected_session_idx;
                self.toggle_park_sidebar_session(idx);
                true
            }
            KeyCode::Char('x') | KeyCode::Char('X')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                let idx = self.workspace_ui.selected_session_idx;
                self.kill_sidebar_session(idx);
                true
            }
            KeyCode::Char('r') | KeyCode::Char('R')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                let idx = self.workspace_ui.selected_session_idx;
                self.restart_sidebar_session(idx);
                true
            }
            KeyCode::Char('c') | KeyCode::Char('C')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                self.clean_exited_sessions();
                true
            }
            KeyCode::Char('v') | KeyCode::Char('V')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                let idx = self.workspace_ui.selected_session_idx;
                self.dock_sidebar_session_as_split(idx);
                true
            }
            KeyCode::Char('d') | KeyCode::Char('D')
                if self.workspace_ui.sidebar_section == SidebarFocus::Workspaces =>
            {
                let idx = self.workspace_ui.selected_workspace_idx;
                if idx > 0 {
                    if let Some((slug, _, _)) = ws_list.get(idx - 1) {
                        let _ = WorkspaceManager::delete_named_workspace(&self.paths, slug);
                        self.workspace_ui.selected_workspace_idx = idx.saturating_sub(1);
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let Some(mut modal) = self.modal.take() else {
            return;
        };
        let mut keep_modal = true;

        match &mut modal {
            ActiveModal::NewProject {
                name_input,
                parent_idx,
                scaffold_detected,
                launch_scaffold,
                downloading,
                status_msg,
            } => match key.code {
                KeyCode::Esc => keep_modal = false,
                KeyCode::Up => {
                    *parent_idx = parent_idx.saturating_sub(1);
                }
                KeyCode::Down => {
                    if *parent_idx + 1 < self.config.parent_folders.len() {
                        *parent_idx += 1;
                    }
                }
                KeyCode::Tab => {
                    if *scaffold_detected {
                        *launch_scaffold = !*launch_scaffold;
                    }
                }
                KeyCode::Char('b') | KeyCode::Char('B')
                    if key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    let seed = self
                        .config
                        .parent_folders
                        .get(*parent_idx)
                        .cloned()
                        .unwrap_or_else(|| {
                            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                        });
                    self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                        DirectoryPickerState::open(
                            "Select Parent Folder for New Project",
                            &seed,
                            DirectoryPickerTarget::NewProjectParent,
                        ),
                    )));
                    return;
                }
                KeyCode::Char('d') | KeyCode::Char('D')
                    if key.modifiers.contains(KeyModifiers::CONTROL)
                        || (!*scaffold_detected && name_input.is_empty()) =>
                {
                    if !*downloading {
                        *downloading = true;
                        *status_msg = Some("Starting download from GitHub Releases...".to_string());
                        let (tx, rx) = mpsc::unbounded_channel();
                        self.scaffold_download_rx = Some(rx);
                        let paths = self.paths.clone();
                        tokio::spawn(async move {
                            let res = download_latest_code_scaffold(&paths)
                                .await
                                .map_err(|e| e.to_string());
                            let _ = tx.send(res);
                        });
                    }
                }
                KeyCode::Backspace => {
                    name_input.pop();
                }
                KeyCode::Char(c) => {
                    name_input.push(c);
                }
                KeyCode::Enter => {
                    let dir_name = name_input.trim().to_string();
                    if dir_name.is_empty() {
                        *status_msg = Some("Enter a directory name first.".to_string());
                    } else {
                        let parent = self
                            .config
                            .parent_folders
                            .get(*parent_idx)
                            .cloned()
                            .unwrap_or_else(|| {
                                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                            });
                        let target_dir = parent.join(&dir_name);
                        if let Err(err) = fs::create_dir_all(&target_dir) {
                            *status_msg = Some(format!("Failed to create dir: {}", err));
                        } else {
                            let use_scaffold = *scaffold_detected && *launch_scaffold;
                            keep_modal = false;
                            if let Err(err) =
                                self.launch_greenfield_project(target_dir, use_scaffold)
                            {
                                self.workspace_ui.toast = Some(format!("Launch error: {}", err));
                            }
                        }
                    }
                }
                _ => {}
            },
            ActiveModal::SaveWorkspace { name_input } => match key.code {
                KeyCode::Esc => keep_modal = false,
                KeyCode::Backspace => {
                    name_input.pop();
                }
                KeyCode::Char(c) => {
                    name_input.push(c);
                }
                KeyCode::Enter => {
                    let name = name_input.trim();
                    if !name.is_empty() {
                        match self
                            .workspaces
                            .save_named_workspace(&self.paths, name, &self.pool)
                        {
                            Ok(()) => {
                                self.workspace_ui.toast =
                                    Some(format!("Saved workspace '{}'", name));
                            }
                            Err(err) => {
                                self.workspace_ui.toast = Some(format!("Save failed: {}", err));
                            }
                        }
                        keep_modal = false;
                    }
                }
                _ => {}
            },
            ActiveModal::CommandPalette {
                query,
                selected_idx,
            } => match key.code {
                KeyCode::Esc => keep_modal = false,
                KeyCode::Up => {
                    *selected_idx = selected_idx.saturating_sub(1);
                }
                KeyCode::Down => {
                    let count = filtered_palette(query).len();
                    if *selected_idx + 1 < count {
                        *selected_idx += 1;
                    }
                }
                KeyCode::Backspace => {
                    query.pop();
                    *selected_idx = 0;
                }
                KeyCode::Char(c) => {
                    query.push(c);
                    *selected_idx = 0;
                }
                KeyCode::Enter => {
                    let matches = filtered_palette(query);
                    let chosen = matches
                        .get((*selected_idx).min(matches.len().saturating_sub(1)))
                        .map(|(id, _)| *id);
                    keep_modal = false;
                    if let Some(cmd_id) = chosen {
                        self.run_palette_command(cmd_id);
                    }
                }
                _ => {}
            },
            ActiveModal::Settings { selected_row } => match key.code {
                KeyCode::Esc => keep_modal = false,
                KeyCode::Up => {
                    *selected_row = selected_row.saturating_sub(1);
                }
                KeyCode::Down => {
                    if *selected_row < 11 {
                        *selected_row += 1;
                    }
                }
                KeyCode::Left => {
                    if *selected_row == 0 {
                        self.cycle_theme(-1);
                        let _ = self.config.save(&self.paths);
                    } else if *selected_row == 5 {
                        self.config.max_cockpit_recents =
                            self.config.max_cockpit_recents.saturating_sub(1);
                        let _ = self.config.save(&self.paths);
                        self.projects = discover_projects(&self.config);
                        let filtered_len =
                            filter_projects(&self.projects, &self.cockpit.search_query).len();
                        self.cockpit.selected_project_idx = self
                            .cockpit
                            .selected_project_idx
                            .min(filtered_len.saturating_sub(1));
                        self.sync_cockpit_inspector_for_selection();
                    } else if *selected_row == 6 {
                        self.config.landing_screen = self.config.landing_screen.prev();
                        let _ = self.config.save(&self.paths);
                    }
                }
                KeyCode::Char('-') | KeyCode::Char('_') if *selected_row == 5 => {
                    self.config.max_cockpit_recents =
                        self.config.max_cockpit_recents.saturating_sub(1);
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                    let filtered_len =
                        filter_projects(&self.projects, &self.cockpit.search_query).len();
                    self.cockpit.selected_project_idx = self
                        .cockpit
                        .selected_project_idx
                        .min(filtered_len.saturating_sub(1));
                    self.sync_cockpit_inspector_for_selection();
                }
                KeyCode::Char('+') | KeyCode::Char('=') if *selected_row == 5 => {
                    self.config.max_cockpit_recents =
                        (self.config.max_cockpit_recents + 1).min(MAX_STORED_RECENTS);
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                    let filtered_len =
                        filter_projects(&self.projects, &self.cockpit.search_query).len();
                    self.cockpit.selected_project_idx = self
                        .cockpit
                        .selected_project_idx
                        .min(filtered_len.saturating_sub(1));
                    self.sync_cockpit_inspector_for_selection();
                }
                KeyCode::Right | KeyCode::Enter => match *selected_row {
                    0 => {
                        self.cycle_theme(1);
                        let _ = self.config.save(&self.paths);
                    }
                    1 => {
                        self.config.theme_sync_code_scaffold =
                            !self.config.theme_sync_code_scaffold;
                        self.refresh_theme();
                        let _ = self.config.save(&self.paths);
                    }
                    2 => {
                        self.config.keymap_preset = match self.config.keymap_preset {
                            KeymapPreset::Prefix => KeymapPreset::DirectChords,
                            KeymapPreset::DirectChords => KeymapPreset::Prefix,
                        };
                        self.keybinds = KeybindEngine::new(
                            self.config.keymap_preset,
                            &self.config.keybind_overrides,
                        );
                        let _ = self.config.save(&self.paths);
                    }
                    3 => {
                        self.config.clipboard.storage_mode =
                            match self.config.clipboard.storage_mode {
                                ClipboardStorageMode::GlobalScratch => {
                                    ClipboardStorageMode::ProjectLocal
                                }
                                ClipboardStorageMode::ProjectLocal => {
                                    ClipboardStorageMode::GlobalScratch
                                }
                            };
                        let _ = self.config.save(&self.paths);
                    }
                    4 => {
                        self.config.show_bottom_bar = !self.config.show_bottom_bar;
                        let _ = self.config.save(&self.paths);
                    }
                    5 => {
                        self.config.max_cockpit_recents = if key.code == KeyCode::Enter {
                            (self.config.max_cockpit_recents + 1) % (MAX_STORED_RECENTS + 1)
                        } else {
                            (self.config.max_cockpit_recents + 1).min(MAX_STORED_RECENTS)
                        };
                        let _ = self.config.save(&self.paths);
                        self.projects = discover_projects(&self.config);
                        let filtered_len =
                            filter_projects(&self.projects, &self.cockpit.search_query).len();
                        self.cockpit.selected_project_idx = self
                            .cockpit
                            .selected_project_idx
                            .min(filtered_len.saturating_sub(1));
                        self.sync_cockpit_inspector_for_selection();
                    }
                    6 => {
                        self.config.landing_screen = self.config.landing_screen.next();
                        let _ = self.config.save(&self.paths);
                    }
                    7 => {
                        keep_modal = false;
                        self.modal = Some(ActiveModal::ManageFolders {
                            section: 0,
                            selected_idx: 0,
                            return_to_settings: true,
                            status_msg: None,
                        });
                    }
                    8 => {
                        keep_modal = false;
                        self.onboarding.step = OnboardingStep::Folders;
                        self.onboarding.path_status = detect_current_exe_path_status();
                        self.onboarding.status_msg = None;
                        self.screen = AppScreen::Onboarding;
                    }
                    9 => {
                        keep_modal = false;
                        self.open_update_check_modal();
                    }
                    10 => {
                        keep_modal = false;
                        let msg = self.handle_add_to_path_action();
                        self.cockpit.status_msg = Some(msg.clone());
                        self.workspace_ui.toast = Some(msg);
                    }
                    11 => {
                        keep_modal = false;
                        self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
                    }
                    _ => {}
                },
                _ => {}
            },
            ActiveModal::ManageFolders {
                section,
                selected_idx,
                return_to_settings,
                status_msg,
            } => {
                let list_len = match *section {
                    0 => self.config.parent_folders.len(),
                    1 => self.config.pinned_paths.len(),
                    _ => self.config.recent_projects.len(),
                };
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V'))
                {
                    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                        Ok(txt) => match self.quick_add_wd_path(*section, &txt) {
                            Ok((idx, msg)) => {
                                *selected_idx = idx;
                                *status_msg = Some(msg);
                            }
                            Err(err) => *status_msg = Some(err),
                        },
                        Err(err) => {
                            *status_msg = Some(format!("Clipboard unavailable: {}", err));
                        }
                    }
                } else if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('x') | KeyCode::Char('X'))
                    && *section == 2
                {
                    let cleared = self.config.clear_recent_projects();
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                    self.cockpit.selected_project_idx = 0;
                    self.sync_cockpit_inspector_for_selection();
                    *selected_idx = 0;
                    *status_msg = Some(if cleared > 0 {
                        format!("Cleared {} recent WD(s).", cleared)
                    } else {
                        "Recent WDs list is already empty.".to_string()
                    });
                } else {
                    match key.code {
                        KeyCode::Esc => {
                            keep_modal = false;
                            if *return_to_settings {
                                self.modal = Some(ActiveModal::Settings { selected_row: 7 });
                            }
                        }
                        KeyCode::Tab | KeyCode::Right => {
                            *section = (*section + 1) % 3;
                            *selected_idx = 0;
                            *status_msg = None;
                        }
                        KeyCode::BackTab | KeyCode::Left => {
                            *section = (*section + 2) % 3;
                            *selected_idx = 0;
                            *status_msg = None;
                        }
                        KeyCode::Up => {
                            *selected_idx = selected_idx.saturating_sub(1);
                        }
                        KeyCode::Down => {
                            if *selected_idx + 1 < list_len {
                                *selected_idx += 1;
                            }
                        }
                        KeyCode::Char('a') | KeyCode::Char('A') => {
                            let (title, target) = if *section == 0 {
                                (
                                    "Add Parent Folder",
                                    DirectoryPickerTarget::ManageAddParentFolder {
                                        return_to_settings: *return_to_settings,
                                    },
                                )
                            } else {
                                (
                                    "Add Pinned Working Directory",
                                    DirectoryPickerTarget::ManageAddPinnedPath {
                                        return_to_settings: *return_to_settings,
                                    },
                                )
                            };
                            let seed =
                                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                            keep_modal = false;
                            self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                                DirectoryPickerState::open(title, &seed, target),
                            )));
                        }
                        KeyCode::Char('v') | KeyCode::Char('V') => {
                            match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                                Ok(txt) => match self.quick_add_wd_path(*section, &txt) {
                                    Ok((idx, msg)) => {
                                        *selected_idx = idx;
                                        *status_msg = Some(msg);
                                    }
                                    Err(err) => *status_msg = Some(err),
                                },
                                Err(err) => {
                                    *status_msg = Some(format!("Clipboard unavailable: {}", err));
                                }
                            }
                        }
                        KeyCode::Char('.') => {
                            let cwd = std::env::current_dir()
                                .map(|p| p.to_string_lossy().to_string())
                                .unwrap_or_else(|_| ".".to_string());
                            match self.quick_add_wd_path(*section, &cwd) {
                                Ok((idx, msg)) => {
                                    *selected_idx = idx;
                                    *status_msg = Some(msg);
                                }
                                Err(err) => *status_msg = Some(err),
                            }
                        }
                        KeyCode::Char('p') | KeyCode::Char('P')
                            if *section == 2 && list_len > 0 =>
                        {
                            let idx = (*selected_idx).min(list_len - 1);
                            let path = self.config.recent_projects[idx].clone();
                            let added = self.config.add_pinned_path(&path);
                            let _ = self.config.save(&self.paths);
                            self.projects = discover_projects(&self.config);
                            *status_msg = Some(if added {
                                format!("Pinned {}", path.display())
                            } else {
                                format!("Already pinned: {}", path.display())
                            });
                        }
                        KeyCode::Enter if *section != 0 && list_len > 0 => {
                            let idx = (*selected_idx).min(list_len - 1);
                            let path = if *section == 1 {
                                self.config.pinned_paths[idx].clone()
                            } else {
                                self.config.recent_projects[idx].clone()
                            };
                            if !path.is_dir() {
                                *status_msg = Some(
                                    "Directory missing; press C to recreate or E to relink."
                                        .to_string(),
                                );
                            } else {
                                keep_modal = false;
                                if self.screen == AppScreen::Workspace {
                                    if let Err(err) = self.open_directory_in_new_tab(path) {
                                        self.workspace_ui.toast =
                                            Some(format!("Open folder failed: {}", err));
                                    }
                                } else {
                                    self.select_or_add_working_dir(path);
                                }
                            }
                        }
                        KeyCode::Char('e') | KeyCode::Char('E') if list_len > 0 => {
                            let idx = (*selected_idx).min(list_len - 1);
                            let (title, seed, target) = match *section {
                                0 => (
                                    "Relink Parent Folder",
                                    self.config.parent_folders[idx].clone(),
                                    DirectoryPickerTarget::ManageRelinkParentFolder {
                                        idx,
                                        return_to_settings: *return_to_settings,
                                    },
                                ),
                                1 => (
                                    "Relink Pinned WD",
                                    self.config.pinned_paths[idx].clone(),
                                    DirectoryPickerTarget::ManageRelinkPinnedPath {
                                        idx,
                                        return_to_settings: *return_to_settings,
                                    },
                                ),
                                _ => (
                                    "Relink Recent WD",
                                    self.config.recent_projects[idx].clone(),
                                    DirectoryPickerTarget::ManageRelinkRecentPath {
                                        idx,
                                        return_to_settings: *return_to_settings,
                                    },
                                ),
                            };
                            keep_modal = false;
                            self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                                DirectoryPickerState::open(title, &seed, target),
                            )));
                        }
                        KeyCode::Char('c') | KeyCode::Char('C') if list_len > 0 => {
                            let idx = (*selected_idx).min(list_len - 1);
                            let target_path = match *section {
                                0 => self.config.parent_folders[idx].clone(),
                                1 => self.config.pinned_paths[idx].clone(),
                                _ => self.config.recent_projects[idx].clone(),
                            };
                            if target_path.is_dir() {
                                *status_msg = Some("Directory already exists.".to_string());
                            } else {
                                match fs::create_dir_all(&target_path) {
                                    Ok(()) => {
                                        self.projects = discover_projects(&self.config);
                                        *status_msg =
                                            Some(format!("Recreated {}", target_path.display()));
                                    }
                                    Err(err) => {
                                        *status_msg = Some(format!("Create failed: {}", err));
                                    }
                                }
                            }
                        }
                        KeyCode::Char('d') | KeyCode::Char('D') | KeyCode::Delete
                            if list_len > 0 =>
                        {
                            let idx = (*selected_idx).min(list_len - 1);
                            let new_len = match *section {
                                0 => {
                                    self.config.parent_folders.remove(idx);
                                    self.config.parent_folders.len()
                                }
                                1 => {
                                    self.config.pinned_paths.remove(idx);
                                    self.config.pinned_paths.len()
                                }
                                _ => {
                                    self.config.recent_projects.remove(idx);
                                    self.config.recent_projects.len()
                                }
                            };
                            let _ = self.config.save(&self.paths);
                            self.projects = discover_projects(&self.config);
                            self.cockpit.selected_project_idx = self
                                .cockpit
                                .selected_project_idx
                                .min(self.projects.len().saturating_sub(1));
                            self.sync_cockpit_inspector_for_selection();
                            *selected_idx = idx.min(new_len.saturating_sub(1));
                            *status_msg = Some(if *section == 2 {
                                "Removed recent WD.".to_string()
                            } else {
                                "Removed path.".to_string()
                            });
                        }
                        KeyCode::Char('x') | KeyCode::Char('X') => {
                            let removed = self.config.prune_missing_in_section(*section);
                            let _ = self.config.save(&self.paths);
                            self.projects = discover_projects(&self.config);
                            *selected_idx = 0;
                            *status_msg = if removed > 0 {
                                Some(format!("Pruned {} missing path(s).", removed))
                            } else {
                                Some("No missing paths in this section.".to_string())
                            };
                        }
                        _ => {}
                    }
                }
            }
            ActiveModal::DirectoryPicker(picker) => {
                if let Some(picked) = self.handle_directory_picker_key(picker, key) {
                    let target = picker.target.clone();
                    keep_modal = false;
                    self.apply_picked_directory(target, picked);
                } else if picker.status_msg.as_deref() == Some("__CLOSE__") {
                    keep_modal = false;
                    self.restore_parent_modal_after_picker(&picker.target);
                }
            }
            ActiveModal::ArgumentBuilder(builder) => {
                keep_modal = self.handle_arg_builder_key(builder, key);
            }
            ActiveModal::SwapHarness { selected_idx } => match key.code {
                KeyCode::Esc => keep_modal = false,
                KeyCode::Up => {
                    *selected_idx = selected_idx.saturating_sub(1);
                }
                KeyCode::Down => {
                    if *selected_idx + 1 < self.installed_harnesses.len() {
                        *selected_idx += 1;
                    }
                }
                KeyCode::Enter => {
                    let chosen = self
                        .installed_harnesses
                        .get(*selected_idx)
                        .map(|h| h.def.id.clone());
                    keep_modal = false;
                    if let Some(harness_id) = chosen {
                        if let Err(err) = self.swap_focused_pane_harness(&harness_id) {
                            self.workspace_ui.toast = Some(format!("Swap failed: {}", err));
                        }
                    }
                }
                _ => {}
            },
            ActiveModal::SelfUpdate { phase } => match phase {
                UpdateModalPhase::Checking => {
                    if key.code == KeyCode::Esc {
                        keep_modal = false;
                    }
                }
                UpdateModalPhase::Available { .. } => match key.code {
                    KeyCode::Esc => keep_modal = false,
                    KeyCode::Enter | KeyCode::Char('u') | KeyCode::Char('U') => {
                        keep_modal = false;
                        self.start_in_place_update();
                    }
                    _ => {}
                },
                UpdateModalPhase::UpToDate => {
                    if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                        keep_modal = false;
                    }
                }
                UpdateModalPhase::Downloading { .. } => {}
                UpdateModalPhase::Complete { .. } => match key.code {
                    KeyCode::Enter => {
                        keep_modal = false;
                        self.should_quit = true;
                    }
                    KeyCode::Esc => keep_modal = false,
                    _ => {}
                },
                UpdateModalPhase::Failed { .. } => match key.code {
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        keep_modal = false;
                        self.start_in_place_update();
                    }
                    KeyCode::Esc | KeyCode::Enter => keep_modal = false,
                    _ => {}
                },
            },
            ActiveModal::SplitWithProject(split) => {
                keep_modal = self.handle_split_with_project_key(split, key);
            }
            ActiveModal::WorkspacesLauncher(ws) => {
                keep_modal = self.handle_workspaces_launcher_key(ws, key);
            }
            ActiveModal::WorkspaceWizard(wiz) => {
                keep_modal = self.handle_workspace_wizard_key(wiz, key);
            }
            ActiveModal::QuickGuide { selected_idx } => {
                if key.code == KeyCode::Esc {
                    keep_modal = false;
                } else {
                    let _ = self.handle_guide_key(selected_idx, key, false);
                }
            }
        }

        if keep_modal && self.modal.is_none() {
            self.modal = Some(modal);
        }
    }

    pub fn open_update_check_modal(&mut self) {
        if let Some(latest) = self.update_available.clone() {
            self.modal = Some(ActiveModal::SelfUpdate {
                phase: UpdateModalPhase::Available { latest },
            });
            return;
        }

        self.modal = Some(ActiveModal::SelfUpdate {
            phase: UpdateModalPhase::Checking,
        });
        if tokio::runtime::Handle::try_current().is_ok() {
            let tx = self.update_tx.clone();
            tokio::spawn(async move {
                let res =
                    match tokio::task::spawn_blocking(crate::updater::check_latest_version).await {
                        Ok(Ok(opt)) => Ok(opt),
                        Ok(Err(e)) => Err(e.to_string()),
                        Err(e) => Err(format!("Task panic: {}", e)),
                    };
                let _ = tx.send(UpdateEvent::CheckResult(res));
            });
        }
    }

    pub fn start_in_place_update(&mut self) {
        self.modal = Some(ActiveModal::SelfUpdate {
            phase: UpdateModalPhase::Downloading {
                target_version: self.update_available.clone(),
            },
        });
        if tokio::runtime::Handle::try_current().is_ok() {
            let tx = self.update_tx.clone();
            tokio::spawn(async move {
                let res = match tokio::task::spawn_blocking(crate::updater::perform_update).await {
                    Ok(Ok(report)) => Ok(report),
                    Ok(Err(e)) => Err(e.to_string()),
                    Err(e) => Err(format!("Task panic: {}", e)),
                };
                let _ = tx.send(UpdateEvent::ApplyResult(res));
            });
        }
    }

    fn refresh_installed_harnesses(&mut self) {
        self.installed_harnesses = probe_installed_harnesses(&self.registry);
    }

    pub fn open_argument_builder(&mut self) {
        let is_pane2 = self.cockpit.editing_pane == 1;
        let h_idx = if is_pane2 {
            self.cockpit
                .pane2
                .harness_idx
                .unwrap_or(self.cockpit.selected_harness_idx)
        } else {
            self.cockpit.selected_harness_idx
        };
        let selected_h = self
            .installed_harnesses
            .get(h_idx)
            .or_else(|| self.installed_harnesses.first());
        let Some(h) = selected_h else {
            self.cockpit.status_msg = Some("No installed harnesses detected.".to_string());
            return;
        };
        let (initial_args, proj_dir) = if is_pane2 {
            let args = if let Some(custom) = &self.cockpit.pane2.custom_args {
                custom.clone()
            } else {
                let all = h.def.all_presets();
                all.get(self.cockpit.pane2.preset_idx % all.len().max(1))
                    .map(|p| p.args.clone())
                    .unwrap_or_default()
            };
            let dir = self
                .cockpit
                .pane2
                .project_dir
                .clone()
                .or_else(|| self.cockpit.pane1_locked_dir.clone());
            (args, dir)
        } else {
            let args = if let Some(custom) = &self.cockpit.custom_args {
                custom.clone()
            } else {
                let all = h.def.all_presets();
                all.get(self.cockpit.selected_preset_idx % all.len().max(1))
                    .map(|p| p.args.clone())
                    .unwrap_or_default()
            };
            let dir = self.selected_cockpit_project_clone().map(|p| p.path);
            (args, dir)
        };
        let mut builder = ArgumentBuilderState::from_harness(&h.def, &initial_args, proj_dir);
        builder.target_pane = if is_pane2 { 1 } else { 0 };
        self.modal = Some(ActiveModal::ArgumentBuilder(Box::new(builder)));
    }

    fn handle_arg_builder_key(
        &mut self,
        builder: &mut ArgumentBuilderState,
        key: KeyEvent,
    ) -> bool {
        if builder.saving_preset {
            match key.code {
                KeyCode::Esc => {
                    builder.saving_preset = false;
                    builder.save_preset_name.clear();
                }
                KeyCode::Backspace => {
                    builder.save_preset_name.pop();
                }
                KeyCode::Char(c) => {
                    builder.save_preset_name.push(c);
                }
                KeyCode::Enter => {
                    let name = builder.save_preset_name.trim().to_string();
                    if name.is_empty() {
                        builder.status_msg = Some("Enter a preset name first.".to_string());
                    } else {
                        let args = builder.composed_args();
                        let preset = ArgumentPreset {
                            name: name.clone(),
                            args,
                            description: "Saved user preset".to_string(),
                        };
                        self.registry
                            .upsert_saved_preset(&builder.harness_id, preset);
                        if let Err(err) = self.registry.save(&self.paths) {
                            builder.status_msg = Some(format!("Failed to save preset: {}", err));
                            return true;
                        }
                        self.refresh_installed_harnesses();
                        let target_h_idx = if builder.target_pane == 1 {
                            self.cockpit
                                .pane2
                                .harness_idx
                                .unwrap_or(self.cockpit.selected_harness_idx)
                        } else {
                            self.cockpit.selected_harness_idx
                        };
                        if let Some(h) = self.installed_harnesses.get(target_h_idx) {
                            if let Some(idx) = h
                                .def
                                .all_presets()
                                .iter()
                                .position(|p| p.name.eq_ignore_ascii_case(&name))
                            {
                                if builder.target_pane == 1 {
                                    self.cockpit.pane2.harness_idx = Some(target_h_idx);
                                    self.cockpit.pane2.preset_idx = idx;
                                } else {
                                    self.cockpit.selected_preset_idx = idx;
                                }
                            }
                        }
                        if builder.target_pane == 1 {
                            self.cockpit.pane2.custom_args = None;
                        } else {
                            self.cockpit.custom_args = None;
                        }
                        self.cockpit.status_msg = Some(format!("Saved preset '{}'", name));
                        return false;
                    }
                }
                _ => {}
            }
            return true;
        }

        if builder.editing_value {
            if key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V'))
            {
                if let Ok(txt) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    let clean = txt.lines().next().unwrap_or("").trim();
                    if builder.is_extra_row_selected() {
                        if !builder.extra_args_input.is_empty() && !clean.is_empty() {
                            builder.extra_args_input.push(' ');
                        }
                        builder.extra_args_input.push_str(clean);
                    } else if let Some(row) = builder.flags.get_mut(builder.flag_idx) {
                        row.enabled = true;
                        row.value.push_str(clean);
                    }
                }
                return true;
            }
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    builder.editing_value = false;
                }
                KeyCode::Backspace => {
                    if builder.is_extra_row_selected() {
                        builder.extra_args_input.pop();
                    } else if let Some(row) = builder.flags.get_mut(builder.flag_idx) {
                        row.value.pop();
                    }
                }
                KeyCode::Char(c) => {
                    if builder.is_extra_row_selected() {
                        builder.extra_args_input.push(c);
                    } else if let Some(row) = builder.flags.get_mut(builder.flag_idx) {
                        row.enabled = true;
                        row.value.push(c);
                    }
                }
                _ => {}
            }
            return true;
        }

        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return true;
        }

        match key.code {
            KeyCode::Esc => return false,
            KeyCode::Tab => {
                builder.section = match builder.section {
                    ArgBuilderSection::Flags => ArgBuilderSection::Presets,
                    ArgBuilderSection::Presets => ArgBuilderSection::Flags,
                };
                builder.status_msg = None;
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                if builder.target_pane == 1 {
                    let h_idx = self
                        .cockpit
                        .pane2
                        .harness_idx
                        .unwrap_or(self.cockpit.selected_harness_idx);
                    self.cockpit.pane2.harness_idx = Some(h_idx);
                    self.cockpit.pane2.custom_args = Some(builder.composed_args());
                } else {
                    self.cockpit.custom_args = Some(builder.composed_args());
                }
                self.cockpit.status_msg =
                    Some(format!("Using once: {}", builder.command_preview()));
                return false;
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                builder.saving_preset = true;
                builder.save_preset_name.clear();
                builder.status_msg = None;
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                let composed = builder.composed_args();
                if let Some(proj) = &builder.project_dir {
                    self.config.remember_project_harness(
                        proj,
                        &builder.harness_id,
                        "Custom",
                        composed.clone(),
                    );
                    if builder.target_pane == 1 {
                        let h_idx = self
                            .cockpit
                            .pane2
                            .harness_idx
                            .unwrap_or(self.cockpit.selected_harness_idx);
                        self.cockpit.pane2.harness_idx = Some(h_idx);
                        self.cockpit.pane2.custom_args = Some(composed);
                    } else {
                        self.cockpit.custom_args = Some(composed);
                    }
                    self.save_current_cockpit_project_config();
                    self.cockpit.status_msg = Some(format!(
                        "Set project default for {}: {}",
                        proj.display(),
                        builder.command_preview()
                    ));
                    return false;
                } else {
                    builder.status_msg = Some(
                        "No project selected; use [U] Use Once or [S] Save Preset.".to_string(),
                    );
                }
            }
            KeyCode::Char('e') | KeyCode::Char('E') => {
                builder.section = ArgBuilderSection::Flags;
                builder.flag_idx = builder.flags.len();
                builder.editing_value = true;
            }
            KeyCode::Up => match builder.section {
                ArgBuilderSection::Flags => {
                    builder.flag_idx = builder.flag_idx.saturating_sub(1);
                }
                ArgBuilderSection::Presets => {
                    builder.preset_idx = builder.preset_idx.saturating_sub(1);
                }
            },
            KeyCode::Down => match builder.section {
                ArgBuilderSection::Flags => {
                    if builder.flag_idx < builder.flags.len() {
                        builder.flag_idx += 1;
                    }
                }
                ArgBuilderSection::Presets => {
                    let count = self
                        .registry
                        .find(&builder.harness_id)
                        .map(|d| d.all_presets().len())
                        .unwrap_or(0);
                    if builder.preset_idx + 1 < count {
                        builder.preset_idx += 1;
                    }
                }
            },
            KeyCode::Char(' ') if builder.section == ArgBuilderSection::Flags => {
                if let Some(row) = builder.flags.get_mut(builder.flag_idx) {
                    row.enabled = !row.enabled;
                } else {
                    builder.editing_value = true;
                }
            }
            KeyCode::Enter => match builder.section {
                ArgBuilderSection::Flags => {
                    if builder.is_extra_row_selected() {
                        builder.editing_value = true;
                    } else if let Some(row) = builder.flags.get_mut(builder.flag_idx) {
                        match row.option.kind {
                            FlagKind::Bool => row.enabled = !row.enabled,
                            FlagKind::Value => {
                                row.enabled = true;
                                builder.editing_value = true;
                            }
                        }
                    }
                }
                ArgBuilderSection::Presets => {
                    if let Some(def) = self.registry.find(&builder.harness_id) {
                        let all = def.all_presets();
                        if let Some(preset) = all.get(builder.preset_idx) {
                            let loaded_args = preset.args.clone();
                            let loaded_name = preset.name.clone();
                            builder.load_args(&loaded_args);
                            builder.status_msg = Some(format!("Loaded preset '{}'", loaded_name));
                        }
                    }
                }
            },
            KeyCode::Char('d') | KeyCode::Char('D')
                if builder.section == ArgBuilderSection::Presets =>
            {
                let saved_name = self.registry.find(&builder.harness_id).and_then(|def| {
                    let rec_len = def.recommended_presets.len();
                    if builder.preset_idx >= rec_len {
                        def.saved_presets
                            .get(builder.preset_idx - rec_len)
                            .map(|p| p.name.clone())
                    } else {
                        None
                    }
                });
                if let Some(name) = saved_name {
                    self.registry
                        .delete_saved_preset(&builder.harness_id, &name);
                    let _ = self.registry.save(&self.paths);
                    self.refresh_installed_harnesses();
                    builder.preset_idx = builder.preset_idx.saturating_sub(1);
                    builder.status_msg = Some(format!("Deleted saved preset '{}'", name));
                } else {
                    builder.status_msg =
                        Some("Built-in recommended presets cannot be deleted.".to_string());
                }
            }
            _ => {}
        }
        true
    }

    fn handle_directory_picker_key(
        &mut self,
        picker: &mut DirectoryPickerState,
        key: KeyEvent,
    ) -> Option<PathBuf> {
        if picker.creating_folder {
            match key.code {
                KeyCode::Esc => {
                    picker.creating_folder = false;
                    picker.new_folder_name.clear();
                }
                KeyCode::Backspace => {
                    picker.new_folder_name.pop();
                }
                KeyCode::Char(c) => {
                    picker.new_folder_name.push(c);
                }
                KeyCode::Enter => {
                    let name = picker.new_folder_name.trim().to_string();
                    if !name.is_empty() {
                        let new_dir = picker.current_dir.join(&name);
                        match fs::create_dir_all(&new_dir) {
                            Ok(()) => {
                                picker.current_dir = new_dir;
                                picker.showing_drives = false;
                                picker.load_directory();
                                picker.status_msg = Some("Created folder.".to_string());
                            }
                            Err(err) => {
                                picker.status_msg = Some(format!("Create folder failed: {}", err));
                            }
                        }
                    }
                    picker.creating_folder = false;
                    picker.new_folder_name.clear();
                }
                _ => {}
            }
            return None;
        }

        if picker.pending_create_path.is_some() {
            match key.code {
                KeyCode::Char('c') | KeyCode::Char('C') => match picker.confirm_create_pending() {
                    Ok(Some(created)) => return Some(created),
                    Ok(None) => {}
                    Err(err) => {
                        picker.status_msg = Some(format!("Create failed: {}", err));
                    }
                },
                KeyCode::Esc => {
                    picker.pending_create_path = None;
                    picker.focus = DirectoryPickerFocus::PathBar;
                    picker.status_msg = Some("Cancelled create; edit path or browse.".to_string());
                }
                _ => {}
            }
            return None;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V'))
        {
            picker.paste_from_clipboard();
            return None;
        }

        if key.code == KeyCode::Tab {
            picker.focus = match picker.focus {
                DirectoryPickerFocus::BrowserList => DirectoryPickerFocus::PathBar,
                DirectoryPickerFocus::PathBar => DirectoryPickerFocus::BrowserList,
            };
            picker.status_msg = None;
            return None;
        }

        if picker.focus == DirectoryPickerFocus::PathBar {
            match key.code {
                KeyCode::Esc => {
                    picker.status_msg = Some("__CLOSE__".to_string());
                }
                KeyCode::Backspace => {
                    picker.path_input.pop();
                    picker.pending_create_path = None;
                }
                KeyCode::Char(c) => {
                    picker.path_input.push(c);
                    picker.pending_create_path = None;
                }
                KeyCode::Enter => return picker.submit_path_bar(),
                _ => {}
            }
            return None;
        }

        match key.code {
            KeyCode::Esc => {
                picker.status_msg = Some("__CLOSE__".to_string());
                None
            }
            KeyCode::Up => {
                picker.selected_idx = picker.selected_idx.saturating_sub(1);
                None
            }
            KeyCode::Down => {
                if picker.selected_idx + 1 < picker.items.len() {
                    picker.selected_idx += 1;
                }
                None
            }
            KeyCode::Backspace | KeyCode::Left => {
                picker.go_parent();
                None
            }
            KeyCode::Char(' ') => Some(picker.current_dir.clone()),
            KeyCode::Enter | KeyCode::Right => picker.activate_selected(),
            KeyCode::Char(c) => {
                picker.typeahead_jump(c);
                None
            }
            _ => None,
        }
    }

    fn apply_picked_directory(&mut self, target: DirectoryPickerTarget, picked: PathBuf) {
        let picked = sanitize_user_path(&picked.to_string_lossy());
        match target {
            DirectoryPickerTarget::OnboardingParentFolder => {
                if !self.config.parent_folders.contains(&picked) {
                    self.config.parent_folders.push(picked);
                }
                self.onboarding.status_msg = None;
            }
            DirectoryPickerTarget::OnboardingPinnedPath => {
                if !self.config.pinned_paths.contains(&picked) {
                    self.config.pinned_paths.push(picked);
                }
                self.onboarding.status_msg = None;
            }
            DirectoryPickerTarget::ManageAddParentFolder { return_to_settings } => {
                let added = self.config.add_parent_folder(&picked);
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                let msg = if added {
                    "Added parent folder.".to_string()
                } else {
                    "Parent folder already listed.".to_string()
                };
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: self.config.parent_folders.len().saturating_sub(1),
                    return_to_settings,
                    status_msg: Some(msg),
                });
            }
            DirectoryPickerTarget::ManageAddPinnedPath { return_to_settings } => {
                let added = self.config.add_pinned_path(&picked);
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                let msg = if added {
                    "Added pinned WD.".to_string()
                } else {
                    "WD already pinned.".to_string()
                };
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 1,
                    selected_idx: self.config.pinned_paths.len().saturating_sub(1),
                    return_to_settings,
                    status_msg: Some(msg),
                });
            }
            DirectoryPickerTarget::ManageRelinkParentFolder {
                idx,
                return_to_settings,
            } => {
                if idx < self.config.parent_folders.len() {
                    self.config.parent_folders[idx] = picked;
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                }
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: idx,
                    return_to_settings,
                    status_msg: Some("Relinked parent folder.".to_string()),
                });
            }
            DirectoryPickerTarget::ManageRelinkPinnedPath {
                idx,
                return_to_settings,
            } => {
                if idx < self.config.pinned_paths.len() {
                    self.config.pinned_paths[idx] = picked;
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                }
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 1,
                    selected_idx: idx,
                    return_to_settings,
                    status_msg: Some("Relinked pinned WD.".to_string()),
                });
            }
            DirectoryPickerTarget::ManageRelinkRecentPath {
                idx,
                return_to_settings,
            } => {
                if idx < self.config.recent_projects.len() {
                    self.config.recent_projects[idx] = picked;
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                }
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 2,
                    selected_idx: idx,
                    return_to_settings,
                    status_msg: Some("Relinked recent WD.".to_string()),
                });
            }
            DirectoryPickerTarget::CockpitOpenFolder => {
                self.select_or_add_working_dir(picked);
            }
            DirectoryPickerTarget::CockpitSetPane2Dir => {
                let cleaned = PathBuf::from(clean_display_path(&picked));
                self.config.record_recent_project(&cleaned);
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                self.cockpit.pane2.project_dir = Some(cleaned.clone());
                self.sync_pane2_harness_for_path(&cleaned);
                let _ = self.focus_project_by_path(&cleaned);
                self.save_current_cockpit_project_config();
                self.cockpit.status_msg = Some(format!("Pane 2 WD set to {}", cleaned.display()));
            }
            DirectoryPickerTarget::WorkspaceOpenFolder => {
                if let Err(err) = self.open_directory_in_new_tab(picked) {
                    self.workspace_ui.toast = Some(format!("Open folder failed: {}", err));
                }
            }
            DirectoryPickerTarget::SplitModalBrowseDir {
                direction,
                harness_idx,
                preset_idx,
            } => {
                self.modal = Some(ActiveModal::SplitWithProject(Box::new(
                    SplitWithProjectState {
                        direction,
                        project_idx: 0,
                        custom_dir: Some(picked),
                        harness_idx,
                        preset_idx,
                        status_msg: None,
                    },
                )));
            }
            DirectoryPickerTarget::WorkspaceWizardBrowseDir(mut wiz) => {
                let cleaned = PathBuf::from(clean_display_path(&picked));
                self.config.record_recent_project(&cleaned);
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                let idx = wiz.active_pane.min(wiz.panes.len().saturating_sub(1));
                if let Some(pane) = wiz.panes.get_mut(idx) {
                    pane.project_dir = Some(cleaned.clone());
                }
                self.sync_wizard_pane_harness(&mut wiz, idx);
                self.sync_wizard_project_cursor(&mut wiz);
                wiz.status_msg = Some(format!("Pane {} WD set to {}", idx + 1, cleaned.display()));
                self.modal = Some(ActiveModal::WorkspaceWizard(wiz));
            }
            DirectoryPickerTarget::CockpitRelinkProject(old_path) => {
                let old_key = crate::config::normalize_project_key(&old_path);
                for p in &mut self.config.pinned_paths {
                    if crate::config::normalize_project_key(p) == old_key {
                        *p = picked.clone();
                    }
                }
                for p in &mut self.config.recent_projects {
                    if crate::config::normalize_project_key(p) == old_key {
                        *p = picked.clone();
                    }
                }
                if let Some(mem) = self.config.project_memory.remove(&old_key) {
                    let new_key = crate::config::normalize_project_key(&picked);
                    self.config.project_memory.insert(new_key, mem);
                }
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                self.cockpit.status_msg = Some(format!("Relinked to {}", picked.display()));
            }
            DirectoryPickerTarget::NewProjectParent => {
                if !self.config.parent_folders.contains(&picked) {
                    self.config.parent_folders.push(picked.clone());
                    let _ = self.config.save(&self.paths);
                }
                let idx = self
                    .config
                    .parent_folders
                    .iter()
                    .position(|p| p == &picked)
                    .unwrap_or(0);
                let scaffold_detected = detect_code_scaffold(&self.config, &self.paths).is_some();
                self.modal = Some(ActiveModal::NewProject {
                    name_input: String::new(),
                    parent_idx: idx,
                    scaffold_detected,
                    launch_scaffold: scaffold_detected,
                    downloading: false,
                    status_msg: Some(format!("Parent set to {}", picked.display())),
                });
            }
        }
    }

    fn restore_parent_modal_after_picker(&mut self, target: &DirectoryPickerTarget) {
        match target {
            DirectoryPickerTarget::ManageAddParentFolder { return_to_settings }
            | DirectoryPickerTarget::ManageRelinkParentFolder {
                return_to_settings, ..
            } => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: 0,
                    return_to_settings: *return_to_settings,
                    status_msg: None,
                });
            }
            DirectoryPickerTarget::ManageAddPinnedPath { return_to_settings }
            | DirectoryPickerTarget::ManageRelinkPinnedPath {
                return_to_settings, ..
            } => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 1,
                    selected_idx: 0,
                    return_to_settings: *return_to_settings,
                    status_msg: None,
                });
            }
            DirectoryPickerTarget::ManageRelinkRecentPath {
                return_to_settings, ..
            } => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 2,
                    selected_idx: 0,
                    return_to_settings: *return_to_settings,
                    status_msg: None,
                });
            }
            DirectoryPickerTarget::NewProjectParent => {
                self.open_new_project_modal();
            }
            DirectoryPickerTarget::SplitModalBrowseDir {
                direction,
                harness_idx,
                preset_idx,
            } => {
                self.modal = Some(ActiveModal::SplitWithProject(Box::new(
                    SplitWithProjectState {
                        direction: *direction,
                        project_idx: 0,
                        custom_dir: None,
                        harness_idx: *harness_idx,
                        preset_idx: *preset_idx,
                        status_msg: None,
                    },
                )));
            }
            DirectoryPickerTarget::WorkspaceWizardBrowseDir(wiz) => {
                self.modal = Some(ActiveModal::WorkspaceWizard(wiz.clone()));
            }
            _ => {}
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        if let Some(ActiveModal::DirectoryPicker(picker)) = &mut self.modal {
            if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                if let Some(bar_rect) = picker.path_bar_rect {
                    if rect_contains(bar_rect, mouse.column, mouse.row) {
                        picker.focus = DirectoryPickerFocus::PathBar;
                        return;
                    }
                }
                if let Some(list_rect) = picker.list_rect {
                    if rect_contains(list_rect, mouse.column, mouse.row) {
                        picker.focus = DirectoryPickerFocus::BrowserList;
                        let rel_row = mouse.row.saturating_sub(list_rect.y + 1) as usize;
                        if rel_row < picker.items.len() {
                            if picker.selected_idx == rel_row {
                                if let Some(picked) = picker.activate_selected() {
                                    let target = picker.target.clone();
                                    self.modal = None;
                                    self.apply_picked_directory(target, picked);
                                }
                            } else {
                                picker.selected_idx = rel_row;
                            }
                        }
                        return;
                    }
                }
            }
            return;
        }

        if let Some(ActiveModal::WorkspaceWizard(_)) = &self.modal {
            if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                if let Some(ActiveModal::WorkspaceWizard(mut wiz)) = self.modal.take() {
                    if wiz.step == WorkspaceWizardStep::Panes {
                        if let Some((pane_idx, _)) = wiz
                            .pane_tab_rects
                            .iter()
                            .find(|(_, r)| rect_contains(*r, mouse.column, mouse.row))
                            .copied()
                        {
                            wiz.active_pane = pane_idx;
                            wiz.editing_extra_args = false;
                            wiz.status_msg = None;
                            self.sync_wizard_project_cursor(&mut wiz);
                        }
                    }
                    self.modal = Some(ActiveModal::WorkspaceWizard(wiz));
                }
            }
            return;
        }

        if self.modal.is_some() {
            return;
        }

        if self.screen == AppScreen::Onboarding {
            if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                self.handle_onboarding_mouse(mouse.column, mouse.row);
            }
            return;
        }

        if self.screen == AppScreen::Cockpit {
            self.handle_cockpit_mouse(mouse);
            return;
        }

        if self.screen != AppScreen::Workspace {
            return;
        }

        if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Middle)) {
            for (tab_idx, rect) in self.workspace_ui.tab_rects.clone() {
                if rect_contains(rect, mouse.column, mouse.row) {
                    self.close_tab_at(tab_idx);
                    return;
                }
            }
        }

        if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            if let Some(sb_rect) = self.workspace_ui.sidebar_button_rect {
                if rect_contains(sb_rect, mouse.column, mouse.row) {
                    self.toggle_sidebar();
                    return;
                }
            }
            for (tab_idx, close_rect) in self.workspace_ui.tab_close_rects.clone() {
                if rect_contains(close_rect, mouse.column, mouse.row) {
                    self.close_tab_at(tab_idx);
                    return;
                }
            }
            if let Some(plus_rect) = self.workspace_ui.new_tab_button_rect {
                if rect_contains(plus_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::NewTab);
                    return;
                }
            }
            if let Some(split_rect) = self.workspace_ui.split_button_rect {
                if rect_contains(split_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::SplitVertical);
                    return;
                }
            }
            if let Some(save_rect) = self.workspace_ui.save_ws_button_rect {
                if rect_contains(save_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::SaveWorkspace);
                    return;
                }
            }
            if let Some(palette_rect) = self.workspace_ui.palette_button_rect {
                if rect_contains(palette_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::OpenCommandPalette);
                    return;
                }
            }
            if let Some(settings_rect) = self.workspace_ui.settings_button_rect {
                if rect_contains(settings_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::OpenSettings);
                    return;
                }
            }
            if let Some(quit_rect) = self.workspace_ui.quit_button_rect {
                if rect_contains(quit_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::Quit);
                    return;
                }
            }
            if let Some(setup_rect) = self.workspace_ui.setup_button_rect {
                if rect_contains(setup_rect, mouse.column, mouse.row) {
                    self.onboarding.step = OnboardingStep::Folders;
                    self.onboarding.path_status = detect_current_exe_path_status();
                    self.onboarding.status_msg = None;
                    self.screen = AppScreen::Onboarding;
                    return;
                }
            }
            if let Some(cockpit_rect) = self.workspace_ui.cockpit_button_rect {
                if rect_contains(cockpit_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::OpenCockpit);
                    return;
                }
            }
            if let Some(help_rect) = self.workspace_ui.help_button_rect {
                if rect_contains(help_rect, mouse.column, mouse.row) {
                    self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
                    return;
                }
            }
            if let Some(upd_rect) = self.workspace_ui.update_button_rect {
                if rect_contains(upd_rect, mouse.column, mouse.row) {
                    self.open_update_check_modal();
                    return;
                }
            }
            for (tab_idx, rect) in &self.workspace_ui.tab_rects {
                if rect_contains(*rect, mouse.column, mouse.row) {
                    self.workspaces.active_tab_idx = *tab_idx;
                    self.workspace_ui.sidebar_focused = false;
                    self.sync_pane_sizes();
                    return;
                }
            }
            if let Some(sb_area) = self.workspace_ui.sidebar_area {
                if rect_contains(sb_area, mouse.column, mouse.row) {
                    self.handle_sidebar_mouse(mouse.column, mouse.row);
                    return;
                }
            }
            for (sess_id, rect) in &self.workspace_ui.pane_rects {
                if rect_contains(*rect, mouse.column, mouse.row) {
                    self.workspace_ui.sidebar_focused = false;
                    if let Some(tab) = self.workspaces.active_tab_mut() {
                        tab.focused_session_id = sess_id.clone();
                    }
                    break;
                }
            }
            // Ctrl+Click on an http(s) link inside a pane opens it in the
            // OS browser and consumes the gesture; other Ctrl+Clicks fall
            // through to normal routing below.
            if mouse.modifiers.contains(KeyModifiers::CONTROL) {
                for (sess_id, rect) in &self.workspace_ui.pane_rects {
                    if !rect_contains(*rect, mouse.column, mouse.row) {
                        continue;
                    }
                    let rel_row = mouse.row.saturating_sub(rect.y);
                    let rel_col = mouse.column.saturating_sub(rect.x);
                    let url = self.pool.get(sess_id).and_then(|s| {
                        s.parser
                            .lock()
                            .ok()
                            .and_then(|p| url_at_cell(p.screen(), rel_row, rel_col))
                    });
                    if let Some(url) = url {
                        match (self.url_opener)(&url) {
                            Ok(()) => {
                                self.workspace_ui.toast = Some(format!("Opened {url}"));
                            }
                            Err(_) => {
                                self.workspace_ui.toast =
                                    Some(format!("Couldn't open link: {url}"));
                            }
                        }
                        return;
                    }
                    break;
                }
            }
            // Right-border scrollbar track: focus the pane, jump to the
            // clicked position, and start a drag-scroll. The track sits
            // outside the content rect, so child mouse apps never see it.
            for (sess_id, rect) in &self.workspace_ui.pane_rects {
                let sb_x = rect.x.saturating_add(rect.width);
                if mouse.column == sb_x
                    && mouse.row >= rect.y
                    && mouse.row < rect.y.saturating_add(rect.height)
                {
                    self.workspace_ui.sidebar_focused = false;
                    if let Some(tab) = self.workspaces.active_tab_mut() {
                        tab.focused_session_id = sess_id.clone();
                    }
                    if let Some(session) = self.pool.get(sess_id) {
                        let row = mouse.row.saturating_sub(rect.y) as usize;
                        let off = scrollbar_offset_for_row(
                            rect.height as usize,
                            session.scrollback_max(),
                            row,
                        );
                        session.set_scrollback(off);
                    }
                    self.workspace_ui.scrollbar_drag = Some(sess_id.clone());
                    return;
                }
            }
        }

        // Scrollbar drag-scrub: row-only tracking, consumed so the child
        // pty never receives spurious drags mid-gesture.
        if matches!(mouse.kind, MouseEventKind::Drag(MouseButton::Left)) {
            if let Some(drag_id) = self.workspace_ui.scrollbar_drag.clone() {
                let drag_rect = self
                    .workspace_ui
                    .pane_rects
                    .iter()
                    .find(|(id, _)| *id == drag_id)
                    .map(|(_, r)| *r);
                if let Some(rect) = drag_rect {
                    if let Some(session) = self.pool.get(&drag_id) {
                        let row = (mouse.row.saturating_sub(rect.y) as usize)
                            .min(rect.height.saturating_sub(1) as usize);
                        let off = scrollbar_offset_for_row(
                            rect.height as usize,
                            session.scrollback_max(),
                            row,
                        );
                        session.set_scrollback(off);
                    }
                } else {
                    self.workspace_ui.scrollbar_drag = None;
                }
                return;
            }
        }

        // Ending a scrollbar drag consumes the release; anything else must
        // still reach the child (click completion) and host handlers below.
        if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left))
            && self.workspace_ui.scrollbar_drag.take().is_some()
        {
            return;
        }

        if matches!(
            mouse.kind,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) && self
            .workspace_ui
            .sidebar_area
            .is_some_and(|r| rect_contains(r, mouse.column, mouse.row))
        {
            let is_down = mouse.kind == MouseEventKind::ScrollDown;
            if self
                .workspace_ui
                .sidebar_workspaces_area
                .is_some_and(|r| rect_contains(r, mouse.column, mouse.row))
            {
                let ws_len = WorkspaceManager::list_named_workspaces(&self.paths).len();
                self.workspace_ui.selected_workspace_idx = if is_down {
                    (self.workspace_ui.selected_workspace_idx + 1).min(ws_len)
                } else {
                    self.workspace_ui.selected_workspace_idx.saturating_sub(1)
                };
            } else {
                let sess_len = self.pool.ordered_sessions().len();
                self.workspace_ui.selected_session_idx = if is_down {
                    (self.workspace_ui.selected_session_idx + 1).min(sess_len.saturating_sub(1))
                } else {
                    self.workspace_ui.selected_session_idx.saturating_sub(1)
                };
            }
            return;
        }

        // Route wheel scrolling & mouse events to the pane under the pointer.
        for (sess_id, rect) in &self.workspace_ui.pane_rects {
            if rect_contains(*rect, mouse.column, mouse.row) {
                let (mode, alt_screen, app_cursor) = self
                    .pool
                    .get(sess_id)
                    .map(|s| s.mouse_scroll_context())
                    .unwrap_or((vt100::MouseProtocolMode::None, false, false));
                let is_scroll = matches!(
                    mouse.kind,
                    MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                );
                let force_host_scroll =
                    is_scroll && mouse.modifiers.contains(KeyModifiers::SHIFT) && !alt_screen;

                if !force_host_scroll && !matches!(mode, vt100::MouseProtocolMode::None) {
                    if let Some(bytes) = mouse_event_to_pty_bytes(mouse, *rect, mode) {
                        let _ = self.pool.write_input(sess_id, &bytes);
                    }
                } else if is_scroll {
                    if !alt_screen {
                        if let Some(session) = self.pool.get(sess_id) {
                            match mouse.kind {
                                MouseEventKind::ScrollUp => {
                                    session.scroll_up(3);
                                }
                                MouseEventKind::ScrollDown => {
                                    session.scroll_down(3);
                                }
                                _ => {}
                            }
                        }
                    } else {
                        let unit: &[u8] = match mouse.kind {
                            MouseEventKind::ScrollUp => {
                                if app_cursor {
                                    b"\x1bOA"
                                } else {
                                    b"\x1b[A"
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if app_cursor {
                                    b"\x1bOB"
                                } else {
                                    b"\x1b[B"
                                }
                            }
                            _ => b"",
                        };
                        if !unit.is_empty() {
                            let mut seq = Vec::with_capacity(unit.len() * 3);
                            for _ in 0..3 {
                                seq.extend_from_slice(unit);
                            }
                            let _ = self.pool.write_input(sess_id, &seq);
                        }
                    }
                }
                break;
            }
        }
    }

    fn handle_onboarding_mouse(&mut self, col: u16, row: u16) {
        if self
            .onboarding
            .launcher_nav_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.finish_onboarding();
            return;
        }
        if self
            .onboarding
            .workspace_nav_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            if !self.workspaces.tabs.is_empty() {
                self.enter_workspace_screen();
            } else {
                self.onboarding.status_msg =
                    Some("No live sessions yet; open Launcher to start a workspace.".to_string());
            }
            return;
        }
        if self
            .onboarding
            .update_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            if self.update_available.is_some() {
                self.start_in_place_update();
            } else {
                self.open_update_check_modal();
            }
            return;
        }
        for (idx, rect_opt) in self.onboarding.header_step_rects.iter().enumerate() {
            if rect_opt.is_some_and(|r| rect_contains(r, col, row)) {
                self.onboarding.step = match idx {
                    0 => OnboardingStep::Folders,
                    1 => OnboardingStep::DefaultHarness,
                    _ => OnboardingStep::Ready,
                };
                self.onboarding.selected_idx = 0;
                self.onboarding.status_msg = None;
                return;
            }
        }
        if self
            .onboarding
            .header_guide_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
            return;
        }
        if self
            .onboarding
            .quit_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.should_quit = true;
            return;
        }
        if self.onboarding.step == OnboardingStep::Folders {
            if let Some((idx, _)) = self
                .onboarding
                .folder_row_rects
                .iter()
                .find(|(_, r)| rect_contains(*r, col, row))
                .copied()
            {
                self.onboarding.selected_idx = idx;
                self.toggle_onboarding_folder_at(idx);
                return;
            }
            if self
                .onboarding
                .add_folder_btn_rect
                .is_some_and(|r| rect_contains(r, col, row))
            {
                let seed = self
                    .config
                    .parent_folders
                    .last()
                    .or_else(|| self.onboarding.suggested_folders.first())
                    .cloned()
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                self.onboarding.status_msg = None;
                self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                    DirectoryPickerState::open(
                        "Add Parent Folder",
                        &seed,
                        DirectoryPickerTarget::OnboardingParentFolder,
                    ),
                )));
                return;
            }
        }
        if self.onboarding.step == OnboardingStep::DefaultHarness {
            if let Some((idx, _)) = self
                .onboarding
                .harness_row_rects
                .iter()
                .find(|(_, r)| rect_contains(*r, col, row))
                .copied()
            {
                self.onboarding.harness_idx = idx;
                if let Some(h) = self.installed_harnesses.get(idx) {
                    self.config.default_harness = Some(h.def.id.clone());
                }
                return;
            }
        }
        if self
            .onboarding
            .primary_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.advance_onboarding_step();
            return;
        }
        if self
            .onboarding
            .path_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            let msg = self.handle_add_to_path_action();
            self.onboarding.status_msg = Some(msg);
            return;
        }
        if self
            .onboarding
            .guide_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
        }
    }

    fn handle_cockpit_mouse(&mut self, mouse: MouseEvent) {
        let col = mouse.column;
        let row = mouse.row;
        match mouse.kind {
            MouseEventKind::ScrollUp => {
                self.cockpit.selected_project_idx =
                    self.cockpit.selected_project_idx.saturating_sub(1);
                self.sync_active_cockpit_pane_for_selection();
                return;
            }
            MouseEventKind::ScrollDown => {
                let filtered_len =
                    filter_projects(&self.projects, &self.cockpit.search_query).len();
                if self.cockpit.selected_project_idx + 1 < filtered_len {
                    self.cockpit.selected_project_idx += 1;
                    self.sync_active_cockpit_pane_for_selection();
                }
                return;
            }
            MouseEventKind::Down(MouseButton::Left) => {}
            _ => return,
        }

        if self
            .cockpit
            .setup_nav_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.onboarding.step = OnboardingStep::Folders;
            self.onboarding.path_status = detect_current_exe_path_status();
            self.onboarding.status_msg = None;
            self.screen = AppScreen::Onboarding;
            return;
        }
        if self
            .cockpit
            .workspace_nav_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            if !self.workspaces.tabs.is_empty() {
                self.enter_workspace_screen();
            } else {
                self.cockpit.status_msg = Some(
                    "No live sessions yet; click [Launch (Enter)] or [Resume (R)] to enter Workspace."
                        .to_string(),
                );
            }
            return;
        }
        if self
            .cockpit
            .update_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            if self.update_available.is_some() {
                self.start_in_place_update();
            } else {
                self.open_update_check_modal();
            }
            return;
        }
        if self
            .cockpit
            .resume_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            if let Err(err) = self.resume_last_session() {
                self.cockpit.status_msg = Some(format!("Resume failed: {}", err));
            }
            return;
        }
        if self
            .cockpit
            .new_project_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.open_new_project_modal();
            return;
        }
        if self
            .cockpit
            .folders_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.modal = Some(ActiveModal::ManageFolders {
                section: 0,
                selected_idx: 0,
                return_to_settings: false,
                status_msg: None,
            });
            return;
        }
        if self
            .cockpit
            .workspaces_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.modal = Some(ActiveModal::WorkspacesLauncher(Box::default()));
            return;
        }
        if self
            .cockpit
            .settings_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.modal = Some(ActiveModal::Settings { selected_row: 0 });
            return;
        }
        if self
            .cockpit
            .guide_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
            return;
        }
        if self
            .cockpit
            .quit_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.should_quit = true;
            return;
        }
        if self
            .cockpit
            .search_box_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.cockpit.search_active = true;
            return;
        }
        if let Some((idx, _)) = self
            .cockpit
            .project_row_rects
            .iter()
            .find(|(_, r)| rect_contains(*r, col, row))
            .copied()
        {
            self.cockpit.search_active = false;
            self.cockpit.selected_project_idx = idx;
            self.sync_active_cockpit_pane_for_selection();
            return;
        }
        if let Some(r1) = self.cockpit.pane1_card_rect {
            if rect_contains(r1, col, row) {
                self.set_cockpit_editing_pane(0);
                return;
            }
        }
        if let Some(r2) = self.cockpit.pane2_card_rect {
            if rect_contains(r2, col, row) {
                self.set_cockpit_editing_pane(1);
                return;
            }
        }
        if self
            .cockpit
            .launch_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            if let Err(err) = self.launch_selected_cockpit_project() {
                self.cockpit.status_msg = Some(format!("Launch failed: {}", err));
            }
            return;
        }
        if self
            .cockpit
            .toggle_split_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.cycle_cockpit_layout_recipe();
            return;
        }
        if self
            .cockpit
            .new_ws_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.open_workspace_wizard(false);
        }
    }

    fn activate_sidebar_session(&mut self, idx: usize) {
        if let Some(sess) = self.pool.ordered_sessions().get(idx) {
            let id = sess.id.clone();
            let title = sess.title.clone();
            if !self.workspaces.focus_session(&id) {
                // A live agent hidden in another workspace is revealed by
                // switching to it, not duplicated into the current view.
                if let Some(ws_name) = self.workspaces.shelved_workspace_for_session(&id) {
                    self.workspaces.shelve_active_view();
                    if self.workspaces.restore_shelved(&ws_name) {
                        self.workspaces.active_workspace_name = Some(ws_name.clone());
                        self.workspaces.focus_session(&id);
                        self.workspace_ui.sidebar_focused = false;
                        self.workspace_ui.toast =
                            Some(format!("Switched to workspace '{}'", ws_name));
                        self.sync_pane_sizes();
                        self.persist_last_session();
                        return;
                    }
                }
                self.workspaces.unpark_to_new_tab(id, title);
                self.sync_pane_sizes();
            }
            self.workspace_ui.sidebar_focused = false;
            self.persist_last_session();
        }
    }

    fn swap_to_sidebar_workspace(&mut self, idx: usize) {
        if idx == 0 {
            if let Err(err) = self.resume_last_session() {
                self.workspace_ui.toast = Some(format!("Swap failed: {}", err));
            } else {
                self.workspace_ui.sidebar_focused = false;
            }
            return;
        }
        let ws_list = WorkspaceManager::list_named_workspaces(&self.paths);
        if let Some((_, _, snap)) = ws_list.get(idx - 1) {
            if self.workspaces.is_active_workspace_name(&snap.name) {
                self.workspace_ui.toast =
                    Some(format!("Workspace '{}' is already active.", snap.name));
                return;
            }
            match self.apply_snapshot(snap.clone(), false) {
                Ok(()) => {
                    self.workspace_ui.toast =
                        Some(format!("Switched to workspace '{}'", snap.name));
                    self.workspace_ui.sidebar_focused = false;
                }
                Err(err) => {
                    self.workspace_ui.toast = Some(format!("Swap failed: {}", err));
                }
            }
        }
    }

    fn add_sidebar_workspace(&mut self, idx: usize) {
        if idx == 0 {
            self.workspace_ui.toast =
                Some("Highlight a different saved workspace to add its tabs.".to_string());
            return;
        }
        let ws_list = WorkspaceManager::list_named_workspaces(&self.paths);
        if let Some((_, _, snap)) = ws_list.get(idx - 1) {
            if self.workspaces.is_active_workspace_name(&snap.name) {
                self.workspace_ui.toast = Some(format!(
                    "Workspace '{}' is already active; highlight a different workspace to add.",
                    snap.name
                ));
            } else if let Err(err) = self.apply_snapshot(snap.clone(), true) {
                self.workspace_ui.toast = Some(format!("Add failed: {}", err));
            } else {
                self.workspace_ui.toast =
                    Some(format!("Added tabs from workspace '{}'", snap.name));
                self.workspace_ui.sidebar_focused = false;
            }
        }
    }

    fn toggle_park_sidebar_session(&mut self, idx: usize) {
        let Some((id, title)) = self
            .pool
            .ordered_sessions()
            .get(idx)
            .map(|s| (s.id.clone(), s.title.clone()))
        else {
            return;
        };
        let is_parked = self.workspaces.parked_session_ids.iter().any(|p| p == &id);
        if is_parked {
            self.workspaces.unpark_to_new_tab(id, title.clone());
            self.workspaces.dirty_since_save = true;
            self.workspace_ui.toast = Some(format!("Opened parked session '{}'", title));
            self.workspace_ui.sidebar_focused = false;
        } else if self.workspaces.park_session(&id) {
            self.workspaces.dirty_since_save = true;
            self.workspace_ui.toast = Some(format!("Parked session '{}'", title));
        }
        self.sync_pane_sizes();
        self.persist_last_session();
    }

    fn kill_sidebar_session(&mut self, idx: usize) {
        let Some((id, title)) = self
            .pool
            .ordered_sessions()
            .get(idx)
            .map(|s| (s.id.clone(), s.title.clone()))
        else {
            return;
        };
        self.workspaces.remove_session_references(&id);
        self.pool.kill_session(&id);
        let remaining = self.pool.ordered_sessions().len();
        self.workspace_ui.selected_session_idx = self
            .workspace_ui
            .selected_session_idx
            .min(remaining.saturating_sub(1));
        self.workspaces.dirty_since_save = true;
        self.sync_pane_sizes();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!("Killed session '{}'", title));
    }

    fn restart_sidebar_session(&mut self, idx: usize) {
        let Some(spec) = self.pool.ordered_sessions().get(idx).map(|s| {
            (
                s.id.clone(),
                s.title.clone(),
                s.project_dir.clone(),
                s.harness_id.clone(),
                s.preset_name.clone(),
                s.extra_args.clone(),
            )
        }) else {
            return;
        };
        let (old_id, title, project_dir, harness_id, preset_name, extra_args) = spec;
        match self.spawn_project_session(&project_dir, &harness_id, &preset_name, extra_args) {
            Ok(new_id) => {
                self.workspaces.replace_session_id(&old_id, &new_id);
                self.pool.kill_session(&old_id);
                self.sync_pane_sizes();
                self.persist_last_session();
                self.workspace_ui.toast =
                    Some(format!("Restarted session '{}' ({})", title, harness_id));
            }
            Err(err) => {
                self.workspace_ui.toast = Some(format!("Restart failed: {}", err));
            }
        }
    }

    fn clean_exited_sessions(&mut self) {
        let exited: Vec<String> = self
            .pool
            .ordered_sessions()
            .into_iter()
            .filter(|s| matches!(s.status, crate::session::SessionStatus::Exited(_)))
            .map(|s| s.id.clone())
            .collect();
        if exited.is_empty() {
            self.workspace_ui.toast = Some("No exited sessions to clean.".to_string());
            return;
        }
        let count = exited.len();
        for id in exited {
            self.workspaces.remove_session_references(&id);
            self.pool.kill_session(&id);
        }
        let remaining = self.pool.ordered_sessions().len();
        self.workspace_ui.selected_session_idx = self
            .workspace_ui
            .selected_session_idx
            .min(remaining.saturating_sub(1));
        self.workspaces.dirty_since_save = true;
        self.sync_pane_sizes();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!("Cleaned {} exited session(s)", count));
    }

    fn dock_sidebar_session_as_split(&mut self, idx: usize) {
        let Some((id, title)) = self
            .pool
            .ordered_sessions()
            .get(idx)
            .map(|s| (s.id.clone(), s.title.clone()))
        else {
            return;
        };
        if !self.workspaces.parked_session_ids.iter().any(|p| p == &id) {
            self.workspace_ui.toast =
                Some("Park a session [P] first to dock it as a split pane.".to_string());
            return;
        }
        let docked = if let Some(tab) = self.workspaces.active_tab_mut() {
            let focused = tab.focused_session_id.clone();
            if tab
                .root
                .split_leaf(&focused, SplitDirection::Vertical, 50, id.clone())
            {
                tab.focused_session_id = id.clone();
                true
            } else {
                false
            }
        } else {
            self.workspaces.unpark_to_new_tab(id.clone(), title.clone());
            self.workspaces.dirty_since_save = true;
            self.workspace_ui.sidebar_focused = false;
            self.sync_pane_sizes();
            self.persist_last_session();
            self.workspace_ui.toast = Some(format!("Opened parked session '{}'", title));
            return;
        };
        if docked {
            self.workspaces.parked_session_ids.retain(|p| p != &id);
            self.workspaces.dirty_since_save = true;
            self.workspace_ui.sidebar_focused = false;
            self.sync_pane_sizes();
            self.persist_last_session();
            self.workspace_ui.toast = Some(format!("Docked '{}' as split pane", title));
        }
    }

    fn handle_sidebar_mouse(&mut self, col: u16, row: u16) {
        if self
            .workspace_ui
            .sidebar_sess_park_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            let idx = self.workspace_ui.selected_session_idx;
            self.toggle_park_sidebar_session(idx);
            return;
        }
        if self
            .workspace_ui
            .sidebar_sess_restart_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            let idx = self.workspace_ui.selected_session_idx;
            self.restart_sidebar_session(idx);
            return;
        }
        if self
            .workspace_ui
            .sidebar_sess_kill_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            let idx = self.workspace_ui.selected_session_idx;
            self.kill_sidebar_session(idx);
            return;
        }
        if self
            .workspace_ui
            .sidebar_sess_clean_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.clean_exited_sessions();
            return;
        }
        if self
            .workspace_ui
            .sidebar_ws_save_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.execute_action(Action::SaveWorkspace);
            return;
        }
        if self
            .workspace_ui
            .sidebar_ws_swap_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            let idx = self.workspace_ui.selected_workspace_idx;
            self.swap_to_sidebar_workspace(idx);
            return;
        }
        if self
            .workspace_ui
            .sidebar_ws_add_btn_rect
            .is_some_and(|r| rect_contains(r, col, row))
        {
            let idx = self.workspace_ui.selected_workspace_idx;
            self.add_sidebar_workspace(idx);
            return;
        }
        if let Some((idx, _)) = self
            .workspace_ui
            .sidebar_session_row_rects
            .iter()
            .find(|(_, r)| rect_contains(*r, col, row))
            .copied()
        {
            self.workspace_ui.sidebar_section = SidebarFocus::Sessions;
            self.workspace_ui.selected_session_idx = idx;
            self.activate_sidebar_session(idx);
            return;
        }
        if let Some((idx, _)) = self
            .workspace_ui
            .sidebar_workspace_row_rects
            .iter()
            .find(|(_, r)| rect_contains(*r, col, row))
            .copied()
        {
            let already_highlighted = self.workspace_ui.sidebar_focused
                && self.workspace_ui.sidebar_section == SidebarFocus::Workspaces
                && self.workspace_ui.selected_workspace_idx == idx;
            self.workspace_ui.sidebar_focused = true;
            self.workspace_ui.sidebar_section = SidebarFocus::Workspaces;
            self.workspace_ui.selected_workspace_idx = idx;
            if already_highlighted {
                self.swap_to_sidebar_workspace(idx);
            } else if idx == 0 {
                self.workspace_ui.toast = Some(
                    "Selected Last Session; click again, click [Swap], or press Enter to load."
                        .to_string(),
                );
            } else {
                let ws_list = WorkspaceManager::list_named_workspaces(&self.paths);
                if let Some((_, _, snap)) = ws_list.get(idx - 1) {
                    if !self.workspaces.is_active_workspace_name(&snap.name) {
                        self.workspace_ui.toast = Some(format!(
                            "Click again, click [Swap], or press Enter to switch to '{}'",
                            snap.name
                        ));
                    } else {
                        self.workspace_ui.toast = None;
                    }
                }
            }
            return;
        }
        self.workspace_ui.sidebar_focused = true;
        if self
            .workspace_ui
            .sidebar_workspaces_area
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.workspace_ui.sidebar_section = SidebarFocus::Workspaces;
        } else if self
            .workspace_ui
            .sidebar_sessions_area
            .is_some_and(|r| rect_contains(r, col, row))
        {
            self.workspace_ui.sidebar_section = SidebarFocus::Sessions;
        }
    }

    fn toggle_sidebar(&mut self) {
        self.workspace_ui.sidebar_open = !self.workspace_ui.sidebar_open;
        self.workspace_ui.sidebar_focused = self.workspace_ui.sidebar_open;
        self.config.sidebar_open = self.workspace_ui.sidebar_open;
        if let Err(err) = self.config.save(&self.paths) {
            self.workspace_ui.toast = Some(format!("Failed to save config: {}", err));
        }
        self.sync_pane_sizes();
    }

    pub fn execute_action(&mut self, action: Action) {
        match action {
            Action::Quit => self.should_quit = true,
            Action::ToggleSidebar => self.toggle_sidebar(),
            Action::ToggleBottomBar => {
                self.config.show_bottom_bar = !self.config.show_bottom_bar;
                let _ = self.config.save(&self.paths);
                self.sync_pane_sizes();
            }
            Action::OpenCockpit => {
                self.projects = discover_projects(&self.config);
                self.cockpit.has_last_session = WorkspaceManager::load_last_session(&self.paths)
                    .map(|s| !s.tabs.is_empty())
                    .unwrap_or(false);
                self.screen = AppScreen::Cockpit;
            }
            Action::OpenSettings => {
                self.modal = Some(ActiveModal::Settings { selected_row: 0 });
            }
            Action::OpenCommandPalette => {
                self.modal = Some(ActiveModal::CommandPalette {
                    query: String::new(),
                    selected_idx: 0,
                });
            }
            Action::SaveWorkspace => {
                self.modal = Some(ActiveModal::SaveWorkspace {
                    name_input: self
                        .workspaces
                        .active_workspace_name
                        .clone()
                        .unwrap_or_default(),
                });
            }
            Action::SwapHarness => {
                self.modal = Some(ActiveModal::SwapHarness { selected_idx: 0 });
            }
            Action::SplitVertical => {
                if self.split_focused_pane(SplitDirection::Vertical).is_ok() {
                    self.workspaces.dirty_since_save = true;
                }
            }
            Action::SplitHorizontal => {
                if self.split_focused_pane(SplitDirection::Horizontal).is_ok() {
                    self.workspaces.dirty_since_save = true;
                }
            }
            Action::ResizePaneGrow => self.resize_focused_pane(5),
            Action::ResizePaneShrink => self.resize_focused_pane(-5),
            Action::NewTab => {
                if self.spawn_new_default_tab().is_ok() {
                    self.workspaces.dirty_since_save = true;
                }
            }
            Action::ClosePane => {
                if let Some(focused) = self.workspaces.focused_session_id().map(str::to_string) {
                    self.workspaces.remove_session_references(&focused);
                    self.pool.kill_session(&focused);
                    self.workspaces.dirty_since_save = true;
                    self.sync_pane_sizes();
                    self.persist_last_session();
                }
            }
            Action::CloseTab => {
                let idx = self.workspaces.active_tab_idx;
                self.close_tab_at(idx);
            }
            Action::FocusNextPane => {
                if let Some(tab) = self.workspaces.active_tab_mut() {
                    tab.next_pane();
                }
            }
            Action::FocusPrevPane => {
                if let Some(tab) = self.workspaces.active_tab_mut() {
                    tab.prev_pane();
                }
            }
            Action::JumpTab(idx) => {
                if idx < self.workspaces.tabs.len() {
                    self.workspaces.active_tab_idx = idx;
                    self.sync_pane_sizes();
                }
            }
            Action::NextTab => {
                if !self.workspaces.tabs.is_empty() {
                    self.workspaces.active_tab_idx =
                        (self.workspaces.active_tab_idx + 1) % self.workspaces.tabs.len();
                    self.sync_pane_sizes();
                }
            }
            Action::PrevTab => {
                if !self.workspaces.tabs.is_empty() {
                    self.workspaces.active_tab_idx = self
                        .workspaces
                        .active_tab_idx
                        .checked_sub(1)
                        .unwrap_or(self.workspaces.tabs.len() - 1);
                    self.sync_pane_sizes();
                }
            }
            Action::ParkSession => {
                if let Some(focused) = self.workspaces.focused_session_id().map(str::to_string) {
                    self.workspaces.park_session(&focused);
                    self.workspaces.dirty_since_save = true;
                    self.sync_pane_sizes();
                    self.persist_last_session();
                    self.workspace_ui.toast = Some(format!("Parked session {}", focused));
                }
            }
            Action::SmartPaste => self.perform_smart_paste(),
            Action::TogglePassThrough => {
                self.workspace_ui.toast = Some("Pass-Through active (F12 to exit)".to_string());
            }
        }
    }

    fn resize_focused_pane(&mut self, delta: i16) {
        let Some(tab) = self.workspaces.active_tab_mut() else {
            return;
        };
        let focused = tab.focused_session_id.clone();
        if let Some(pct) = tab.root.resize_pane(&focused, delta) {
            self.sync_pane_sizes();
            self.persist_last_session();
            self.workspace_ui.toast = Some(format!("Pane split: {}/{}", pct, 100 - pct));
        } else {
            self.workspace_ui.toast = Some("Split the pane first to resize".to_string());
        }
    }

    pub fn close_tab_at(&mut self, tab_idx: usize) {
        if tab_idx >= self.workspaces.tabs.len() {
            return;
        }
        let tab = self.workspaces.tabs.remove(tab_idx);
        for id in tab.root.session_ids() {
            self.pool.kill_session(&id);
        }
        if self.workspaces.active_tab_idx >= self.workspaces.tabs.len()
            && !self.workspaces.tabs.is_empty()
        {
            self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        } else if tab_idx < self.workspaces.active_tab_idx {
            self.workspaces.active_tab_idx = self.workspaces.active_tab_idx.saturating_sub(1);
        }
        self.workspaces.dirty_since_save = true;
        self.sync_pane_sizes();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!("Closed tab '{}'", tab.title));
    }

    fn run_palette_command(&mut self, id: &str) {
        match id {
            "cockpit" => self.execute_action(Action::OpenCockpit),
            "workspaces" => {
                self.modal = Some(ActiveModal::WorkspacesLauncher(Box::default()));
            }
            "create_workspace" => self.open_workspace_wizard(false),
            "guide" => {
                self.modal = Some(ActiveModal::QuickGuide { selected_idx: 0 });
            }
            "manage_folders" => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: 0,
                    return_to_settings: false,
                    status_msg: None,
                });
            }
            "open_folder" => {
                let target = if self.screen == AppScreen::Workspace {
                    DirectoryPickerTarget::WorkspaceOpenFolder
                } else {
                    DirectoryPickerTarget::CockpitOpenFolder
                };
                self.open_browse_wd_picker(target);
            }
            "edit_args" => self.open_argument_builder(),
            "new_tab" => self.execute_action(Action::NewTab),
            "close_pane" => self.execute_action(Action::ClosePane),
            "close_tab" => self.execute_action(Action::CloseTab),
            "split_v" => self.execute_action(Action::SplitVertical),
            "split_h" => self.execute_action(Action::SplitHorizontal),
            "resize_grow" => self.execute_action(Action::ResizePaneGrow),
            "resize_shrink" => self.execute_action(Action::ResizePaneShrink),
            "split_v_project" => self.open_split_with_project_modal(SplitDirection::Vertical),
            "split_h_project" => self.open_split_with_project_modal(SplitDirection::Horizontal),
            "smart_paste" => self.execute_action(Action::SmartPaste),
            "save_ws" => self.execute_action(Action::SaveWorkspace),
            "swap_harness" => self.execute_action(Action::SwapHarness),
            "toggle_sidebar" => self.execute_action(Action::ToggleSidebar),
            "settings" => self.execute_action(Action::OpenSettings),
            "self_update" => self.open_update_check_modal(),
            "quit" => self.execute_action(Action::Quit),
            _ => {}
        }
    }

    fn perform_smart_paste(&mut self) {
        let Some(session_id) = self.workspaces.focused_session_id().map(str::to_string) else {
            return;
        };
        let Some(session) = self.pool.get(&session_id) else {
            return;
        };
        let cwd = session.project_dir.clone();
        let harness_def = self.registry.find(&session.harness_id).cloned();

        match extract_clipboard_for_harness(harness_def.as_ref(), &cwd, &self.config, &self.paths) {
            Ok(SmartPasteResult::SavedImage { path, formatted }) => {
                let _ = self.pool.write_paste(&session_id, &formatted);
                self.workspace_ui.toast = Some(format!("Pasted image -> {}", path.display()));
            }
            Ok(SmartPasteResult::FilePath { formatted, .. }) => {
                let _ = self.pool.write_paste(&session_id, &formatted);
                self.workspace_ui.toast = Some(format!("Pasted file ref: {}", formatted));
            }
            Ok(SmartPasteResult::Text(text)) => {
                let _ = self.pool.write_paste(&session_id, &text);
            }
            Ok(SmartPasteResult::Empty) => {
                self.workspace_ui.toast = Some("Clipboard is empty".to_string());
            }
            Err(err) => {
                self.workspace_ui.toast = Some(format!("Clipboard error: {}", err));
            }
        }
    }

    fn sync_active_cockpit_pane_for_selection(&mut self) {
        if self.cockpit.editing_pane == 1 {
            self.sync_cockpit_pane2_for_selection();
        } else {
            self.sync_cockpit_inspector_for_selection();
        }
    }

    fn sync_cockpit_inspector_for_selection(&mut self) {
        if self.cockpit.editing_pane == 1 {
            return;
        }
        let filtered = filter_projects(&self.projects, &self.cockpit.search_query);
        let Some(proj) = filtered
            .get(
                self.cockpit
                    .selected_project_idx
                    .min(filtered.len().saturating_sub(1)),
            )
            .copied()
        else {
            return;
        };

        if let Some((installed_h, preset_name, extra_args)) =
            resolve_default_harness_for_project_with_mru(
                &proj.path,
                &self.config,
                &self.installed_harnesses,
                self.detected_mru_harness.as_deref(),
            )
        {
            if let Some(h_idx) = self
                .installed_harnesses
                .iter()
                .position(|h| h.def.id == installed_h.def.id)
            {
                self.cockpit.selected_harness_idx = h_idx;
                let p_idx = installed_h
                    .def
                    .all_presets()
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(&preset_name))
                    .unwrap_or(0);
                self.cockpit.selected_preset_idx = p_idx;
                self.cockpit.custom_args = if extra_args.is_empty() {
                    None
                } else {
                    Some(extra_args)
                };
            }
        }

        if let Some(mem) = self.config.get_project_harness(&proj.path).cloned() {
            self.cockpit.selected_recipe_idx = mem.recipe.to_index();
            self.cockpit.split_ratio = if mem.recipe == LayoutRecipe::Solo {
                50
            } else {
                mem.split_ratio
                    .unwrap_or_else(|| mem.recipe.default_ratio())
                    .clamp(20, 80)
            };
            self.cockpit.split_direction = mem.split_direction;
            if mem.recipe != LayoutRecipe::Solo {
                if let Some(p2_mem) = mem.pane2 {
                    let harness_idx = p2_mem.harness_id.as_deref().and_then(|id| {
                        self.installed_harnesses
                            .iter()
                            .position(|h| h.def.id.eq_ignore_ascii_case(id))
                    });
                    let preset_idx = harness_idx
                        .and_then(|idx| self.installed_harnesses.get(idx))
                        .map(|h| {
                            h.def
                                .all_presets()
                                .iter()
                                .position(|p| p.name.eq_ignore_ascii_case(&p2_mem.preset_name))
                                .unwrap_or(0)
                        })
                        .unwrap_or(0);
                    self.cockpit.pane2 = Pane2Config {
                        project_dir: p2_mem.project_dir,
                        harness_idx,
                        preset_idx,
                        custom_args: if p2_mem.extra_args.is_empty() {
                            None
                        } else {
                            Some(p2_mem.extra_args)
                        },
                    };
                } else {
                    self.cockpit.pane2 = Pane2Config::default();
                }
            } else {
                self.cockpit.pane2 = Pane2Config::default();
            }
        } else {
            self.cockpit.selected_recipe_idx = LayoutRecipe::Solo.to_index();
            self.cockpit.split_ratio = 50;
            self.cockpit.split_direction = SplitDirection::Vertical;
            self.cockpit.pane2 = Pane2Config::default();
        }
    }

    fn save_current_cockpit_project_config(&mut self) {
        let p1_dir = if self.cockpit.editing_pane == 1 {
            self.cockpit
                .pane1_locked_dir
                .clone()
                .or_else(|| self.selected_cockpit_project_clone().map(|p| p.path))
        } else {
            self.selected_cockpit_project_clone().map(|p| p.path)
        };
        let Some(p1_dir) = p1_dir else {
            return;
        };

        let (harness_id, preset_name, extra_args) = self.resolve_harness_command(
            self.cockpit.selected_harness_idx,
            self.cockpit.selected_preset_idx,
            self.cockpit.custom_args.as_deref(),
        );
        let recipe = self.cockpit.selected_recipe();
        let (split_ratio, pane2) = if recipe == LayoutRecipe::Solo {
            (None, None)
        } else {
            let p2_mem = match self.cockpit.pane2.harness_idx {
                Some(h2_idx) => {
                    let (h2_id, p2_preset, p2_extra) = self.resolve_harness_command(
                        h2_idx,
                        self.cockpit.pane2.preset_idx,
                        self.cockpit.pane2.custom_args.as_deref(),
                    );
                    Pane2Memory {
                        project_dir: self.cockpit.pane2.project_dir.clone(),
                        harness_id: Some(h2_id),
                        preset_name: p2_preset,
                        extra_args: p2_extra,
                    }
                }
                None => Pane2Memory {
                    project_dir: self.cockpit.pane2.project_dir.clone(),
                    harness_id: None,
                    preset_name: String::new(),
                    extra_args: self.cockpit.pane2.custom_args.clone().unwrap_or_default(),
                },
            };
            (Some(self.cockpit.split_ratio.clamp(20, 80)), Some(p2_mem))
        };

        let memory = ProjectHarnessMemory {
            harness_id,
            preset_name,
            extra_args,
            recipe,
            split_ratio,
            split_direction: self.cockpit.split_direction,
            pane2,
            launched_harnesses: Vec::new(),
        };
        self.config.remember_project_cockpit_config(&p1_dir, memory);
        let _ = self.config.save(&self.paths);
    }

    fn sync_pane2_harness_for_path(&mut self, path: &std::path::Path) {
        if let Some((installed_h, preset_name, extra_args)) =
            resolve_default_harness_for_project_with_mru(
                path,
                &self.config,
                &self.installed_harnesses,
                self.detected_mru_harness.as_deref(),
            )
        {
            if let Some(h_idx) = self
                .installed_harnesses
                .iter()
                .position(|h| h.def.id == installed_h.def.id)
            {
                self.cockpit.pane2.harness_idx = Some(h_idx);
                let p_idx = installed_h
                    .def
                    .all_presets()
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(&preset_name))
                    .unwrap_or(0);
                self.cockpit.pane2.preset_idx = p_idx;
                self.cockpit.pane2.custom_args = if extra_args.is_empty() {
                    None
                } else {
                    Some(extra_args)
                };
            }
        }
    }

    fn sync_cockpit_pane2_for_selection(&mut self) {
        let Some(proj) = self.selected_cockpit_project_clone() else {
            return;
        };
        self.cockpit.pane2.project_dir = Some(proj.path.clone());
        self.sync_pane2_harness_for_path(&proj.path);
        self.save_current_cockpit_project_config();
    }

    fn resolve_harness_command(
        &self,
        harness_idx: usize,
        preset_idx: usize,
        custom_args: Option<&[String]>,
    ) -> (String, String, Vec<String>) {
        let harness_id = self
            .installed_harnesses
            .get(harness_idx)
            .map(|h| h.def.id.clone())
            .unwrap_or_else(|| "shell".to_string());
        if let Some(custom) = custom_args {
            (harness_id, "Custom".to_string(), custom.to_vec())
        } else {
            let p_name = self
                .installed_harnesses
                .get(harness_idx)
                .and_then(|h| {
                    let all = h.def.all_presets();
                    all.get(preset_idx % all.len().max(1))
                        .map(|p| p.name.clone())
                })
                .unwrap_or_else(|| "Default".to_string());
            (harness_id, p_name, vec![])
        }
    }

    fn resolve_cockpit_launch_specs(&self) -> Result<CockpitLaunchSpecs> {
        let filtered = filter_projects(&self.projects, &self.cockpit.search_query);
        let selected_entry = filtered
            .get(
                self.cockpit
                    .selected_project_idx
                    .min(filtered.len().saturating_sub(1)),
            )
            .copied();

        let p1_path = if self.cockpit.editing_pane == 1 {
            if let Some(locked) = &self.cockpit.pane1_locked_dir {
                locked.clone()
            } else {
                selected_entry.map(|p| p.path.clone()).unwrap_or_else(|| {
                    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                })
            }
        } else {
            if let Some(entry) = selected_entry {
                if entry.missing {
                    anyhow::bail!(
                        "Directory missing ({}): press C to recreate, E to relink, or D to remove",
                        entry.path.display()
                    );
                }
            }
            selected_entry
                .map(|p| p.path.clone())
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        };

        if !p1_path.is_dir() {
            anyhow::bail!(
                "Directory missing ({}): press C to recreate, E to relink, or D to remove",
                p1_path.display()
            );
        }

        let (h1_id, p1_preset, p1_extra) = self.resolve_harness_command(
            self.cockpit.selected_harness_idx,
            self.cockpit.selected_preset_idx,
            self.cockpit.custom_args.as_deref(),
        );
        let pane1 = SessionSpecSnapshot {
            title: SessionPool::project_label(&p1_path),
            project_dir: p1_path.clone(),
            harness_id: h1_id.clone(),
            preset_name: p1_preset.clone(),
            extra_args: p1_extra.clone(),
        };

        let recipe = self.cockpit.selected_recipe();
        let pane2 = match recipe {
            LayoutRecipe::Solo => None,
            LayoutRecipe::TwinAgents | LayoutRecipe::AgentPlusUtility => {
                let ratio = self.cockpit.split_ratio.clamp(20, 80);
                let direction = self.cockpit.split_direction;
                let p2_path = self
                    .cockpit
                    .pane2
                    .project_dir
                    .clone()
                    .unwrap_or_else(|| p1_path.clone());
                if !p2_path.is_dir() {
                    anyhow::bail!(
                        "Pane 2 directory missing ({}): update Pane 2 WD or press X to reset",
                        p2_path.display()
                    );
                }
                let (h2_id, p2_preset, p2_extra) =
                    if let Some(h2_idx) = self.cockpit.pane2.harness_idx {
                        self.resolve_harness_command(
                            h2_idx,
                            self.cockpit.pane2.preset_idx,
                            self.cockpit.pane2.custom_args.as_deref(),
                        )
                    } else if recipe == LayoutRecipe::TwinAgents {
                        let same_dir = normalize_project_key(&p2_path)
                            .eq_ignore_ascii_case(&normalize_project_key(&p1_path));
                        if same_dir {
                            (
                                h1_id,
                                p1_preset,
                                self.cockpit.pane2.custom_args.clone().unwrap_or(p1_extra),
                            )
                        } else {
                            // Never silently carry Pane 1's Resume preset onto a different/new WD.
                            let saved_p2 = self
                                .config
                                .get_project_harness(&p2_path)
                                .filter(|m| m.harness_id.eq_ignore_ascii_case(&h1_id));
                            let preset = saved_p2
                                .map(|m| m.preset_name.clone())
                                .filter(|p| !p.is_empty())
                                .unwrap_or_else(|| "Default".to_string());
                            let extra = self
                                .cockpit
                                .pane2
                                .custom_args
                                .clone()
                                .or_else(|| saved_p2.map(|m| m.extra_args.clone()))
                                .unwrap_or_default();
                            (h1_id, preset, extra)
                        }
                    } else {
                        (
                            self.default_utility_harness_id(),
                            "Default".to_string(),
                            self.cockpit.pane2.custom_args.clone().unwrap_or_default(),
                        )
                    };
                Some((
                    direction,
                    ratio,
                    SessionSpecSnapshot {
                        title: SessionPool::project_label(&p2_path),
                        project_dir: p2_path,
                        harness_id: h2_id,
                        preset_name: p2_preset,
                        extra_args: p2_extra,
                    },
                ))
            }
        };

        Ok((pane1, pane2))
    }

    fn build_cockpit_workspace_snapshot(&self, name: &str) -> Result<WorkspaceSnapshot> {
        let (pane1, pane2_opt) = self.resolve_cockpit_launch_specs()?;
        let (sessions, root, tab_title) = if let Some((direction, ratio, pane2)) = pane2_opt {
            let title = if normalize_project_key(&pane1.project_dir)
                .eq_ignore_ascii_case(&normalize_project_key(&pane2.project_dir))
            {
                pane1.title.clone()
            } else {
                format!("{} + {}", pane1.title, pane2.title)
            };
            (
                vec![pane1, pane2],
                SnapshotNode::Split {
                    direction,
                    ratio,
                    first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
                    second: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
                },
                title,
            )
        } else {
            let title = pane1.title.clone();
            (vec![pane1], SnapshotNode::Leaf { session_idx: 0 }, title)
        };

        Ok(WorkspaceSnapshot {
            name: name.to_string(),
            active_tab_idx: 0,
            tabs: vec![TabSnapshot {
                title: tab_title,
                root,
                focused_session_idx: 0,
            }],
            parked_session_indices: vec![],
            sessions,
        })
    }

    pub fn save_cockpit_config_as_workspace(&mut self, name: &str) -> Result<()> {
        let snap = self.build_cockpit_workspace_snapshot(name)?;
        WorkspaceManager::save_snapshot_as_named(&self.paths, &snap)
    }

    fn open_split_with_project_modal(&mut self, direction: SplitDirection) {
        self.modal = Some(ActiveModal::SplitWithProject(Box::new(
            SplitWithProjectState {
                direction,
                ..Default::default()
            },
        )));
    }

    fn handle_split_with_project_key(
        &mut self,
        split: &mut SplitWithProjectState,
        key: KeyEvent,
    ) -> bool {
        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return true;
        }
        let len = self.projects.len();
        match key.code {
            KeyCode::Esc => return false,
            KeyCode::Tab => {
                split.direction = match split.direction {
                    SplitDirection::Vertical => SplitDirection::Horizontal,
                    SplitDirection::Horizontal => SplitDirection::Vertical,
                };
            }
            KeyCode::Up => {
                split.custom_dir = None;
                split.project_idx = split.project_idx.saturating_sub(1);
                self.sync_split_modal_harness(split);
            }
            KeyCode::Down => {
                split.custom_dir = None;
                if split.project_idx + 1 < len {
                    split.project_idx += 1;
                    self.sync_split_modal_harness(split);
                }
            }
            KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Right => {
                if !self.installed_harnesses.is_empty() {
                    split.harness_idx = (split.harness_idx + 1) % self.installed_harnesses.len();
                    split.preset_idx = 0;
                }
            }
            KeyCode::Left => {
                if !self.installed_harnesses.is_empty() {
                    split.harness_idx = split
                        .harness_idx
                        .checked_sub(1)
                        .unwrap_or(self.installed_harnesses.len() - 1);
                    split.preset_idx = 0;
                }
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                if let Some(h) = self.installed_harnesses.get(split.harness_idx) {
                    let count = h.def.all_presets().len().max(1);
                    split.preset_idx = (split.preset_idx + 1) % count;
                }
            }
            KeyCode::Char('b') | KeyCode::Char('B') => {
                let seed = split
                    .custom_dir
                    .clone()
                    .or_else(|| self.projects.get(split.project_idx).map(|p| p.path.clone()))
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                    DirectoryPickerState::open(
                        "Pick Working Directory for Split Pane",
                        &seed,
                        DirectoryPickerTarget::SplitModalBrowseDir {
                            direction: split.direction,
                            harness_idx: split.harness_idx,
                            preset_idx: split.preset_idx,
                        },
                    ),
                )));
                return false;
            }
            KeyCode::Enter => {
                let target_dir = split
                    .custom_dir
                    .clone()
                    .or_else(|| self.projects.get(split.project_idx).map(|p| p.path.clone()));
                let Some(dir) = target_dir else {
                    split.status_msg =
                        Some("No directory selected; press [B] to browse.".to_string());
                    return true;
                };
                if !dir.is_dir() {
                    split.status_msg = Some(format!("Directory does not exist: {}", dir.display()));
                    return true;
                }
                let (h_id, p_name, extra) =
                    self.resolve_harness_command(split.harness_idx, split.preset_idx, None);
                if let Err(err) = self.split_focused_pane_with_project(
                    split.direction,
                    dir,
                    &h_id,
                    &p_name,
                    extra,
                ) {
                    split.status_msg = Some(format!("Split failed: {}", err));
                    return true;
                }
                return false;
            }
            _ => {}
        }
        true
    }

    fn sync_split_modal_harness(&self, split: &mut SplitWithProjectState) {
        let Some(proj) = self.projects.get(split.project_idx) else {
            return;
        };
        if let Some((installed_h, preset_name, _)) = resolve_default_harness_for_project_with_mru(
            &proj.path,
            &self.config,
            &self.installed_harnesses,
            self.detected_mru_harness.as_deref(),
        ) {
            if let Some(h_idx) = self
                .installed_harnesses
                .iter()
                .position(|h| h.def.id == installed_h.def.id)
            {
                split.harness_idx = h_idx;
                split.preset_idx = installed_h
                    .def
                    .all_presets()
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(&preset_name))
                    .unwrap_or(0);
            }
        }
    }

    fn split_focused_pane_with_project(
        &mut self,
        direction: SplitDirection,
        dir: PathBuf,
        harness_id: &str,
        preset_name: &str,
        extra_args: Vec<String>,
    ) -> Result<()> {
        self.config.record_recent_project(&dir);
        self.config
            .remember_project_harness(&dir, harness_id, preset_name, extra_args.clone());
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);

        let new_id = self.spawn_project_session(&dir, harness_id, preset_name, extra_args)?;
        if let Some(tab) = self.workspaces.active_tab_mut() {
            let focused_id = tab.focused_session_id.clone();
            if !tab
                .root
                .split_leaf(&focused_id, direction, 50, new_id.clone())
            {
                tab.root = LayoutNode::Leaf {
                    session_id: new_id.clone(),
                };
            }
            tab.focused_session_id = new_id;
        } else {
            let tab_id = self.workspaces.allocate_tab_id();
            self.workspaces.tabs.push(Tab {
                id: tab_id,
                title: SessionPool::project_label(&dir),
                root: LayoutNode::Leaf {
                    session_id: new_id.clone(),
                },
                focused_session_id: new_id,
            });
            self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        }
        self.workspace_ui.sidebar_focused = false;
        self.enter_workspace_screen();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!(
            "Split with {} ({})",
            SessionPool::project_label(&dir),
            harness_id
        ));
        Ok(())
    }

    fn handle_workspaces_launcher_key(
        &mut self,
        ws: &mut WorkspacesLauncherState,
        key: KeyEvent,
    ) -> bool {
        if ws.saving_cockpit {
            match key.code {
                KeyCode::Esc => {
                    ws.saving_cockpit = false;
                    ws.save_name_input.clear();
                    ws.status_msg = None;
                }
                KeyCode::Backspace => {
                    ws.save_name_input.pop();
                }
                KeyCode::Char(c) => {
                    ws.save_name_input.push(c);
                }
                KeyCode::Enter => {
                    let name = ws.save_name_input.trim().to_string();
                    if name.is_empty() {
                        ws.status_msg = Some("Enter a workspace name first.".to_string());
                    } else {
                        let save_res = if self.screen == AppScreen::Workspace
                            && !self.workspaces.tabs.is_empty()
                        {
                            self.workspaces
                                .save_named_workspace(&self.paths, &name, &self.pool)
                        } else {
                            self.save_cockpit_config_as_workspace(&name)
                        };
                        match save_res {
                            Ok(()) => {
                                ws.saving_cockpit = false;
                                ws.save_name_input.clear();
                                ws.status_msg = Some(format!("Saved workspace '{}'", name));
                            }
                            Err(err) => {
                                ws.status_msg = Some(format!("Save failed: {}", err));
                            }
                        }
                    }
                }
                _ => {}
            }
            return true;
        }

        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return true;
        }

        let entries = build_launcher_entries(&self.workspaces, &self.paths);
        match key.code {
            KeyCode::Esc => return false,
            KeyCode::Up => {
                ws.selected_idx = ws.selected_idx.saturating_sub(1);
            }
            KeyCode::Down => {
                if ws.selected_idx + 1 < entries.len() {
                    ws.selected_idx += 1;
                }
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                self.open_workspace_wizard(true);
                return false;
            }
            KeyCode::Char('n') | KeyCode::Char('N') => {
                ws.saving_cockpit = true;
                ws.save_name_input.clear();
                ws.status_msg = None;
            }
            KeyCode::Char('d') | KeyCode::Char('D') => {
                if let Some(LauncherEntry::Named { slug, snap }) = entries.get(ws.selected_idx) {
                    if let Err(err) = WorkspaceManager::delete_named_workspace(&self.paths, slug) {
                        ws.status_msg = Some(format!("Delete failed: {}", err));
                    } else {
                        // Without its file the name is unreachable, so drop
                        // any shelved live view too; its sessions stay alive
                        // in the pool, visible and killable under Sessions.
                        self.workspaces.drop_shelved(&snap.name);
                        ws.selected_idx = ws.selected_idx.saturating_sub(1);
                        ws.status_msg = Some(format!("Deleted workspace '{}'", snap.name));
                    }
                } else {
                    ws.status_msg =
                        Some("Only saved named workspaces can be deleted here.".to_string());
                }
            }
            KeyCode::Char('a') | KeyCode::Char('A') => match entries.get(ws.selected_idx) {
                Some(LauncherEntry::Named { snap, .. }) => {
                    if self.workspaces.tabs.is_empty() {
                        ws.status_msg =
                            Some("No active workspace yet; press Enter to launch.".to_string());
                    } else if self.workspaces.is_active_workspace_name(&snap.name) {
                        ws.status_msg = Some(format!(
                            "Workspace '{}' is already active; highlight a different workspace to add.",
                            snap.name
                        ));
                    } else {
                        match self.apply_snapshot(snap.clone(), true) {
                            Ok(()) => {
                                self.workspace_ui.toast =
                                    Some(format!("Added tabs from workspace '{}'", snap.name));
                                return false;
                            }
                            Err(err) => ws.status_msg = Some(format!("Add failed: {}", err)),
                        }
                    }
                }
                _ => {
                    ws.status_msg =
                        Some("Highlight a different saved workspace to add its tabs.".to_string());
                }
            },
            KeyCode::Enter => match entries.get(ws.selected_idx) {
                Some(LauncherEntry::ActiveTabs { .. }) => {
                    self.enter_workspace_screen();
                    return false;
                }
                Some(LauncherEntry::LastSession(snap))
                | Some(LauncherEntry::Named { snap, .. }) => {
                    match self.apply_snapshot(snap.clone(), false) {
                        Ok(()) => return false,
                        Err(err) => ws.status_msg = Some(format!("Launch failed: {}", err)),
                    }
                }
                None => {
                    ws.status_msg = Some(
                        "No saved workspace yet; press [N] to save current setup.".to_string(),
                    );
                }
            },
            _ => {}
        }
        true
    }

    pub fn open_workspace_wizard(&mut self, return_to_launcher: bool) {
        let mut wiz = WorkspaceWizardState::new(return_to_launcher);
        self.seed_workspace_wizard_panes(&mut wiz);
        self.modal = Some(ActiveModal::WorkspaceWizard(Box::new(wiz)));
    }

    fn seed_workspace_wizard_panes(&self, wiz: &mut WorkspaceWizardState) {
        let mut default_dirs = Vec::new();
        if let Some(selected) = self.selected_cockpit_project_clone() {
            default_dirs.push(selected.path);
        }
        for p in &self.projects {
            let key = normalize_project_key(&p.path);
            if !p.missing
                && !default_dirs
                    .iter()
                    .any(|d| normalize_project_key(d).eq_ignore_ascii_case(&key))
            {
                default_dirs.push(p.path.clone());
            }
        }
        let had_count = wiz.panes.len();
        wiz.ensure_pane_count(&default_dirs, self.cockpit.selected_harness_idx);
        for idx in had_count..wiz.panes.len() {
            self.sync_wizard_pane_harness(wiz, idx);
        }
        self.sync_wizard_project_cursor(wiz);
    }

    fn assign_wizard_pane_from_project_list(
        &self,
        wiz: &mut WorkspaceWizardState,
        pane_idx: usize,
    ) {
        if let Some(proj) = self.projects.get(wiz.project_list_idx) {
            if let Some(pane) = wiz.panes.get_mut(pane_idx) {
                pane.project_dir = Some(proj.path.clone());
            }
            self.sync_wizard_pane_harness(wiz, pane_idx);
        }
    }

    fn sync_wizard_project_cursor(&self, wiz: &mut WorkspaceWizardState) {
        let Some(target) = wiz
            .panes
            .get(wiz.active_pane)
            .and_then(|p| p.project_dir.as_ref())
        else {
            return;
        };
        let key = normalize_project_key(target);
        if let Some(idx) = self
            .projects
            .iter()
            .position(|p| normalize_project_key(&p.path).eq_ignore_ascii_case(&key))
        {
            wiz.project_list_idx = idx;
        }
    }

    fn sync_wizard_pane_harness(&self, wiz: &mut WorkspaceWizardState, pane_idx: usize) {
        let Some(pane) = wiz.panes.get_mut(pane_idx) else {
            return;
        };
        let Some(dir) = pane.project_dir.as_deref() else {
            return;
        };
        let Some((installed_h, preset_name, extra_args)) =
            resolve_default_harness_for_project_with_mru(
                dir,
                &self.config,
                &self.installed_harnesses,
                self.detected_mru_harness.as_deref(),
            )
        else {
            return;
        };
        if let Some(h_idx) = self
            .installed_harnesses
            .iter()
            .position(|h| h.def.id == installed_h.def.id)
        {
            pane.harness_idx = h_idx;
            pane.preset_idx = installed_h
                .def
                .all_presets()
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(&preset_name))
                .unwrap_or(0);
            if pane.extra_args_input.is_empty() && !extra_args.is_empty() {
                pane.extra_args_input = extra_args.join(" ");
            }
        }
    }

    fn close_workspace_wizard(&mut self, return_to_launcher: bool, status_msg: Option<String>) {
        if return_to_launcher {
            self.modal = Some(ActiveModal::WorkspacesLauncher(Box::new(
                WorkspacesLauncherState {
                    status_msg,
                    ..Default::default()
                },
            )));
        } else if let Some(msg) = status_msg {
            if self.screen == AppScreen::Cockpit {
                self.cockpit.status_msg = Some(msg);
            } else {
                self.workspace_ui.toast = Some(msg);
            }
        }
    }

    fn handle_workspace_wizard_key(
        &mut self,
        wiz: &mut WorkspaceWizardState,
        key: KeyEvent,
    ) -> bool {
        match wiz.step {
            WorkspaceWizardStep::Name => self.handle_wizard_name_key(wiz, key),
            WorkspaceWizardStep::Layout => self.handle_wizard_layout_key(wiz, key),
            WorkspaceWizardStep::Panes => self.handle_wizard_panes_key(wiz, key),
            WorkspaceWizardStep::Review => self.handle_wizard_review_key(wiz, key),
        }
    }

    fn handle_wizard_name_key(&mut self, wiz: &mut WorkspaceWizardState, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => {
                self.close_workspace_wizard(wiz.return_to_launcher, None);
                false
            }
            KeyCode::Backspace => {
                wiz.name_input.pop();
                true
            }
            KeyCode::Char(c) => {
                wiz.name_input.push(c);
                wiz.status_msg = None;
                true
            }
            KeyCode::Enter => {
                if wiz.name_input.trim().is_empty() {
                    wiz.status_msg = Some("Enter a workspace name first.".to_string());
                } else {
                    wiz.step = WorkspaceWizardStep::Layout;
                    wiz.status_msg = None;
                }
                true
            }
            _ => true,
        }
    }

    fn handle_wizard_layout_key(&mut self, wiz: &mut WorkspaceWizardState, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return true;
        }
        let len = WizardLayoutTemplate::all().len();
        match key.code {
            KeyCode::Esc => {
                self.close_workspace_wizard(wiz.return_to_launcher, None);
                return false;
            }
            KeyCode::Backspace => {
                wiz.step = WorkspaceWizardStep::Name;
                wiz.status_msg = None;
            }
            KeyCode::Up => {
                wiz.layout_idx = wiz.layout_idx.checked_sub(1).unwrap_or(len - 1);
            }
            KeyCode::Down => {
                wiz.layout_idx = (wiz.layout_idx + 1) % len;
            }
            KeyCode::Char('+') | KeyCode::Char('=') if wiz.selected_layout().supports_ratio() => {
                wiz.split_ratio = (wiz.split_ratio + 5).min(80);
            }
            KeyCode::Char('-') | KeyCode::Char('_') if wiz.selected_layout().supports_ratio() => {
                wiz.split_ratio = wiz.split_ratio.saturating_sub(5).max(20);
            }
            KeyCode::Char('v') | KeyCode::Char('V') => {
                if wiz.selected_layout() == WizardLayoutTemplate::SplitVertical {
                    wiz.layout_idx = 2;
                } else if wiz.selected_layout() == WizardLayoutTemplate::SplitHorizontal {
                    wiz.layout_idx = 1;
                }
            }
            KeyCode::Enter => {
                self.seed_workspace_wizard_panes(wiz);
                wiz.step = WorkspaceWizardStep::Panes;
                wiz.status_msg = None;
            }
            _ => {}
        }
        true
    }

    fn handle_wizard_panes_key(&mut self, wiz: &mut WorkspaceWizardState, key: KeyEvent) -> bool {
        let pane_idx = wiz.active_pane.min(wiz.panes.len().saturating_sub(1));
        if wiz.editing_extra_args {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    wiz.editing_extra_args = false;
                }
                KeyCode::Backspace => {
                    if let Some(pane) = wiz.panes.get_mut(pane_idx) {
                        pane.extra_args_input.pop();
                    }
                }
                KeyCode::Char(c) => {
                    if let Some(pane) = wiz.panes.get_mut(pane_idx) {
                        pane.extra_args_input.push(c);
                    }
                }
                _ => {}
            }
            return true;
        }

        if key.kind != KeyEventKind::Press && !matches!(key.code, KeyCode::Up | KeyCode::Down) {
            return true;
        }

        let pane_count = wiz.panes.len().max(1);
        match key.code {
            KeyCode::Esc => {
                self.close_workspace_wizard(wiz.return_to_launcher, None);
                return false;
            }
            KeyCode::Backspace => {
                wiz.step = WorkspaceWizardStep::Layout;
                wiz.status_msg = None;
            }
            KeyCode::Tab => {
                wiz.active_pane = (pane_idx + 1) % pane_count;
                self.sync_wizard_project_cursor(wiz);
                wiz.status_msg = None;
            }
            KeyCode::BackTab => {
                wiz.active_pane = pane_idx.checked_sub(1).unwrap_or(pane_count - 1);
                self.sync_wizard_project_cursor(wiz);
                wiz.status_msg = None;
            }
            KeyCode::Char(c @ '1'..='4') => {
                let target = (c as usize) - ('1' as usize);
                if target < pane_count {
                    wiz.active_pane = target;
                    self.sync_wizard_project_cursor(wiz);
                    wiz.status_msg = None;
                }
            }
            KeyCode::Up => {
                wiz.project_list_idx = wiz.project_list_idx.saturating_sub(1);
                self.assign_wizard_pane_from_project_list(wiz, pane_idx);
            }
            KeyCode::Down => {
                if wiz.project_list_idx + 1 < self.projects.len() {
                    wiz.project_list_idx += 1;
                    self.assign_wizard_pane_from_project_list(wiz, pane_idx);
                }
            }
            KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Right => {
                if !self.installed_harnesses.is_empty() {
                    if let Some(pane) = wiz.panes.get_mut(pane_idx) {
                        pane.harness_idx = (pane.harness_idx + 1) % self.installed_harnesses.len();
                        pane.preset_idx = 0;
                    }
                }
            }
            KeyCode::Left => {
                if !self.installed_harnesses.is_empty() {
                    if let Some(pane) = wiz.panes.get_mut(pane_idx) {
                        pane.harness_idx = pane
                            .harness_idx
                            .checked_sub(1)
                            .unwrap_or(self.installed_harnesses.len() - 1);
                        pane.preset_idx = 0;
                    }
                }
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                if let Some(pane) = wiz.panes.get_mut(pane_idx) {
                    if let Some(h) = self.installed_harnesses.get(pane.harness_idx) {
                        let count = h.def.all_presets().len().max(1);
                        pane.preset_idx = (pane.preset_idx + 1) % count;
                    }
                }
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                wiz.editing_extra_args = true;
            }
            KeyCode::Char('b') | KeyCode::Char('B') => {
                let seed = wiz
                    .panes
                    .get(pane_idx)
                    .and_then(|p| p.project_dir.clone())
                    .filter(|p| p.is_dir())
                    .or_else(|| self.config.parent_folders.first().cloned())
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                    DirectoryPickerState::open(
                        format!("Select WD for Pane {}", pane_idx + 1),
                        &seed,
                        DirectoryPickerTarget::WorkspaceWizardBrowseDir(Box::new(wiz.clone())),
                    ),
                )));
                return false;
            }
            KeyCode::Enter => {
                wiz.step = WorkspaceWizardStep::Review;
                wiz.status_msg = None;
            }
            _ => {}
        }
        true
    }

    fn handle_wizard_review_key(&mut self, wiz: &mut WorkspaceWizardState, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }
        match key.code {
            KeyCode::Esc => {
                self.close_workspace_wizard(wiz.return_to_launcher, None);
                false
            }
            KeyCode::Backspace => {
                wiz.step = WorkspaceWizardStep::Panes;
                wiz.status_msg = None;
                true
            }
            KeyCode::Char('s') | KeyCode::Char('S') => match self.build_snapshot_from_wizard(wiz) {
                Ok(snap) => match WorkspaceManager::save_snapshot_as_named(&self.paths, &snap) {
                    Ok(()) => {
                        self.close_workspace_wizard(
                            wiz.return_to_launcher,
                            Some(format!("Saved workspace '{}'", snap.name)),
                        );
                        false
                    }
                    Err(err) => {
                        wiz.status_msg = Some(format!("Save failed: {}", err));
                        true
                    }
                },
                Err(err) => {
                    wiz.status_msg = Some(err.to_string());
                    true
                }
            },
            KeyCode::Enter => match self.build_snapshot_from_wizard(wiz) {
                Ok(snap) => {
                    if let Err(err) = WorkspaceManager::save_snapshot_as_named(&self.paths, &snap) {
                        wiz.status_msg = Some(format!("Save failed: {}", err));
                        return true;
                    }
                    // A wizard rebuild is explicit fresh intent: evict any
                    // shelved live view under this name so the new specs
                    // launch. Evicted sessions stay alive in the pool,
                    // visible and killable under Sessions.
                    self.workspaces.drop_shelved(&snap.name);
                    match self.apply_snapshot(snap, false) {
                        Ok(()) => false,
                        Err(err) => {
                            wiz.status_msg = Some(format!("Launch failed: {}", err));
                            true
                        }
                    }
                }
                Err(err) => {
                    wiz.status_msg = Some(err.to_string());
                    true
                }
            },
            _ => true,
        }
    }

    fn build_snapshot_from_wizard(&self, wiz: &WorkspaceWizardState) -> Result<WorkspaceSnapshot> {
        let name = wiz.name_input.trim().to_string();
        if name.is_empty() {
            anyhow::bail!("Workspace name cannot be empty.");
        }
        let layout = wiz.selected_layout();
        let mut sessions = Vec::with_capacity(wiz.panes.len());
        for (idx, pane) in wiz.panes.iter().enumerate() {
            let Some(dir) = &pane.project_dir else {
                anyhow::bail!("Pane {} has no Working Directory configured.", idx + 1);
            };
            if !dir.is_dir() {
                anyhow::bail!(
                    "Pane {} directory does not exist: {}",
                    idx + 1,
                    dir.display()
                );
            }
            let (h_id, p_name, _) =
                self.resolve_harness_command(pane.harness_idx, pane.preset_idx, None);
            let extra = crate::harness::split_shell_args(&pane.extra_args_input);
            sessions.push(SessionSpecSnapshot {
                title: SessionPool::project_label(dir),
                project_dir: dir.clone(),
                harness_id: h_id,
                preset_name: p_name,
                extra_args: extra,
            });
        }
        let tab_title = if sessions.len() == 1 {
            sessions[0].title.clone()
        } else {
            name.clone()
        };
        Ok(WorkspaceSnapshot {
            name,
            active_tab_idx: 0,
            tabs: vec![TabSnapshot {
                title: tab_title,
                root: layout.build_snapshot_root(wiz.split_ratio),
                focused_session_idx: 0,
            }],
            parked_session_indices: vec![],
            sessions,
        })
    }

    fn launch_selected_cockpit_project(&mut self) -> Result<()> {
        let (pane1, pane2_opt) = self.resolve_cockpit_launch_specs()?;

        self.save_current_cockpit_project_config();
        self.config.record_recent_project(&pane1.project_dir);
        self.config.last_used_harness = Some(pane1.harness_id.clone());
        if let Some((_, _, pane2)) = &pane2_opt {
            self.config.record_recent_project(&pane2.project_dir);
            if !normalize_project_key(&pane1.project_dir)
                .eq_ignore_ascii_case(&normalize_project_key(&pane2.project_dir))
            {
                self.config.remember_project_harness(
                    &pane2.project_dir,
                    &pane2.harness_id,
                    &pane2.preset_name,
                    pane2.extra_args.clone(),
                );
            }
        }
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);

        let primary_id = self.spawn_project_session(
            &pane1.project_dir,
            &pane1.harness_id,
            &pane1.preset_name,
            pane1.extra_args,
        )?;

        let (root, tab_title) = if let Some((direction, ratio, pane2)) = pane2_opt {
            let sec = self.spawn_project_session(
                &pane2.project_dir,
                &pane2.harness_id,
                &pane2.preset_name,
                pane2.extra_args,
            )?;
            let title = if normalize_project_key(&pane1.project_dir)
                .eq_ignore_ascii_case(&normalize_project_key(&pane2.project_dir))
            {
                pane1.title
            } else {
                format!("{} + {}", pane1.title, pane2.title)
            };
            (
                LayoutNode::Split {
                    direction,
                    ratio,
                    first: Box::new(LayoutNode::Leaf {
                        session_id: primary_id.clone(),
                    }),
                    second: Box::new(LayoutNode::Leaf { session_id: sec }),
                },
                title,
            )
        } else {
            (
                LayoutNode::Leaf {
                    session_id: primary_id.clone(),
                },
                pane1.title,
            )
        };

        self.cockpit.editing_pane = 0;
        self.cockpit.pane1_locked_dir = None;

        let tab_id = self.workspaces.allocate_tab_id();
        self.workspaces.tabs.push(Tab {
            id: tab_id,
            title: tab_title,
            root,
            focused_session_id: primary_id,
        });
        if self.workspaces.active_workspace_name.is_some() {
            self.workspaces.dirty_since_save = true;
        }
        self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        self.workspace_ui.sidebar_open = self.config.sidebar_open;
        self.workspace_ui.sidebar_focused = false;
        self.enter_workspace_screen();
        self.persist_last_session();
        Ok(())
    }

    fn open_new_project_modal(&mut self) {
        let scaffold_detected = detect_code_scaffold(&self.config, &self.paths).is_some();
        self.modal = Some(ActiveModal::NewProject {
            name_input: String::new(),
            parent_idx: 0,
            scaffold_detected,
            launch_scaffold: scaffold_detected,
            downloading: false,
            status_msg: None,
        });
    }

    fn launch_greenfield_project(
        &mut self,
        project_dir: PathBuf,
        use_scaffold: bool,
    ) -> Result<()> {
        let target_harness_id = resolve_default_harness_for_project_with_mru(
            &project_dir,
            &self.config,
            &self.installed_harnesses,
            self.detected_mru_harness.as_deref(),
        )
        .map(|(h, _, _)| h.def.id.clone())
        .unwrap_or_else(|| self.default_utility_harness_id());

        self.config.record_recent_project(&project_dir);
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);

        let session_id = if use_scaffold {
            if let Some(cmd) = detect_code_scaffold(&self.config, &self.paths) {
                let id = self.pool.allocate_id("scaffold");
                self.pool.spawn_session(SessionSpawnSpec {
                    id: id.clone(),
                    title: format!("scaffold:{}", SessionPool::project_label(&project_dir)),
                    project_dir: project_dir.clone(),
                    harness_id: "code-scaffold".to_string(),
                    preset_name: "Default".to_string(),
                    resolved_cmd: cmd,
                    args: vec![],
                    extra_args: vec![],
                    rows: 24,
                    cols: 80,
                })?;
                self.handoffs.register(
                    id.clone(),
                    PendingHandoff {
                        project_dir: project_dir.clone(),
                        target_harness_id,
                        target_preset: "Default".to_string(),
                        extra_args: vec![],
                    },
                );
                id
            } else {
                self.spawn_project_session(&project_dir, &target_harness_id, "Default", vec![])?
            }
        } else {
            self.spawn_project_session(&project_dir, &target_harness_id, "Default", vec![])?
        };

        let tab_id = self.workspaces.allocate_tab_id();
        self.workspaces.tabs.push(Tab {
            id: tab_id,
            title: SessionPool::project_label(&project_dir),
            root: LayoutNode::Leaf {
                session_id: session_id.clone(),
            },
            focused_session_id: session_id,
        });
        self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        self.workspace_ui.sidebar_open = self.config.sidebar_open;
        self.workspace_ui.sidebar_focused = false;
        self.enter_workspace_screen();
        self.persist_last_session();
        Ok(())
    }

    fn spawn_new_default_tab(&mut self) -> Result<()> {
        let cwd = self
            .workspaces
            .focused_session_id()
            .and_then(|id| self.pool.get(id))
            .map(|s| s.project_dir.clone())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let harness = self
            .workspaces
            .focused_session_id()
            .and_then(|id| self.pool.get(id))
            .map(|s| s.harness_id.clone())
            .unwrap_or_else(|| self.default_utility_harness_id());
        let id = self.spawn_project_session(&cwd, &harness, "Default", vec![])?;
        let tab_id = self.workspaces.allocate_tab_id();
        self.workspaces.tabs.push(Tab {
            id: tab_id,
            title: SessionPool::project_label(&cwd),
            root: LayoutNode::Leaf {
                session_id: id.clone(),
            },
            focused_session_id: id,
        });
        self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        self.sync_pane_sizes();
        self.persist_last_session();
        Ok(())
    }

    fn split_focused_pane(&mut self, direction: SplitDirection) -> Result<()> {
        let Some(focused_id) = self.workspaces.focused_session_id().map(str::to_string) else {
            return self.spawn_new_default_tab();
        };
        let cwd = self
            .pool
            .get(&focused_id)
            .map(|s| s.project_dir.clone())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let util = self.default_utility_harness_id();
        let new_id = self.spawn_project_session(&cwd, &util, "Default", vec![])?;
        if let Some(tab) = self.workspaces.active_tab_mut() {
            tab.root
                .split_leaf(&focused_id, direction, 50, new_id.clone());
            tab.focused_session_id = new_id;
        }
        self.sync_pane_sizes();
        self.persist_last_session();
        Ok(())
    }

    fn swap_focused_pane_harness(&mut self, new_harness_id: &str) -> Result<()> {
        let Some(old_id) = self.workspaces.focused_session_id().map(str::to_string) else {
            return Ok(());
        };
        let Some(cwd) = self.pool.get(&old_id).map(|s| s.project_dir.clone()) else {
            return Ok(());
        };
        let new_id = self.spawn_project_session(&cwd, new_harness_id, "Default", vec![])?;
        for tab in &mut self.workspaces.tabs {
            if tab.root.replace_session(&old_id, &new_id) && tab.focused_session_id == old_id {
                tab.focused_session_id = new_id.clone();
            }
        }
        self.pool.kill_session(&old_id);
        self.config
            .remember_project_harness(&cwd, new_harness_id, "Default", vec![]);
        self.config.last_used_harness = Some(new_harness_id.to_string());
        let _ = self.config.save(&self.paths);
        self.sync_pane_sizes();
        self.persist_last_session();
        Ok(())
    }

    fn spawn_project_session(
        &mut self,
        project_dir: &std::path::Path,
        harness_id: &str,
        preset_name: &str,
        extra_args: Vec<String>,
    ) -> Result<String> {
        let installed = self
            .installed_harnesses
            .iter()
            .find(|h| h.def.id.eq_ignore_ascii_case(harness_id));
        let (resolved_cmd, args, final_harness_id) = if let Some(h) = installed {
            (
                h.resolved.clone(),
                h.def.resolve_preset_args(preset_name),
                h.def.id.clone(),
            )
        } else {
            (
                SessionPool::default_shell_cmd(),
                vec![],
                "shell".to_string(),
            )
        };

        let (args, extra_args, resume_notice) = resolve_wd_scoped_resume_args(
            &final_harness_id,
            project_dir,
            args,
            extra_args,
            self.config
                .has_launched_harness_in_project(project_dir, &final_harness_id),
            default_agy_brain_dir().as_deref(),
        );
        if let Some(msg) = resume_notice {
            self.workspace_ui.toast = Some(msg);
        }

        let id = self.pool.allocate_id(&final_harness_id);
        let title = SessionPool::project_label(project_dir);
        self.pool.spawn_session(SessionSpawnSpec {
            id: id.clone(),
            title,
            project_dir: project_dir.to_path_buf(),
            harness_id: final_harness_id.clone(),
            preset_name: preset_name.to_string(),
            resolved_cmd,
            args,
            extra_args,
            rows: 24,
            cols: 80,
        })?;
        self.config
            .record_harness_launch(project_dir, &final_harness_id);
        let _ = self.config.save(&self.paths);
        Ok(id)
    }

    fn default_utility_harness_id(&self) -> String {
        for cand in ["pwsh", "cmd", "bash"] {
            if self
                .installed_harnesses
                .iter()
                .any(|h| h.def.id.eq_ignore_ascii_case(cand))
            {
                return cand.to_string();
            }
        }
        self.installed_harnesses
            .first()
            .map(|h| h.def.id.clone())
            .unwrap_or_else(|| "shell".to_string())
    }

    fn resume_last_session(&mut self) -> Result<()> {
        let snap = WorkspaceManager::load_last_session(&self.paths)
            .ok_or_else(|| anyhow::anyhow!("No last_session.toml snapshot found"))?;
        self.apply_snapshot(snap, false)
    }

    fn apply_snapshot(&mut self, snap: WorkspaceSnapshot, merge: bool) -> Result<()> {
        if !merge
            && !self.workspaces.tabs.is_empty()
            && (self.workspaces.is_active_workspace_name(&snap.name)
                || snap.name == LAST_SESSION_NAME)
        {
            // The target already matches the live view: rebuilding it would
            // only kill running agents to respawn identical tabs.
            return Ok(());
        }

        // Shelve the outgoing view so its agents keep running while hidden.
        // A shelved target restores live with no respawn; otherwise the view
        // is rebuilt from the snapshot without touching other sessions.
        let mut restored = false;
        if !merge {
            self.workspaces.shelve_active_view();
            if self.workspaces.restore_shelved(&snap.name) {
                restored = true;
                self.workspaces.active_workspace_name = Some(snap.name.clone());
            } else {
                self.workspaces.tabs.clear();
                self.workspaces.parked_session_ids.clear();
            }
        }

        if !restored {
            let mut spawned_ids = Vec::with_capacity(snap.sessions.len());
            let mut missing_dirs = 0usize;
            for spec in &snap.sessions {
                if !spec.project_dir.is_dir() {
                    missing_dirs += 1;
                }
                let id = self.spawn_project_session(
                    &spec.project_dir,
                    &spec.harness_id,
                    &spec.preset_name,
                    spec.extra_args.clone(),
                )?;
                spawned_ids.push(id);
            }

            for tab_snap in &snap.tabs {
                if let Some(root) = hydrate_layout_node(&tab_snap.root, &spawned_ids) {
                    let focused = spawned_ids
                        .get(tab_snap.focused_session_idx)
                        .cloned()
                        .or_else(|| root.session_ids().into_iter().next())
                        .unwrap_or_default();
                    let id = self.workspaces.allocate_tab_id();
                    self.workspaces.tabs.push(Tab {
                        id,
                        title: tab_snap.title.clone(),
                        root,
                        focused_session_id: focused,
                    });
                }
            }

            for parked_idx in &snap.parked_session_indices {
                if let Some(id) = spawned_ids.get(*parked_idx) {
                    self.workspaces.parked_session_ids.push(id.clone());
                }
            }

            if !self.workspaces.tabs.is_empty() && !merge {
                self.workspaces.active_tab_idx =
                    snap.active_tab_idx.min(self.workspaces.tabs.len() - 1);
            } else if !self.workspaces.tabs.is_empty() {
                self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
            }
            if !merge || self.workspaces.active_workspace_name.is_none() {
                self.workspaces.active_workspace_name = Some(snap.name.clone());
            }
            self.workspaces.dirty_since_save = merge;
            if missing_dirs > 0 {
                self.workspace_ui.toast = Some(format!(
                    "Warning: {} restored session dir(s) missing on disk; fell back to cwd",
                    missing_dirs
                ));
            }
        }
        if !merge {
            let named = WorkspaceManager::list_named_workspaces(&self.paths);
            if let Some(pos) = named
                .iter()
                .position(|(_, _, s)| self.workspaces.is_active_workspace_name(&s.name))
            {
                self.workspace_ui.selected_workspace_idx = pos + 1;
            } else {
                self.workspace_ui.selected_workspace_idx = 0;
            }
        }
        self.workspace_ui.sidebar_open = self.config.sidebar_open;
        self.workspace_ui.sidebar_focused = false;
        self.enter_workspace_screen();
        self.persist_last_session();
        Ok(())
    }

    pub fn open_directory_in_new_tab(&mut self, dir: PathBuf) -> Result<()> {
        if !dir.is_dir() {
            anyhow::bail!("Directory does not exist: {}", dir.display());
        }
        let cleaned = PathBuf::from(clean_display_path(&dir));
        self.config.record_recent_project(&cleaned);
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);

        let (harness_id, preset_name, extra_args) = if let Some((h, preset, args)) =
            resolve_default_harness_for_project_with_mru(
                &cleaned,
                &self.config,
                &self.installed_harnesses,
                self.detected_mru_harness.as_deref(),
            ) {
            (h.def.id.clone(), preset, args)
        } else {
            (
                self.default_utility_harness_id(),
                "Default".to_string(),
                vec![],
            )
        };

        let id = self.spawn_project_session(&cleaned, &harness_id, &preset_name, extra_args)?;
        let tab_id = self.workspaces.allocate_tab_id();
        self.workspaces.tabs.push(Tab {
            id: tab_id,
            title: SessionPool::project_label(&cleaned),
            root: LayoutNode::Leaf {
                session_id: id.clone(),
            },
            focused_session_id: id,
        });
        self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        self.workspace_ui.sidebar_focused = false;
        self.enter_workspace_screen();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!("Opened WD: {}", cleaned.display()));
        Ok(())
    }

    fn enter_workspace_screen(&mut self) {
        self.screen = AppScreen::Workspace;
        if !self.workspace_tip_shown && self.workspace_ui.toast.is_none() {
            self.workspace_ui.toast = Some(
                "Tip: Click top bar buttons or press Ctrl+Space -> ? for controls".to_string(),
            );
        }
        self.workspace_tip_shown = true;
        self.sync_pane_sizes();
    }

    fn sync_pane_sizes(&mut self) {
        if self.screen != AppScreen::Workspace {
            return;
        }
        let reserved_bottom = if self.config.show_bottom_bar { 1 } else { 0 };
        let body_h = self
            .viewport_size
            .height
            .saturating_sub(WORKSPACE_TOP_CHROME_HEIGHT + reserved_bottom);
        let sidebar_w = if self.workspace_ui.sidebar_open && self.viewport_size.width >= 48 {
            32
        } else {
            0
        };
        let viewport = Rect::new(
            sidebar_w,
            WORKSPACE_TOP_CHROME_HEIGHT,
            self.viewport_size.width.saturating_sub(sidebar_w),
            body_h,
        );

        if let Some(tab) = self.workspaces.active_tab() {
            for (session_id, rect) in tab.root.compute_rects(viewport) {
                let inner_rows = rect.height.saturating_sub(2).max(2);
                let inner_cols = rect.width.saturating_sub(2).max(10);
                let _ = self
                    .pool
                    .resize_session(&session_id, inner_rows, inner_cols);
            }
        }
    }

    fn persist_last_session(&self) {
        let _ = self.workspaces.save_last_session(&self.paths, &self.pool);
    }

    fn cycle_theme(&mut self, delta: isize) {
        if self.all_themes.is_empty() {
            return;
        }
        let len = self.all_themes.len() as isize;
        let current = self
            .all_themes
            .iter()
            .position(|t| t.name == self.theme.base.name)
            .unwrap_or(1) as isize;
        let next = ((current + delta).rem_euclid(len)) as usize;
        self.onboarding.theme_idx = next;
        self.config.theme = Some(self.all_themes[next].name.clone());
        self.refresh_theme();
    }

    fn refresh_theme(&mut self) {
        self.all_themes = ThemeEngine::all_themes(
            self.config.theme_sync_code_scaffold,
            &self.config.custom_themes,
            None,
        );
        self.theme = ThemeEngine::resolve(
            self.config.theme.as_deref(),
            self.config.theme_sync_code_scaffold,
            &self.config.custom_themes,
            &self.config.theme_mux,
            None,
        );
    }

    pub fn shutdown_cleanup(&mut self) {
        self.config.sidebar_open = self.workspace_ui.sidebar_open;
        let _ = self.config.save(&self.paths);
        self.persist_last_session();
        self.pool.shutdown_all();
        let _ = run_clipboard_cleanup(
            &self.config.clipboard.cleanup_policy,
            &self.paths.clips_dir,
            CleanupTrigger::Exit,
        );
    }
}

fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x && col < rect.x + rect.width && row >= rect.y && row < rect.y + rect.height
}

/// Opens an `http(s)` URL with the OS default browser, detached.
/// The URL is validated to a quote-free RFC 3986 subset so it always
/// travels as one argument (never through a shell command line).
fn open_url_external(url: &str) -> Result<()> {
    if !(url.starts_with("http://") || url.starts_with("https://"))
        || !url.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(
                    ch,
                    '-' | '_'
                        | '.'
                        | '~'
                        | ':'
                        | '/'
                        | '?'
                        | '#'
                        | '['
                        | ']'
                        | '@'
                        | '!'
                        | '$'
                        | '&'
                        | '*'
                        | '+'
                        | ','
                        | ';'
                        | '='
                        | '%'
                )
        })
    {
        anyhow::bail!("refusing to open non-http(s) URL");
    }
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &format!("\"{url}\"")])
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use tempfile::tempdir;

    #[test]
    fn test_headless_ui_renders_onboarding_cockpit_workspace_and_modal() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut app = App::load_or_init(paths, tx).unwrap();

        let backend = TestBackend::new(100, 32);
        let mut terminal = Terminal::new(backend).unwrap();

        // 1. Onboarding
        terminal.draw(|f| app.render(f)).unwrap();

        // 2. Cockpit
        app.screen = AppScreen::Cockpit;
        terminal.draw(|f| app.render(f)).unwrap();

        // Workspace + Sidebar + Modal
        app.screen = AppScreen::Workspace;
        app.workspace_ui.sidebar_open = true;
        terminal.draw(|f| app.render(f)).unwrap();

        app.modal = Some(ActiveModal::CommandPalette {
            query: "split".to_string(),
            selected_idx: 0,
        });
        terminal.draw(|f| app.render(f)).unwrap();
    }
}
