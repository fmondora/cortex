//! T36 (I35, docs/impl/T36-terminal-brain-profiles.md): the brains a terminal can run, their state, their
//! profiles and models, and the area's remembered default.
//!
//! - **Profiles.** Claude Code: Read, Plan, Edit, Full (the [`ChatMode`]s) plus the user's own settings files
//!   `<claude config dir>/settings.<name>.json`; Codex: «Default» plus the `[profiles.<name>]` of
//!   `<codex home>/config.toml` (only the names are read); the others: «Default». Ids: `readOnly`, `plan`, `edit`,
//!   `full`, `default`, `user:<name>`.
//! - **States.** Detected or not, signed in or not (only the presence of the CLI's own login file or API key
//!   variable; Claude's login is in the Keychain and never read), disabled when `tauri/engines-probe.json`
//!   records a status other than the known working ones.
//! - **Area default** (`<data>/terminal-defaults.json`, Tauri-only): the last brain, profile and model the user
//!   opened or switched to in that area.
//!
//! Pure functions over paths and an environment map, so the tests use a fixture HOME.

use super::model::TerminalProgram;
use crate::chat::model::ChatMode;
use crate::error::{CortexError, CortexResult};
use crate::json_io;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DEFAULTS_FILE: &str = "terminal-defaults.json";
const DEFAULTS_VERSION: i64 = 1;
pub const USER_PREFIX: &str = "user:";
pub const DEFAULT_PROFILE: &str = "default";
/// The Claude Code model aliases `claude --help` names (Default = none passed).
pub const CLAUDE_MODELS: [&str; 3] = ["fable", "opus", "sonnet"];
/// The probe statuses that do not disable a terminal (`T31` §0.7): the TUI does not need a headless mode,
/// detection says whether it is installed, the sign-in is checked here.
const PROBE_OK: [&str; 4] = ["probed", "needs-sign-in", "not-installed", "no-headless-mode"];
/// The statuses of `tauri/engines-probe.json` (12 Dec 2026), kept here because the crate builds without the
/// folder above it (the portability copy, a packaged source); a test keeps the two equal.
const PROBE: [(&str, &str); 3] = [("codex", "probed"), ("grok", "needs-sign-in"), ("qwen", "probed")];

/// A terminal profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Profile {
    /// Claude Code's Read / Plan / Edit / Full.
    Mode(ChatMode),
    /// The CLI's own defaults (no flag): every brain but Claude Code.
    Default,
    /// The user's own: a Claude settings file or a Codex profile, by name.
    User(String),
}

impl Profile {
    pub fn parse(id: &str) -> Option<Profile> {
        let id = id.trim();
        if let Some(name) = id.strip_prefix(USER_PREFIX) {
            return valid_name(name).then(|| Profile::User(name.to_string()));
        }
        Some(match id {
            "readOnly" => Profile::Mode(ChatMode::ReadOnly),
            "plan" => Profile::Mode(ChatMode::Plan),
            "edit" => Profile::Mode(ChatMode::Edit),
            "full" => Profile::Mode(ChatMode::Full),
            DEFAULT_PROFILE => Profile::Default,
            _ => return None,
        })
    }

    pub fn id(&self) -> String {
        match self {
            Profile::Mode(ChatMode::ReadOnly) => "readOnly".into(),
            Profile::Mode(ChatMode::Plan) => "plan".into(),
            Profile::Mode(ChatMode::Edit) => "edit".into(),
            Profile::Mode(ChatMode::Full) => "full".into(),
            Profile::Default => DEFAULT_PROFILE.into(),
            Profile::User(n) => format!("{USER_PREFIX}{n}"),
        }
    }

    /// Whether this profile applies to `program` (Read/Plan/Edit/Full: Claude Code only; Default: the others).
    pub fn fits(&self, program: TerminalProgram) -> bool {
        match self {
            Profile::Mode(_) => program == TerminalProgram::Claude,
            Profile::Default => program != TerminalProgram::Claude,
            Profile::User(_) => matches!(program, TerminalProgram::Claude | TerminalProgram::Codex),
        }
    }
}

/// The profile a brain starts in when nothing else is chosen: Claude Code in Full (T36 §0.3), the others in
/// their own defaults.
pub fn default_profile(program: TerminalProgram) -> Profile {
    if program == TerminalProgram::Claude {
        Profile::Mode(ChatMode::Full)
    } else {
        Profile::Default
    }
}

