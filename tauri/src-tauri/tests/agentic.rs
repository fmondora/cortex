//! T6: mappa del sistema agentico. Criteri di accettazione:
//! 1. tre progetti fixture in /tmp (ricco, minimale, vuoto): conteggi e percorsi; frontmatter
//!    malformato → avviso, non crash;
//! 2. nessun accesso fuori dalla cartella (registro dei percorsi aperti, link simbolici compresi);
//! 3. modifica di un agente con conflitto → nessuna sovrascrittura;
//! 4. repo da 5.000 file scansionato in meno di 300 ms, fuori dal thread chiamante.
//!
//! Più: plugin (Installa/Rimuovi solo su `.claude/settings.json`), prova MCP solo su richiesta
//! (server finto in /tmp), giri recenti dal registro, osservatore. Tutto in /tmp, nessuna rete.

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

/// Il progetto «ricco»: tutte le piattaforme, un plugin nel repo, un agente rotto.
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

/* ---------- Criterio 1: tre progetti ---------- */

#[test]
fn progetto_ricco_conteggi_e_percorsi() {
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
    // Frontmatter malformato: avviso, l'agente c'è lo stesso.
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
    // Nessun segreto nella mappa.
    let json = serde_json::to_string(&m).unwrap();
    for s in ["SEGRETISSIMA", "valore-segreto", "XYZ", "abc123"] {
        assert!(!json.contains(s), "segreto «{s}» nella mappa");
    }
    assert_eq!(
        paths(&m.plugins, |p| &p.id),
        vec!["lint@casa", "remoto@altrove"]
    );
    // Origine e luogo distinti (T9): il plugin del repo è nel repo e locale; quello del marketplace
    // remoto, senza cache dei plugin, non è su questo Mac (non «remoto»: non gira altrove).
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
fn progetto_minimale_e_vuoto() {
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
fn file_malformati_avvisi_mai_panico() {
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

/* ---------- Criterio 2: niente fuori dalla cartella ---------- */

#[test]
fn nessun_accesso_fuori_dalla_cartella_link_compresi() {
    let fuori = tmp();
    let o = fuori.path();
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
    // Una «home» con file utente: lo scanner non deve mai arrivarci.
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
    // Relativo, che risale fino a / e poi scende fuori.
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

    // Il dettaglio (memorie comprese) resta dentro: `memory: ../fuori` non si segue.
    let det =
        detail::read_agent(p, ".claude/agents/dentro.md", &ScanOptions::default(), true).unwrap();
    assert!(det.memories.is_empty());
    assert!(det.memory_note.unwrap().contains("leads outside"));
    // Un link che porta fuori non si apre nemmeno come agente.
    assert!(matches!(
        detail::read_agent(p, ".claude/agents/link.md", &ScanOptions::default(), true),
        Err(CortexError::NotFound(_))
    ));
}

#[test]
fn la_scansione_non_avvia_i_server_mcp() {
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
fn modifica_con_conflitto_non_sovrascrive() {
    let d = tmp();
    ricco(d.path());
    let rel = ".claude/agents/revisore.md";
    let det = detail::read_agent(d.path(), rel, &ScanOptions::default(), true).unwrap();
    assert!(det.editable);
    assert_eq!(det.fields[0].key, "name");
    assert_eq!(det.memories.len(), 2);
    assert_eq!(det.memories[0].text, "Il modulo pagamenti è fragile");
    assert_eq!(det.provenance.kind, "repo");
    // Qualcuno modifica il file da fuori.
    std::fs::write(d.path().join(rel), "cambiato da fuori\n").unwrap();
    let out = detail::write_agent(d.path(), rel, "la mia versione\n", &det.hash, false).unwrap();
    assert_eq!(out.status, WriteStatus::Conflict);
    assert_eq!(
        std::fs::read_to_string(d.path().join(rel)).unwrap(),
        "cambiato da fuori\n"
    );
    // Con l'impronta giusta si salva.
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
    // Un agente di plugin non si modifica qui.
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
    // Un percorso che non è un agente: rifiutato.
    assert!(detail::write_agent(d.path(), "README.md", "x", "h", false).is_err());
}

/* ---------- Criterio 4: 5.000 file sotto i 300 ms ---------- */

#[test]
fn repo_grande_sotto_300_ms_fuori_dal_thread() {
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
    // Primo giro a vuoto (cache del filesystem), poi la misura: su un altro thread, come il comando.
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

/* ---------- Plugin e marketplace ---------- */

#[test]
fn marketplace_e_azioni_sui_plugin() {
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

    // Installa: solo `.claude/settings.json`, il resto resta com'era.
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

    // Impronta vecchia: niente scrittura.
    let r = plugins::plugin_action(
        d.path(),
        "lint@casa",
        PluginAction::Remove,
        v.settings_hash.as_deref(),
    )
    .unwrap();
    assert_eq!(r.status, "conflict");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), after);

    // Rimuovi con l'impronta giusta.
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
    // Aggiorna: nessuna rete, niente da fare per un plugin nel repo.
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
fn plugin_action_non_segue_un_claude_che_porta_fuori() {
    let fuori = tmp();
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
    symlink(fuori.path(), d.path().join(".claude")).unwrap();
    let r = plugins::plugin_action(d.path(), "a@m", PluginAction::Install, None);
    assert!(r.is_err());
    assert!(std::fs::read_dir(fuori.path()).unwrap().next().is_none());
}

/* ---------- Prova MCP solo su richiesta ---------- */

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
fn prova_mcp_con_server_finto() {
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

/* ---------- Giri recenti e osservatore ---------- */

#[test]
fn registro_tiene_i_giri_finiti() {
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
fn registro_bot_come_giro() {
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
fn osservatore_segnala_i_file_agentici() {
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
