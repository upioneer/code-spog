use crate::clipboard::{
    extract_clipboard_for_harness, run_clipboard_cleanup, CleanupTrigger, SmartPasteResult,
};
use crate::config::{AppConfig, AppPaths, ClipboardStorageMode, KeymapPreset};
use crate::discovery::{discover_projects, filter_projects, missing_parent_folders, ProjectEntry};
use crate::harness::{
    probe_installed_harnesses, resolve_default_harness_for_project, HarnessRegistry,
    InstalledHarness,
};
use crate::keybind::{Action, KeyInputOutcome, KeybindEngine};
use crate::scaffold::{
    detect_code_scaffold, download_latest_code_scaffold, HandoffTracker, PendingHandoff,
};
use crate::session::{PtyEvent, SessionPool, SessionSpawnSpec};
use crate::theme::{ResolvedTheme, Theme, ThemeEngine};
use crate::tui::AppEvent;
use crate::ui::cockpit::{render_cockpit, CockpitState};
use crate::ui::dir_picker::{
    sanitize_user_path, DirectoryPickerFocus, DirectoryPickerState, DirectoryPickerTarget,
};
use crate::ui::modals::{filtered_palette, render_modal, ActiveModal};
use crate::ui::onboarding::{render_onboarding, OnboardingState, OnboardingStep};
use crate::ui::workspace_view::{
    render_workspace, SidebarFocus, WorkspaceRenderCtx, WorkspaceUiState,
};
use crate::widgets::pty_view::{key_event_to_pty_bytes, mouse_event_to_pty_bytes};
use crate::workspace::{
    hydrate_layout_node, LayoutNode, LayoutRecipe, SplitDirection, Tab, WorkspaceManager,
    WorkspaceSnapshot,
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

pub struct App {
    pub paths: AppPaths,
    pub config: AppConfig,
    pub registry: HarnessRegistry,
    pub installed_harnesses: Vec<InstalledHarness>,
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
    pub should_quit: bool,
    pub viewport_size: Rect,
    scaffold_download_rx: Option<mpsc::UnboundedReceiver<Result<PathBuf, String>>>,
}

impl App {
    pub fn load_or_init(paths: AppPaths, pty_tx: mpsc::UnboundedSender<PtyEvent>) -> Result<Self> {
        paths.ensure_dirs()?;
        let config = AppConfig::load(&paths)?;
        let registry = HarnessRegistry::load_or_create(&paths)?;
        let installed_harnesses = probe_installed_harnesses(&registry);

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
        let onboarding = OnboardingState {
            theme_idx: all_themes
                .iter()
                .position(|t| t.name == theme.base.name)
                .unwrap_or(1),
            ..Default::default()
        };

        let workspace_ui = WorkspaceUiState {
            sidebar_open: config.sidebar_open,
            sidebar_focused: false,
            ..Default::default()
        };

        let mut app = Self {
            paths,
            config,
            registry,
            installed_harnesses,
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
            should_quit: false,
            viewport_size: Rect::new(0, 0, 120, 40),
            scaffold_download_rx: None,
        };
        app.sync_cockpit_inspector_for_selection();
        Ok(app)
    }

    pub fn render(&mut self, frame: &mut Frame<'_>) {
        let area = frame.size();
        self.viewport_size = area;
        match self.screen {
            AppScreen::Onboarding => {
                render_onboarding(
                    frame,
                    area,
                    &self.onboarding,
                    &self.config,
                    &self.installed_harnesses,
                    &self.all_themes,
                    &self.theme,
                );
            }
            AppScreen::Cockpit => {
                let filtered = filter_projects(&self.projects, &self.cockpit.search_query);
                let missing_parents = missing_parent_folders(&self.config);
                render_cockpit(
                    frame,
                    area,
                    &self.cockpit,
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
                    theme: &self.theme,
                };
                render_workspace(frame, area, &ctx, &mut self.workspace_ui);
            }
        }

        if let Some(modal) = &mut self.modal {
            render_modal(
                frame,
                area,
                modal,
                &self.config,
                &self.installed_harnesses,
                &self.theme,
            );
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
                ActiveModal::CommandPalette {
                    query,
                    selected_idx,
                } => {
                    query.push_str(&single_line);
                    *selected_idx = 0;
                }
                _ => {}
            }
            return;
        }

        if self.screen == AppScreen::Cockpit && self.cockpit.search_active {
            self.cockpit.search_query.push_str(&single_line);
            self.cockpit.selected_project_idx = 0;
            self.sync_cockpit_inspector_for_selection();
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

    fn handle_onboarding_key(&mut self, key: KeyEvent) {
        if self.onboarding.editing {
            match key.code {
                KeyCode::Esc => {
                    self.onboarding.editing = false;
                    self.onboarding.path_input.clear();
                }
                KeyCode::Enter => {
                    let raw = self.onboarding.path_input.trim().to_string();
                    if !raw.is_empty() {
                        let pb = PathBuf::from(&raw);
                        if pb.is_dir() {
                            match self.onboarding.step {
                                OnboardingStep::ParentFolders => {
                                    if !self.config.parent_folders.contains(&pb) {
                                        self.config.parent_folders.push(pb);
                                    }
                                    self.onboarding.status_msg = None;
                                }
                                OnboardingStep::PinnedPaths => {
                                    if !self.config.pinned_paths.contains(&pb) {
                                        self.config.pinned_paths.push(pb);
                                    }
                                    self.onboarding.status_msg = None;
                                }
                                _ => {}
                            }
                            self.onboarding.path_input.clear();
                            self.onboarding.editing = false;
                        } else {
                            self.onboarding.status_msg =
                                Some(format!("Directory does not exist: {}", raw));
                        }
                    } else {
                        self.onboarding.editing = false;
                    }
                }
                KeyCode::Backspace => {
                    self.onboarding.path_input.pop();
                }
                KeyCode::Char(c) => {
                    self.onboarding.path_input.push(c);
                }
                _ => {}
            }
            return;
        }

        if key.kind != KeyEventKind::Press {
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
            KeyCode::Char('a') | KeyCode::Char('A')
                if matches!(
                    self.onboarding.step,
                    OnboardingStep::ParentFolders | OnboardingStep::PinnedPaths
                ) =>
            {
                let (title, target, seed) = match self.onboarding.step {
                    OnboardingStep::ParentFolders => (
                        "Add Parent Folder",
                        DirectoryPickerTarget::OnboardingParentFolder,
                        self.config
                            .parent_folders
                            .last()
                            .cloned()
                            .unwrap_or_else(|| {
                                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                            }),
                    ),
                    _ => (
                        "Add Pinned Project Path",
                        DirectoryPickerTarget::OnboardingPinnedPath,
                        self.config
                            .pinned_paths
                            .last()
                            .or_else(|| self.config.parent_folders.first())
                            .cloned()
                            .unwrap_or_else(|| {
                                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                            }),
                    ),
                };
                self.onboarding.status_msg = None;
                self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                    DirectoryPickerState::open(title, &seed, target),
                )));
            }
            KeyCode::Char('d') | KeyCode::Char('D') => match self.onboarding.step {
                OnboardingStep::ParentFolders if !self.config.parent_folders.is_empty() => {
                    let idx = self
                        .onboarding
                        .selected_idx
                        .min(self.config.parent_folders.len() - 1);
                    self.config.parent_folders.remove(idx);
                    self.onboarding.selected_idx = idx.saturating_sub(1);
                }
                OnboardingStep::PinnedPaths if !self.config.pinned_paths.is_empty() => {
                    let idx = self
                        .onboarding
                        .selected_idx
                        .min(self.config.pinned_paths.len() - 1);
                    self.config.pinned_paths.remove(idx);
                    self.onboarding.selected_idx = idx.saturating_sub(1);
                }
                _ => {}
            },
            KeyCode::Up => match self.onboarding.step {
                OnboardingStep::DefaultHarness => {
                    self.onboarding.harness_idx = self.onboarding.harness_idx.saturating_sub(1);
                }
                _ => {
                    self.onboarding.selected_idx = self.onboarding.selected_idx.saturating_sub(1);
                }
            },
            KeyCode::Down => match self.onboarding.step {
                OnboardingStep::ParentFolders => {
                    if self.onboarding.selected_idx + 1 < self.config.parent_folders.len() {
                        self.onboarding.selected_idx += 1;
                    }
                }
                OnboardingStep::PinnedPaths => {
                    if self.onboarding.selected_idx + 1 < self.config.pinned_paths.len() {
                        self.onboarding.selected_idx += 1;
                    }
                }
                OnboardingStep::DefaultHarness => {
                    if self.onboarding.harness_idx + 1 < self.installed_harnesses.len() {
                        self.onboarding.harness_idx += 1;
                    }
                }
                OnboardingStep::KeymapAndTheme => {}
            },
            KeyCode::Char('k') | KeyCode::Char('K')
                if self.onboarding.step == OnboardingStep::KeymapAndTheme =>
            {
                self.config.keymap_preset = match self.config.keymap_preset {
                    KeymapPreset::Prefix => KeymapPreset::DirectChords,
                    KeymapPreset::DirectChords => KeymapPreset::Prefix,
                };
                self.keybinds =
                    KeybindEngine::new(self.config.keymap_preset, &self.config.keybind_overrides);
            }
            KeyCode::Char('s') | KeyCode::Char('S')
                if self.onboarding.step == OnboardingStep::KeymapAndTheme =>
            {
                self.config.theme_sync_code_scaffold = !self.config.theme_sync_code_scaffold;
                self.refresh_theme();
            }
            KeyCode::Char('t') | KeyCode::Char('T') | KeyCode::Right
                if self.onboarding.step == OnboardingStep::KeymapAndTheme =>
            {
                self.cycle_theme(1);
            }
            KeyCode::Left if self.onboarding.step == OnboardingStep::KeymapAndTheme => {
                self.cycle_theme(-1);
            }
            KeyCode::Enter | KeyCode::Char('n') | KeyCode::Char('N') => {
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
            _ => {}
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

        if self.cockpit.search_active {
            match key.code {
                KeyCode::Esc => {
                    self.cockpit.search_active = false;
                    self.cockpit.search_query.clear();
                    self.cockpit.selected_project_idx = 0;
                    self.sync_cockpit_inspector_for_selection();
                }
                KeyCode::Enter => {
                    self.cockpit.search_active = false;
                }
                KeyCode::Backspace => {
                    self.cockpit.search_query.pop();
                    self.cockpit.selected_project_idx = 0;
                    self.sync_cockpit_inspector_for_selection();
                }
                KeyCode::Char(c) => {
                    self.cockpit.search_query.push(c);
                    self.cockpit.selected_project_idx = 0;
                    self.sync_cockpit_inspector_for_selection();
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
                self.sync_cockpit_inspector_for_selection();
            }
            KeyCode::Down => {
                if self.cockpit.selected_project_idx + 1 < filtered_len {
                    self.cockpit.selected_project_idx += 1;
                    self.sync_cockpit_inspector_for_selection();
                }
            }
            KeyCode::Char('l') | KeyCode::Char('L') => {
                self.cockpit.selected_recipe_idx =
                    (self.cockpit.selected_recipe_idx + 1) % LayoutRecipe::all().len();
            }
            KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Right => {
                if !self.installed_harnesses.is_empty() {
                    self.cockpit.selected_harness_idx =
                        (self.cockpit.selected_harness_idx + 1) % self.installed_harnesses.len();
                    self.cockpit.selected_preset_idx = 0;
                }
            }
            KeyCode::Left => {
                if !self.installed_harnesses.is_empty() {
                    self.cockpit.selected_harness_idx = self
                        .cockpit
                        .selected_harness_idx
                        .checked_sub(1)
                        .unwrap_or(self.installed_harnesses.len() - 1);
                    self.cockpit.selected_preset_idx = 0;
                }
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                if let Some(h) = self
                    .installed_harnesses
                    .get(self.cockpit.selected_harness_idx)
                {
                    let len = h.def.all_presets().len().max(1);
                    self.cockpit.selected_preset_idx = (self.cockpit.selected_preset_idx + 1) % len;
                }
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                self.modal = Some(ActiveModal::Settings { selected_row: 0 });
            }
            KeyCode::Char('w') | KeyCode::Char('W') => {
                if !self.workspaces.tabs.is_empty() {
                    self.screen = AppScreen::Workspace;
                } else if let Err(err) = self.resume_last_session() {
                    self.cockpit.status_msg = Some(format!("No saved session: {}", err));
                }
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
            KeyCode::Char('d') | KeyCode::Char('D') => {
                self.remove_selected_missing_project();
            }
            KeyCode::Enter => {
                if let Err(err) = self.launch_selected_cockpit_project() {
                    self.cockpit.status_msg = Some(format!("Launch failed: {}", err));
                }
            }
            _ => {}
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

    fn remove_selected_missing_project(&mut self) {
        let Some(proj) = self.selected_cockpit_project_clone() else {
            return;
        };
        if !proj.missing {
            return;
        }
        let target_key = crate::config::normalize_project_key(&proj.path);
        self.config
            .pinned_paths
            .retain(|p| crate::config::normalize_project_key(p) != target_key);
        self.config
            .recent_projects
            .retain(|p| crate::config::normalize_project_key(p) != target_key);
        let _ = self.config.save(&self.paths);
        self.projects = discover_projects(&self.config);
        self.cockpit.selected_project_idx = self
            .cockpit
            .selected_project_idx
            .min(self.projects.len().saturating_sub(1));
        self.cockpit.status_msg = Some(format!("Removed missing path {}", proj.path.display()));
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

        let outcome = self.keybinds.process_workspace_key(key);
        match outcome {
            KeyInputOutcome::Action(act) => self.execute_action(act),
            KeyInputOutcome::PrefixArmed => {
                self.workspace_ui.toast = Some(
                    "PREFIX: | SplitV, _ SplitH, c NewTab, 1..9 Jump, s Sidebar, v Paste, p Palette, k Cockpit, q Quit".to_string(),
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
                        let _ = self.pool.write_input(&session_id, &bytes);
                    }
                }
            }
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
                        if let Some(sess) = self
                            .pool
                            .ordered_sessions()
                            .get(self.workspace_ui.selected_session_idx)
                        {
                            let id = sess.id.clone();
                            let title = sess.title.clone();
                            if !self.workspaces.focus_session(&id) {
                                self.workspaces.unpark_to_new_tab(id, title);
                                self.sync_pane_sizes();
                            }
                            self.workspace_ui.sidebar_focused = false;
                            self.persist_last_session();
                        }
                    }
                    SidebarFocus::Workspaces => {
                        let idx = self.workspace_ui.selected_workspace_idx;
                        if idx == 0 {
                            let _ = self.resume_last_session();
                        } else if let Some((_, _, snap)) = ws_list.get(idx - 1) {
                            let _ = self.apply_snapshot(snap.clone(), false);
                        }
                        self.workspace_ui.sidebar_focused = false;
                    }
                }
                true
            }
            KeyCode::Char('m') | KeyCode::Char('M')
                if self.workspace_ui.sidebar_section == SidebarFocus::Workspaces =>
            {
                let idx = self.workspace_ui.selected_workspace_idx;
                if idx > 0 {
                    if let Some((_, _, snap)) = ws_list.get(idx - 1) {
                        let _ = self.apply_snapshot(snap.clone(), true);
                    }
                }
                true
            }
            KeyCode::Char('p') | KeyCode::Char('P')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                if let Some(sess) = self
                    .pool
                    .ordered_sessions()
                    .get(self.workspace_ui.selected_session_idx)
                {
                    let id = sess.id.clone();
                    self.workspaces.park_session(&id);
                    self.sync_pane_sizes();
                    self.persist_last_session();
                }
                true
            }
            KeyCode::Char('x') | KeyCode::Char('X')
                if self.workspace_ui.sidebar_section == SidebarFocus::Sessions =>
            {
                if let Some(sess) = self
                    .pool
                    .ordered_sessions()
                    .get(self.workspace_ui.selected_session_idx)
                {
                    let id = sess.id.clone();
                    self.workspaces.remove_session_references(&id);
                    self.pool.kill_session(&id);
                    self.sync_pane_sizes();
                    self.persist_last_session();
                }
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
                    if *selected_row < 6 {
                        *selected_row += 1;
                    }
                }
                KeyCode::Left => {
                    if *selected_row == 0 {
                        self.cycle_theme(-1);
                        let _ = self.config.save(&self.paths);
                    }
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
                        keep_modal = false;
                        self.modal = Some(ActiveModal::ManageFolders {
                            section: 0,
                            selected_idx: 0,
                            status_msg: None,
                        });
                    }
                    6 => {
                        keep_modal = false;
                        self.onboarding.step = OnboardingStep::ParentFolders;
                        self.screen = AppScreen::Onboarding;
                    }
                    _ => {}
                },
                _ => {}
            },
            ActiveModal::ManageFolders {
                section,
                selected_idx,
                status_msg,
            } => {
                let list_len = if *section == 0 {
                    self.config.parent_folders.len()
                } else {
                    self.config.pinned_paths.len()
                };
                match key.code {
                    KeyCode::Esc => {
                        keep_modal = false;
                        self.modal = Some(ActiveModal::Settings { selected_row: 5 });
                    }
                    KeyCode::Tab => {
                        *section = if *section == 0 { 1 } else { 0 };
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
                                DirectoryPickerTarget::SettingsAddParentFolder,
                            )
                        } else {
                            (
                                "Add Pinned Path",
                                DirectoryPickerTarget::SettingsAddPinnedPath,
                            )
                        };
                        let seed = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                        keep_modal = false;
                        self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                            DirectoryPickerState::open(title, &seed, target),
                        )));
                    }
                    KeyCode::Char('e') | KeyCode::Char('E') if list_len > 0 => {
                        let idx = (*selected_idx).min(list_len - 1);
                        let (title, seed, target) = if *section == 0 {
                            (
                                "Relink Parent Folder",
                                self.config.parent_folders[idx].clone(),
                                DirectoryPickerTarget::SettingsRelinkParentFolder(idx),
                            )
                        } else {
                            (
                                "Relink Pinned Path",
                                self.config.pinned_paths[idx].clone(),
                                DirectoryPickerTarget::SettingsRelinkPinnedPath(idx),
                            )
                        };
                        keep_modal = false;
                        self.modal = Some(ActiveModal::DirectoryPicker(Box::new(
                            DirectoryPickerState::open(title, &seed, target),
                        )));
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') if list_len > 0 => {
                        let idx = (*selected_idx).min(list_len - 1);
                        let target_path = if *section == 0 {
                            self.config.parent_folders[idx].clone()
                        } else {
                            self.config.pinned_paths[idx].clone()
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
                    KeyCode::Char('d') | KeyCode::Char('D') if list_len > 0 => {
                        let idx = (*selected_idx).min(list_len - 1);
                        if *section == 0 {
                            self.config.parent_folders.remove(idx);
                        } else {
                            self.config.pinned_paths.remove(idx);
                        }
                        let _ = self.config.save(&self.paths);
                        self.projects = discover_projects(&self.config);
                        *selected_idx = idx.saturating_sub(1);
                        *status_msg = Some("Removed path.".to_string());
                    }
                    _ => {}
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
        }

        if keep_modal && self.modal.is_none() {
            self.modal = Some(modal);
        }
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
            DirectoryPickerTarget::SettingsAddParentFolder => {
                if !self.config.parent_folders.contains(&picked) {
                    self.config.parent_folders.push(picked);
                }
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: self.config.parent_folders.len().saturating_sub(1),
                    status_msg: Some("Added parent folder.".to_string()),
                });
            }
            DirectoryPickerTarget::SettingsAddPinnedPath => {
                if !self.config.pinned_paths.contains(&picked) {
                    self.config.pinned_paths.push(picked);
                }
                let _ = self.config.save(&self.paths);
                self.projects = discover_projects(&self.config);
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 1,
                    selected_idx: self.config.pinned_paths.len().saturating_sub(1),
                    status_msg: Some("Added pinned path.".to_string()),
                });
            }
            DirectoryPickerTarget::SettingsRelinkParentFolder(idx) => {
                if idx < self.config.parent_folders.len() {
                    self.config.parent_folders[idx] = picked;
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                }
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: idx,
                    status_msg: Some("Relinked parent folder.".to_string()),
                });
            }
            DirectoryPickerTarget::SettingsRelinkPinnedPath(idx) => {
                if idx < self.config.pinned_paths.len() {
                    self.config.pinned_paths[idx] = picked;
                    let _ = self.config.save(&self.paths);
                    self.projects = discover_projects(&self.config);
                }
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 1,
                    selected_idx: idx,
                    status_msg: Some("Relinked pinned path.".to_string()),
                });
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
            DirectoryPickerTarget::SettingsAddParentFolder
            | DirectoryPickerTarget::SettingsRelinkParentFolder(_) => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 0,
                    selected_idx: 0,
                    status_msg: None,
                });
            }
            DirectoryPickerTarget::SettingsAddPinnedPath
            | DirectoryPickerTarget::SettingsRelinkPinnedPath(_) => {
                self.modal = Some(ActiveModal::ManageFolders {
                    section: 1,
                    selected_idx: 0,
                    status_msg: None,
                });
            }
            DirectoryPickerTarget::NewProjectParent => {
                self.open_new_project_modal();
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

        if self.modal.is_some() || self.screen != AppScreen::Workspace {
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
            if let Some(cockpit_rect) = self.workspace_ui.cockpit_button_rect {
                if rect_contains(cockpit_rect, mouse.column, mouse.row) {
                    self.execute_action(Action::OpenCockpit);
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
                    self.workspace_ui.sidebar_focused = true;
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
        }

        // Forward mouse events to the pane under the pointer if the child requested mouse tracking.
        for (sess_id, rect) in &self.workspace_ui.pane_rects {
            if rect_contains(*rect, mouse.column, mouse.row) {
                let mode = self
                    .pool
                    .get(sess_id)
                    .and_then(|s| {
                        s.parser
                            .lock()
                            .ok()
                            .map(|p| p.screen().mouse_protocol_mode())
                    })
                    .unwrap_or(vt100::MouseProtocolMode::None);
                if let Some(bytes) = mouse_event_to_pty_bytes(mouse, *rect, mode) {
                    let _ = self.pool.write_input(sess_id, &bytes);
                }
                break;
            }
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
                    name_input: String::new(),
                });
            }
            Action::SwapHarness => {
                self.modal = Some(ActiveModal::SwapHarness { selected_idx: 0 });
            }
            Action::SplitVertical => {
                let _ = self.split_focused_pane(SplitDirection::Vertical);
            }
            Action::SplitHorizontal => {
                let _ = self.split_focused_pane(SplitDirection::Horizontal);
            }
            Action::NewTab => {
                let _ = self.spawn_new_default_tab();
            }
            Action::ClosePane => {
                if let Some(focused) = self.workspaces.focused_session_id().map(str::to_string) {
                    self.workspaces.remove_session_references(&focused);
                    self.pool.kill_session(&focused);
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
        self.sync_pane_sizes();
        self.persist_last_session();
        self.workspace_ui.toast = Some(format!("Closed tab '{}'", tab.title));
    }

    fn run_palette_command(&mut self, id: &str) {
        match id {
            "cockpit" => self.execute_action(Action::OpenCockpit),
            "new_tab" => self.execute_action(Action::NewTab),
            "close_pane" => self.execute_action(Action::ClosePane),
            "close_tab" => self.execute_action(Action::CloseTab),
            "split_v" => self.execute_action(Action::SplitVertical),
            "split_h" => self.execute_action(Action::SplitHorizontal),
            "smart_paste" => self.execute_action(Action::SmartPaste),
            "save_ws" => self.execute_action(Action::SaveWorkspace),
            "swap_harness" => self.execute_action(Action::SwapHarness),
            "toggle_sidebar" => self.execute_action(Action::ToggleSidebar),
            "settings" => self.execute_action(Action::OpenSettings),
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

    fn sync_cockpit_inspector_for_selection(&mut self) {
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

        if let Some((installed_h, preset_name, _)) =
            resolve_default_harness_for_project(&proj.path, &self.config, &self.installed_harnesses)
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
            }
        }
    }

    fn launch_selected_cockpit_project(&mut self) -> Result<()> {
        let filtered = filter_projects(&self.projects, &self.cockpit.search_query);
        let selected_entry = filtered
            .get(
                self.cockpit
                    .selected_project_idx
                    .min(filtered.len().saturating_sub(1)),
            )
            .copied();
        if let Some(entry) = selected_entry {
            if entry.missing {
                anyhow::bail!(
                    "Directory missing ({}): press C to recreate, E to relink, or D to remove",
                    entry.path.display()
                );
            }
        }
        let proj_path = selected_entry
            .map(|p| p.path.clone())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let harness_id = self
            .installed_harnesses
            .get(self.cockpit.selected_harness_idx)
            .map(|h| h.def.id.clone())
            .unwrap_or_else(|| "shell".to_string());
        let preset_name = self
            .installed_harnesses
            .get(self.cockpit.selected_harness_idx)
            .and_then(|h| {
                h.def
                    .all_presets()
                    .get(self.cockpit.selected_preset_idx)
                    .map(|p| p.name.clone())
            })
            .unwrap_or_else(|| "Default".to_string());

        self.config.record_recent_project(&proj_path);
        self.config
            .remember_project_harness(&proj_path, &harness_id, &preset_name, vec![]);
        let _ = self.config.save(&self.paths);

        let recipe = self.cockpit.selected_recipe();
        let primary_id =
            self.spawn_project_session(&proj_path, &harness_id, &preset_name, vec![])?;

        let root = match recipe {
            LayoutRecipe::Solo => LayoutNode::Leaf {
                session_id: primary_id.clone(),
            },
            LayoutRecipe::TwinAgents => {
                let sec =
                    self.spawn_project_session(&proj_path, &harness_id, &preset_name, vec![])?;
                LayoutNode::Split {
                    direction: SplitDirection::Vertical,
                    ratio: 50,
                    first: Box::new(LayoutNode::Leaf {
                        session_id: primary_id.clone(),
                    }),
                    second: Box::new(LayoutNode::Leaf { session_id: sec }),
                }
            }
            LayoutRecipe::AgentPlusUtility => {
                let util_harness = self.default_utility_harness_id();
                let sec =
                    self.spawn_project_session(&proj_path, &util_harness, "Default", vec![])?;
                LayoutNode::Split {
                    direction: SplitDirection::Vertical,
                    ratio: 70,
                    first: Box::new(LayoutNode::Leaf {
                        session_id: primary_id.clone(),
                    }),
                    second: Box::new(LayoutNode::Leaf { session_id: sec }),
                }
            }
        };

        let tab_id = self.workspaces.allocate_tab_id();
        self.workspaces.tabs.push(Tab {
            id: tab_id,
            title: SessionPool::project_label(&proj_path),
            root,
            focused_session_id: primary_id,
        });
        self.workspaces.active_tab_idx = self.workspaces.tabs.len() - 1;
        self.workspace_ui.sidebar_open = self.config.sidebar_open;
        self.workspace_ui.sidebar_focused = false;
        self.screen = AppScreen::Workspace;
        self.sync_pane_sizes();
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
        let target_harness_id = self
            .config
            .default_harness
            .clone()
            .or_else(|| self.installed_harnesses.first().map(|h| h.def.id.clone()))
            .unwrap_or_else(|| "shell".to_string());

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
        self.screen = AppScreen::Workspace;
        self.sync_pane_sizes();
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

        let id = self.pool.allocate_id(&final_harness_id);
        let title = SessionPool::project_label(project_dir);
        self.pool.spawn_session(SessionSpawnSpec {
            id: id.clone(),
            title,
            project_dir: project_dir.to_path_buf(),
            harness_id: final_harness_id,
            preset_name: preset_name.to_string(),
            resolved_cmd,
            args,
            extra_args,
            rows: 24,
            cols: 80,
        })?;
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
        if !merge {
            self.workspaces.tabs.clear();
            self.workspaces.parked_session_ids.clear();
            self.pool.kill_all();
        }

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
        self.workspaces.active_workspace_name = Some(snap.name);
        self.workspace_ui.sidebar_open = self.config.sidebar_open;
        self.workspace_ui.sidebar_focused = false;
        self.screen = AppScreen::Workspace;
        if missing_dirs > 0 {
            self.workspace_ui.toast = Some(format!(
                "Warning: {} restored session dir(s) missing on disk; fell back to cwd",
                missing_dirs
            ));
        }
        self.sync_pane_sizes();
        self.persist_last_session();
        Ok(())
    }

    fn sync_pane_sizes(&mut self) {
        if self.screen != AppScreen::Workspace {
            return;
        }
        let reserved_bottom = if self.config.show_bottom_bar { 1 } else { 0 };
        let body_h = self
            .viewport_size
            .height
            .saturating_sub(1 + reserved_bottom);
        let sidebar_w = if self.workspace_ui.sidebar_open && self.viewport_size.width >= 48 {
            32
        } else {
            0
        };
        let viewport = Rect::new(
            sidebar_w,
            1,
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
        self.pool.kill_all();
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

        // 3. Workspace + Sidebar + Modal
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
