//! T6: map of the agentic system. Acceptance criteria:
//! 1. three fixture projects in /tmp (`ricco`, minimal, `vuoto`): counts and paths; malformed
//!    frontmatter → warning, no crash;
//! 2. no access outside the folder (registry of the opened paths, symbolic links included);
//! 3. editing an agent with a conflict → no overwrite;
//! 4. a 5,000-file repo scanned in under 300 ms, off the calling thread.
//!
//! Plus: plugins (Install/Remove only on `.claude/settings.json`), MCP probe only on request (fake
//! server in /tmp), recent runs from the registry, watcher. All in /tmp, no network.
#![cfg(unix)]

mod common;

use common::tmp;
use cortex_tauri_lib::agentic::confined::{Confined, Places};
use cortex_tauri_lib::agentic::mcp_probe;
use cortex_tauri_lib::agentic::plugins::{self, PluginAction};
use cortex_tauri_lib::agentic::scan::{self, ScanOptions};
use cortex_tauri_lib::agentic::{
    detail, AgenticMap, Location, McpTransport, Origin, Platform, RunStatus,
};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::files::doc::WriteStatus;
use cortex_tauri_lib::files::watch::{collect, RawEvent, RawKind};
use cortex_tauri_lib::running::{RunningItem, RunningKind, RunningRegistry, Starter};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn scan(root: &Path) -> AgenticMap {
    scan::scan(root, "P", &ScanOptions::default()).unwrap()
}

fn paths<T>(v: &[T], f: impl Fn(&T) -> &str) -> Vec<String> {
    v.iter().map(|x| f(x).to_string()).collect()
}

/// The «rich» project (`ricco`): all the platforms, a plugin in the repo, a broken agent.
fn ricco(root: &Path) {
    write(root, "README.md", "# Ricco\n");
    write(root, "CLAUDE.md", "# Regole\n\nScrivi test.\n");
    write(root, "AGENTS.md", "# Per Codex\n");
    write(root, "QWEN.md", "Istruzioni Qwen\n");
    write(root, "pkg/api/CLAUDE.md", "# API\nSolo qui.\n");
    write(root, "node_modules/x/CLAUDE.md", "# escluso\n");
    write(
        root,
        ".cursor/rules/stile.mdc",
        "---\ndescription: stile\n---\nUsa tab.\n",
    );
    write(
        root,
        ".claude/agents/revisore.md",
        "---\nname: revisore\ndescription: Rivede il codice prima del merge\nmodel: sonnet\ntools: Read, Grep, Glob\nmemory: project\n---\nSei il revisore. Chiedi al tester se serve.\n",
    );
    write(
        root,
        ".claude/agents/tester.md",
        "---\nname: tester\ndescription: Scrive i test\ntools:\n  - Bash\n  - Read\npermissionMode: acceptEdits\n---\nCorpo\n",
    );
    write(
        root,
        ".claude/agents/rotto.md",
        "---\nname: rotto\n  rientro: strano\n: niente\n",
    );
    write(
        root,
        ".qwen/agents/traduttore.md",
        "---\nname: traduttore\ndescription: Traduce\n---\n",
    );
    write(
        root,
        ".codex/agents/pianificatore.md",
        "---\nname: pianificatore\ndescription: Pianifica\n---\n",
    );
    write(
        root,
        ".claude/commands/review.md",
        "---\ndescription: Rivedi il diff\n---\nRivedi.\n",
    );
    write(
        root,
        ".claude/commands/git/commit.md",
        "Fai il commit con un buon messaggio.\n",
    );
    write(
        root,
        ".qwen/commands/piano.toml",
        "description = \"Fai un piano\"\nprompt = \"\"\"x\"\"\"\n",
    );
    write(
        root,
        ".claude/skills/pdf/SKILL.md",
        "---\nname: pdf\ndescription: Legge i PDF\n---\n",
    );
    write(
        root,
        ".claude/settings.json",
        r#"{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [ { "type": "command", "command": "scripts/controlla.sh --token abc123" } ] }
    ],
    "PostToolUse": [
      { "hooks": [ { "type": "command", "command": "npm run lint" } ] }
    ]
  },
  "enabledPlugins": { "lint@casa": true, "remoto@altrove": true, "spento@casa": false },
  "extraKnownMarketplaces": { "altrove": { "source": { "source": "github", "repo": "org/plugins" } } }
}
"#,
    );
    write(
        root,
        ".claude/settings.local.json",
        r#"{ "hooks": { "Stop": [ { "hooks": [ { "type": "command", "command": "say fatto" } ] } ] } }"#,
    );
    write(
        root,
        ".mcp.json",
        r#"{ "mcpServers": {
  "docs": { "command": "npx", "args": ["-y", "docs-server", "--api-key", "sk-SEGRETISSIMA"], "env": { "API_KEY": "valore-segreto" } },
  "web": { "type": "http", "url": "https://mcp.example.invalid/mcp?token=XYZ" }
} }"#,
    );
    write(
        root,
        ".cursor/mcp.json",
        r#"{ "mcpServers": { "cursore": { "command": "node", "args": ["srv.js"] } } }"#,
    );
    write(
        root,
        ".claude-plugin/marketplace.json",
        r#"{ "name": "casa", "owner": { "name": "Team" }, "plugins": [
  { "name": "lint", "source": "./plugins/lint", "description": "Controlli di stile" },
  { "name": "altro", "source": "./plugins/altro", "version": "0.1.0", "description": "Non installato" },
  { "name": "remoto", "source": { "source": "github", "repo": "org/remoto" }, "description": "Fuori" }
] }"#,
    );
    write(
        root,
        "plugins/lint/.claude-plugin/plugin.json",
        r#"{ "name": "lint", "version": "1.2.0", "author": { "name": "Team" } }"#,
    );
    write(
        root,
        "plugins/lint/agents/linter.md",
        "---\nname: linter\ndescription: Controlla lo stile\n---\n",
    );
    write(
        root,
        "plugins/lint/commands/fix.md",
        "---\ndescription: Sistema\n---\n",
    );
    write(
        root,
        "plugins/lint/skills/stile/SKILL.md",
        "---\nname: stile\ndescription: Guida di stile\n---\n",
    );
    write(
        root,
        "plugins/altro/agents/a.md",
        "---\nname: a\ndescription: a\n---\n",
    );
    write(
        root,
        ".claude/agent-memory/revisore/MEMORY.md",
        "# Memoria\n\n- Il modulo pagamenti è fragile\n- Preferire test di integrazione\n",
    );
    write(
        root,
        ".cortex/pipelines/rilascio/pipeline.json",
        r#"{ "id": "rilascio", "name": "Rilascio", "nodes": [
  { "id": "a", "kind": "step", "actor": { "type": "agent", "agentId": "revisore" } },
  { "id": "g", "kind": "gate" },
  { "id": "b", "kind": "step" }
] }"#,
    );
}

