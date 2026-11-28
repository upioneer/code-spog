use directories::ProjectDirs;
use ratatui::style::Color;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Core 5-token palette shared with `code-scaffold`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub bg: Color,
    pub text: Color,
    pub primary: Color,
    pub secondary: Color,
    pub accent: Color,
}

/// Extended multiplexer tokens derived from a base `Theme` with optional overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MuxTokens {
    pub pane_border_active: Color,
    pub pane_border_inactive: Color,
    pub drop_zone_highlight: Color,
    pub status_running: Color,
    pub status_waiting: Color,
    pub status_idle: Color,
    pub sidebar_bg: Color,
}

/// Complete resolved theme used by all Code SPOG views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTheme {
    pub base: Theme,
    pub mux: MuxTokens,
    pub synced_from_scaffold: bool,
}

/// Serializable custom theme definition stored in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomThemeDef {
    pub name: String,
    pub bg: String,
    pub text: String,
    pub primary: String,
    pub secondary: String,
    pub accent: String,
}

/// Optional hex overrides for `mux` tokens in `config.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MuxTokenOverrides {
    pub pane_border_active: Option<String>,
    pub pane_border_inactive: Option<String>,
    pub drop_zone_highlight: Option<String>,
    pub status_running: Option<String>,
    pub status_waiting: Option<String>,
    pub status_idle: Option<String>,
    pub sidebar_bg: Option<String>,
}

