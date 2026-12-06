//! Temi: i tre incorporati (`system` = Chiaro/Scuro/come il sistema, `teamsystem`, `sacredspace`)
//! più i personalizzati, JSON in `<data>/Themes/` nello schema di `DesignTokens.swift` (T3).
//!
//! La validazione è quella di `DesignTokens.decode` Swift, con gli stessi messaggi e lo stesso
//! ordine dei controlli: `id` e `name` obbligatori; `colors`, `typography`, `spacing`, `radii`
//! facoltativi (le chiavi assenti prendono i valori del tema «Sistema macOS»); chiavi di colore
//! sconosciute rifiutate; colori `#RRGGBB`, `#RRGGBBAA` o `system:<nome>`; opacità fra 0 e 1; id
//! fatto di lettere, cifre, `-` e `_`; stili di testo, pesi e dimensioni (6–96) della tipografia.
//! Le altre chiavi (in cima, nella tipografia, nei font) si ignorano, come `JSONDecoder`.
//!
//! L'import (`import`) copia il file così com'è in `Themes/<id>.json`, come `ThemeStore`: gli id
//! dei temi incorporati sono riservati, un personalizzato con lo stesso id si sostituisce.

use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

pub const THEMES_DIR: &str = "Themes";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeMeta {
    pub id: String,
    pub name: String,
    /// Tema personalizzato da `<data>/Themes/`.
    pub custom: bool,
    /// I token validati (solo i personalizzati: gli incorporati sono nel CSS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<DesignTokens>,
}

/// `list_themes`: i temi più gli errori dei file personalizzati che non si leggono.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemesLoad {
    pub themes: Vec<ThemeMeta>,
    pub errors: Vec<String>,
}

pub const BUILT_IN: [(&str, &str); 3] = [
    ("system", "Chiaro e Scuro"),
    ("teamsystem", "TeamSystem"),
    ("sacredspace", "SacredSpace"),
];

