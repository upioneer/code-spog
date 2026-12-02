use crate::config::KeymapPreset;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    SplitVertical,
    SplitHorizontal,
    ResizePaneGrow,
    ResizePaneShrink,
    ClosePane,
    FocusNextPane,
    FocusPrevPane,
    NewTab,
    CloseTab,
    JumpTab(usize),
    NextTab,
    PrevTab,
    ToggleSidebar,
    SmartPaste,
    OpenCommandPalette,
    OpenCockpit,
    OpenSettings,
    SaveWorkspace,
    ParkSession,
    TogglePassThrough,
    ToggleBottomBar,
    SwapHarness,
    Quit,
}

impl Action {
    pub fn from_config_key(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "split_vertical" => Some(Self::SplitVertical),
            "split_horizontal" => Some(Self::SplitHorizontal),
            "resize_pane_grow" => Some(Self::ResizePaneGrow),
            "resize_pane_shrink" => Some(Self::ResizePaneShrink),
            "close_pane" => Some(Self::ClosePane),
            "focus_next_pane" => Some(Self::FocusNextPane),
            "focus_prev_pane" => Some(Self::FocusPrevPane),
            "new_tab" => Some(Self::NewTab),
            "close_tab" => Some(Self::CloseTab),
            "next_tab" => Some(Self::NextTab),
            "prev_tab" => Some(Self::PrevTab),
            "toggle_sidebar" => Some(Self::ToggleSidebar),
            "smart_paste" => Some(Self::SmartPaste),
            "open_command_palette" => Some(Self::OpenCommandPalette),
            "open_cockpit" => Some(Self::OpenCockpit),
            "open_settings" => Some(Self::OpenSettings),
            "save_workspace" => Some(Self::SaveWorkspace),
            "park_session" => Some(Self::ParkSession),
            "toggle_pass_through" => Some(Self::TogglePassThrough),
            "toggle_bottom_bar" => Some(Self::ToggleBottomBar),
            "swap_harness" => Some(Self::SwapHarness),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyInputOutcome {
    Action(Action),
    ForwardToPty,
    PrefixArmed,
    PrefixCancelled,
    ExitedPassThrough,
}

#[derive(Debug, Clone)]
pub struct KeybindEngine {
    pub preset: KeymapPreset,
    pub prefix_armed: bool,
    pub pass_through: bool,
    custom_prefix_keys: HashMap<String, Action>,
    custom_chord_keys: HashMap<String, Action>,
}

impl KeybindEngine {
    pub fn new(preset: KeymapPreset, overrides: &HashMap<String, String>) -> Self {
        let mut custom_prefix_keys = HashMap::new();
        let mut custom_chord_keys = HashMap::new();

        for (action_name, binding) in overrides {
            if let Some(action) = Action::from_config_key(action_name) {
                let norm = binding.trim().to_ascii_lowercase();
                if norm.contains('+') {
                    custom_chord_keys.insert(norm, action);
                } else {
                    custom_prefix_keys.insert(norm, action);
                }
            }
        }

        Self {
            preset,
            prefix_armed: false,
            pass_through: false,
            custom_prefix_keys,
            custom_chord_keys,
        }
    }

    pub fn mode_label(&self) -> &'static str {
        if self.pass_through {
            "PASSTHROUGH (F12 exits)"
        } else if self.prefix_armed {
            "Ctrl+Space -> key (Esc cancel)"
        } else {
            match self.preset {
                KeymapPreset::Prefix => "Menu: Ctrl+Space",
                KeymapPreset::DirectChords => "Direct Chords",
            }
        }
    }

    pub fn process_workspace_key(&mut self, key: KeyEvent) -> KeyInputOutcome {
        if self.pass_through {
            if is_passthrough_exit(key) {
                self.pass_through = false;
                return KeyInputOutcome::ExitedPassThrough;
            }
            return KeyInputOutcome::ForwardToPty;
        }

        if let Some(action) = self.match_custom_chord(key) {
            self.prefix_armed = false;
            return KeyInputOutcome::Action(action);
        }

        match self.preset {
            KeymapPreset::Prefix => self.process_prefix_mode(key),
            KeymapPreset::DirectChords => self.process_direct_chords(key),
        }
    }

    fn process_prefix_mode(&mut self, key: KeyEvent) -> KeyInputOutcome {
        if self.prefix_armed {
            self.prefix_armed = false;
            if is_ctrl_space(key) {
                return KeyInputOutcome::ForwardToPty;
            }
            if key.code == KeyCode::Esc {
                return KeyInputOutcome::PrefixCancelled;
            }

            if let KeyCode::Char(c) = key.code {
                let lower = c.to_ascii_lowercase().to_string();
                if let Some(act) = self.custom_prefix_keys.get(&lower) {
                    return KeyInputOutcome::Action(act.clone());
                }
            }

            if let Some(act) = default_prefix_action(key) {
                if act == Action::TogglePassThrough {
                    self.pass_through = true;
                }
                return KeyInputOutcome::Action(act);
            }
            return KeyInputOutcome::PrefixCancelled;
        }

        if is_ctrl_space(key) {
            self.prefix_armed = true;
            return KeyInputOutcome::PrefixArmed;
        }

        if is_passthrough_exit(key) {
            self.pass_through = true;
            return KeyInputOutcome::Action(Action::TogglePassThrough);
        }

        KeyInputOutcome::ForwardToPty
    }

    fn process_direct_chords(&mut self, key: KeyEvent) -> KeyInputOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        if alt && !ctrl {
            match key.code {
                KeyCode::Char('|') => return KeyInputOutcome::Action(Action::SplitVertical),
                KeyCode::Char('\\') => return KeyInputOutcome::Action(Action::SplitVertical),
                KeyCode::Char('-') | KeyCode::Char('_') => {
                    return KeyInputOutcome::Action(Action::SplitHorizontal)
                }
                KeyCode::Char(']')
                | KeyCode::Char('>')
                | KeyCode::Char('+')
                | KeyCode::Char('=') => return KeyInputOutcome::Action(Action::ResizePaneGrow),
                KeyCode::Char('[') | KeyCode::Char('<') => {
                    return KeyInputOutcome::Action(Action::ResizePaneShrink)
                }
                KeyCode::Char(c @ '1'..='9') => {
                    let idx = (c as usize) - ('1' as usize);
                    return KeyInputOutcome::Action(Action::JumpTab(idx));
                }
                KeyCode::Char('w') | KeyCode::Char('W') => {
                    return KeyInputOutcome::Action(Action::CloseTab)
                }
                KeyCode::Tab => return KeyInputOutcome::Action(Action::FocusNextPane),
                _ => {}
            }
        }

        if ctrl && shift {
            if let KeyCode::Char(c) = key.code {
                match c.to_ascii_lowercase() {
                    'p' => return KeyInputOutcome::Action(Action::OpenCommandPalette),
                    'v' => return KeyInputOutcome::Action(Action::SmartPaste),
                    's' => return KeyInputOutcome::Action(Action::ToggleSidebar),
                    'h' => return KeyInputOutcome::Action(Action::SwapHarness),
                    't' => return KeyInputOutcome::Action(Action::NewTab),
                    'w' => return KeyInputOutcome::Action(Action::SaveWorkspace),
                    'x' => return KeyInputOutcome::Action(Action::ClosePane),
                    'k' => return KeyInputOutcome::Action(Action::OpenCockpit),
                    'q' => return KeyInputOutcome::Action(Action::Quit),
                    _ => {}
                }
            }
        }

        if is_passthrough_exit(key) {
            self.pass_through = true;
            return KeyInputOutcome::Action(Action::TogglePassThrough);
        }

        // Still allow Ctrl+Space as a quick fallback leader even in DirectChords.
        if is_ctrl_space(key) {
            self.prefix_armed = true;
            return KeyInputOutcome::PrefixArmed;
        }

        KeyInputOutcome::ForwardToPty
    }