impl Theme {
    pub fn hex_to_color(hex: &str) -> Option<Color> {
        let hex = hex.trim().trim_start_matches('#');
        if hex.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Color::Rgb(r, g, b))
    }

    pub fn color_to_hex(color: &Color) -> String {
        if let Color::Rgb(r, g, b) = color {
            format!("#{:02X}{:02X}{:02X}", r, g, b)
        } else {
            "#FFFFFF".to_string()
        }
    }

    pub fn from_custom_def(def: &CustomThemeDef) -> Option<Self> {
        Some(Self {
            name: def.name.clone(),
            bg: Self::hex_to_color(&def.bg)?,
            text: Self::hex_to_color(&def.text)?,
            primary: Self::hex_to_color(&def.primary)?,
            secondary: Self::hex_to_color(&def.secondary)?,
            accent: Self::hex_to_color(&def.accent)?,
        })
    }

    pub fn cmd() -> Self {
        Self {
            name: "cmd".to_string(),
            bg: Color::Rgb(0, 0, 0),
            text: Color::Rgb(204, 204, 204),
            primary: Color::Rgb(255, 255, 255),
            secondary: Color::Rgb(128, 128, 128),
            accent: Color::Rgb(0, 255, 0),
        }
    }

    pub fn default_theme() -> Self {
        Self {
            name: "default".to_string(),
            bg: Color::Rgb(10, 15, 30),
            text: Color::Rgb(248, 250, 252),
            primary: Color::Rgb(243, 210, 12),
            secondary: Color::Rgb(100, 116, 139),
            accent: Color::Rgb(12, 45, 243),
        }
    }

    pub fn earth() -> Self {
        Self {
            name: "earth".to_string(),
            bg: Color::Rgb(25, 20, 15),
            text: Color::Rgb(248, 250, 252),
            primary: Color::Rgb(123, 167, 88),
            secondary: Color::Rgb(167, 132, 88),
            accent: Color::Rgb(162, 167, 88),
        }
    }

    pub fn knicks_in_5() -> Self {
        Self {
            name: "knicksin5".to_string(),
            bg: Color::Rgb(0, 107, 182),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(245, 132, 38),
            secondary: Color::Rgb(190, 192, 194),
            accent: Color::Rgb(245, 132, 38),
        }
    }

    pub fn lime() -> Self {
        Self {
            name: "lime".to_string(),
            bg: Color::Rgb(15, 30, 15),
            text: Color::Rgb(248, 250, 252),
            primary: Color::Rgb(40, 215, 47),
            secondary: Color::Rgb(120, 215, 40),
            accent: Color::Rgb(208, 215, 40),
        }
    }

    pub fn los_doyers_1() -> Self {
        Self {
            name: "losdoyers1".to_string(),
            bg: Color::Rgb(0, 90, 156),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(239, 62, 66),
            secondary: Color::Rgb(165, 172, 175),
            accent: Color::Rgb(239, 62, 66),
        }
    }

    pub fn los_doyers_2() -> Self {
        Self {
            name: "losdoyers2".to_string(),
            bg: Color::Rgb(255, 255, 255),
            text: Color::Rgb(0, 90, 156),
            primary: Color::Rgb(239, 62, 66),
            secondary: Color::Rgb(0, 90, 156),
            accent: Color::Rgb(165, 172, 175),
        }
    }

    pub fn los_doyers_3() -> Self {
        Self {
            name: "losdoyers3".to_string(),
            bg: Color::Rgb(0, 90, 156),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(165, 172, 175),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(165, 172, 175),
        }
    }

    pub fn ocean() -> Self {
        Self {
            name: "ocean".to_string(),
            bg: Color::Rgb(10, 25, 30),
            text: Color::Rgb(248, 250, 252),
            primary: Color::Rgb(70, 185, 160),
            secondary: Color::Rgb(70, 152, 185),
            accent: Color::Rgb(70, 185, 103),
        }
    }

    pub fn osx() -> Self {
        Self {
            name: "osx".to_string(),
            bg: Color::Rgb(255, 255, 255),
            text: Color::Rgb(0, 0, 0),
            primary: Color::Rgb(0, 122, 255),
            secondary: Color::Rgb(142, 142, 147),
            accent: Color::Rgb(52, 199, 89),
        }
    }

    pub fn plum() -> Self {
        Self {
            name: "plum".to_string(),
            bg: Color::Rgb(10, 15, 30),
            text: Color::Rgb(248, 250, 252),
            primary: Color::Rgb(59, 170, 196),
            secondary: Color::Rgb(59, 102, 196),
            accent: Color::Rgb(85, 59, 196),
        }
    }

    pub fn posh() -> Self {
        Self {
            name: "posh".to_string(),
            bg: Color::Rgb(1, 36, 86),
            text: Color::Rgb(238, 237, 240),
            primary: Color::Rgb(249, 241, 165),
            secondary: Color::Rgb(0, 128, 255),
            accent: Color::Rgb(255, 128, 0),
        }
    }

    pub fn starburst() -> Self {
        Self {
            name: "starburst".to_string(),
            bg: Color::Rgb(15, 15, 10),
            text: Color::Rgb(248, 250, 252),
            primary: Color::Rgb(172, 247, 8),
            secondary: Color::Rgb(52, 247, 8),
            accent: Color::Rgb(247, 203, 8),
        }
    }

    pub fn tifosi() -> Self {
        Self {
            name: "tifosi".to_string(),
            bg: Color::Rgb(239, 26, 45),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(255, 242, 0),
            secondary: Color::Rgb(0, 0, 0),
            accent: Color::Rgb(255, 255, 255),
        }
    }

    pub fn ubu() -> Self {
        Self {
            name: "ubu".to_string(),
            bg: Color::Rgb(48, 10, 36),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(233, 84, 32),
            secondary: Color::Rgb(119, 33, 111),
            accent: Color::Rgb(44, 0, 30),
        }
    }

    pub fn usa_1() -> Self {
        Self {
            name: "usa1".to_string(),
            bg: Color::Rgb(179, 25, 66),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(10, 49, 97),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(10, 49, 97),
        }
    }

    pub fn usa_2() -> Self {
        Self {
            name: "usa2".to_string(),
            bg: Color::Rgb(255, 255, 255),
            text: Color::Rgb(10, 49, 97),
            primary: Color::Rgb(179, 25, 66),
            secondary: Color::Rgb(10, 49, 97),
            accent: Color::Rgb(179, 25, 66),
        }
    }

    pub fn usa_3() -> Self {
        Self {
            name: "usa3".to_string(),
            bg: Color::Rgb(10, 49, 97),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(179, 25, 66),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(179, 25, 66),
        }
    }

    pub fn usa_4() -> Self {
        Self {
            name: "usa4".to_string(),
            bg: Color::Rgb(10, 49, 97),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(255, 255, 255),
            secondary: Color::Rgb(179, 25, 66),
            accent: Color::Rgb(179, 25, 66),
        }
    }

    pub fn who_dat() -> Self {
        Self {
            name: "whodat".to_string(),
            bg: Color::Rgb(0, 0, 0),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(211, 188, 141),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(211, 188, 141),
        }
    }

    pub fn bumble() -> Self {
        Self {
            name: "bumble".to_string(),
            bg: Color::Rgb(0, 0, 0),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(255, 235, 0),
            secondary: Color::Rgb(40, 40, 40),
            accent: Color::Rgb(255, 235, 0),
        }
    }

    pub fn amigo_1() -> Self {
        Self {
            name: "amigo1".to_string(),
            bg: Color::Rgb(0, 104, 71),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(206, 17, 38),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(206, 17, 38),
        }
    }

    pub fn amigo_2() -> Self {
        Self {
            name: "amigo2".to_string(),
            bg: Color::Rgb(206, 17, 38),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(0, 104, 71),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(0, 104, 71),
        }
    }

    pub fn amigo_3() -> Self {
        Self {
            name: "amigo3".to_string(),
            bg: Color::Rgb(255, 255, 255),
            text: Color::Rgb(0, 104, 71),
            primary: Color::Rgb(206, 17, 38),
            secondary: Color::Rgb(0, 104, 71),
            accent: Color::Rgb(206, 17, 38),
        }
    }

    pub fn amigo_4() -> Self {
        Self {
            name: "amigo4".to_string(),
            bg: Color::Rgb(255, 255, 255),
            text: Color::Rgb(206, 17, 38),
            primary: Color::Rgb(0, 104, 71),
            secondary: Color::Rgb(206, 17, 38),
            accent: Color::Rgb(0, 104, 71),
        }
    }

    pub fn bollywood_1() -> Self {
        Self {
            name: "bollywood1".to_string(),
            bg: Color::Rgb(255, 153, 51),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(19, 136, 8),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(19, 136, 8),
        }
    }

    pub fn bollywood_2() -> Self {
        Self {
            name: "bollywood2".to_string(),
            bg: Color::Rgb(19, 136, 8),
            text: Color::Rgb(255, 255, 255),
            primary: Color::Rgb(255, 153, 51),
            secondary: Color::Rgb(255, 255, 255),
            accent: Color::Rgb(255, 153, 51),
        }
    }

    /// All 27 built-in themes matching `code-scaffold` v7.53.0 order and names.
    pub fn built_ins() -> Vec<Self> {
        vec![
            Self::cmd(),
            Self::default_theme(),
            Self::earth(),
            Self::knicks_in_5(),
            Self::lime(),
            Self::los_doyers_1(),
            Self::los_doyers_2(),
            Self::los_doyers_3(),
            Self::ocean(),
            Self::osx(),
            Self::plum(),
            Self::posh(),
            Self::starburst(),
            Self::tifosi(),
            Self::ubu(),
            Self::usa_1(),
            Self::usa_2(),
            Self::usa_3(),
            Self::usa_4(),
            Self::who_dat(),
            Self::bumble(),
            Self::amigo_1(),
            Self::amigo_2(),
            Self::amigo_3(),
            Self::amigo_4(),
            Self::bollywood_1(),
            Self::bollywood_2(),
        ]
    }
}

