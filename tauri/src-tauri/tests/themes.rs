//! Criterio 2 di T3: temi personalizzati nello schema di `DesignTokens.swift`. Un JSON valido si
//! importa (in `Themes/<id>.json`) e si elenca con i suoi token; uno non valido dà l'errore di
//! `DesignTokens.decode` (gli stessi casi e messaggi di `DesignTokensTests.swift`). Fixture in /tmp.

mod common;

use common::{isolated_gate, tmp};
use cortex_tauri_lib::themes::{self, decode, system_tokens, ThemeError};

fn err(json: &str) -> ThemeError {
    decode(json.as_bytes()).unwrap_err()
}

/// Una fixture valida: tutte le sezioni, colori con variante scura e opacità.
const VALID: &str = r##"{
  "id": "notte-blu",
  "name": "Notte blu",
  "colors": {
    "accent": { "light": "#3065AB", "dark": "#63bbe8" },
    "surface": "#fbfaf8",
    "ink": "#1f1d1a",
    "tagBackground": { "light": "system:purple", "opacity": 0.12 },
    "badgeBackground": "#E63076FF"
  },
  "typography": {
    "family": "Roboto",
    "fallbackFamilies": ["Helvetica Neue"],
    "body": { "size": 13 },
    "eyebrow": { "size": 11, "weight": "600", "uppercase": true, "tracking": 0.08 }
  },
  "spacing": [4, 8, 12],
  "radii": { "md": 8 },
  "nonUsata": "le chiavi in più si ignorano"
}"##;