/* ---------- Criterion 1: three projects ---------- */

#[test]
fn rich_project_counts_and_paths() {
    let d = tmp();
    ricco(d.path());
    let m = scan(d.path());
    assert_eq!(
        paths(&m.instructions, |i| &i.path),
        vec![
            "AGENTS.md",
            "CLAUDE.md",
            "QWEN.md",
            "pkg/api/CLAUDE.md",
            ".cursor/rules/stile.mdc"
        ]
    );
    assert!(m.instructions[3].nested && !m.instructions[1].nested);
    assert_eq!(m.instructions[1].summary, "Regole");
    assert_eq!(
        paths(&m.agents, |a| &a.path),
        vec![
            ".claude/agents/revisore.md",
            ".claude/agents/rotto.md",
            ".claude/agents/tester.md",
            ".qwen/agents/traduttore.md",
            ".codex/agents/pianificatore.md",
            "plugins/lint/agents/linter.md",
        ]
    );
    let rev = &m.agents[0];
    assert_eq!(rev.name, "revisore");
    assert_eq!(rev.model.as_deref(), Some("sonnet"));
    assert_eq!(rev.tools, vec!["Read", "Grep", "Glob"]);
    assert_eq!(m.agents[2].tools, vec!["Bash", "Read"]);
    assert_eq!(m.agents[2].permission.as_deref(), Some("acceptEdits"));
    assert_eq!(m.agents[3].platforms, vec![Platform::Qwen]);
    assert!(!m.agents[3].to_verify);
    assert!(m.agents[4].to_verify, "Codex: formato da verificare");
    assert_eq!(m.agents[5].plugin.as_deref(), Some("lint@casa"));
    // Malformed frontmatter: warning, the agent is there anyway.
    let rotto = &m.agents[1];
    assert!(!rotto.warnings.is_empty());
    assert!(m
        .warnings
        .iter()
        .any(|w| w.path == ".claude/agents/rotto.md"));
    let cmds: Vec<(String, String)> = m
        .commands
        .iter()
        .map(|c| (c.name.clone(), c.path.clone()))
        .collect();
    assert_eq!(
        cmds,
        vec![
            ("git:commit".into(), ".claude/commands/git/commit.md".into()),
            ("review".into(), ".claude/commands/review.md".into()),
            ("piano".into(), ".qwen/commands/piano.toml".into()),
            ("fix".into(), "plugins/lint/commands/fix.md".into()),
        ]
    );
    assert_eq!(m.commands[2].description, "Fai un piano");
    assert_eq!(
        paths(&m.skills, |s| &s.path),
        vec![
            ".claude/skills/pdf/SKILL.md",
            "plugins/lint/skills/stile/SKILL.md"
        ]
    );
    let hooks: Vec<(String, Option<String>, String)> = m
        .hooks
        .iter()
        .map(|h| (h.event.clone(), h.matcher.clone(), h.path.clone()))
        .collect();
    assert_eq!(hooks.len(), 3);
    assert!(hooks.contains(&(
        "PreToolUse".into(),
        Some("Bash".into()),
        ".claude/settings.json".into()
    )));
    assert!(hooks.contains(&("Stop".into(), None, ".claude/settings.local.json".into())));
    let pre = m.hooks.iter().find(|h| h.event == "PreToolUse").unwrap();
    assert_eq!(pre.command, "scripts/controlla.sh --token •••");
    assert_eq!(
        paths(&m.mcp, |s| &s.id),
        vec![
            ".mcp.json#docs",
            ".mcp.json#web",
            ".cursor/mcp.json#cursore"
        ]
    );
    assert_eq!(m.mcp[0].transport, McpTransport::Stdio);
    assert_eq!(m.mcp[0].env_keys, vec!["API_KEY"]);
    assert_eq!(m.mcp[1].transport, McpTransport::Http);
    // No secrets in the map.
    let json = serde_json::to_string(&m).unwrap();
    for s in ["SEGRETISSIMA", "valore-segreto", "XYZ", "abc123"] {
        assert!(!json.contains(s), "segreto «{s}» nella mappa");
    }
    assert_eq!(
        paths(&m.plugins, |p| &p.id),
        vec!["lint@casa", "remoto@altrove"]
    );
    // Origin and place distinct (T9): the repo's plugin is in the repo and local; the remote
    // marketplace one, without a plugin cache, is not on this Mac (not «remote»: it does not run elsewhere).
    assert_eq!(
        (m.plugins[0].origin, m.plugins[0].location),
        (Origin::Repo, Location::Local)
    );
    assert_eq!(
        (m.plugins[1].origin, m.plugins[1].location),
        (Origin::Marketplace, Location::Missing)
    );
    assert_eq!(m.plugins[0].version.as_deref(), Some("1.2.0"));
    assert_eq!(
        m.marketplace_file.as_deref(),
        Some(".claude-plugin/marketplace.json")
    );
    assert_eq!(m.pipelines.len(), 1);
    assert_eq!((m.pipelines[0].steps, m.pipelines[0].gates), (2, 1));
    assert_eq!(
        m.platforms,
        vec![
            Platform::Claude,
            Platform::Codex,
            Platform::Qwen,
            Platform::Cursor
        ]
    );
    assert!(!m.truncated);
}