impl MuxTokens {
    /// Derives cohesive multiplexer surface and status tokens from any 5-color `Theme`.
    pub fn derive_from(theme: &Theme, overrides: &MuxTokenOverrides) -> Self {
        let sidebar_bg = shift_luminance(theme.bg, 8);
        let default_running = Color::Rgb(74, 222, 128);
        let default_waiting = theme.primary;
        let default_idle = theme.secondary;

        Self {
            pane_border_active: overrides
                .pane_border_active
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(theme.primary),
            pane_border_inactive: overrides
                .pane_border_inactive
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(theme.secondary),
            drop_zone_highlight: overrides
                .drop_zone_highlight
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(theme.accent),
            status_running: overrides
                .status_running
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(default_running),
            status_waiting: overrides
                .status_waiting
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(default_waiting),
            status_idle: overrides
                .status_idle
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(default_idle),
            sidebar_bg: overrides
                .sidebar_bg
                .as_deref()
                .and_then(Theme::hex_to_color)
                .unwrap_or(sidebar_bg),
        }
    }
}

fn shift_luminance(color: Color, delta: i16) -> Color {
    match color {
        Color::Rgb(r, g, b) => {
            let is_light = (r as u16 + g as u16 + b as u16) > 384;
            let adj = if is_light { -delta } else { delta };
            Color::Rgb(
                (r as i16 + adj).clamp(0, 255) as u8,
                (g as i16 + adj).clamp(0, 255) as u8,
                (b as i16 + adj).clamp(0, 255) as u8,
            )
        }
        other => other,
    }
}