#[test]
fn tema_valido_con_ripieghi_di_sistema() {
    let t = decode(VALID.as_bytes()).unwrap();
    assert_eq!(t.id, "notte-blu");
    assert_eq!(t.name, "Notte blu");
    let accent = &t.colors["accent"];
    assert_eq!(accent.light, "#3065ab");
    assert_eq!(accent.dark.as_deref(), Some("#63bbe8"));
    assert_eq!(t.colors["tagBackground"].light, "system:purple");
    assert_eq!(t.colors["tagBackground"].opacity, Some(0.12));
    assert_eq!(
        t.colors["badgeBackground"].light, "#e63076",
        "alfa piena non si scrive"
    );
    // Le chiavi assenti prendono «Sistema macOS».
    let sys = system_tokens();
    assert_eq!(t.colors.len(), 16);
    assert_eq!(t.colors["danger"], sys.colors["danger"]);
    assert_eq!(t.typography.family.as_deref(), Some("Roboto"));
    assert_eq!(t.typography.body.size, Some(13.0));
    assert_eq!(t.typography.title, sys.typography.title);
    assert_eq!(t.typography.eyebrow.as_ref().unwrap().uppercase, Some(true));
    assert_eq!(t.spacing, vec![4.0, 8.0, 12.0]);
    assert_eq!(t.radii.md, 8.0);
    assert_eq!(t.radii.pill, sys.radii.pill);
    // Il caso di `partialThemeFallsBackToSystemValues`.
    let p =
        decode(br##"{ "id": "mio", "name": "Mio", "colors": { "accent": "#112233" } }"##).unwrap();
    assert_eq!(p.colors["accent"].light, "#112233");
    assert_eq!(p.colors["ink"], sys.colors["ink"]);
    assert_eq!(p.typography, sys.typography);
    assert_eq!(p.radii, sys.radii);
}

#[test]
fn temi_non_validi_con_i_messaggi_di_swift() {
    // Gli stessi casi di `invalidThemesHaveClearErrors`.
    assert!(matches!(err("{ non è json"), ThemeError::NotJson(_)));
    assert!(err("{ non è json")
        .to_string()
        .starts_with("Il file non è un JSON valido: "));
    assert_eq!(
        err(r#"{ "name": "X" }"#),
        ThemeError::MissingKey("id".into())
    );
    assert_eq!(
        err(r#"{ "name": "X" }"#).to_string(),
        "Manca la chiave «id»."
    );
    assert_eq!(
        err(r##"{ "id": "x", "name": "X", "colors": { "accent": "blu" } }"##).to_string(),
        "Valore non valido per «colors.accent»: «blu». Atteso un colore «#RRGGBB» o «system:nome»."
    );
    assert_eq!(
        err(r##"{ "id": "x", "name": "X", "colors": { "ink": { "light": "#12" } } }"##).to_string(),
        "Valore non valido per «colors.ink»: «#12». Atteso un colore «#RRGGBB» o «system:nome»."
    );
    assert_eq!(
        err(r##"{ "id": "x", "name": "X", "colors": { "acent": "#112233" } }"##).to_string(),
        "Chiave sconosciuta «colors.acent»: controlla che non sia un refuso."
    );
    assert_eq!(
        err(r#"{ "id": "con spazi", "name": "X" }"#).to_string(),
        "Valore non valido per «id»: «con spazi». Atteso lettere, cifre, «-» o «_»."
    );
    let typography = r#"{ "id": "x", "name": "X", "typography": {
      "title": { "size": 20 }, "h1": { "size": 20 }, "h2": { "size": 18 }, "h3": { "size": 16 },
      "body": { "size": 13, "weight": "grassetto" }, "small": { "size": 11 }, "caption": { "size": 10 } } }"#;
    assert_eq!(
        err(typography).to_string(),
        "Valore non valido per «typography.body.weight»: «grassetto». Atteso «regular», «bold» o un peso CSS (400, 700…)."
    );
    // Altri controlli di `DesignTokens.init(from:)` e `ColorToken`.
    assert_eq!(
        err(r##"{ "id": "x", "name": "X", "colors": { "ink": { "light": "#112233", "opacity": 2 } } }"##)
            .to_string(),
        "Valore non valido per «colors.ink.opacity»: «2.0». Atteso un numero tra 0 e 1."
    );
    assert_eq!(
        err(r#"{ "id": "x", "name": "X", "typography": { "h1": { "size": 120 } } }"#).to_string(),
        "Valore non valido per «typography.h1.size»: «120.0». Atteso una dimensione tra 6 e 96 punti."
    );
    assert_eq!(
        err(r#"{ "id": "x", "name": "X", "typography": { "caption": { "textStyle": "enorme" } } }"#)
            .to_string(),
        "Valore non valido per «typography.caption.textStyle»: «enorme». Atteso uno stile di testo di sistema (es. «body»)."
    );
    assert_eq!(
        err(r##"{ "id": "x", "name": "X", "colors": { "ink": { "dark": "#112233" } } }"##),
        ThemeError::MissingKey("colors.ink.light".into())
    );
    assert_eq!(
        err(r#"{ "id": "x", "name": "X", "spacing": "4" }"#).to_string(),
        "Valore non valido per «spacing»: «tipo errato». Atteso il tipo previsto dallo schema."
    );
    assert_eq!(
        err(r##"{ "id": "x", "name": "X", "colors": { "ink": "system:rosa" } }"##).to_string(),
        "Valore non valido per «colors.ink»: «system:rosa». Atteso un colore «#RRGGBB» o «system:nome»."
    );
    assert_eq!(
        err(r#"{ "id": 3, "name": "X" }"#).to_string(),
        "Valore non valido per «id»: «tipo errato». Atteso il tipo previsto dallo schema."
    );
    // Il messaggio di Swift per `reservedID`.
    assert_eq!(
        ThemeError::ReservedId("teamsystem".into()).to_string(),
        "L'id «teamsystem» appartiene a un tema incluso in Cortex: scegline un altro."
    );
}

#[test]
fn import_valido_si_installa_e_si_elenca_non_valido_no() {
    let d = tmp();
    let src = tmp();
    let gate = isolated_gate(d.path());
    let file = src.path().join("notte.json");
    std::fs::write(&file, VALID).unwrap();
    let meta = themes::import(&gate, &file).unwrap();
    assert_eq!(meta.id, "notte-blu");
    assert!(meta.custom);
    let installed = d.path().join("Themes/notte-blu.json");
    assert_eq!(
        std::fs::read_to_string(&installed).unwrap(),
        VALID,
        "copiato com'è"
    );

    let load = themes::load(d.path());
    let ids: Vec<&str> = load.themes.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["system", "teamsystem", "sacredspace", "notte-blu"]
    );
    let custom = load.themes.last().unwrap();
    assert_eq!(
        custom.tokens.as_ref().unwrap().colors["accent"]
            .dark
            .as_deref(),
        Some("#63bbe8")
    );
    assert!(load.errors.is_empty());

    // Non valido: errore come Swift, nulla installato.
    let broken = src.path().join("rotto.json");
    std::fs::write(
        &broken,
        r##"{ "id": "rotto", "name": "R", "colors": { "accent": "rosso" } }"##,
    )
    .unwrap();
    let e = themes::import(&gate, &broken).unwrap_err();
    assert_eq!(e.kind(), "invalidData");
    assert_eq!(
        e.message(),
        "Valore non valido per «colors.accent»: «rosso». Atteso un colore «#RRGGBB» o «system:nome»."
    );
    let reserved = src.path().join("finto.json");
    std::fs::write(&reserved, r#"{ "id": "teamsystem", "name": "Finto" }"#).unwrap();
    assert_eq!(
        themes::import(&gate, &reserved).unwrap_err().message(),
        "L'id «teamsystem» appartiene a un tema incluso in Cortex: scegline un altro."
    );
    let names: Vec<String> = std::fs::read_dir(d.path().join("Themes"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["notte-blu.json"]);

    // Un file rotto messo a mano nella cartella: negli errori, gli altri restano.
    std::fs::write(d.path().join("Themes/a-rotto.json"), "{ rotto").unwrap();
    let load = themes::load(d.path());
    assert_eq!(load.themes.len(), 4);
    assert_eq!(load.errors.len(), 1);
    assert!(load.errors[0].starts_with("a-rotto.json: Il file non è un JSON valido"));
}

#[test]
fn import_in_sola_lettura_rifiutato() {
    let d = tmp();
    let src = tmp();
    let gate = std::sync::Arc::new(cortex_tauri_lib::gate::WriteGate::new(
        cortex_tauri_lib::data_dir::DataDirInfo {
            path: d.path().to_path_buf(),
            isolated: false,
            writable: false,
            readonly_reason: None,
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let file = src.path().join("t.json");
    std::fs::write(&file, VALID).unwrap();
    assert_eq!(themes::import(&gate, &file).unwrap_err().kind(), "readOnly");
    assert!(!d.path().join("Themes").exists());
}
