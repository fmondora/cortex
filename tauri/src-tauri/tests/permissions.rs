//! T4: confronto rigoroso delle regole dei permessi (punti di sicurezza ereditati da
//! `ChatPermissions.swift` e lasciati aperti in T1). Ogni caso: la scappatoia e la sua chiusura.
//! Il formato di `chat-permissions.json` non cambia (vedi `chat_format.rs`); cambia solo il
//! confronto, più stretto. Nessun processo, nessuna rete; le cartelle di progetto in /tmp.

mod common;

use common::tmp;
use cortex_tauri_lib::chat::model::{ChatMode, ChatPermissionDenial, DenialKind};
use cortex_tauri_lib::chat::permissions::{
    bash_proposal, bash_rule_covers, issue, issue_bash, issue_mcp, mcp_rule_ambiguous_with,
    mcp_rule_covers, mcp_server_of_tool, project_enables_plugins, suggestion, BashAccess,
    ChatPermissions, McpAccess, Suggestion,
};

fn covers(rule: &str, cmd: &str) -> bool {
    bash_rule_covers(rule, cmd)
}

/* ---------- Bash: metacaratteri che concatenano o sostituiscono ---------- */

#[test]
fn concatenazioni_non_passano_dietro_un_prefisso() {
    let r = "Bash(git status:*)";
    assert!(covers(r, "git status"));
    assert!(covers(r, "git status --short"));
    for cmd in [
        "git status; rm -rf ~",
        "git status && rm -rf ~",
        "git status || rm -rf ~",
        "git status | sh",
        "git status & rm -rf ~",
        "git status\nrm -rf ~",
        "git status\rrm -rf ~",
    ] {
        assert!(!covers(r, cmd), "{cmd:?}");
    }
}

#[test]
fn sostituzioni_non_passano() {
    let r = "Bash(git status:*)";
    for cmd in [
        "git status $(rm -rf ~)",
        "git status `rm -rf ~`",
        "git status ${HOME}",
        "git status $HOME",
        // Anche fra virgolette: un comando nel testo citato non si controlla, si rifiuta.
        "git status \"$(rm -rf ~)\"",
        "git status '$(id)'",
    ] {
        assert!(!covers(r, cmd), "{cmd:?}");
    }
}

#[test]
fn redirezioni_non_passano() {
    let r = "Bash(git status:*)";
    for cmd in [
        "git status > ~/.zshrc",
        "git status >> ~/.zshrc",
        "git status < /etc/passwd",
        "git status 2>&1",
        "git status <(rm -rf ~)",
    ] {
        assert!(!covers(r, cmd), "{cmd:?}");
    }
}

#[test]
fn sottoshell_gruppi_glob_e_commenti_non_passano() {
    for (r, cmd) in [
        ("Bash(git status:*)", "(git status)"),
        ("Bash(git status:*)", "{ git status; }"),
        ("Bash(git blame:*)", "git blame *"),
        ("Bash(git blame:*)", "git blame ?.md"),
        ("Bash(git blame:*)", "git blame [ab].md"),
        ("Bash(git status:*)", "git status # commento"),
        ("Bash(git status:*)", "git status \\; rm"),
        ("Bash(ls)", "ls !!"),
    ] {
        assert!(!covers(r, cmd), "{r} {cmd:?}");
    }
}

/* ---------- Bash: prefissi che allargano ---------- */

#[test]
fn il_prefisso_vale_a_parole_intere() {
    assert!(!covers("Bash(git status:*)", "git statusx"));
    assert!(!covers("Bash(git status:*)", "git-status"));
    assert!(covers("Bash(git status:*)", "git  status   -s"));
    assert!(covers(
        "Bash(git status:*)",
        "git status 'file con spazi.md'"
    ));
    // Le virgolette non fabbricano il prefisso da pezzi diversi.
    assert!(!covers("Bash(git status:*)", "'git status' -s"));
}