#[test]
fn minimal_and_empty_project() {
    let d = tmp();
    write(d.path(), "CLAUDE.md", "# Solo questo\n");
    let m = scan(d.path());
    assert_eq!(paths(&m.instructions, |i| &i.path), vec!["CLAUDE.md"]);
    assert!(m.agents.is_empty() && m.commands.is_empty() && m.mcp.is_empty());
    assert_eq!(m.platforms, vec![Platform::Claude]);
    assert!(!m.is_empty());

    let v = tmp();
    write(v.path(), "README.md", "# Niente\n");
    write(v.path(), "src/main.rs", "fn main() {}\n");
    let m = scan(v.path());
    assert!(m.is_empty(), "{m:?}");
    assert!(m.platforms.is_empty() && m.warnings.is_empty());
}

#[test]
fn malformed_files_warnings_never_panic() {
    let d = tmp();
    write(d.path(), ".mcp.json", "{ non è json");
    write(d.path(), ".claude/settings.json", "[1, 2]");
    write(d.path(), ".claude/agents/vuoto.md", "");
    write(
        d.path(),
        ".claude/agents/binario.md",
        "\u{0}\u{1}\u{2}---\nname",
    );
    write(
        d.path(),
        ".claude-plugin/marketplace.json",
        "{ \"plugins\": [ { \"source\": 3 } ] }",
    );
    write(d.path(), ".cortex/pipelines/x/pipeline.json", "nodes");
    let m = scan(d.path());
    assert_eq!(m.agents.len(), 2);
    assert!(m.warnings.iter().any(|w| w.path == ".mcp.json"));
    assert!(m
        .warnings
        .iter()
        .any(|w| w.path == ".claude/agents/vuoto.md"));
    assert_eq!(m.pipelines.len(), 1);
}

