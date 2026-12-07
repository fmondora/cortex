//! T13a: the Italian detector of the tests (moved here in T20c so the bot prompt test uses it too).

pub const ACCENTS: &[char] = &['à', 'è', 'é', 'ì', 'ò', 'ù', 'À', 'È', 'É', 'Ì', 'Ò', 'Ù'];

/// Common Italian words that are not English words (whole-word, case-insensitive).
pub const WORDS: &[&str] = &[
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
pub const ELISIONS: &[&str] = &[
    "l'", "un'", "dell'", "all'", "dall'", "nell'", "sull'", "c'", "d'", "quell'", "po'",
];

/// Why `text` looks Italian (an accent, a common Italian word, an elision), or `None`.
pub fn italian(text: &str) -> Option<String> {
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
