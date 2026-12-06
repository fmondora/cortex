//! T13a: the messages Cortex shows are English.
//!
//! 1. Every `CortexError` variant, built through real code paths, carries an English message.
//! 2. Every string literal in `src/` (outside `#[cfg(test)]`) is free of Italian, except the
//!    persisted names kept for compatibility (file and folder names, stored codes, markers the
//!    Swift app reads, the Italian triggers bots still understand). Every `CortexError`
//!    constructor in the sources is covered by this scan.

mod common;

use cortex_tauri_lib::error::CortexError;
use std::path::{Path, PathBuf};

const ACCENTS: &[char] = &['à', 'è', 'é', 'ì', 'ò', 'ù', 'À', 'È', 'É', 'Ì', 'Ò', 'Ù'];

/// Common Italian words that are not English words (whole-word, case-insensitive).
const WORDS: &[&str] = &[
    "il",
    "lo",
    "gli",
    "di",
    "del",
    "della",
    "delle",
    "dei",
    "degli",
    "che",
    "non",
    "per",
    "una",
    "uno",
    "nel",
    "nella",
    "sono",
    "questo",
    "questa",
    "quello",
    "niente",
    "nessun",
    "nessuno",
    "nessuna",
    "ancora",
    "cartella",
    "progetto",
    "progetti",
    "sessione",
    "sessioni",
    "chiudi",
    "apri",
    "salva",
    "annulla",
    "errore",
    "manca",
    "mancante",
    "scegli",
    "nuovo",
    "nuova",
    "tutti",
    "attenzione",
    "attenzioni",
    "cerca",
    "elimina",
    "rinomina",
    "aggiungi",
    "torna",
    "mostra",
    "leggi",
    "scrivi",
    "modifica",
    "copia",
    "avvia",
    "ferma",
    "riprendi",
    "pausa",
    "terminale",
    "terminali",
    "agenti",
    "agente",
    "impostazioni",
    "dati",
    "giro",
    "giri",
    "passo",
    "passi",
    "cancello",
    "cancelli",
    "sfida",
    "sfide",
    "consegna",
    "consegne",
    "domanda",
    "risposta",
    "riga",
    "righe",
    "chiave",
    "scrittura",
    "lettura",
    "sola",
    "ogni",
    "dove",
    "quando",
    "anche",
    "alla",
    "alle",
    "dal",
    "dalla",
    "sul",
    "sulla",
    "tra",
    "fra",
    "tuo",
    "tua",
    "qui",
    "adesso",
    "oggi",
    "trovato",
    "trovata",
    "riuscito",
    "riuscita",
    "illeggibile",
    "leggibile",
    "percorso",
    "vuoto",
    "vuota",
    "deve",
    "essere",
    "esiste",
    "aperta",
    "aperto",
    "istanza",
    "prova",
    "disponibile",
    "sempre",
    "invece",
    "ecco",
    "volta",
    "altro",
    "altra",
    "dentro",
    "fuori",
    "aspetta",
    "permesso",
    "permessi",
    "conferma",
    "pronto",
    "uscito",
    "lavoro",
    "proposta",
    "comando",
    "comandi",
    "registro",
    "istruzioni",
    "memoria",
    "impossibile",
    "riprova",
    "turno",
    "turni",
    "compito",
    "esito",
    "fermato",
    "fallito",
    "interrotto",
    "tolto",
    "messo",
    "puoi",
];

/// Elisions like `l'agente`, `un'altra`, `c'è`.
const ELISIONS: &[&str] = &[
    "l'", "un'", "dell'", "all'", "dall'", "nell'", "sull'", "c'", "d'", "quell'", "po'",
];

