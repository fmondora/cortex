//! T10b §1 «Claude's TUI»: Claude Code's theme in the terminals opened by Cortex.
//!
//! From the documentation (settings-reference, `theme` entry; terminal-config): the `light-ansi` and
//! `dark-ansi` themes use only the terminal's ANSI palette, which Cortex takes from the theme. The key
//! goes into the terminal's `--settings` file (the same as the T10a hooks), so it holds for that run
//! and does not touch `~/.claude/settings.json`. Step zero, point 5 (`compat::THEME_VIA_SETTINGS`).
//!
//! Point 6 (`compat::THEME_PLUGIN_DIR`, **off**): a custom Cortex theme, brought by a plugin with
//! `--plugin-dir <data>/claude-theme` and chosen with `"theme": "custom:cortex:<slug>"`, that gives the
//! user message a faint band of the accent. The plugin format and the name of the user message color
//! **are not verified**: they are all below ([`PLUGIN_MANIFEST`], [`USER_MESSAGE_KEY`]) and are fixed
//! here, after the manual run described in the README.

use serde_json::json;
use std::path::{Path, PathBuf};

/// The theme plugin's folder, inside Cortex's data folder (never under `~/.claude`).
pub const PLUGIN_DIR: &str = "claude-theme";
/// The plugin's name (the theme prefix: `custom:cortex:<slug>`).
pub const PLUGIN_NAME: &str = "cortex";
/// To verify (point 6): the path of the manifest and of the themes folder in a plugin.
pub const PLUGIN_MANIFEST: &str = ".claude-plugin/plugin.json";
pub const PLUGIN_THEMES: &str = "themes";
/// To verify (point 6): the key of the user message background color.
pub const USER_MESSAGE_KEY: &str = "userMessageBackground";

/// What the frontend says about Cortex's appearance (`set_terminal_appearance`): the effective variant
/// and, for Claude's custom theme, the terminal's accent and background.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalAppearance {
    pub dark: bool,
    /// `#rrggbb`.
    #[serde(default)]
    pub accent: Option<String>,
    /// `#rrggbb`: the terminal background.
    #[serde(default)]
    pub background: Option<String>,
}

/// Claude Code's ANSI theme for the variant.
pub fn ansi_theme(dark: bool) -> &'static str {
    if dark {
        "dark-ansi"
    } else {
        "light-ansi"
    }
}

/// The custom theme's slug for the variant.
pub fn custom_slug(dark: bool) -> &'static str {
    if dark {
        "cortex-scuro"
    } else {
        "cortex-chiaro"
    }
}

/// What the theme adds when Claude starts: the value of `theme` and the extra arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeTheme {
    pub theme: String,
    pub extra_args: Vec<String>,
}