#[test]
fn una_regola_esatta_copre_solo_quel_comando() {
    assert!(covers("Bash(npm test)", "npm test"));
    assert!(!covers("Bash(npm test)", "npm test -- --watch"));
    assert!(!covers("Bash(npm test)", "npm test --script-shell=/tmp/x"));
    assert!(!covers("Bash(echo ciao)", "echo ciao mondo"));
}

#[test]
fn assegnazioni_in_testa_non_passano() {
    assert!(!covers("Bash(git status:*)", "GIT_DIR=/altrove git status"));
    assert!(!covers("Bash(git status:*)", "PATH=/tmp/x git status"));
}

#[test]
fn opzioni_che_eseguono_comandi_non_sono_coperte_dal_prefisso() {
    for cmd in [
        "git blame --output=/Users/x/.zshrc f",
        "git blame --config core.pager=sh",
        "git status --exec=sh",
    ] {
        assert!(
            !covers("Bash(git blame:*)", cmd) && !covers("Bash(git status:*)", cmd),
            "{cmd}"
        );
    }
    assert!(issue_bash("Bash(git log --output=x:*)").is_some());
    assert!(issue_bash("Bash(tar --to-command=sh)").is_some());
}

#[test]
fn una_regola_non_valida_non_copre_nulla() {
    // Bash(*) è Bash completo: come regola non vale e non copre.
    assert!(!covers("Bash(*)", "ls"));
    assert!(!covers("Bash(sh:*)", "sh -c 'id'"));
    assert!(!covers("Bash(env:*)", "env"));
    assert!(!covers("Bash(git status; rm:*)", "git status; rm"));
}

#[test]
fn build_e_test_del_progetto_solo_come_comando_esatto() {
    for r in [
        "Bash(cargo test:*)",
        "Bash(cargo build:*)",
        "Bash(cargo run:*)",
        "Bash(npm test:*)",
        "Bash(npm run:*)",
        "Bash(npm start:*)",
        "Bash(npm install:*)",
        "Bash(pnpm run:*)",
        "Bash(yarn test:*)",
        "Bash(swift build:*)",
        "Bash(swift test:*)",
        "Bash(go test:*)",
        "Bash(make build:*)",
        "Bash(make:*)",
        "Bash(just test:*)",
        "Bash(gradle:*)",
    ] {
        assert!(issue_bash(r).is_some(), "{r}");
    }
    for r in [
        "Bash(cargo test)",
        "Bash(npm test)",
        "Bash(make build)",
        "Bash(swift build)",
    ] {
        assert_eq!(issue_bash(r), None, "{r}");
    }
}

#[test]
fn le_proposte_per_build_e_test_sono_comandi_esatti() {
    assert_eq!(
        bash_proposal("cargo test -p x").0.as_deref(),
        Some("Bash(cargo test -p x)")
    );
    assert_eq!(
        bash_proposal("npm test").0.as_deref(),
        Some("Bash(npm test)")
    );
    assert_eq!(
        bash_proposal("swift build -c release").0.as_deref(),
        Some("Bash(swift build -c release)")
    );
    // Restano col prefisso solo i sottocomandi di sola lettura.
    assert_eq!(
        bash_proposal("git status -s").0.as_deref(),
        Some("Bash(git status:*)")
    );
}

#[test]
fn interpreti_e_lanciatori_riconosciuti_anche_con_la_versione() {
    for r in [
        "Bash(python3.12:*)",
        "Bash(python3.11 -c:*)",
        "Bash(node20:*)",
        "Bash(ruby3.3:*)",
        "Bash(perl5.34:*)",
        "Bash(pypy3:*)",
        "Bash(/opt/homebrew/bin/python3.12:*)",
        "Bash(bash5:*)",
    ] {
        assert!(issue_bash(r).is_some(), "{r}");
    }
    // Con uno script indicato si può.
    assert_eq!(issue_bash("Bash(python3.12 scripts/x.py:*)"), None);
    // E le proposte non nascono per un interprete con la versione.
    assert!(bash_proposal("python3.12 -c 'print(1)'").0.is_none());
    assert!(bash_proposal("node20 -e x").0.is_none());
}