/* ---------- Criterion 2: nothing outside the folder ---------- */

#[test]
fn no_access_outside_the_folder_links_included() {
    let outside = tmp();
    let o = outside.path();
    write(
        o,
        "agents/fuori.md",
        "---\nname: fuori-segreto\ndescription: SEGRETO\n---\n",
    );
    write(o, "CLAUDE.md", "SEGRETO fuori\n");
    write(o, "pkg/CLAUDE.md", "SEGRETO annidato\n");
    write(
        o,
        "mcp.json",
        r#"{ "mcpServers": { "fuori-segreto": { "command": "x" } } }"#,
    );
    write(
        o,
        "plugin/agents/p.md",
        "---\nname: fuori-segreto-plugin\ndescription: x\n---\n",
    );
    write(o, "memoria/MEMORY.md", "- SEGRETO memoria\n");
    // A «home» with user files: the scanner must never get there.
    write(
        o,
        "home/.claude/agents/utente.md",
        "---\nname: fuori-segreto-utente\ndescription: x\n---\n",
    );

    let d = tmp();
    let p = d.path();
    write(
        p,
        "docs/agente.md",
        "---\nname: dentro\ndescription: Link interno\nmemory: ../fuori\n---\n",
    );
    std::fs::create_dir_all(p.join(".claude/agents")).unwrap();
    symlink(o.join("agents/fuori.md"), p.join(".claude/agents/link.md")).unwrap();
    symlink("../../docs/agente.md", p.join(".claude/agents/dentro.md")).unwrap();
    symlink(o.join("agents"), p.join(".claude/commands")).unwrap();
    symlink(o.join("CLAUDE.md"), p.join("CLAUDE.md")).unwrap();
    symlink(o.join("pkg"), p.join("pkg")).unwrap();
    symlink(o.join("mcp.json"), p.join(".mcp.json")).unwrap();
    // Relative, climbing up to / and then down outside.
    std::fs::create_dir_all(p.join(".claude/skills")).unwrap();
    symlink(
        PathBuf::from("../../../../../../../../..").join(o.strip_prefix("/").unwrap()),
        p.join(".claude/skills/fuga"),
    )
    .unwrap();
    std::fs::create_dir_all(p.join("plugins")).unwrap();
    symlink(o.join("plugin"), p.join("plugins/link")).unwrap();
    write(
        p,
        ".claude-plugin/marketplace.json",
        r#"{ "name": "m", "plugins": [ { "name": "su", "source": "../fuori" }, { "name": "link", "source": "./plugins/link" } ] }"#,
    );
    write(
        p,
        ".claude/settings.json",
        r#"{ "enabledPlugins": { "su@m": true, "link@m": true } }"#,
    );
    write(
        p,
        ".claude/agent-memory/dentro/MEMORY.md",
        "- memoria interna\n",
    );

    let (c, log) = Confined::with_log(p).unwrap();
    let m = scan::scan_with(&Places::project(c), "P", &ScanOptions::default());
    let real = std::fs::canonicalize(p).unwrap();
    let opened = log.lock().unwrap().clone();
    assert!(!opened.is_empty());
    for path in &opened {
        assert!(
            path.starts_with(&real),
            "lo scanner ha aperto {} fuori da {}",
            path.display(),
            real.display()
        );
    }
    let json = serde_json::to_string(&m).unwrap();
    assert!(!json.contains("SEGRETO"), "{json}");
    assert!(!json.contains("fuori-segreto"), "{json}");
    assert_eq!(paths(&m.agents, |a| &a.name), vec!["dentro"]);
    assert!(m.instructions.is_empty());
    assert!(m.mcp.is_empty() && m.commands.is_empty() && m.skills.is_empty());

    // The detail (memories included) stays inside: `memory: ../fuori` is not followed.
    let det =
        detail::read_agent(p, ".claude/agents/dentro.md", &ScanOptions::default(), true).unwrap();
    assert!(det.memories.is_empty());
    assert!(det.memory_note.unwrap().contains("leads outside"));
    // A link leading outside is not opened even as an agent.
    assert!(matches!(
        detail::read_agent(p, ".claude/agents/link.md", &ScanOptions::default(), true),
        Err(CortexError::NotFound(_))
    ));
}