fn hex(c: &str) -> Option<[u8; 3]> {
    let h = c.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// `a` mixed into `b` (share of `a`), as `#rrggbb`.
fn mix(a: [u8; 3], b: [u8; 3], share: f64) -> String {
    let c: Vec<u8> = (0..3)
        .map(|i| (a[i] as f64 * share + b[i] as f64 * (1.0 - share)).round() as u8)
        .collect();
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Writes the theme plugin to `<data>/claude-theme` (point 6). The user message on a band of the accent
/// at 14% over the terminal background.
pub fn write_plugin(data: &Path, a: &TerminalAppearance) -> std::io::Result<PathBuf> {
    let dir = data.join(PLUGIN_DIR);
    let manifest = dir.join(PLUGIN_MANIFEST);
    if let Some(p) = manifest.parent() {
        std::fs::create_dir_all(p)?;
    }
    let text = serde_json::to_string_pretty(&json!({
        "name": PLUGIN_NAME,
        "version": "1.0.0",
        "description": "The Cortex theme for Claude Code (band on the user message).",
    }))
    .map_err(std::io::Error::other)?;
    write_if_changed(data, &manifest, &text)?;
    let themes = dir.join(PLUGIN_THEMES);
    std::fs::create_dir_all(&themes)?;
    let bg = a.background.as_deref().and_then(hex).unwrap_or(if a.dark {
        [18, 17, 16]
    } else {
        [241, 239, 234]
    });
    let accent = a.accent.as_deref().and_then(hex).unwrap_or(if a.dark {
        [155, 154, 252]
    } else {
        [82, 80, 204]
    });
    let slug = custom_slug(a.dark);
    let text = serde_json::to_string_pretty(&json!({
        "name": if a.dark { "Cortex scuro" } else { "Cortex chiaro" },
        "base": ansi_theme(a.dark),
        "colors": { USER_MESSAGE_KEY: mix(accent, bg, 0.14) },
    }))
    .map_err(std::io::Error::other)?;
    write_if_changed(data, &themes.join(format!("{slug}.json")), &text)?;
    Ok(dir)
}

fn write_if_changed(data: &Path, path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    // T34 (H2b): Cortex's own write (guarded while a Full turn runs).
    crate::owned::wrote(data, path, Some(text.as_bytes()));
    Ok(())
}

/// Claude's theme for a terminal: `None` if the switch is off or point 5 does not hold. With point 6
/// the custom theme (and its plugin written in the data folder), otherwise `light-ansi` /
/// `dark-ansi`.
pub fn for_terminal(
    data: &Path,
    enabled: bool,
    compat: &super::compat::Compat,
    appearance: &TerminalAppearance,
) -> Option<ClaudeTheme> {
    if !enabled || !compat.theme_via_settings {
        return None;
    }
    if compat.theme_plugin {
        match write_plugin(data, appearance) {
            Ok(dir) => {
                return Some(ClaudeTheme {
                    theme: format!("custom:{PLUGIN_NAME}:{}", custom_slug(appearance.dark)),
                    extra_args: vec!["--plugin-dir".into(), dir.to_string_lossy().into_owned()],
                })
            }
            Err(e) => eprintln!("cortex: Claude theme plugin not written: {e}"),
        }
    }
    Some(ClaudeTheme {
        theme: ansi_theme(appearance.dark).into(),
        extra_args: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude_session::compat::Compat;

    #[test]
    fn theme_by_variant_and_switch() {
        let d = Path::new("/nonesiste");
        let c = Compat::default();
        let dark = TerminalAppearance {
            dark: true,
            ..Default::default()
        };
        assert_eq!(for_terminal(d, true, &c, &dark).unwrap().theme, "dark-ansi");
        assert_eq!(
            for_terminal(d, true, &c, &TerminalAppearance::default())
                .unwrap()
                .theme,
            "light-ansi"
        );
        assert!(for_terminal(d, false, &c, &dark).is_none());
        let off = Compat {
            theme_via_settings: false,
            ..c
        };
        assert!(for_terminal(d, true, &off, &dark).is_none());
    }

    #[test]
    fn theme_plugin_in_the_data_folder() {
        let dir = tempfile::Builder::new()
            .prefix("cortex-tema-")
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap();
        let c = Compat {
            theme_plugin: true,
            ..Compat::default()
        };
        let a = TerminalAppearance {
            dark: false,
            accent: Some("#5250cc".into()),
            background: Some("#f1efea".into()),
        };
        let t = for_terminal(dir.path(), true, &c, &a).unwrap();
        assert_eq!(t.theme, "custom:cortex:cortex-chiaro");
        assert_eq!(t.extra_args[0], "--plugin-dir");
        assert!(t.extra_args[1].starts_with(dir.path().to_str().unwrap()));
        let theme: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("claude-theme/themes/cortex-chiaro.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(theme["base"], "light-ansi");
        // 14% of #5250cc over #f1efea.
        assert_eq!(theme["colors"][USER_MESSAGE_KEY], "#dbd9e6");
    }
}