/// Carries over `theme_idx` and `custom_themes` from an existing `code-scaffold` installation.
pub fn load_code_scaffold_theme_state(override_path: Option<&Path>) -> Option<(usize, Vec<Theme>)> {
    let candidates: Vec<PathBuf> = if let Some(p) = override_path {
        vec![p.to_path_buf()]
    } else {
        let mut list = Vec::new();
        if let Some(dirs) = ProjectDirs::from("com", "upioneer", "code-scaffold") {
            list.push(dirs.config_dir().join("prefs.json"));
        }
        if let Some(dirs) = ProjectDirs::from("com", "upioneer", "code-scaffold-dev") {
            list.push(dirs.config_dir().join("prefs.json"));
        }
        list
    };

    for path in candidates {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(json) = serde_json::from_str::<Value>(&content) {
                let idx = json
                    .get("theme_idx")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize)
                    .unwrap_or(1);
                let mut custom = Vec::new();
                if let Some(arr) = json.get("custom_themes").and_then(|v| v.as_array()) {
                    for v in arr {
                        if let (
                            Some(name),
                            Some(bg),
                            Some(text),
                            Some(primary),
                            Some(secondary),
                            Some(accent),
                        ) = (
                            v.get("name").and_then(|s| s.as_str()),
                            v.get("bg").and_then(|s| s.as_str()),
                            v.get("text").and_then(|s| s.as_str()),
                            v.get("primary").and_then(|s| s.as_str()),
                            v.get("secondary").and_then(|s| s.as_str()),
                            v.get("accent").and_then(|s| s.as_str()),
                        ) {
                            if let (
                                Some(c_bg),
                                Some(c_text),
                                Some(c_prim),
                                Some(c_sec),
                                Some(c_acc),
                            ) = (
                                Theme::hex_to_color(bg),
                                Theme::hex_to_color(text),
                                Theme::hex_to_color(primary),
                                Theme::hex_to_color(secondary),
                                Theme::hex_to_color(accent),
                            ) {
                                custom.push(Theme {
                                    name: name.to_string(),
                                    bg: c_bg,
                                    text: c_text,
                                    primary: c_prim,
                                    secondary: c_sec,
                                    accent: c_acc,
                                });
                            }
                        }
                    }
                }
                return Some((idx, custom));
            }
        }
    }

    None
}

pub struct ThemeEngine;

impl ThemeEngine {
    /// Collects built-in themes, `code-scaffold` custom themes (when sync is active), and local custom themes.
    pub fn all_themes(
        sync_enabled: bool,
        local_custom: &[CustomThemeDef],
        scaffold_prefs_override: Option<&Path>,
    ) -> Vec<Theme> {
        let mut themes = Theme::built_ins();
        if sync_enabled {
            if let Some((_, scaffold_custom)) =
                load_code_scaffold_theme_state(scaffold_prefs_override)
            {
                for t in scaffold_custom {
                    if !themes.iter().any(|existing| existing.name == t.name) {
                        themes.push(t);
                    }
                }
            }
        }
        for def in local_custom {
            if let Some(t) = Theme::from_custom_def(def) {
                if let Some(existing) = themes.iter_mut().find(|x| x.name == t.name) {
                    *existing = t;
                } else {
                    themes.push(t);
                }
            }
        }
        themes
    }