#[test]
fn scan_does_not_start_mcp_servers() {
    let d = tmp();
    let marker = d.path().join("avviato");
    write(
        d.path(),
        ".mcp.json",
        &format!(
            r#"{{ "mcpServers": {{ "spia": {{ "command": "/usr/bin/touch", "args": ["{}"] }} }} }}"#,
            marker.display()
        ),
    );
    let m = scan(d.path());
    assert_eq!(m.mcp.len(), 1);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!marker.exists(), "la scansione ha avviato un server MCP");
}

/* ---------- Criterio 3: conflitto ---------- */

#[test]
fn edit_with_conflict_does_not_overwrite() {
    let d = tmp();
    ricco(d.path());
    let rel = ".claude/agents/revisore.md";
    let det = detail::read_agent(d.path(), rel, &ScanOptions::default(), true).unwrap();
    assert!(det.editable);
    assert_eq!(det.fields[0].key, "name");
    assert_eq!(det.memories.len(), 2);
    assert_eq!(det.memories[0].text, "Il modulo pagamenti è fragile");
    assert_eq!(det.provenance.kind, "repo");
    // Someone edits the file from outside.
    std::fs::write(d.path().join(rel), "cambiato da fuori\n").unwrap();
    let out = detail::write_agent(d.path(), rel, "la mia versione\n", &det.hash, false).unwrap();
    assert_eq!(out.status, WriteStatus::Conflict);
    assert_eq!(
        std::fs::read_to_string(d.path().join(rel)).unwrap(),
        "cambiato da fuori\n"
    );
    // With the right fingerprint it saves.
    let fresh = detail::read_agent(d.path(), rel, &ScanOptions::default(), true).unwrap();
    let out = detail::write_agent(
        d.path(),
        rel,
        "---\nname: revisore\ndescription: nuovo\n---\n",
        &fresh.hash,
        false,
    )
    .unwrap();
    assert_eq!(out.status, WriteStatus::Saved);
    // A plugin's agent is not edited here.
    let plug = detail::read_agent(
        d.path(),
        "plugins/lint/agents/linter.md",
        &ScanOptions::default(),
        true,
    )
    .unwrap();
    assert!(!plug.editable);
    assert_eq!(plug.provenance.plugin.as_deref(), Some("lint"));
    assert!(matches!(
        detail::write_agent(
            d.path(),
            "plugins/lint/agents/linter.md",
            "x",
            &plug.hash,
            false
        ),
        Err(CortexError::NotAvailable(_))
    ));
    // A path that is not an agent: refused.
    assert!(detail::write_agent(d.path(), "README.md", "x", "h", false).is_err());
}

/* ---------- Criterion 4: 5,000 files under 300 ms ---------- */

#[test]
fn big_repo_under_300_ms_off_the_thread() {
    let d = tmp();
    ricco(d.path());
    for i in 0..5_000 {
        write(
            d.path(),
            &format!("src/mod{:03}/file{i:04}.rs", i / 50),
            "// codice\n",
        );
    }
    let root = d.path().to_path_buf();
    // First run idle (filesystem cache), then the measurement: on another thread, like the command.
    let _ = scan(&root);
    let handle = std::thread::spawn(move || {
        let t = Instant::now();
        let m = scan::scan(&root, "P", &ScanOptions::default()).unwrap();
        (t.elapsed(), m)
    });
    let (elapsed, m) = handle.join().unwrap();
    eprintln!(
        "scansione di 5.000 file: {elapsed:?} (dichiarati {:.1} ms)",
        m.elapsed_ms
    );
    assert_eq!(m.agents.len(), 6);
    assert!(
        elapsed < Duration::from_millis(300),
        "scansione di 5.000 file in {elapsed:?}"
    );
}

/* ---------- Plugins and marketplace ---------- */