/* ---------- Token (normalizzati: tutte le chiavi presenti) ---------- */

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorToken {
    /// `#rrggbb`, `#rrggbbaa` o `system:<nome>` (come `ColorValue.string` di Swift).
    pub light: String,
    #[serde(default)]
    pub dark: Option<String>,
    #[serde(default)]
    pub opacity: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontToken {
    #[serde(default)]
    pub text_style: Option<String>,
    #[serde(default)]
    pub size: Option<f64>,
    #[serde(default)]
    pub weight: Option<String>,
    #[serde(default)]
    pub uppercase: Option<bool>,
    #[serde(default)]
    pub tracking: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Typography {
    pub family: Option<String>,
    pub fallback_families: Option<Vec<String>>,
    pub title: FontToken,
    pub h1: FontToken,
    pub h2: FontToken,
    pub h3: FontToken,
    pub body: FontToken,
    pub small: FontToken,
    pub caption: FontToken,
    pub eyebrow: Option<FontToken>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Radii {
    pub xs: f64,
    pub sm: f64,
    pub md: f64,
    pub lg: f64,
    pub pill: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignTokens {
    pub id: String,
    pub name: String,
    /// Le 16 chiavi di `Colors.keys`, sempre tutte.
    pub colors: BTreeMap<String, ColorToken>,
    pub typography: Typography,
    pub spacing: Vec<f64>,
    pub radii: Radii,
    /// T10b: i colori ANSI del terminale, se il tema li dichiara (chiave solo di Cortex Tauri:
    /// Swift la ignora). Vincono sulla corrispondenza dai colori del tema; quelli assenti no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<BTreeMap<String, ColorToken>>,
}

/// T10b: le 16 chiavi di `terminal` (i nomi di xterm).
pub const ANSI_KEYS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];

pub const COLOR_KEYS: [&str; 16] = [
    "accent",
    "surface",
    "surfaceMuted",
    "ink",
    "ink2",
    "ink3",
    "rule",
    "success",
    "warning",
    "danger",
    "info",
    "tagBackground",
    "tagForeground",
    "wikilinkForeground",
    "badgeBackground",
    "badgeForeground",
];

const SYSTEM_COLOR_NAMES: [&str; 27] = [
    "accent",
    "primary",
    "secondary",
    "tertiary",
    "quaternary",
    "separator",
    "link",
    "windowBackground",
    "controlBackground",
    "textBackground",
    "underPageBackground",
    "red",
    "orange",
    "yellow",
    "green",
    "mint",
    "teal",
    "cyan",
    "blue",
    "indigo",
    "purple",
    "pink",
    "brown",
    "gray",
    "white",
    "black",
    "clear",
];

const TEXT_STYLES: [&str; 11] = [
    "largeTitle",
    "title",
    "title2",
    "title3",
    "headline",
    "subheadline",
    "body",
    "callout",
    "footnote",
    "caption",
    "caption2",
];

fn sys(name: &str, opacity: Option<f64>) -> ColorToken {
    ColorToken {
        light: format!("system:{name}"),
        dark: None,
        opacity,
    }
}

fn font(style: &str, weight: Option<&str>) -> FontToken {
    FontToken {
        text_style: Some(style.into()),
        weight: weight.map(String::from),
        ..FontToken::default()
    }
}

/// «Sistema macOS» (`DesignTokens.system`): il ripiego per ogni chiave assente.
pub fn system_tokens() -> DesignTokens {
    let colors: BTreeMap<String, ColorToken> = [
        ("accent", sys("accent", None)),
        ("surface", sys("textBackground", None)),
        ("surfaceMuted", sys("quaternary", Some(0.5))),
        ("ink", sys("primary", None)),
        ("ink2", sys("secondary", None)),
        ("ink3", sys("tertiary", None)),
        ("rule", sys("separator", None)),
        ("success", sys("green", None)),
        ("warning", sys("orange", None)),
        ("danger", sys("red", None)),
        ("info", sys("blue", None)),
        ("tagBackground", sys("purple", Some(0.12))),
        ("tagForeground", sys("purple", None)),
        ("wikilinkForeground", sys("link", None)),
        ("badgeBackground", sys("quaternary", Some(0.6))),
        ("badgeForeground", sys("secondary", None)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    DesignTokens {
        id: "system".into(),
        name: "Sistema macOS".into(),
        colors,
        typography: Typography {
            family: None,
            fallback_families: None,
            title: font("largeTitle", Some("semibold")),
            h1: font("title", Some("bold")),
            h2: font("title2", Some("semibold")),
            h3: font("title3", Some("semibold")),
            body: font("body", None),
            small: font("callout", None),
            caption: font("caption", None),
            eyebrow: None,
        },
        spacing: vec![4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 48.0, 64.0],
        radii: Radii {
            xs: 3.0,
            sm: 6.0,
            md: 10.0,
            lg: 16.0,
            pill: 999.0,
        },
        terminal: None,
    }
}

/* ---------- Errori (testi di `ThemeError` Swift) ---------- */

#[derive(Debug, Clone, PartialEq)]
pub enum ThemeError {
    NotJson(String),
    MissingKey(String),
    UnknownKey(String),
    InvalidValue {
        path: String,
        value: String,
        expected: String,
    },
    ReservedId(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThemeError::NotJson(d) => write!(f, "Il file non è un JSON valido: {d}"),
            ThemeError::MissingKey(p) => write!(f, "Manca la chiave «{p}»."),
            ThemeError::UnknownKey(p) => write!(
                f,
                "Chiave sconosciuta «{p}»: controlla che non sia un refuso."
            ),
            ThemeError::InvalidValue {
                path,
                value,
                expected,
            } => write!(
                f,
                "Valore non valido per «{path}»: «{value}». Atteso {expected}."
            ),
            ThemeError::ReservedId(id) => write!(
                f,
                "L'id «{id}» appartiene a un tema incluso in Cortex: scegline un altro."
            ),
        }
    }
}

impl From<ThemeError> for CortexError {
    fn from(e: ThemeError) -> Self {
        CortexError::InvalidData(e.to_string())
    }
}

const COLOR_EXPECTED: &str = "un colore «#RRGGBB» o «system:nome»";

fn invalid(path: &str, value: &str, expected: &str) -> ThemeError {
    ThemeError::InvalidValue {
        path: path.into(),
        value: value.into(),
        expected: expected.into(),
    }
}

/// `DecodingError.typeMismatch` come lo traduce `DesignTokens.decode`.
fn mismatch(path: &str) -> ThemeError {
    invalid(path, "tipo errato", "il tipo previsto dallo schema")
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.into()
    } else {
        format!("{path}.{key}")
    }
}

/// `String(Double)` di Swift: `2.0`, `1.5`, `0.12`.
fn swift_double(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e16 {
        format!("{x:.1}")
    } else {
        format!("{x}")
    }
}

/* ---------- Decodifica come `JSONDecoder` ---------- */

type R<T> = Result<T, ThemeError>;

/// Valore obbligatorio: assente o `null` → `missingKey`.
fn required<'a>(obj: &'a Map<String, Value>, key: &str, path: &str) -> R<&'a Value> {
    match obj.get(key) {
        None | Some(Value::Null) => Err(ThemeError::MissingKey(join(path, key))),
        Some(v) => Ok(v),
    }
}

/// `decodeIfPresent`: assente o `null` → `None`.
fn optional<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    obj.get(key).filter(|v| !v.is_null())
}