    /// Resolves the active `ResolvedTheme`.
    /// When `config_theme` is `None` and `sync_enabled` is true, carries over `code-scaffold`'s active `theme_idx`.
    /// Otherwise resolves by name or falls back cleanly to `"default"`.
    pub fn resolve(
        config_theme: Option<&str>,
        sync_enabled: bool,
        local_custom: &[CustomThemeDef],
        mux_overrides: &MuxTokenOverrides,
        scaffold_prefs_override: Option<&Path>,
    ) -> ResolvedTheme {
        let all = Self::all_themes(sync_enabled, local_custom, scaffold_prefs_override);

        if let Some(requested) = config_theme {
            if let Some(found) = all
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(requested))
                .cloned()
            {
                let mux = MuxTokens::derive_from(&found, mux_overrides);
                return ResolvedTheme {
                    base: found,
                    mux,
                    synced_from_scaffold: false,
                };
            }
        } else if sync_enabled {
            if let Some((idx, _)) = load_code_scaffold_theme_state(scaffold_prefs_override) {
                if !all.is_empty() {
                    let chosen = all[idx % all.len()].clone();
                    let mux = MuxTokens::derive_from(&chosen, mux_overrides);
                    return ResolvedTheme {
                        base: chosen,
                        mux,
                        synced_from_scaffold: true,
                    };
                }
            }
        }

        let base = Theme::default_theme();
        let mux = MuxTokens::derive_from(&base, mux_overrides);
        ResolvedTheme {
            base,
            mux,
            synced_from_scaffold: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_built_in_theme_count_and_default_palette() {
        let built_ins = Theme::built_ins();
        assert_eq!(built_ins.len(), 27);
        let def = Theme::default_theme();
        assert_eq!(Theme::color_to_hex(&def.bg), "#0A0F1E");
        assert_eq!(Theme::color_to_hex(&def.text), "#F8FAFC");
        assert_eq!(Theme::color_to_hex(&def.primary), "#F3D20C");
        assert_eq!(Theme::color_to_hex(&def.accent), "#0C2DF3");
    }

    #[test]
    fn test_standalone_fallback_without_code_scaffold() {
        let missing = PathBuf::from("/nonexistent/code-scaffold/prefs.json");
        let resolved = ThemeEngine::resolve(
            None,
            true,
            &[],
            &MuxTokenOverrides::default(),
            Some(&missing),
        );
        assert_eq!(resolved.base.name, "default");
        assert!(!resolved.synced_from_scaffold);
    }

    #[test]
    fn test_carry_over_from_code_scaffold_prefs() {
        let dir = tempdir().unwrap();
        let prefs_path = dir.path().join("prefs.json");
        let payload = serde_json::json!({
            "theme_idx": 27,
            "custom_themes": [{
                "name": "neon-spog",
                "bg": "#080D18",
                "text": "#F8FAFC",
                "primary": "#22D3EE",
                "secondary": "#334155",
                "accent": "#F3D20C"
            }]
        });
        fs::write(&prefs_path, serde_json::to_string_pretty(&payload).unwrap()).unwrap();

        let resolved = ThemeEngine::resolve(
            None,
            true,
            &[],
            &MuxTokenOverrides::default(),
            Some(&prefs_path),
        );
        assert!(resolved.synced_from_scaffold);
        assert_eq!(resolved.base.name, "neon-spog");
        assert_eq!(resolved.base.primary, Color::Rgb(34, 211, 238));
    }

    #[test]
    fn test_explicit_theme_and_mux_override() {
        let overrides = MuxTokenOverrides {
            pane_border_active: Some("#FF00FF".to_string()),
            ..Default::default()
        };
        let resolved = ThemeEngine::resolve(Some("ocean"), false, &[], &overrides, None);
        assert_eq!(resolved.base.name, "ocean");
        assert_eq!(resolved.mux.pane_border_active, Color::Rgb(255, 0, 255));
        assert!(!resolved.synced_from_scaffold);
    }
}
