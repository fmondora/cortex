//! T4: strict comparison of the permission rules (security points inherited from
//! `ChatPermissions.swift` and left open in T1). Each case: the loophole and how it is closed.
//! The format of `chat-permissions.json` does not change (see `chat_format.rs`); only the
//! comparison changes, stricter. No processes, no network; the project folders in /tmp.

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

/* ---------- Bash: metacharacters that chain or substitute ---------- */

#[test]
fn concatenations_do_not_pass_behind_a_prefix() {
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
fn substitutions_do_not_pass() {
    let r = "Bash(git status:*)";
    for cmd in [
        "git status $(rm -rf ~)",
        "git status `rm -rf ~`",
        "git status ${HOME}",
        "git status $HOME",
        // Inside quotes too: a command in quoted text is not checked, it is refused.
        "git status \"$(rm -rf ~)\"",
        "git status '$(id)'",
    ] {
        assert!(!covers(r, cmd), "{cmd:?}");
    }
}

#[test]
fn redirections_do_not_pass() {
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
fn subshells_groups_globs_and_comments_do_not_pass() {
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

/* ---------- Bash: prefixes that widen ---------- */

#[test]
fn prefix_holds_on_whole_words() {
    assert!(!covers("Bash(git status:*)", "git statusx"));
    assert!(!covers("Bash(git status:*)", "git-status"));
    assert!(covers("Bash(git status:*)", "git  status   -s"));
    assert!(covers(
        "Bash(git status:*)",
        "git status 'file con spazi.md'"
    ));
    // Quotes do not build the prefix out of different pieces.
    assert!(!covers("Bash(git status:*)", "'git status' -s"));
}

#[test]
fn an_exact_rule_covers_only_that_command() {
    assert!(covers("Bash(npm test)", "npm test"));
    assert!(!covers("Bash(npm test)", "npm test -- --watch"));
    assert!(!covers("Bash(npm test)", "npm test --script-shell=/tmp/x"));
    assert!(!covers("Bash(echo ciao)", "echo ciao mondo"));
}

#[test]
fn leading_assignments_do_not_pass() {
    assert!(!covers("Bash(git status:*)", "GIT_DIR=/altrove git status"));
    assert!(!covers("Bash(git status:*)", "PATH=/tmp/x git status"));
}

#[test]
fn options_that_run_commands_are_not_covered_by_the_prefix() {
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
fn an_invalid_rule_covers_nothing() {
    // Bash(*) is full Bash: as a rule it is not valid and covers nothing.
    assert!(!covers("Bash(*)", "ls"));
    assert!(!covers("Bash(sh:*)", "sh -c 'id'"));
    assert!(!covers("Bash(env:*)", "env"));
    assert!(!covers("Bash(git status; rm:*)", "git status; rm"));
}

#[test]
fn project_build_and_test_only_as_exact_command() {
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
fn build_and_test_proposals_are_exact_commands() {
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
    // Only the read-only subcommands stay with the prefix.
    assert_eq!(
        bash_proposal("git status -s").0.as_deref(),
        Some("Bash(git status:*)")
    );
}

#[test]
fn interpreters_and_launchers_recognized_with_the_version_too() {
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
    // With a given script it can.
    assert_eq!(issue_bash("Bash(python3.12 scripts/x.py:*)"), None);
    // And proposals are not made for an interpreter with the version.
    assert!(bash_proposal("python3.12 -c 'print(1)'").0.is_none());
    assert!(bash_proposal("node20 -e x").0.is_none());
}

#[test]
fn programs_that_edit_with_the_version() {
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
    // A server whose name starts like another's is not covered.
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fx_bis__ping"));
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fxx__ping"));
    // Ambiguous name (server `fx__altro` or tool `altro__ping`?): never covered.
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fx__altro__ping"));
    assert!(!mcp_rule_covers("mcp__fx__altro", "mcp__fx__altro__ping"));
    // Nor is the server alone a tool.
    assert!(!mcp_rule_covers("mcp__fx", "mcp__fx"));
}

#[test]
fn mcp_ambiguous_names_are_not_valid_rules() {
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
fn mcp_server_of_a_tool_only_if_not_ambiguous() {
    assert_eq!(
        mcp_server_of_tool("mcp__fx__ping").as_deref(),
        Some("mcp__fx")
    );
    assert_eq!(mcp_server_of_tool("mcp__fx__a__b"), None);
    assert_eq!(mcp_server_of_tool("mcp__fx"), None);
}

#[test]
fn mcp_all_does_not_include_ambiguous_known_servers() {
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

/* ---------- Plugin MCP: project settings only when needed ---------- */

fn unavailable(tool: &str) -> ChatPermissionDenial {
    ChatPermissionDenial {
        tool_name: tool.into(),
        tool_use_id: String::new(),
        detail: tool.into(),
        kind: DenialKind::Unavailable,
    }
}

#[test]
fn plugin_server_proposes_project_settings_only_if_they_enable_it() {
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
    // Declared in .mcp.json: proposed as before.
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
fn disabled_plugins_do_not_count() {
    let d = tmp();
    std::fs::create_dir_all(d.path().join(".claude")).unwrap();
    std::fs::write(
        d.path().join(".claude/settings.local.json"),
        r#"{ "enabledPlugins": { "x@m": false } }"#,
    )
    .unwrap();
    assert!(!project_enables_plugins(&d.path().to_string_lossy()));
}

/* ---------- The file format does not change, broad rules are dropped ---------- */

#[test]
fn broad_rules_saved_by_swift_are_dropped_on_read() {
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
    // Same keys as Swift on write.
    let back = serde_json::to_value(&p).unwrap();
    let mut keys: Vec<&String> = back.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["bash", "bashRules", "mcp", "mcpRules", "projectServers"]
    );
}

/* ---------- T4 review: `:*` rules as a list of allowed things ---------- */

#[test]
fn prefixes_worth_full_bash_are_not_valid_rules() {
    for r in [
        // interpreters with a «+» option or a subcommand in place of the script
        "Bash(bash +x:*)",
        "Bash(sh +e:*)",
        "Bash(deno eval:*)",
        "Bash(deno run:*)",
        "Bash(bun x:*)",
        "Bash(bun run:*)",
        "Bash(pipx run:*)",
        "Bash(pnpx:*)",
        "Bash(npx tsc:*)",
        // aliases, toolchains, unlisted subcommands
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
        // programs that run commands with their options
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
fn narrow_rules_stay_valid() {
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
        // exact commands: also for the programs that do not work with the prefix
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
fn mcp_ambiguous_rules_with_known_servers_do_not_go_to_claude() {
    let p = ChatPermissions {
        mcp: McpAccess::Allowlist,
        mcp_rules: vec!["mcp__srv".into(), "mcp__fx__ping".into()],
        ..ChatPermissions::default()
    };
    // No ambiguous known server: the rules pass.
    let known = vec!["mcp__srv".to_string(), "mcp__fx".to_string()];
    assert_eq!(p.mcp_allowed(&known), ["mcp__srv", "mcp__fx__ping"]);
    // A known server «srv__x»: «mcp__srv» might cover it in Claude Code, it does not pass.
    let known = vec!["mcp__srv__x".to_string(), "mcp__fx".to_string()];
    assert_eq!(p.mcp_allowed(&known), ["mcp__fx__ping"]);
    // A server «fx__ping»: «mcp__fx__ping» would be that whole server.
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