fn string(v: &Value, path: &str) -> R<String> {
    v.as_str().map(String::from).ok_or_else(|| mismatch(path))
}

fn number(v: &Value, path: &str) -> R<f64> {
    v.as_f64().ok_or_else(|| mismatch(path))
}

fn opt_string(obj: &Map<String, Value>, key: &str, path: &str) -> R<Option<String>> {
    optional(obj, key)
        .map(|v| string(v, &join(path, key)))
        .transpose()
}

fn opt_number(obj: &Map<String, Value>, key: &str, path: &str) -> R<Option<f64>> {
    optional(obj, key)
        .map(|v| number(v, &join(path, key)))
        .transpose()
}

fn object<'a>(v: &'a Value, path: &str) -> R<&'a Map<String, Value>> {
    match v {
        Value::Object(m) => Ok(m),
        Value::Null => Err(ThemeError::MissingKey(path.into())),
        _ => Err(mismatch(path)),
    }
}

/// `ColorValue(string:)`: spazi ai lati tolti; `#` + 6 o 8 cifre esadecimali, o un colore di
/// sistema ammesso. Restituisce la forma normalizzata (`ColorValue.string`).
pub fn parse_color(raw: &str) -> Option<String> {
    let value = raw.trim_matches(|c: char| c == ' ' || c == '\t');
    if let Some(name) = value.strip_prefix("system:") {
        return SYSTEM_COLOR_NAMES
            .contains(&name)
            .then(|| format!("system:{name}"));
    }
    let hex = value.strip_prefix('#')?;
    if !(hex.len() == 6 || hex.len() == 8) || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let hex = hex.to_ascii_lowercase();
    // Un'opacità piena non si scrive (`#rrggbbff` → `#rrggbb`), come `ColorValue.string`.
    Some(if hex.len() == 8 && hex.ends_with("ff") {
        format!("#{}", &hex[..6])
    } else {
        format!("#{hex}")
    })
}

fn color_value(raw: &str, path: &str) -> R<String> {
    parse_color(raw).ok_or_else(|| invalid(path, raw, COLOR_EXPECTED))
}

fn color_token(v: &Value, path: &str) -> R<ColorToken> {
    match v {
        Value::String(s) => Ok(ColorToken {
            light: color_value(s, path)?,
            dark: None,
            opacity: None,
        }),
        Value::Object(m) => {
            let light = string(required(m, "light", path)?, &join(path, "light"))?;
            let light = color_value(&light, path)?;
            let dark = opt_string(m, "dark", path)?
                .map(|d| color_value(&d, path))
                .transpose()?;
            let opacity = opt_number(m, "opacity", path)?;
            if let Some(o) = opacity {
                if !(0.0..=1.0).contains(&o) {
                    return Err(invalid(
                        &join(path, "opacity"),
                        &swift_double(o),
                        "un numero tra 0 e 1",
                    ));
                }
            }
            Ok(ColorToken {
                light,
                dark,
                opacity,
            })
        }
        Value::Null => Err(ThemeError::MissingKey(path.into())),
        _ => Err(mismatch(path)),
    }
}

fn font_token(v: &Value, path: &str) -> R<FontToken> {
    let m = object(v, path)?;
    Ok(FontToken {
        text_style: opt_string(m, "textStyle", path)?,
        size: opt_number(m, "size", path)?,
        weight: opt_string(m, "weight", path)?,
        uppercase: optional(m, "uppercase")
            .map(|u| {
                u.as_bool()
                    .ok_or_else(|| mismatch(&join(path, "uppercase")))
            })
            .transpose()?,
        tracking: opt_number(m, "tracking", path)?,
    })
}