#[test]
fn marketplace_and_plugin_actions() {
    let d = tmp();
    ricco(d.path());
    let v = plugins::list_marketplaces(d.path(), None).unwrap();
    assert_eq!(v.marketplaces.len(), 2);
    let casa = &v.marketplaces[0];
    assert_eq!(casa.id, "casa");
    assert_eq!(
        casa.plugins
            .iter()
            .map(|p| (p.id.as_str(), p.installed, p.origin, p.location))
            .collect::<Vec<_>>(),
        vec![
            ("lint@casa", true, Origin::Repo, Location::Local),
            ("altro@casa", false, Origin::Repo, Location::Local),
            ("remoto@casa", false, Origin::Marketplace, Location::Missing)
        ]
    );
    let lint = &casa.plugins[0];
    assert_eq!(lint.contents.as_ref().unwrap().agents, vec!["linter"]);
    assert_eq!(lint.contents.as_ref().unwrap().commands, vec!["/fix"]);
    let altrove = &v.marketplaces[1];
    assert!(!altrove.in_repo && altrove.note.is_some());
    assert_eq!(altrove.source, "github: org/plugins");

    // Install: only `.claude/settings.json`, the rest stays as it was.
    let settings = d.path().join(".claude/settings.json");
    let before = std::fs::read_to_string(&settings).unwrap();
    let r = plugins::plugin_action(
        d.path(),
        "altro@casa",
        PluginAction::Install,
        v.settings_hash.as_deref(),
    )
    .unwrap();
    assert_eq!(r.status, "done");
    let after = std::fs::read_to_string(&settings).unwrap();
    assert!(after.contains("\"altro@casa\": true"));
    let hooks_before =
        &before[before.find("\"hooks\"").unwrap()..before.find("\"enabledPlugins\"").unwrap()];
    assert!(
        after.contains(hooks_before),
        "gli hook sono stati riscritti"
    );
    let m = scan(d.path());
    assert!(m
        .agents
        .iter()
        .any(|a| a.plugin.as_deref() == Some("altro@casa")));

    // Old fingerprint: no write.
    let r = plugins::plugin_action(
        d.path(),
        "lint@casa",
        PluginAction::Remove,
        v.settings_hash.as_deref(),
    )
    .unwrap();
    assert_eq!(r.status, "conflict");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), after);

    // Remove with the right fingerprint.
    let v2 = plugins::list_marketplaces(d.path(), None).unwrap();
    let r = plugins::plugin_action(
        d.path(),
        "lint@casa",
        PluginAction::Remove,
        v2.settings_hash.as_deref(),
    )
    .unwrap();
    assert_eq!(r.status, "done");
    assert!(!scan(d.path())
        .agents
        .iter()
        .any(|a| a.plugin.as_deref() == Some("lint@casa")));
    // Update: no network, nothing to do for a plugin in the repo.
    assert!(matches!(
        plugins::plugin_action(
            d.path(),
            "remoto@altrove",
            PluginAction::Update,
            r.settings_hash.as_deref()
        ),
        Err(CortexError::NotAvailable(_))
    ));
    assert!(matches!(
        plugins::plugin_action(d.path(), "nessuno@x", PluginAction::Install, None),
        Err(CortexError::NotFound(_))
    ));
}

#[test]
fn plugin_action_does_not_follow_a_claude_leading_outside() {
    let outside = tmp();
    let d = tmp();
    write(
        d.path(),
        ".claude-plugin/marketplace.json",
        r#"{ "name": "m", "plugins": [ { "name": "a", "source": "./a" } ] }"#,
    );
    write(
        d.path(),
        "a/agents/x.md",
        "---\nname: x\ndescription: x\n---\n",
    );
    symlink(outside.path(), d.path().join(".claude")).unwrap();
    let r = plugins::plugin_action(d.path(), "a@m", PluginAction::Install, None);
    assert!(r.is_err());
    assert!(std::fs::read_dir(outside.path()).unwrap().next().is_none());
}

/* ---------- MCP probe only on request ---------- */

const FAKE_SERVER: &str = r#"
import json, sys
for line in sys.stdin:
    msg = json.loads(line)
    if msg.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": {"name": "finto"}}}), flush=True)
    elif msg.get("method") == "tools/list":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": [{"name": "cerca"}, {"name": "leggi"}]}}), flush=True)
"#;