    fn match_custom_chord(&self, key: KeyEvent) -> Option<Action> {
        let spec = format_key_spec(key);
        self.custom_chord_keys.get(&spec).cloned()
    }
}

fn is_ctrl_space(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char(' ') | KeyCode::Null)
}

fn is_passthrough_exit(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::F(12))
        || (key.modifiers.contains(KeyModifiers::CONTROL)
            && key.modifiers.contains(KeyModifiers::ALT)
            && matches!(key.code, KeyCode::Char('p') | KeyCode::Char('P')))
}

fn default_prefix_action(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Char('|') | KeyCode::Char('\\') => Some(Action::SplitVertical),
        KeyCode::Char('_') | KeyCode::Char('-') => Some(Action::SplitHorizontal),
        KeyCode::Char(']') | KeyCode::Char('>') | KeyCode::Char('+') | KeyCode::Char('=') => {
            Some(Action::ResizePaneGrow)
        }
        KeyCode::Char('[') | KeyCode::Char('<') => Some(Action::ResizePaneShrink),
        KeyCode::Char(c @ '1'..='9') => Some(Action::JumpTab((c as usize) - ('1' as usize))),
        KeyCode::Tab | KeyCode::Char('o') => Some(Action::FocusNextPane),
        KeyCode::BackTab => Some(Action::FocusPrevPane),
        KeyCode::Char('c') | KeyCode::Char('t') => Some(Action::NewTab),
        KeyCode::Char('x') => Some(Action::ClosePane),
        KeyCode::Char('X') => Some(Action::CloseTab),
        KeyCode::Char('n') => Some(Action::NextTab),
        KeyCode::Char('N') => Some(Action::PrevTab),
        KeyCode::Char('s') => Some(Action::ToggleSidebar),
        KeyCode::Char('v') => Some(Action::SmartPaste),
        KeyCode::Char('p') => Some(Action::OpenCommandPalette),
        KeyCode::Char('k') => Some(Action::OpenCockpit),
        KeyCode::Char(',') => Some(Action::OpenSettings),
        KeyCode::Char('w') => Some(Action::SaveWorkspace),
        KeyCode::Char('z') => Some(Action::ParkSession),
        KeyCode::Char('h') => Some(Action::SwapHarness),
        KeyCode::Char('b') => Some(Action::ToggleBottomBar),
        KeyCode::Char('P') => Some(Action::TogglePassThrough),
        KeyCode::Char('q') => Some(Action::Quit),
        _ => None,
    }
}