/// A user profile's name: letters, digits, `_`, `-`, `.` (not first), at most 64.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && !n.starts_with('.')
        && !n.starts_with('-')
        && n.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
        // Review fix (T36 L): a name the argument guard refuses («yolo», …) would never start: not listed.
        && crate::chat::permissions::dangerous_arguments(&[n.to_string()]).is_empty()
}

fn home(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    env.get("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// `CLAUDE_CONFIG_DIR`, else `$HOME/.claude`.
pub fn claude_config_dir(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    env.get("CLAUDE_CONFIG_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home(env).map(|h| h.join(".claude")))
}

/// `CODEX_HOME`, else `$HOME/.codex`.
pub fn codex_home(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    env.get("CODEX_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home(env).map(|h| h.join(".codex")))
}

/// The user's Claude settings profiles: `settings.<name>.json` files in the config folder (names only).
pub fn claude_profiles(config_dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(config_dir)
        .map(|it| {
            it.flatten()
                .filter(|e| e.path().is_file())
                .filter_map(|e| {
                    let f = e.file_name().to_string_lossy().into_owned();
                    let name = f.strip_prefix("settings.")?.strip_suffix(".json")?.to_string();
                    (name != "local" && valid_name(&name)).then_some(name)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The file of a Claude settings profile, when it is still there.
pub fn claude_profile_file(config_dir: &Path, name: &str) -> Option<PathBuf> {
    if !valid_name(name) || name == "local" {
        return None;
    }
    let f = config_dir.join(format!("settings.{name}.json"));
    f.is_file().then_some(f)
}

/// The Codex profiles: the `[profiles.<name>]` table headers of `config.toml` (names only; nothing else of the
/// file is read).
pub fn codex_profiles(codex_home: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(codex_home.join("config.toml")).unwrap_or_default();
    let mut out: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let inner = l.strip_prefix('[')?.split(']').next()?.trim();
            if l.starts_with("[[") {
                return None;
            }
            let name = inner.strip_prefix("profiles.")?.trim();
            let name = name
                .strip_prefix('"')
                .and_then(|n| n.strip_suffix('"'))
                .unwrap_or(name);
            (valid_name(name) && !name.contains('.')).then(|| name.to_string())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The models a brain offers (Default, i.e. none passed, is always first and not listed here).
pub fn models(program: TerminalProgram) -> Vec<String> {
    match program {
        TerminalProgram::Claude => CLAUDE_MODELS.iter().map(|m| m.to_string()).collect(),
        _ => vec![],
    }
}

/// A brain's state in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrainState {
    Ready,
    NeedsSignIn,
    NotInstalled,
    Disabled,
}

/// The inline fix of a brain that is not ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainFix {
    /// `signIn`, `install` or `why`.
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInfo {
    pub id: String,
    pub label: String,
    pub user: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainInfo {
    pub program: TerminalProgram,
    pub label: String,
    pub state: BrainState,
    pub reason: Option<String>,
    pub fix: Option<BrainFix>,
    pub models: Vec<String>,
    pub profiles: Vec<ProfileInfo>,
    pub default_profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaDefault {
    pub program: TerminalProgram,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalBrains {
    pub brains: Vec<BrainInfo>,
    pub area_default: Option<AreaDefault>,
}

/// Signed in, from the CLI's own login file or API key variable (`None`: not known here).
pub fn signed_in(program: TerminalProgram, env: &BTreeMap<String, String>) -> Option<bool> {
    use crate::bots::engine::{CODEX_API_KEY_ENV, CODEX_AUTH_FILE, GROK_API_KEY_ENV, GROK_AUTH_FILE};
    let set = |k: &str| env.get(k).is_some_and(|v| !v.is_empty());
    match program {
        TerminalProgram::Codex => Some(
            set(CODEX_API_KEY_ENV)
                || set("OPENAI_API_KEY")
                || codex_home(env).is_some_and(|h| h.join(CODEX_AUTH_FILE).is_file()),
        ),
        TerminalProgram::Grok => Some(
            set(GROK_API_KEY_ENV)
                || home(env).is_some_and(|h| h.join(".grok").join(GROK_AUTH_FILE).is_file()),
        ),
        _ => None,
    }
}

/// The probe's recorded status of a brain (`tauri/engines-probe.json`), with its note.
pub fn probe_status(probe: &Value, program: TerminalProgram) -> Option<(String, Option<String>)> {
    let key = match program {
        TerminalProgram::Codex => "codex",
        TerminalProgram::Grok => "grok",
        TerminalProgram::Qwen => "qwen",
        TerminalProgram::Gemini => "gemini",
        _ => return None,
    };
    let e = probe.get(key)?;
    let status = e.get("status")?.as_str()?.to_string();
    let note = ["note", "evidence"]
        .iter()
        .find_map(|k| e.get(*k).and_then(Value::as_str))
        .map(String::from);
    Some((status, note))
}

/// The bundled probe's statuses, in the probe file's shape.
pub fn bundled_probe() -> Value {
    Value::Object(
        PROBE
            .iter()
            .map(|(k, st)| (k.to_string(), serde_json::json!({ "status": st })))
            .collect(),
    )
}

/// The sign-in command of a brain.
pub fn sign_in_command(program: TerminalProgram) -> &'static str {
    match program {
        TerminalProgram::Codex => "codex login",
        TerminalProgram::Grok => "grok login",
        TerminalProgram::Claude => "claude, then /login",
        _ => "",
    }
}

/// A brain's state, reason and fix. `detected`: `None` while detection has not run (counted as ready, as the
/// chat picker does for Claude Code).
pub fn state(
    program: TerminalProgram,
    detected: Option<bool>,
    signed_in: Option<bool>,
    probe: Option<(String, Option<String>)>,
) -> (BrainState, Option<String>, Option<BrainFix>) {
    if program == TerminalProgram::Shell {
        return (BrainState::Ready, None, None);
    }
    let label = program.label();
    if let Some((status, note)) = probe.filter(|(s, _)| !PROBE_OK.contains(&s.as_str())) {
        let why = note.unwrap_or_else(|| format!("The probe recorded “{status}”."));
        return (
            BrainState::Disabled,
            Some(format!("Disabled by the engine probe ({status}).")),
            Some(BrainFix {
                kind: "why".into(),
                text: format!("{why} Run scripts/probe-engines.sh again after fixing it."),
            }),
        );
    }
    if detected == Some(false) {
        return (
            BrainState::NotInstalled,
            Some(format!("{label} was not found.")),
            Some(BrainFix {
                kind: "install".into(),
                text: match program.agent_kind().and_then(crate::agents::launch::override_var) {
                    Some(var) => format!(
                        "Install {label}, then Detect again: Cortex looks in your login shell's PATH and the usual install folders (or set {var} to its path)."
                    ),
                    None => format!("Install {label}, then Detect again."),
                },
            }),
        );
    }
    if signed_in == Some(false) {
        return (
            BrainState::NeedsSignIn,
            Some(format!("{label} is not signed in.")),
            Some(BrainFix {
                kind: "signIn".into(),
                text: format!("Once, in a Shell terminal: {}", sign_in_command(program)),
            }),
        );
    }
    (BrainState::Ready, None, None)
}

fn profile_label(p: &Profile) -> String {
    match p {
        Profile::Mode(m) => m.short_label().into(),
        Profile::Default => "Default".into(),
        Profile::User(n) => n.clone(),
    }
}

/// The profiles of a brain, built-in first, then the user's own (from the fixture or real HOME in `env`).
pub fn profiles(program: TerminalProgram, env: &BTreeMap<String, String>) -> Vec<ProfileInfo> {
    let builtin: Vec<Profile> = match program {
        TerminalProgram::Claude => [ChatMode::ReadOnly, ChatMode::Plan, ChatMode::Edit, ChatMode::Full]
            .into_iter()
            .map(Profile::Mode)
            .collect(),
        _ => vec![Profile::Default],
    };
    let users = match program {
        TerminalProgram::Claude => claude_config_dir(env).map(|d| claude_profiles(&d)),
        TerminalProgram::Codex => codex_home(env).map(|d| codex_profiles(&d)),
        _ => None,
    }
    .unwrap_or_default();
    builtin
        .iter()
        .map(|p| ProfileInfo {
            id: p.id(),
            label: profile_label(p),
            user: false,
        })
        .chain(users.into_iter().map(|n| ProfileInfo {
            id: Profile::User(n.clone()).id(),
            label: n,
            user: true,
        }))
        .collect()
}

/// Every brain, with its state (`detected(program)`: `None` before detection).
pub fn brains(
    env: &BTreeMap<String, String>,
    probe: &Value,
    detected: impl Fn(TerminalProgram) -> Option<bool>,
) -> Vec<BrainInfo> {
    TerminalProgram::ALL
        .iter()
        .map(|&p| {
            let (state, reason, fix) =
                state(p, detected(p), signed_in(p, env), probe_status(probe, p));
            BrainInfo {
                program: p,
                label: p.label().into(),
                state,
                reason,
                fix,
                models: models(p),
                profiles: if p == TerminalProgram::Shell {
                    vec![]
                } else {
                    profiles(p, env)
                },
                default_profile: default_profile(p).id(),
            }
        })
        .collect()
}

/* ---------- The area's default ---------- */

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    version: i64,
    #[serde(default)]
    areas: BTreeMap<String, Value>,
}

fn defaults_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DEFAULTS_FILE)
}

/// `None`: newer or unreadable (never overwritten).
fn load(data_dir: &Path) -> Option<Stored> {
    match std::fs::read(defaults_path(data_dir)) {
        Err(_) => Some(Stored {
            version: DEFAULTS_VERSION,
            areas: BTreeMap::new(),
        }),
        Ok(b) => serde_json::from_slice::<Stored>(&b)
            .ok()
            .filter(|s| s.version <= DEFAULTS_VERSION),
    }
}

/// The area's remembered brain, profile and model (an entry that does not read is ignored).
pub fn area_default(data_dir: &Path, area_id: &str) -> Option<AreaDefault> {
    let s = load(data_dir)?;
    let v = s.areas.get(&area_id.to_uppercase())?.clone();
    let d: AreaDefault = serde_json::from_value(v).ok()?;
    Some(AreaDefault {
        profile: d
            .profile
            .filter(|p| Profile::parse(p).is_some_and(|p| p.fits(d.program))),
        model: d.model.filter(|m| models(d.program).contains(m)),
        program: d.program,
    })
}

/// Remembers the area's brain, profile and model.
pub fn remember(data_dir: &Path, area_id: &str, d: &AreaDefault) -> CortexResult<()> {
    if !crate::chat::model::is_uuid(area_id) {
        return Err(CortexError::InvalidData("Invalid area id.".into()));
    }
    let mut s = load(data_dir).ok_or_else(|| {
        CortexError::ReadOnly(format!(
            "{DEFAULTS_FILE} is from a newer version of Cortex or not readable: it is not overwritten."
        ))
    })?;
    s.version = DEFAULTS_VERSION;
    s.areas.insert(
        area_id.to_uppercase(),
        serde_json::to_value(d).map_err(|e| CortexError::Io(e.to_string()))?,
    );
    let bytes = json_io::to_swift_json_unescaped(&s)?;
    json_io::write_atomic(&defaults_path(data_dir), &bytes)
}

/// What the user picked for a new terminal or a switch: the profile and model resolved for `program`
/// (`None` profile: the area's default for that brain, else the brain's default).
pub fn resolve_choice(
    data_dir: &Path,
    area_id: &str,
    program: TerminalProgram,
    profile: Option<&str>,
    model: Option<&str>,
) -> CortexResult<(Profile, Option<String>)> {
    let remembered = area_default(data_dir, area_id).filter(|d| d.program == program);
    let profile = match profile {
        Some(id) => Profile::parse(id)
            .filter(|p| p.fits(program))
            .ok_or_else(|| CortexError::InvalidData(format!("Unknown profile for {}: {id}.", program.label())))?,
        None => remembered
            .as_ref()
            .and_then(|d| d.profile.as_deref())
            .and_then(Profile::parse)
            .unwrap_or_else(|| default_profile(program)),
    };
    let model = match model {
        Some("") => None,
        Some(m) if models(program).iter().any(|x| x == m) => Some(m.to_string()),
        Some(m) => {
            return Err(CortexError::InvalidData(format!(
                "Unknown model for {}: {m}.",
                program.label()
            )))
        }
        None => remembered.and_then(|d| d.model),
    };
    Ok((profile, model))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> (tempfile::TempDir, BTreeMap<String, String>) {
        let d = tempfile::Builder::new()
            .prefix("cortex-t36-")
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap();
        let env = [("HOME".to_string(), d.path().display().to_string())].into();
        (d, env)
    }

    #[test]
    fn profile_ids_round_trip_and_fit_their_brains() {
        for id in ["readOnly", "plan", "edit", "full", "default", "user:work", "user:a.b-c_1"] {
            assert_eq!(Profile::parse(id).unwrap().id(), id);
        }
        for bad in ["auto", "bypassPermissions", "user:", "user:../x", "user:.hidden", "user:a b", ""] {
            assert_eq!(Profile::parse(bad), None, "{bad}");
        }
        assert!(Profile::Mode(ChatMode::Full).fits(TerminalProgram::Claude));
        assert!(!Profile::Mode(ChatMode::Full).fits(TerminalProgram::Codex));
        assert!(Profile::Default.fits(TerminalProgram::Grok));
        assert!(!Profile::Default.fits(TerminalProgram::Claude));
        assert!(Profile::User("x".into()).fits(TerminalProgram::Codex));
        assert!(!Profile::User("x".into()).fits(TerminalProgram::Qwen));
        assert_eq!(default_profile(TerminalProgram::Claude), Profile::Mode(ChatMode::Full));
        assert_eq!(default_profile(TerminalProgram::Codex), Profile::Default);
    }

    /// I25: no profile, default or remembered value maps to `auto` or `bypassPermissions`.
    #[test]
    fn no_profile_passes_auto_or_bypass() {
        let (_d, env) = fixture();
        for p in TerminalProgram::ALL {
            for info in profiles(p, &env) {
                if let Some(Profile::Mode(m)) = Profile::parse(&info.id) {
                    assert!(!matches!(m.permission_mode(), Some("auto") | Some("bypassPermissions")));
                }
            }
        }
    }

    #[test]
    fn user_profiles_come_from_the_fixture_home_names_only() {
        let (d, env) = fixture();
        let claude = d.path().join(".claude");
        std::fs::create_dir_all(&claude).unwrap();
        for f in ["settings.json", "settings.local.json", "settings.work.json", "settings.zen.json", "settings..json", "other.json"] {
            std::fs::write(claude.join(f), "{}").unwrap();
        }
        std::fs::create_dir_all(claude.join("settings.dir.json")).unwrap();
        assert_eq!(claude_profiles(&claude), ["work", "zen"]);
        assert_eq!(claude_profile_file(&claude, "work"), Some(claude.join("settings.work.json")));
        assert_eq!(claude_profile_file(&claude, "local"), None);
        assert_eq!(claude_profile_file(&claude, "gone"), None);
        let codex = d.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("config.toml"),
            "model = \"x\"\n[profiles.fast]\nmodel = \"o\"\n  [profiles.\"deep\"]\n[profiles.a.b]\n[[profiles.arr]]\n[mcp_servers.x]\n# [profiles.commented]\n",
        )
        .unwrap();
        assert_eq!(codex_profiles(&codex), ["deep", "fast"]);
        let ids: Vec<String> = profiles(TerminalProgram::Codex, &env).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["default", "user:deep", "user:fast"]);
        let ids: Vec<String> = profiles(TerminalProgram::Claude, &env).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["readOnly", "plan", "edit", "full", "user:work", "user:zen"]);
        // CODEX_HOME and CLAUDE_CONFIG_DIR win over HOME.
        let mut env2 = env.clone();
        env2.insert("CODEX_HOME".into(), "/tmp/cortex-t36-nowhere".into());
        assert_eq!(profiles(TerminalProgram::Codex, &env2).len(), 1);
    }

    #[test]
    fn each_state_has_its_reason_and_fix() {
        let (d, env) = fixture();
        assert_eq!(state(TerminalProgram::Claude, Some(true), None, None).0, BrainState::Ready);
        let (s, r, f) = state(TerminalProgram::Gemini, Some(false), None, None);
        assert_eq!(s, BrainState::NotInstalled);
        assert!(r.unwrap().contains("Gemini"));
        assert_eq!(f.unwrap().kind, "install");
        assert_eq!(signed_in(TerminalProgram::Codex, &env), Some(false));
        let (s, _, f) = state(TerminalProgram::Codex, Some(true), signed_in(TerminalProgram::Codex, &env), None);
        assert_eq!(s, BrainState::NeedsSignIn);
        assert!(f.unwrap().text.contains("codex login"));
        std::fs::create_dir_all(d.path().join(".codex")).unwrap();
        std::fs::write(d.path().join(".codex/auth.json"), "{}").unwrap();
        assert_eq!(signed_in(TerminalProgram::Codex, &env), Some(true));
        let mut grok = env.clone();
        grok.insert("XAI_API_KEY".into(), "x".into());
        assert_eq!(signed_in(TerminalProgram::Grok, &grok), Some(true));
        let probe = json!({ "qwen": { "status": "broken", "note": "the stream stops" }, "codex": { "status": "probed" } });
        let (s, r, f) = state(TerminalProgram::Qwen, Some(true), None, probe_status(&probe, TerminalProgram::Qwen));
        assert_eq!(s, BrainState::Disabled);
        assert!(r.unwrap().contains("broken"));
        let f = f.unwrap();
        assert_eq!(f.kind, "why");
        assert!(f.text.contains("the stream stops"));
        assert_eq!(state(TerminalProgram::Codex, Some(true), Some(true), probe_status(&probe, TerminalProgram::Codex)).0, BrainState::Ready);
        // The bundled probe disables nothing today.
        let all = brains(&env, &bundled_probe(), |_| Some(true));
        assert!(all.iter().all(|b| b.state != BrainState::Disabled), "{all:?}");
        assert_eq!(all.len(), 6);
        assert_eq!(all[1].default_profile, "full");
        assert_eq!(all[1].models, ["fable", "opus", "sonnet"]);
        assert!(all[0].profiles.is_empty(), "the Shell has none");
    }

    #[test]
    fn profile_names_the_guard_refuses_are_not_listed() {
        for bad in ["-x", "--yolo", "yolo", "a/b", "..", ".hidden", ""] {
            assert!(!valid_name(bad), "{bad}");
        }
        for ok in ["work", "fast-2", "team_a.b"] {
            assert!(valid_name(ok), "{ok}");
        }
    }

    #[test]
    fn the_bundled_statuses_are_the_probe_files() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../engines-probe.json");
        let Ok(text) = std::fs::read_to_string(&file) else {
            return; // a copy of the crate without the folder above it
        };
        let v: Value = serde_json::from_str(&text).unwrap();
        let from_file: Vec<(String, String)> = v
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, e)| (k.clone(), e["status"].as_str().unwrap_or_default().to_string()))
            .collect();
        let here: Vec<(String, String)> =
            PROBE.iter().map(|(k, s)| (k.to_string(), s.to_string())).collect();
        assert_eq!(from_file, here, "update PROBE after scripts/probe-engines.sh");
    }

    #[test]
    fn the_area_default_round_trips_and_resolves() {
        let (d, _) = fixture();
        let area = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
        assert_eq!(area_default(d.path(), area), None);
        let (p, m) = resolve_choice(d.path(), area, TerminalProgram::Claude, None, None).unwrap();
        assert_eq!((p, m), (Profile::Mode(ChatMode::Full), None), "no default: Full");
        remember(
            d.path(),
            area,
            &AreaDefault { program: TerminalProgram::Claude, profile: Some("plan".into()), model: Some("opus".into()) },
        )
        .unwrap();
        assert_eq!(area_default(d.path(), &area.to_lowercase()).unwrap().profile.as_deref(), Some("plan"));
        let (p, m) = resolve_choice(d.path(), area, TerminalProgram::Claude, None, None).unwrap();
        assert_eq!((p, m.as_deref()), (Profile::Mode(ChatMode::Plan), Some("opus")));
        // Another brain does not inherit Claude's profile.
        let (p, m) = resolve_choice(d.path(), area, TerminalProgram::Codex, None, None).unwrap();
        assert_eq!((p, m), (Profile::Default, None));
        assert!(resolve_choice(d.path(), area, TerminalProgram::Codex, Some("full"), None).is_err());
        assert!(resolve_choice(d.path(), area, TerminalProgram::Claude, None, Some("gpt")).is_err());
        assert!(resolve_choice(d.path(), area, TerminalProgram::Claude, Some("auto"), None).is_err());
        // A hand-edited entry with a mode that does not fit is ignored.
        std::fs::write(
            d.path().join(DEFAULTS_FILE),
            format!(r#"{{"version":1,"areas":{{"{area}":{{"program":"codex","profile":"full","model":"opus"}}}}}}"#),
        )
        .unwrap();
        let ad = area_default(d.path(), area).unwrap();
        assert_eq!((ad.profile, ad.model), (None, None));
        // A newer file is never overwritten.
        std::fs::write(d.path().join(DEFAULTS_FILE), r#"{"version":9,"areas":{}}"#).unwrap();
        assert!(remember(d.path(), area, &AreaDefault { program: TerminalProgram::Shell, profile: None, model: None }).is_err());
    }
}
