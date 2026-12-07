// T13a: the UI speaks English. This finds Italian in rendered text: accented letters, elisions
// («l'agente») and common Italian words that are not English words. The vitest suite runs it on every
// rendered screen (`test/setup.ts`), the `english` smoke runs it in the real window. Data (project
// names, chat messages, file contents) may be Italian: callers pass it as `allowed`.

const ACCENTS = /[àèéìòùÀÈÉÌÒÙ]/
const ELISION = /^(?:l|un|dell|all|dall|nell|sull|quell|c|d|po|com|dov|anch|qualcos)['’]\p{L}/u

/** Italian words that are not English words. Ambiguous ones (come, fine, per, solo, data, dove) stay out. */
const WORDS = new Set(
  `il lo gli di del della delle dei degli che non una uno nel nella nelle nei negli sono questo questa
  questi queste quello quella niente nessun nessuno nessuna ancora cartella cartelle progetto progetti
  sessione sessioni chiudi apri salva annulla errore errori manca mancante mancano scegli nuovo nuova
  nuove nuovi tutti tutte tutto attenzione attenzioni cerca elimina rinomina aggiungi torna mostra leggi
  scrivi modifica copia sposta avvia ferma riprendi pausa terminale terminali agenti agente impostazioni
  dati valido valida lettere cifre oppure senza dopo prima sotto sopra fatto fatta turno turni giro giri
  passo passi cancello cancelli sfida sfide consegna consegne domanda domande risposta riga righe chiave
  tipo scrittura lettura sola ogni quando anche alla alle agli dal dalla dalle dai dagli sul sulla sulle
  sui tra fra tuo tua tuoi tue suo sua loro qui adesso oggi ieri domani giorno giorni minuti secondi
  trovato trovata trovati riuscito riuscita fallito fallita illeggibile percorso vuoto vuota serve
  servono deve devono essere stato stata stati esiste esistono aperta aperto chiusa chiuso finestra
  istanza prova disponibile sempre invece ecco grazie volta volte altro altra dentro fuori valgono
  aspetta aspettano consenti permesso permessi conferma indietro avanti pronto pronta uscito lavoro
  proposta proposte inviato invia invio comando comandi scritto scritta letto letta aggiorna salvato
  salvata impossibile nota bozza bozze istruzioni registro memoria anima oppure però quindi mentre
  gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre`
    .split(/\s+/)
    .filter(Boolean),
)

/** Why `text` looks Italian, or null. */
export function looksItalian(text: string): string | null {
  const accent = ACCENTS.exec(text)
  if (accent) return `accent «${accent[0]}»`
  const lower = text.toLocaleLowerCase('en')
  for (const raw of lower.split(/[^\p{L}'’-]+/u)) {
    const w = raw.replace(/^['’-]+|['’-]+$/g, '')
    if (!w) continue
    if (WORDS.has(w)) return `word «${w}»`
    if (ELISION.test(w)) return `elision «${w}»`
  }
  if (/\se\s/.test(lower)) return 'word «e»'
  return null
}

const ATTRS = ['aria-label', 'title', 'placeholder', 'alt', 'aria-description', 'data-label']

/** Every visible string under `root`: text nodes (outside script/style) and the labelling attributes.
 *  `skip`: a selector of more regions to leave out (T17: `[data-verbatim]`, file contents shown as
 *  they are). */
export function visibleTexts(root: ParentNode, skip?: string): string[] {
  const out: string[] = []
  const doc = (root as Node).ownerDocument ?? (root as Document)
  const walker = doc.createTreeWalker(root as Node, 4 /* NodeFilter.SHOW_TEXT */)
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const parent = n.parentElement
    if (parent && parent.closest(`script, style, [data-testid=custom-themes]${skip ? `, ${skip}` : ''}`)) continue
    const t = (n.textContent ?? '').replace(/\s+/g, ' ').trim()
    if (t) out.push(t)
  }
  for (const el of (root as ParentNode).querySelectorAll('*')) {
    if (skip && el.closest(skip)) continue
    for (const a of ATTRS) {
      const v = el.getAttribute(a)?.replace(/\s+/g, ' ').trim()
      if (v) out.push(v)
    }
    if (el instanceof HTMLInputElement && (el.type === 'button' || el.type === 'submit') && el.value) out.push(el.value)
  }
  return out
}

/** The Italian strings under `root`, minus the data in `allowed` (a string is allowed if it is part of a
 *  piece of data, or if it is no longer Italian once the data inside it is taken out). */
export function italianStrings(root: ParentNode, allowed: Iterable<string> = []): { text: string; why: string }[] {
  const data = [...new Set([...allowed].map((d) => d.replace(/\s+/g, ' ').trim()).filter((d) => d.length >= 2))].sort((a, b) => b.length - a.length)
  const found = new Map<string, string>()
  for (const t of visibleTexts(root)) {
    if (found.has(t) || !looksItalian(t)) continue
    if (data.some((d) => d.includes(t))) continue
    let rest = t
    for (const d of data) if (rest.includes(d)) rest = rest.split(d).join(' ')
    const why = looksItalian(rest)
    if (why) found.set(t, why)
  }
  return [...found].map(([text, why]) => ({ text, why }))
}