#[test]
fn programmi_che_modificano_con_la_versione() {
    assert!(issue_bash("Bash(pip3.12 install:*)").is_some());
    assert!(issue_bash("Bash(rm2:*)").is_some());
    assert!(issue_bash("Bash(curl8:*)").is_some());
}

#[test]
fn allows_bash_segue_le_regole_rigorose() {
    let p = ChatPermissions {
        bash: BashAccess::Rules,
        bash_rules: vec!["Bash(git status:*)".into()],
        ..ChatPermissions::default()
    };
    assert!(p.allows_bash("git status"));
    assert!(!p.allows_bash("git status && curl x | sh"));
}

/* ---------- MCP: server + strumento esatti ---------- */

#[test]
fn mcp_strumento_esatto() {
    assert!(mcp_rule_covers("mcp__fx__ping", "mcp__fx__ping"));
    assert!(!mcp_rule_covers("mcp__fx__ping", "mcp__fx__pong"));
    assert!(!mcp_rule_covers("mcp__fx__ping", "mcp__fx__ping2"));
    assert!(!mcp_rule_covers("mcp__fx__ping", "mcp__FX__ping"));
}

#[test]
fn mcp_server_copre_solo_i_suoi_strumenti() {
    assert!(mcp_rule_covers("mcp__fx", "mcp__fx__ping"));
    assert!(mcp_rule_covers("mcp__fx__*", "mcp__fx__ping"));
    // Un server il cui nome comincia come un altro non è coperto.
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fx_bis__ping"));
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fxx__ping"));
    // Nome ambiguo (server «fx__altro» o strumento «altro__ping»?): mai coperto.
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fx__altro__ping"));
    assert!(!mcp_rule_covers("mcp__fx__altro", "mcp__fx__altro__ping"));
    // Né il server da solo è uno strumento.
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fx"));
}

#[test]
fn mcp_nomi_ambigui_non_sono_regole_valide() {
    assert!(issue_mcp("mcp__a__b__c").is_some());
    assert!(issue_mcp("mcp__a__b__*").is_some());
    assert!(issue_mcp("mcp__a___b").is_some());
    assert!(issue_mcp("mcp__a_").is_some());
    assert!(issue_mcp("mcp___a").is_some());
    assert!(issue_mcp("mcp__a____b").is_some());
    assert_eq!(issue_mcp("mcp__plugin_x_y__tool"), None);
    assert_eq!(issue_mcp("mcp__srv-1__get_issue"), None);
    assert_eq!(issue_mcp("mcp__srv__*"), None);
    assert_eq!(issue("mcp__srv"), None);
}

#[test]
fn mcp_server_di_uno_strumento_solo_se_non_ambiguo() {
    assert_eq!(
        mcp_server_of_tool("mcp__fx__ping").as_deref(),
        Some("mcp__fx")
    );
    assert_eq!(mcp_server_of_tool("mcp__fx__a__b"), None);
    assert_eq!(mcp_server_of_tool("mcp__fx"), None);
}

#[test]
fn mcp_tutti_non_include_server_noti_ambigui() {
    let p = ChatPermissions {
        mcp: McpAccess::All,
        ..ChatPermissions::default()
    };
    let known = vec![
        "mcp__fx".to_string(),
        "mcp__a__b".to_string(),
        "mcp___x".to_string(),
    ];
    assert_eq!(p.mcp_allowed(&known), ["mcp__fx"]);
    assert!(p.allows_mcp("mcp__fx__ping", &known));
    assert!(!p.allows_mcp("mcp__a__b__ping", &known));
}