fn resolved_weight(w: &str) -> bool {
    matches!(
        w.to_lowercase().as_str(),
        "ultralight"
            | "100"
            | "thin"
            | "200"
            | "light"
            | "300"
            | "regular"
            | "normal"
            | "400"
            | "medium"
            | "500"
            | "semibold"
            | "600"
            | "bold"
            | "700"
            | "heavy"
            | "800"
            | "black"
            | "900"
    )
}

/// `DesignTokens.decode(data)`: i token validati, o l'errore come lo dà Swift.
pub fn decode(bytes: &[u8]) -> R<DesignTokens> {
    let root: Value =
        serde_json::from_slice(bytes).map_err(|e| ThemeError::NotJson(e.to_string()))?;
    let obj = object(&root, "").map_err(|_| mismatch(""))?;
    let fallback = system_tokens();
    let id = string(required(obj, "id", "")?, "id")?;
    let name = string(required(obj, "name", "")?, "name")?;

    let colors = match optional(obj, "colors") {
        None => fallback.colors.clone(),
        Some(v) => {
            let m = object(v, "colors")?;
            let mut parsed = BTreeMap::new();
            for (k, v) in m {
                parsed.insert(k.clone(), color_token(v, &join("colors", k))?);
            }
            if let Some(unknown) = parsed.keys().find(|k| !COLOR_KEYS.contains(&k.as_str())) {
                return Err(ThemeError::UnknownKey(join("colors", unknown)));
            }
            let mut colors = fallback.colors.clone();
            colors.extend(parsed);
            colors
        }
    };

    let typography = match optional(obj, "typography") {
        None => fallback.typography.clone(),
        Some(v) => {
            let p = "typography";
            let m = object(v, p)?;
            let fb = &fallback.typography;
            let role = |key: &str, fb: &FontToken| -> R<FontToken> {
                optional(m, key)
                    .map(|v| font_token(v, &join(p, key)))
                    .transpose()
                    .map(|t| t.unwrap_or_else(|| fb.clone()))
            };
            Typography {
                family: opt_string(m, "family", p)?,
                fallback_families: optional(m, "fallbackFamilies")
                    .map(|v| {
                        let path = join(p, "fallbackFamilies");
                        let arr = v.as_array().ok_or_else(|| mismatch(&path))?;
                        arr.iter()
                            .enumerate()
                            .map(|(i, x)| string(x, &format!("{path}.Index {i}")))
                            .collect::<R<Vec<_>>>()
                    })
                    .transpose()?,
                title: role("title", &fb.title)?,
                h1: role("h1", &fb.h1)?,
                h2: role("h2", &fb.h2)?,
                h3: role("h3", &fb.h3)?,
                body: role("body", &fb.body)?,
                small: role("small", &fb.small)?,
                caption: role("caption", &fb.caption)?,
                eyebrow: optional(m, "eyebrow")
                    .map(|v| font_token(v, &join(p, "eyebrow")))
                    .transpose()?,
            }
        }
    };

    let spacing = match optional(obj, "spacing") {
        None => fallback.spacing.clone(),
        Some(v) => v
            .as_array()
            .ok_or_else(|| mismatch("spacing"))?
            .iter()
            .enumerate()
            .map(|(i, x)| number(x, &format!("spacing.Index {i}")))
            .collect::<R<Vec<_>>>()?,
    };

    let radii = match optional(obj, "radii") {
        None => fallback.radii,
        Some(v) => {
            let m = object(v, "radii")?;
            let fb = fallback.radii;
            Radii {
                xs: opt_number(m, "xs", "radii")?.unwrap_or(fb.xs),
                sm: opt_number(m, "sm", "radii")?.unwrap_or(fb.sm),
                md: opt_number(m, "md", "radii")?.unwrap_or(fb.md),
                lg: opt_number(m, "lg", "radii")?.unwrap_or(fb.lg),
                pill: opt_number(m, "pill", "radii")?.unwrap_or(fb.pill),
            }
        }
    };

    let trimmed = id.trim_matches(|c: char| c == ' ' || c == '\t');
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return Err(invalid("id", &id, "lettere, cifre, «-» o «_»"));
    }
    let t = &typography;
    for (role, token) in [
        ("title", Some(&t.title)),
        ("h1", Some(&t.h1)),
        ("h2", Some(&t.h2)),
        ("h3", Some(&t.h3)),
        ("body", Some(&t.body)),
        ("small", Some(&t.small)),
        ("caption", Some(&t.caption)),
        ("eyebrow", t.eyebrow.as_ref()),
    ] {
        let Some(token) = token else { continue };
        if let Some(style) = &token.text_style {
            if !TEXT_STYLES.contains(&style.as_str()) {
                return Err(invalid(
                    &format!("typography.{role}.textStyle"),
                    style,
                    "uno stile di testo di sistema (es. «body»)",
                ));
            }
        }
        if let Some(w) = &token.weight {
            if !resolved_weight(w) {
                return Err(invalid(
                    &format!("typography.{role}.weight"),
                    w,
                    "«regular», «bold» o un peso CSS (400, 700…)",
                ));
            }
        }
        if let Some(size) = token.size {
            if !(6.0..=96.0).contains(&size) {
                return Err(invalid(
                    &format!("typography.{role}.size"),
                    &swift_double(size),
                    "una dimensione tra 6 e 96 punti",
                ));
            }
        }
    }

    // T10b: `terminal`, i colori ANSI (stesse regole dei colori; chiavi sconosciute rifiutate),
    // dopo i controlli di Swift: un file che Swift rifiuta dà lo stesso errore.
    let terminal = match optional(obj, "terminal") {
        None => None,
        Some(v) => {
            let m = object(v, "terminal")?;
            let mut parsed = BTreeMap::new();
            for (k, v) in m {
                parsed.insert(k.clone(), color_token(v, &join("terminal", k))?);
            }
            if let Some(unknown) = parsed.keys().find(|k| !ANSI_KEYS.contains(&k.as_str())) {
                return Err(ThemeError::UnknownKey(join("terminal", unknown)));
            }
            Some(parsed)
        }
    };

    Ok(DesignTokens {
        id: trimmed.to_string(),
        name,
        colors,
        typography,
        spacing,
        radii,
        terminal,
    })
}