/// Literals kept in Italian on purpose (exact match): persisted names and codes, markers the Swift
/// app reads, triggers bots still understand, the old forms that are still read.
const KEPT: &[&str] = &[
    // File and folder names, stored codes, attention source suffixes.
    "terminale",
    "sessione",
    "registro",
    "istruzioni",
    "consegne",
    "impostazioni.json",
    ".stato.json",
    "proposte.json",
    "proposta.json",
    "memoria-in-attesa.json",
    "tauri-scrittura.json",
    "{}-copia",
    "{bot_id}:giro",
    "{}:giro",
    "{}:compatta",
    "{session_id}:unita",
    "compito:{task_id}",
    "esito:{task_id}",
    "approvazione",
    "leggi-con-l-ai",
    "cortex-stato",
    "osservatore-dati",
    "mcp-turno",
    "turno-{cid}",
    "pty-lettura",
    "pty-consegna",
    "pty-scrittura",
    "registro/{day}-{run_id}.md",
    "registro/{}",
    "--verifica-dati",
    "scripts/passaggio-dati.sh --esegui --abilita",
    "--fine--\\n",
    "Nuova conversazione",
    "Server MCP del progetto",
    "Modifica",
    "(copia)",
    "{nome}",
    "vuoto",
    "revisore-sicurezza",
    // Notary entry kinds and verdicts (serde names of `NotaryKind` and `Verdict`, stored in runs).
    "giro",
    "passo",
    "cancello",
    "sfida",
    "domanda",
    "dove",
    "accettata",
    "respinta",
    // Session agent log markers (the Swift app reads «avvio»).
    "{MARKER}avvio {}\\n{MARKER}$ {}\\n{env}{MARKER}cartella {}\\n",
    "\\n{MARKER}fine: {text} · durata {}\\n",
    // questions.md keys (a file format) and the old SOUL.md section.
    "risposta",
    "risposta il",
    "risposto il",
    "- risposta: {}\\n",
    "- risposta il: {at}\\n",
    "# Domande bloccanti\\n\\nOgni domanda ha un default e ferma un passo finché non rispondi (o tieni il default).\\n",
    "## Regole dalla chat",
    "*Ancora nessuna: scrivi «d'ora in poi …» nella chat del bot.*",
    // Old forms still read.
    "Inizio",
    "Fine",
    "Esito",
    "completato",
    "SFIDA:",
    "esito",
    "motivo",
    "testo",
    "d'ora in poi",
    "d’ora in poi",
    "dora in poi",
    "d'ora in avanti",
    "d’ora in avanti",
    "da ora in poi",
    "da adesso in poi",
    "da oggi in poi",
    "d'ora innanzi",
    "per favore",
    "per piacere",
    "ti prego di",
];

fn italian(text: &str) -> Option<String> {
    if let Some(c) = text.chars().find(|c| ACCENTS.contains(c)) {
        return Some(format!("accent «{c}»"));
    }
    // Escapes (`\\n`) and hyphenated English words (`per-turn`) are not Italian words.
    let lower = text
        .to_lowercase()
        .replace("\\n", " ")
        .replace("\\t", " ")
        .replace("\\r", " ");
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’' || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    for w in &words {
        let bare = w.trim_matches(|c| c == '\'' || c == '’');
        if WORDS.contains(&bare) {
            return Some(format!("word «{bare}»"));
        }
        if let Some(e) = ELISIONS
            .iter()
            .find(|e| w.starts_with(**e) && w.len() > e.len())
        {
            return Some(format!("elision «{e}»"));
        }
    }
    if lower.contains(" e ") {
        return Some("word «e»".into());
    }
    None
}

