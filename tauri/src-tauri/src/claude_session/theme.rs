//! T10b §1 «La TUI di Claude»: il tema di Claude Code nei terminali aperti da Cortex.
//!
//! Dalla documentazione (settings-reference, voce `theme`; terminal-config): i temi `light-ansi` e
//! `dark-ansi` usano solo la palette ANSI del terminale, che Cortex prende dal tema. La chiave va nel
//! file `--settings` del terminale (lo stesso degli hook di T10a), quindi vale per quella esecuzione
//! e non tocca `~/.claude/settings.json`. Passo zero, punto 5 (`compat::THEME_VIA_SETTINGS`).
//!
//! Punto 6 (`compat::THEME_PLUGIN_DIR`, **spento**): un tema personalizzato di Cortex, portato da un
//! plugin con `--plugin-dir <data>/claude-theme` e scelto con `"theme": "custom:cortex:<slug>"`, che
//! dà al messaggio utente una fascia tenue dell'accento. Il formato del plugin e il nome del colore
//! del messaggio utente **non sono verificati**: stanno tutti qui sotto ([`PLUGIN_MANIFEST`],
//! [`USER_MESSAGE_KEY`]) e si correggono qui, dopo il giro a mano descritto nel README.

use serde_json::json;
use std::path::{Path, PathBuf};

/// La cartella del plugin del tema, dentro la cartella dati di Cortex (mai sotto `~/.claude`).
pub const PLUGIN_DIR: &str = "claude-theme";
/// Il nome del plugin (il prefisso del tema: `custom:cortex:<slug>`).
pub const PLUGIN_NAME: &str = "cortex";
/// Da verificare (punto 6): il percorso del manifesto e della cartella dei temi in un plugin.
pub const PLUGIN_MANIFEST: &str = ".claude-plugin/plugin.json";
pub const PLUGIN_THEMES: &str = "themes";
/// Da verificare (punto 6): la chiave del colore di sfondo del messaggio utente.
pub const USER_MESSAGE_KEY: &str = "userMessageBackground";

/// Ciò che il frontend dice dell'aspetto di Cortex (`set_terminal_appearance`): la variante
/// effettiva e, per il tema personalizzato di Claude, accento e sfondo del terminale.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalAppearance {
    pub dark: bool,
    /// `#rrggbb`.
    #[serde(default)]
    pub accent: Option<String>,
    /// `#rrggbb`: lo sfondo del terminale.
    #[serde(default)]
    pub background: Option<String>,
}

/// Il tema ANSI di Claude Code per la variante.
pub fn ansi_theme(dark: bool) -> &'static str {
    if dark {
        "dark-ansi"
    } else {
        "light-ansi"
    }
}

/// Lo slug del tema personalizzato per la variante.
pub fn custom_slug(dark: bool) -> &'static str {
    if dark {
        "cortex-scuro"
    } else {
        "cortex-chiaro"
    }
}

/// Che cosa aggiunge il tema all'avvio di Claude: il valore di `theme` e gli argomenti in più.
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

/// `a` mescolato a `b` (quota di `a`), in `#rrggbb`.
fn mix(a: [u8; 3], b: [u8; 3], share: f64) -> String {
    let c: Vec<u8> = (0..3)
        .map(|i| (a[i] as f64 * share + b[i] as f64 * (1.0 - share)).round() as u8)
        .collect();
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Scrive il plugin del tema in `<data>/claude-theme` (punto 6). Il messaggio utente su una fascia
/// dell'accento al 14% sullo sfondo del terminale.
pub fn write_plugin(data: &Path, a: &TerminalAppearance) -> std::io::Result<PathBuf> {
    let dir = data.join(PLUGIN_DIR);
    let manifest = dir.join(PLUGIN_MANIFEST);
    if let Some(p) = manifest.parent() {
        std::fs::create_dir_all(p)?;
    }
    let text = serde_json::to_string_pretty(&json!({
        "name": PLUGIN_NAME,
        "version": "1.0.0",
        "description": "Il tema di Cortex per Claude Code (fascia sul messaggio utente).",
    }))
    .map_err(std::io::Error::other)?;
    write_if_changed(&manifest, &text)?;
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
    write_if_changed(&themes.join(format!("{slug}.json")), &text)?;
    Ok(dir)
}

fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Il tema di Claude per un terminale: `None` se l'interruttore è spento o il punto 5 non regge.
/// Con il punto 6 il tema personalizzato (e il suo plugin scritto nella cartella dati), altrimenti
/// `light-ansi` / `dark-ansi`.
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
            Err(e) => eprintln!("cortex: plugin del tema di Claude non scritto: {e}"),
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
    fn tema_secondo_variante_e_interruttore() {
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
    fn plugin_del_tema_nella_cartella_dati() {
        let dir = tempfile::Builder::new()
            .prefix("cortex-tema-")
            .tempdir_in("/tmp")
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
        // 14% di #5250cc su #f1efea.
        assert_eq!(theme["colors"][USER_MESSAGE_KEY], "#dbd9e6");
    }
}