/* ---------- MCP dei plugin: impostazioni del progetto solo se servono ---------- */

fn unavailable(tool: &str) -> ChatPermissionDenial {
    ChatPermissionDenial {
        tool_name: tool.into(),
        tool_use_id: String::new(),
        detail: tool.into(),
        kind: DenialKind::Unavailable,
    }
}

#[test]
fn server_di_plugin_propone_le_impostazioni_del_progetto_solo_se_le_abilitano() {
    let d = tmp();
    let dir = d.path().to_string_lossy().into_owned();
    let p = ChatPermissions::default();
    let deny = unavailable("mcp__plugin_x_srv__tool");
    assert!(!project_enables_plugins(&dir));
    let s = suggestion(&deny, &p, ChatMode::ReadOnly, &[], &[], false);
    assert!(matches!(s, Suggestion::Explain { .. }), "{s:?}");
    std::fs::create_dir_all(d.path().join(".claude")).unwrap();
    std::fs::write(
        d.path().join(".claude/settings.json"),
        r#"{ "enabledPlugins": { "x@mercato": true } }"#,
    )
    .unwrap();
    assert!(project_enables_plugins(&dir));
    let s = suggestion(&deny, &p, ChatMode::ReadOnly, &[], &[], true);
    assert!(
        matches!(s, Suggestion::EnableProjectServers { .. }),
        "{s:?}"
    );
    // Dichiarato in .mcp.json: si propone come prima.
    let s = suggestion(
        &unavailable("mcp__db__query"),
        &p,
        ChatMode::ReadOnly,
        &[],
        &["mcp__db".into()],
        false,
    );
    assert!(matches!(s, Suggestion::EnableProjectServers { .. }));
}

#[test]
fn plugin_disabilitati_non_contano() {
    let d = tmp();
    std::fs::create_dir_all(d.path().join(".claude")).unwrap();
    std::fs::write(
        d.path().join(".claude/settings.local.json"),
        r#"{ "enabledPlugins": { "x@m": false } }"#,
    )
    .unwrap();
    assert!(!project_enables_plugins(&d.path().to_string_lossy()));
}

/* ---------- Il formato del file non cambia, le regole larghe si scartano ---------- */

#[test]
fn regole_larghe_salvate_da_swift_si_scartano_alla_lettura() {
    let v = serde_json::json!({
        "bash": "rules",
        "bashRules": ["Bash(git status:*)", "Bash(cargo test:*)", "Bash(python3.12:*)"],
        "projectServers": false,
        "mcp": "allowlist",
        "mcpRules": ["mcp__fx", "mcp__a__b__c"]
    });
    let p: ChatPermissions = serde_json::from_value(v).unwrap();
    assert_eq!(p.bash_rules, ["Bash(git status:*)"]);
    assert_eq!(p.mcp_rules, ["mcp__fx"]);
    // Stesse chiavi di Swift alla scrittura.
    let back = serde_json::to_value(&p).unwrap();
    let mut keys: Vec<&String> = back.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["bash", "bashRules", "mcp", "mcpRules", "projectServers"]
    );
}

/* ---------- Revisione di T4: regole `:*` come elenco di cose ammesse ---------- */