fn format_key_spec(key: KeyEvent) -> String {
    let mut parts = Vec::new();
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        parts.push("ctrl");
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        parts.push("alt");
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) {
        parts.push("shift");
    }
    let k = match key.code {
        KeyCode::Char(' ') => "space".to_string(),
        KeyCode::Char(c) => c.to_ascii_lowercase().to_string(),
        KeyCode::F(n) => format!("f{}", n),
        KeyCode::Enter => "enter".to_string(),
        KeyCode::Tab => "tab".to_string(),
        KeyCode::Esc => "esc".to_string(),
        _ => "".to_string(),
    };
    if k.is_empty() {
        return String::new();
    }
    parts.push(&k);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    #[test]
    fn test_prefix_mode_sequence_and_passthrough() {
        let mut engine = KeybindEngine::new(KeymapPreset::Prefix, &HashMap::new());

        let leader = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
        assert_eq!(
            engine.process_workspace_key(leader),
            KeyInputOutcome::PrefixArmed
        );
        let pipe = KeyEvent::new(KeyCode::Char('|'), KeyModifiers::SHIFT);
        assert_eq!(
            engine.process_workspace_key(pipe),
            KeyInputOutcome::Action(Action::SplitVertical)
        );

        // PassThrough captures everything except F12.
        assert_eq!(
            engine.process_workspace_key(leader),
            KeyInputOutcome::PrefixArmed
        );
        let upper_p = KeyEvent::new(KeyCode::Char('P'), KeyModifiers::SHIFT);
        assert_eq!(
            engine.process_workspace_key(upper_p),
            KeyInputOutcome::Action(Action::TogglePassThrough)
        );
        assert_eq!(
            engine.process_workspace_key(leader),
            KeyInputOutcome::ForwardToPty
        );
        assert_eq!(
            engine.process_workspace_key(KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE)),
            KeyInputOutcome::ExitedPassThrough
        );
    }

    #[test]
    fn test_held_keys_repeat_through_prefix_mode() {
        let mut engine = KeybindEngine::new(KeymapPreset::Prefix, &HashMap::new());
        // Held (auto-repeat) keys must flow to the pty exactly like presses.
        for kind in [KeyEventKind::Press, KeyEventKind::Repeat] {
            let mut key = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
            key.kind = kind;
            assert_eq!(
                engine.process_workspace_key(key),
                KeyInputOutcome::ForwardToPty,
                "kind {kind:?} was swallowed"
            );
        }
    }

    #[test]
    fn test_direct_chords_and_custom_override() {
        let mut overrides = HashMap::new();
        overrides.insert("open_cockpit".to_string(), "ctrl+k".to_string());
        let mut engine = KeybindEngine::new(KeymapPreset::DirectChords, &overrides);

        let alt_2 = KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT);
        assert_eq!(
            engine.process_workspace_key(alt_2),
            KeyInputOutcome::Action(Action::JumpTab(1))
        );

        let custom = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
        assert_eq!(
            engine.process_workspace_key(custom),
            KeyInputOutcome::Action(Action::OpenCockpit)
        );
    }

    #[test]
    fn test_resize_pane_keybinds_prefix_and_direct_chords() {
        let mut prefix = KeybindEngine::new(KeymapPreset::Prefix, &HashMap::new());
        let leader = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);

        for (code, mods) in [
            (KeyCode::Char(']'), KeyModifiers::NONE),
            (KeyCode::Char('+'), KeyModifiers::SHIFT),
            (KeyCode::Char('='), KeyModifiers::NONE),
        ] {
            assert_eq!(
                prefix.process_workspace_key(leader),
                KeyInputOutcome::PrefixArmed
            );
            assert_eq!(
                prefix.process_workspace_key(KeyEvent::new(code, mods)),
                KeyInputOutcome::Action(Action::ResizePaneGrow)
            );
        }

        for (code, mods) in [
            (KeyCode::Char('['), KeyModifiers::NONE),
            (KeyCode::Char('<'), KeyModifiers::SHIFT),
        ] {
            assert_eq!(
                prefix.process_workspace_key(leader),
                KeyInputOutcome::PrefixArmed
            );
            assert_eq!(
                prefix.process_workspace_key(KeyEvent::new(code, mods)),
                KeyInputOutcome::Action(Action::ResizePaneShrink)
            );
        }

        // '-' remains bound to SplitHorizontal
        assert_eq!(
            prefix.process_workspace_key(leader),
            KeyInputOutcome::PrefixArmed
        );
        assert_eq!(
            prefix.process_workspace_key(KeyEvent::new(KeyCode::Char('-'), KeyModifiers::NONE)),
            KeyInputOutcome::Action(Action::SplitHorizontal)
        );

        let mut dc = KeybindEngine::new(KeymapPreset::DirectChords, &HashMap::new());
        assert_eq!(
            dc.process_workspace_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::ALT)),
            KeyInputOutcome::Action(Action::ResizePaneGrow)
        );
        assert_eq!(
            dc.process_workspace_key(KeyEvent::new(KeyCode::Char('='), KeyModifiers::ALT)),
            KeyInputOutcome::Action(Action::ResizePaneGrow)
        );
        assert_eq!(
            dc.process_workspace_key(KeyEvent::new(KeyCode::Char('['), KeyModifiers::ALT)),
            KeyInputOutcome::Action(Action::ResizePaneShrink)
        );
        assert_eq!(
            dc.process_workspace_key(KeyEvent::new(KeyCode::Char('-'), KeyModifiers::ALT)),
            KeyInputOutcome::Action(Action::SplitHorizontal)
        );
    }
}