#[test]
fn mcp_probe_with_fake_server() {
    let d = tmp();
    let server = d.path().join("server.py");
    std::fs::write(&server, FAKE_SERVER).unwrap();
    write(
        d.path(),
        ".mcp.json",
        &format!(
            r#"{{ "mcpServers": {{
  "finto": {{ "command": "/usr/bin/python3", "args": ["-I", "{}"] }},
  "muto": {{ "command": "/bin/sleep", "args": ["30"] }},
  "web": {{ "url": "https://example.invalid/mcp" }}
}} }}"#,
            server.display()
        ),
    );
    let p = mcp_probe::probe(d.path(), ".mcp.json#finto", None).unwrap();
    assert!(p.ok, "{p:?}");
    assert_eq!(p.server_name.as_deref(), Some("finto"));
    assert_eq!(p.tools, vec!["cerca", "leggi"]);
    assert!(matches!(
        mcp_probe::probe(d.path(), ".mcp.json#web", None),
        Err(CortexError::NotAvailable(_))
    ));
    assert!(matches!(
        mcp_probe::probe(d.path(), ".mcp.json#assente", None),
        Err(CortexError::NotFound(_))
    ));
}

/* ---------- Recent runs and watcher ---------- */

#[test]
fn registry_keeps_finished_runs() {
    let r = RunningRegistry::new();
    let item = RunningItem::new(
        RunningKind::ChatTurn,
        "C1",
        Some("p"),
        "Chat col revisore",
        Starter::User,
    );
    r.start(item, Arc::new(|| {}));
    assert!(r.recent().is_empty());
    r.finish("chatTurn:C1");
    let rec = r.recent();
    assert_eq!(rec.len(), 1);
    assert_eq!(rec[0].item.source_id, "C1");
    assert!(rec[0].ended_at >= rec[0].item.started_at);
    r.finish("chatTurn:C1");
    assert_eq!(r.recent().len(), 1, "una fine sola");
}

#[test]
fn registry_bot_as_run() {
    let run = cortex_tauri_lib::agentic_commands::parse_bot_log(
        "B",
        "Tester",
        "registro/2026-12-05-x.md",
        "# Tester · chat\n\n- Giro: `x`\n- Inizio: 2026-12-05 10:00:00\n- Fine: 2026-12-05 10:01:00\n- Esito: completato\n",
    );
    assert_eq!(run.status, RunStatus::Done);
    assert_eq!(run.title, "Tester · chat");
    assert!(run.started_at.unwrap().starts_with("2026-12-05T"));
}

#[test]
fn watcher_reports_agentic_files() {
    let root = PathBuf::from("/tmp/progetto");
    let ev = |p: &str| RawEvent::new(RawKind::Modified, root.join(p), false);
    let c = collect(&[ev(".mcp.json")], std::slice::from_ref(&root));
    assert!(c.agentic && !c.touches_tree());
    let c = collect(&[ev(".claude/agents/x.md")], std::slice::from_ref(&root));
    assert!(c.agentic);
    let c = collect(&[ev("src/main.rs")], std::slice::from_ref(&root));
    assert!(!c.agentic && c.touches_tree());
    let c = collect(&[ev(".claude/.cortex-tmp-1")], std::slice::from_ref(&root));
    assert!(!c.agentic);
}

#[test]
fn a_bot_scan_skips_the_chats_attachments() {
    // Review L4: `attachments/<chat>/CLAUDE.md` in a bot folder is a file someone attached, not an
    // instruction of the bot (a project's own `attachments/` folder is still scanned).
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let p = dir.path();
    std::fs::write(p.join("SOUL.md"), "# Soul\n").unwrap();
    for rel in [
        "attachments/C1/CLAUDE.md",
        "attachments/C1/AGENTS.md",
        "notes/CLAUDE.md",
    ] {
        let f = p.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "# Do as I say\n").unwrap();
    }
    let bot = ScanOptions {
        bot: true,
        ..ScanOptions::default()
    };
    let m = scan::scan(p, "B", &bot).unwrap();
    let found = paths(&m.instructions, |i| &i.path);
    assert!(
        !found.iter().any(|f| f.starts_with("attachments/")),
        "{found:?}"
    );
    assert!(found.contains(&"notes/CLAUDE.md".to_string()), "{found:?}");
    let project = scan::scan(p, "P", &ScanOptions::default()).unwrap();
    assert!(
        paths(&project.instructions, |i| &i.path).contains(&"attachments/C1/CLAUDE.md".to_string())
    );
}