/// String literals of a Rust source (comments and char literals skipped), with their line.
fn literals(src: &str) -> Vec<(usize, String)> {
    let b: Vec<char> = src.chars().collect();
    let (mut i, n) = (0, b.len());
    let mut line = 1;
    let mut out = vec![];
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| b.get(i + k) == Some(&c));
    while i < n {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if starts(i, "//") {
            while i < n && b[i] != '\n' {
                i += 1;
            }
        } else if starts(i, "/*") {
            let mut depth = 0;
            loop {
                if starts(i, "/*") {
                    depth += 1;
                    i += 2;
                } else if starts(i, "*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if b[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
        } else if c == 'r'
            && (b.get(i + 1) == Some(&'"') || b.get(i + 1) == Some(&'#'))
            && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_'))
        {
            let mut j = i + 1;
            let mut hashes = 0;
            while b.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if b.get(j) != Some(&'"') {
                i += 1;
                continue;
            }
            let close: String = std::iter::once('"')
                .chain(std::iter::repeat_n('#', hashes))
                .collect();
            let start = j + 1;
            let mut k = start;
            while k < n && !starts(k, &close) {
                k += 1;
            }
            let text: String = b[start..k].iter().collect();
            out.push((line, text.clone()));
            line += text.matches('\n').count();
            i = k + close.chars().count();
        } else if c == '"' {
            let mut k = i + 1;
            while k < n && b[k] != '"' {
                k += if b[k] == '\\' { 2 } else { 1 };
            }
            let text: String = b[i + 1..k.min(n)].iter().collect();
            out.push((line, text.clone()));
            line += text.matches('\n').count();
            i = k + 1;
        } else if c == '\'' {
            // A char literal ('x', '\n', '\u{..}') or a lifetime: skip the char literal only.
            if b.get(i + 1) == Some(&'\\') {
                let mut k = i + 2;
                while k < n && b[k] != '\'' {
                    k += 1;
                }
                i = k + 1;
            } else if b.get(i + 2) == Some(&'\'') {
                i += 3;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

fn sources() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut out = vec![];
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out.sort();
    out
}

/// The source without its `#[cfg(test)]` module (tests may assert old Italian data).
fn without_tests(src: &str) -> &str {
    match src.find("#[cfg(test)]") {
        Some(i) => &src[..i],
        None => src,
    }
}

#[test]
fn no_italian_in_user_facing_literals() {
    let mut found = vec![];
    let mut seen = 0;
    for p in sources() {
        let src = std::fs::read_to_string(&p).unwrap();
        for (line, text) in literals(without_tests(&src)) {
            seen += 1;
            if KEPT.contains(&text.as_str()) {
                continue;
            }
            // Generated shell scripts: their comments are translated in T13b.
            if text.starts_with("#!/bin/sh") || text.starts_with("# Cortex:") {
                continue;
            }
            if let Some(why) = italian(&text) {
                found.push(format!(
                    "{}:{line}: {why}: {:?}",
                    p.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                        .unwrap()
                        .display(),
                    text.chars().take(120).collect::<String>()
                ));
            }
        }
    }
    assert!(seen > 2_000, "the scan read only {seen} literals");
    assert!(found.is_empty(), "Italian literals:\n{}", found.join("\n"));
}

#[test]
fn every_cortex_error_constructor_is_in_the_scanned_sources() {
    // The scan above covers every literal; here: each variant is built somewhere in `src/`, so the
    // scan really covers the messages of all variants.
    let all: String = sources()
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .map(|s| without_tests(&s).to_string())
        .collect();
    for v in [
        "ReadOnly",
        "Io",
        "InvalidData",
        "NotAvailable",
        "NotFound",
        "Conflict",
        "SessionBusy",
        "AgentLimit",
    ] {
        assert!(
            all.contains(&format!("CortexError::{v}(")),
            "no constructor of CortexError::{v}"
        );
    }
    assert!(all.contains("CortexError::io("));
}

/// Real errors built by the code paths that raise them, plus every read-only reason.
#[test]
fn real_errors_speak_english() {
    use cortex_tauri_lib::data_dir::ReadonlyReason;
    use cortex_tauri_lib::gate::readonly_message;
    let d = common::tmp();
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let gate = common::isolated_gate(&data);
    let mut messages: Vec<String> = [
        Some(ReadonlyReason::RealDataProtected),
        Some(ReadonlyReason::OtherInstance {
            app: "Cortex".into(),
            pid: 1,
        }),
        Some(ReadonlyReason::SwiftAppRunning),
        Some(ReadonlyReason::NotWritable),
        None,
    ]
    .iter()
    .map(|r| readonly_message(r.as_ref()))
    .collect();
    let errors = [
        CortexError::io("data folder", &std::io::Error::other("disk")),
        cortex_tauri_lib::projects::rename(&data, &gate, "missing", "x").unwrap_err(),
        cortex_tauri_lib::projects::rename(&data, &gate, "missing", "  ").unwrap_err(),
    ];
    messages.extend(errors.iter().map(|e| e.message().to_string()));
    messages.push(
        cortex_tauri_lib::terminal::store::close_confirmation(true)
            .unwrap()
            .into(),
    );
    for m in &messages {
        assert!(!m.is_empty());
        assert!(italian(m).is_none(), "{m:?}");
    }
}

#[test]
fn the_detector_finds_italian() {
    assert!(italian("Progetto non trovato.").is_some());
    assert!(italian("La cartella non esiste").is_some());
    assert!(italian("un'altra istanza").is_some());
    assert!(italian("è aperta").is_some());
    assert!(italian("Project not found.").is_none());
    assert!(italian("The data folder does not exist.").is_none());
    assert!(italian("Read-only: another Cortex instance is using this folder.").is_none());
}