/* ---------- Elenco e import ---------- */

fn built_in() -> Vec<ThemeMeta> {
    BUILT_IN
        .iter()
        .map(|(id, name)| ThemeMeta {
            id: (*id).into(),
            name: (*name).into(),
            custom: false,
            tokens: None,
        })
        .collect()
}

pub fn is_built_in(id: &str) -> bool {
    BUILT_IN.iter().any(|(b, _)| *b == id)
}

/// Incorporati per primi, poi i personalizzati validi in ordine di nome file (come
/// `ThemeStore.loadCustom`): id doppi o di un incorporato saltati, file non validi negli errori.
pub fn load(data_dir: &Path) -> ThemesLoad {
    let mut themes = built_in();
    let mut errors = vec![];
    if !data_dir.is_absolute() {
        return ThemesLoad { themes, errors };
    }
    let Ok(entries) = std::fs::read_dir(data_dir.join(THEMES_DIR)) else {
        return ThemesLoad { themes, errors };
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort_by_key(|p| p.file_name().map(|n| n.to_os_string()));
    for file in files {
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let result = std::fs::read(&file)
            .map_err(|e| ThemeError::NotJson(e.to_string()))
            .and_then(|b| decode(&b));
        match result {
            Ok(t) => {
                if themes.iter().any(|x| x.id == t.id) {
                    continue;
                }
                themes.push(ThemeMeta {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    custom: true,
                    tokens: Some(t),
                });
            }
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    ThemesLoad { themes, errors }
}

pub fn list(data_dir: &Path) -> Vec<ThemeMeta> {
    load(data_dir).themes
}

/// «Importa tema…»: valida il JSON e lo copia in `Themes/<id>.json` (scrittura atomica). Un
/// personalizzato con lo stesso id si sostituisce; gli id degli incorporati sono riservati.
pub fn import(gate: &WriteGate, source: &Path) -> CortexResult<ThemeMeta> {
    let bytes = std::fs::read(source).map_err(|e| ThemeError::NotJson(e.to_string()))?;
    let tokens = decode(&bytes)?;
    if is_built_in(&tokens.id) {
        return Err(ThemeError::ReservedId(tokens.id).into());
    }
    gate.check()?;
    let dir = gate.path().join(THEMES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| CortexError::io("cartella dei temi", &e))?;
    json_io::write_atomic(&dir.join(format!("{}.json", tokens.id)), &bytes)?;
    Ok(ThemeMeta {
        id: tokens.id.clone(),
        name: tokens.name.clone(),
        custom: true,
        tokens: Some(tokens),
    })
}