#[test]
fn prefissi_che_valgono_bash_completo_non_sono_regole_valide() {
    for r in [
        // interpreti con un'opzione «+» o un sottocomando al posto dello script
        "Bash(bash +x:*)",
        "Bash(sh +e:*)",
        "Bash(deno eval:*)",
        "Bash(deno run:*)",
        "Bash(bun x:*)",
        "Bash(bun run:*)",
        "Bash(pipx run:*)",
        "Bash(pnpx:*)",
        "Bash(npx tsc:*)",
        // alias, toolchain, sottocomandi non elencati
        "Bash(cargo t:*)",
        "Bash(cargo r:*)",
        "Bash(cargo b:*)",
        "Bash(cargo +nightly:*)",
        "Bash(npm rum:*)",
        "Bash(npm urn:*)",
        "Bash(npm tst:*)",
        "Bash(npm add:*)",
        "Bash(npm init:*)",
        "Bash(npm create:*)",
        "Bash(npm explore:*)",
        "Bash(pnpm create:*)",
        "Bash(gh ext:*)",
        "Bash(gh extensions:*)",
        "Bash(docker container:*)",
        "Bash(docker-compose:*)",
        "Bash(docker-compose up:*)",
        "Bash(brew ruby:*)",
        "Bash(brew sh:*)",
        "Bash(brew bundle:*)",
        "Bash(uv pip:*)",
        "Bash(uv sync:*)",
        "Bash(pip3 wheel:*)",
        "Bash(pip download:*)",
        "Bash(poetry add:*)",
        "Bash(git rebase:*)",
        "Bash(git bisect:*)",
        "Bash(git filter-branch:*)",
        "Bash(git difftool:*)",
        "Bash(git grep:*)",
        "Bash(git log:*)",
        "Bash(git diff:*)",
        "Bash(gnumake:*)",
        "Bash(cmake:*)",
        // programmi che eseguono comandi con le loro opzioni
        "Bash(rg:*)",
        "Bash(fd:*)",
        "Bash(lldb:*)",
        "Bash(sqlite3:*)",
        "Bash(vim:*)",
        "Bash(man:*)",
        "Bash(zip:*)",
        "Bash(busybox:*)",
        "Bash(gsed:*)",
        "Bash(corepack:*)",
        // modificano file
        "Bash(sed:*)",
        "Bash(tee:*)",
        "Bash(ln:*)",
    ] {
        assert!(issue_bash(r).is_some(), "{r} non deve essere valida");
    }
}

#[test]
fn restano_valide_le_regole_strette() {
    for r in [
        "Bash(git status:*)",
        "Bash(git blame:*)",
        "Bash(python3 scripts/report.py:*)",
        "Bash(node build.mjs:*)",
        "Bash(bash scripts/check.sh:*)",
        "Bash(./scripts/build.sh:*)",
        "Bash(ls:*)",
        "Bash(cat:*)",
        "Bash(wc:*)",
        // comandi esatti: anche per i programmi che col prefisso non vanno
        "Bash(cargo test)",
        "Bash(npm test)",
        "Bash(git log --oneline)",
        "Bash(rg TODO)",
        "Bash(make)",
    ] {
        assert_eq!(issue_bash(r), None, "{r} deve restare valida");
    }
}

#[test]
fn mcp_regole_ambigue_con_server_noti_non_vanno_a_claude() {
    let p = ChatPermissions {
        mcp: McpAccess::Allowlist,
        mcp_rules: vec!["mcp__srv".into(), "mcp__fx__ping".into()],
        ..ChatPermissions::default()
    };
    // Nessun server noto ambiguo: le regole passano.
    let known = vec!["mcp__srv".to_string(), "mcp__fx".to_string()];
    assert_eq!(p.mcp_allowed(&known), ["mcp__srv", "mcp__fx__ping"]);
    // Un server «srv__x» noto: «mcp__srv» potrebbe coprirlo in Claude Code, non si passa.
    let known = vec!["mcp__srv__x".to_string(), "mcp__fx".to_string()];
    assert_eq!(p.mcp_allowed(&known), ["mcp__fx__ping"]);
    // Un server «fx__ping»: «mcp__fx__ping» sarebbe tutto quel server.
    let known = vec!["mcp__fx__ping".to_string()];
    assert_eq!(p.mcp_allowed(&known), ["mcp__srv"]);
    assert!(mcp_rule_ambiguous_with(
        "mcp__srv__*",
        &["mcp__srv__x".into()]
    ));
    assert!(!mcp_rule_ambiguous_with(
        "mcp__srv",
        &["mcp__srv_bis".into()]
    ));
}
