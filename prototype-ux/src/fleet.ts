// La flotta finta: ~50 bot in cinque gruppi, le loro cartelle, le Attenzioni e la coda di partenza.
// Testi brevi e ripetibili per gruppo: nessuna biografia unica. Tutto di fantasia.
import * as D from './data'

type G = { icon: string; color: string; soul: string; feed: string[]; istruzioni: Record<string, string> }

const rules = `${D.RULES_HEADING}\n\n${D.RULES_EMPTY}\n`

export const GROUP_LOOK: Record<D.BotGroup, G> = {
  Qualità: {
    icon: 'flask',
    color: 'indigo',
    soul: `# {nome}

{ruolo}

## Cosa faccio

- Guardo i Lavori pronti dei progetti spuntati.
- Ti segnalo quello che non torna, con il passo per rifarlo.

## Cosa non faccio

- Non correggo da solo: propongo un Lavoro.

${rules}`,
    feed: ['Ha guardato i Lavori pronti: niente di nuovo.', 'Ha trovato una cosa da segnalare e te l\'ha scritta.'],
    istruzioni: {
      'come-provo.md': '# Come provo\n\n- Prima le prove veloci, poi quelle lente.\n- Una prova che fallisce si rifà una volta prima di segnalarla.',
      'cosa-segnalare.md': '# Cosa segnalare\n\n- Solo quello che si può rifare.\n- Le cose di gusto le tengo per me.',
    },
  },
  Documentazione: {
    icon: 'book',
    color: 'amber',
    soul: `# {nome}

{ruolo}

## Cosa faccio

- Aggiorno le pagine quando il codice cambia.
- Scrivo per chi riaprirà il progetto tra sei mesi.

## Cosa non faccio

- Non tocco il codice.

${rules}`,
    feed: ['Ha riletto le note cambiate ieri: tutte in ordine.', 'Ha trovato una pagina che racconta una cosa vecchia.'],
    istruzioni: {
      'tono.md': '# Tono\n\n- Frasi corte, un esempio quando serve.\n- Niente gergo se c\'è una parola normale.',
      'dove-scrivo.md': '# Dove scrivo\n\n- `README.md` per chi arriva.\n- `docs/` per chi resta.',
    },
  },
  Casa: {
    icon: 'sprout',
    color: 'green',
    soul: `# {nome}

{ruolo}

## Cosa faccio

- Ti ricordo le cose al momento giusto, non prima.

## Cosa non faccio

- Non compro niente e non chiamo nessuno.

${rules}`,
    feed: ['Ha controllato il calendario di casa: niente per oggi.', 'Ti ha lasciato un promemoria per domani.'],
    istruzioni: { 'promemoria.md': '# Promemoria\n\n- Uno solo per volta.\n- La sera prima, non la mattina stessa.' },
  },
  Ricerca: {
    icon: 'compass',
    color: 'pink',
    soul: `# {nome}

{ruolo}

## Cosa faccio

- Leggo, confronto, riassumo.
- Cito sempre da dove viene una cosa.

## Cosa non faccio

- Non cambio i file dei progetti: guardo soltanto.

${rules}`,
    feed: ['Ha letto due fonti nuove e ne ha tenuta una.', 'Ha aggiornato il suo elenco di letture.'],
    istruzioni: {
      'fonti.md': '# Fonti\n\n- Due fonti che si contraddicono valgono più di una che conferma.',
      'formato-dei-riassunti.md': '# Formato dei riassunti\n\n- Tre righe, poi il link.\n- Una domanda aperta in fondo.',
    },
  },
  Ops: {
    icon: 'server',
    color: 'slate',
    soul: `# {nome}

{ruolo}

## Cosa faccio

- Controllo che le cose della notte siano andate.
- Ti avviso prima che diventi un problema.

## Cosa non faccio

- Non cancello niente senza chiedere.

${rules}`,
    feed: ['Ha fatto il giro della notte: tutto verde.', 'Ha visto una soglia vicina, non ancora superata.'],
    istruzioni: {
      'soglie.md': '# Soglie\n\n- Disco: avviso all\'80%.\n- Backup: avviso se manca quello della notte.',
      'cosa-non-toccare.md': '# Cosa non toccare\n\n- I backup degli ultimi sette giorni.\n- I file che non ho creato io.',
    },
  },
}

/*
 * Una riga per bot. `on`: progetti abilitati (c = cortex, g = gittana, f = finance).
 * `st`: p = in pausa, a = archiviato. `n`: u = solo urgenti, d = riepilogo giornaliero.
 * `idle`: giorni dall'ultimo giro. `b`: [usati, giri al giorno].
 */
type Row = { id: string; name: string; role: string; on?: string; st?: 'p' | 'a'; n?: 'u' | 'd'; idle?: number; b?: [number, number]; pin?: boolean; icon?: string; color?: string }

const ROWS: Record<D.BotGroup, Row[]> = {
  Qualità: [
    { id: 'flaky', name: 'Cacciatore di flaky', role: 'Ritrova le prove che falliscono una volta sì e una no.', on: 'g' },
    { id: 'link', name: 'Controllore dei link', role: 'Segue i link delle note e ti dice quali portano nel vuoto.', on: 'g', icon: 'eye' },
    { id: 'tipi', name: 'Guardiano dei tipi', role: 'Tiene d\'occhio i tipi che si allargano senza motivo.', on: 'cg' },
    { id: 'lente', name: 'Prove lente', role: 'Misura le prove e segnala quelle oltre i 30 secondi.', on: 'cg', b: [9, 10] },
    { id: 'notturno-qa', name: 'Collaudatore notturno', role: 'Rifà tutte le prove di notte, quando nessuno guarda.', st: 'p' },
    { id: 'todo', name: 'Spazzino dei TODO', role: 'Raccoglie i TODO dimenticati e propone chi li chiude.', on: 'c', n: 'd' },
    { id: 'copertura', name: 'Misuratore di copertura', role: 'Dice quali parti non ha mai provato nessuno.' },
    { id: 'accessibilita', name: 'Verificatore di accessibilità', role: 'Controlla contrasti, etichette e tastiera.', icon: 'eye' },
    { id: 'dipendenze', name: 'Sentinella delle dipendenze', role: 'Avvisa quando una libreria resta indietro.', st: 'a' },
    { id: 'linter', name: 'Linter gentile', role: 'Segnala lo stile che stona, con garbo.' },
  ],
  Documentazione: [
    { id: 'documentarista', name: 'Documentarista', role: 'Tiene aggiornati README e note quando il codice cambia.', on: 'c' },
    { id: 'cronista', name: 'Cronista dei rilasci', role: 'Scrive le note di rilascio dai Lavori approvati.', icon: 'feather' },
    { id: 'glossarista', name: 'Glossarista', role: 'Tiene il glossario allineato con le parole che usi davvero.', on: 'g' },
    { id: 'bozze', name: 'Correttore di bozze', role: 'Rilegge i testi lunghi e toglie le ripetizioni.', icon: 'feather' },
    { id: 'traduttore', name: 'Traduttore', role: 'Tiene allineate le pagine in italiano e in inglese.', st: 'p' },
    { id: 'indicizzatore', name: 'Indicizzatore', role: 'Costruisce gli indici delle note per parole chiave.', on: 'c' },
    { id: 'decisioni', name: 'Archivista delle decisioni', role: 'Mette in fila le decisioni prese sulla panchina.' },
    { id: 'riassuntore', name: 'Riassuntore', role: 'Fa il riassunto della settimana di ogni progetto.', n: 'd' },
    { id: 'readme', name: 'Custode del README', role: 'Si accorge quando il README racconta un progetto che non c\'è più.', on: 'c' },
    { id: 'redattore', name: 'Redattore delle note', role: 'Divide le note troppo lunghe in note più corte.', st: 'a' },
  ],
  Casa: [
    { id: 'giardiniere', name: 'Giardiniere', role: 'Ricorda cosa seminare e quando annaffiare.', n: 'u', pin: true },
    { id: 'dispensa', name: 'Dispensa', role: 'Sa cosa sta per finire in cucina.', icon: 'house' },
    { id: 'bollette', name: 'Bollette', role: 'Avvisa prima delle scadenze, con l\'importo finto.', on: 'f', icon: 'house' },
    { id: 'spesa', name: 'Lista della spesa', role: 'Mette insieme la lista dai messaggi della settimana.', icon: 'house' },
    { id: 'caldaia', name: 'Manutenzione caldaia', role: 'Ricorda il controllo annuale.', st: 'p', icon: 'house' },
    { id: 'rifiuti', name: 'Calendario dei rifiuti', role: 'Ti dice la sera prima cosa portare fuori.', n: 'd' },
    { id: 'piante', name: 'Piante da annaffiare', role: 'Tiene il turno delle piante di casa.' },
    { id: 'cantina', name: 'Inventario della cantina', role: 'Conta barattoli e bottiglie una volta al mese.', idle: 23, icon: 'house' },
    { id: 'compleanni', name: 'Promemoria compleanni', role: 'Ti avvisa una settimana prima, non il giorno stesso.', st: 'a' },
  ],
  Ricerca: [
    { id: 'esploratore', name: 'Esploratore', role: 'Apre piste nuove a partire da una domanda.' },
    { id: 'bibliotecario', name: 'Bibliotecario', role: 'Cataloga quello che leggi e lo ritrova quando serve.', n: 'd', icon: 'book' },
    { id: 'articoli', name: 'Lettore di articoli', role: 'Legge gli articoli salvati e te ne racconta tre righe.' },
    { id: 'fonti', name: 'Confronta-fonti', role: 'Mette a confronto due fonti che dicono cose diverse.' },
    { id: 'dataset', name: 'Cercatore di dataset', role: 'Trova dati aperti per le domande che fai.', st: 'p' },
    { id: 'prezzi', name: 'Osservatore dei prezzi', role: 'Segue tre prezzi finti e avvisa se cambiano.', n: 'u' },
    { id: 'sintetizzatore', name: 'Sintetizzatore', role: 'Riduce dieci pagine a una.', icon: 'sparkles' },
    { id: 'librerie', name: 'Scout delle librerie', role: 'Cerca librerie piccole che fanno una cosa sola.', idle: 25 },
    { id: 'annotatore', name: 'Annotatore', role: 'Aggiunge note a margine ai PDF finti.', st: 'a' },
    { id: 'curioso', name: 'Curioso del venerdì', role: 'Il venerdì ti porta una cosa che non sapevi.', idle: 21, icon: 'sparkles' },
  ],
  Ops: [
    { id: 'backup', name: 'Sentinella dei backup', role: 'Controlla che i backup della notte ci siano davvero.', on: 'cf' },
    { id: 'dischi', name: 'Guardiano dei dischi', role: 'Avvisa prima che un disco si riempia.' },
    { id: 'log', name: 'Rotatore dei log', role: 'Accorcia i log vecchi e li mette da parte.', idle: 22 },
    { id: 'certificati', name: 'Controllore dei certificati', role: 'Guarda le scadenze dei certificati finti.', on: 'f', n: 'u' },
    { id: 'worktree', name: 'Pulitore dei worktree', role: 'Toglie i worktree dei Lavori chiusi da una settimana.', on: 'c' },
    { id: 'code', name: 'Sorvegliante delle code', role: 'Guarda le code dei bot e ti dice chi aspetta da troppo.', b: [10, 10] },
    { id: 'costi', name: 'Contatore dei costi', role: 'Somma il costo finto dei giri di tutti i bot.', on: 'f', b: [18, 20] },
    { id: 'aggiornatore', name: 'Aggiornatore', role: 'Propone gli aggiornamenti dei programmi, uno alla volta.', st: 'a' },
    { id: 'notturno', name: 'Turno di notte', role: 'Fa i lavori lunghi mentre dormi.', st: 'p' },
  ],
}

const P: Record<string, string> = { c: 'cortex', g: 'gittana', f: 'finance' }

export const soulFor = (group: D.BotGroup, name: string, role: string) =>
  GROUP_LOOK[group].soul.replace('{nome}', name).replace('{ruolo}', role)

function makeBot(group: D.BotGroup, r: Row, i: number): D.Bot {
  const look = GROUP_LOOK[group]
  const soul = soulFor(group, r.name, r.role)
  const idle = r.idle ?? (r.st === 'a' ? 30 : 0)
  const last = idle || (i % 3) // giorni fa
  const enabled = Object.fromEntries([...(r.on ?? '')].map((c) => [P[c], true]))
  const runs = group === 'Ops' ? 20 : 10
  return {
    id: r.id,
    name: r.name,
    role: r.role,
    group,
    slug: r.id,
    soul,
    history: [{ id: `${r.id}-h1`, at: D.dayAt(30 + (i % 9), 10, i), msg: `Creata dal modello «${group}»`, soul }],
    pinned: r.pin,
    notify: r.n === 'u' ? 'urgent' : r.n === 'd' ? 'digest' : 'all',
    budget: { runs: r.b?.[1] ?? runs, used: r.b?.[0] ?? (r.st ? 0 : (i * 3) % 7) },
    idleDays: r.idle,
    mode: 'ask',
    platform: (['claude', 'codex', 'qwen', 'grok'] as const)[i % 4],
    icon: r.icon ?? look.icon,
    color: r.color ?? look.color,
    triggers: { chat: true, times: i % 2 ? [] : [{ id: `${r.id}-t1`, days: i % 4 ? 'nei giorni feriali' : 'ogni giorno', at: `0${7 + (i % 3)}:30` }] },
    enabled,
    feed: [
      {
        id: `${r.id}-f1`,
        at: D.dayAt(last, 7 + (i % 3), 30 + (i % 20)),
        text: look.feed[i % look.feed.length],
        run: { trigger: i % 2 ? 'a mano' : 'sveglia', outcome: i % 2 ? 'segnalazione' : 'niente da fare', ms: 14_000 + i * 900 },
      },
    ],
    memory: i % 3 === 0 ? [{ id: `${r.id}-m1`, at: D.dayAt(last + 2, 9), status: 'ok', text: 'Il venerdì pomeriggio niente Lavori nuovi.' }] : [],
    memoryMode: i % 2 ? 'auto' : 'propose',
    paused: r.st === 'p',
    archived: r.st === 'a',
  }
}

/** Tutti i bot, nell'ordine dei gruppi. Tester e Revisore stanno in Qualità, in testa. */
export const fleet: D.Bot[] = D.GROUPS.flatMap((g) => [
  ...(g === 'Qualità' ? D.bots : []),
  ...ROWS[g].map((r, i) => makeBot(g, r, i + (g === 'Qualità' ? 2 : 0))),
])

/** Le istruzioni di ogni bot: file `.md` della sua cartella, modificabili come le note. */
export const botNotes: D.Note[] = fleet.flatMap((b) => {
  const files =
    b.id === 'tester'
      ? {
          'prove-cortex.md': '# Prove su cortex\n\n- Si lanciano con `npm test`.\n- Le prove lente (oltre 30 s) si segnalano a parte.',
          'prove-gittana.md': '# Prove su gittana\n\n- Girano con la rete spenta.\n- I percorsi finti non hanno coordinate vere.',
        }
      : GROUP_LOOK[b.group].istruzioni
  return Object.entries(files).map(([name, body]) => ({
    id: `${b.id}:${name}`,
    project: D.botKey(b.id),
    path: `istruzioni/${name}`,
    title: /^#\s+(.+)$/m.exec(body)?.[1] ?? name,
    body,
  }))
})

/* ---------- Attenzioni di partenza ---------- */

const draft = (title: string, summary: string): D.JobDraft => ({ title, summary, steps: ['Lettura', 'Modifica', 'Prove del Tester'] })

type Seed = Omit<D.BotAttention, 'status' | 'at' | 'title'> & { mins: number; title?: string }

const SEEDS: Seed[] = [
  // Revisore: 5 qui + la domanda in chat = 6, una urgente.
  { id: 's-r1', botId: 'revisore', project: 'gittana', kind: 'proposal', urgent: true, mins: 12, detail: '«Nel riordino la giacca è sparita da «Se piove»: la rimetto?»', draft: draft('Giacca anche in «Se piove»', 'Rimette la giacca leggera nella sezione «Se piove» della lista attrezzi.') },
  { id: 's-r2', botId: 'revisore', project: 'cortex', kind: 'signal', mins: 40, detail: '«Titoli più corti accorcia anche un titolo che era già corto. Non ho il permesso su cortex: te lo segnalo e basta.»' },
  { id: 's-r3', botId: 'revisore', project: 'gittana', kind: 'proposal', mins: 65, detail: '«Due percorsi hanno lo stesso nome: li distinguo con il dislivello.»', draft: draft('Nomi dei percorsi distinti', 'Aggiunge il dislivello al nome dei percorsi doppi.') },
  { id: 's-r4', botId: 'revisore', project: 'gittana', kind: 'proposal', mins: 110, detail: '«`perFatica` non ha una prova: ne scrivo una piccola.»', draft: draft('Prova per perFatica', 'Una prova con tre sentieri finti, in ordine di fatica.') },
  { id: 's-r5', botId: 'revisore', project: 'finance', kind: 'signal', mins: 180, detail: '«L\'arrotondamento tocca solo marzo: aprile è rimasto com\'era. Su finance non posso agire.»' },
  // Sentinella dei backup: tutto, una urgente.
  { id: 's-b1', botId: 'backup', project: 'cortex', kind: 'signal', urgent: true, mins: 25, title: 'Sentinella dei backup: manca il backup di stanotte', detail: '«Il backup di cortex non è partito: il disco finto era pieno.»' },
  { id: 's-b2', botId: 'backup', project: 'finance', kind: 'proposal', mins: 300, detail: '«Tengo solo gli ultimi sette backup di finance.»', draft: draft('Solo gli ultimi sette backup', 'Toglie i backup finti più vecchi di una settimana.') },
  // Certificati: solo urgenti. Una passa, due restano silenziate.
  { id: 's-c1', botId: 'certificati', project: 'finance', kind: 'signal', urgent: true, mins: 50, title: 'Un certificato scade tra 5 giorni', detail: '«Il certificato finto di finance scade mercoledì.»' },
  { id: 's-c2', botId: 'certificati', project: 'finance', kind: 'signal', mins: 90, detail: '«Un certificato di prova scade a marzo: nessuna fretta.»' },
  { id: 's-c3', botId: 'certificati', project: 'finance', kind: 'proposal', mins: 95, detail: '«Aggiungo un promemoria a febbraio per il rinnovo.»', draft: draft('Promemoria per il rinnovo', 'Una riga nel calendario finto di febbraio.') },
  // Lettore di articoli: tutto, non agisce da nessuna parte.
  { id: 's-l1', botId: 'articoli', project: 'cortex', kind: 'signal', mins: 140, detail: '«Tre articoli sulle sezioni a cassetto: te li riassumo in chat?»' },
  { id: 's-l2', botId: 'articoli', project: 'gittana', kind: 'signal', mins: 220, detail: '«Un articolo sui sentieri ad anello cita il colle ipsum.»' },
  // Bibliotecario: riepilogo giornaliero.
  ...['Ha catalogato 4 libri nuovi.', 'Un articolo salvato due volte: ne ha tenuto uno.', 'Tre letture senza autore: le ha messe in «da completare».', 'Ha ritrovato la nota sul glossario che cercavi martedì.', 'Due link salvati non rispondono più.'].map(
    (t, i): Seed => ({ id: `s-bib${i}`, botId: 'bibliotecario', project: i % 2 ? 'gittana' : 'cortex', kind: 'signal', mins: 30 + i * 70, title: 'Bibliotecario: una novità', detail: `«${t}»` }),
  ),
  // Spazzino dei TODO: riepilogo giornaliero.
  ...['`annaffiatoio.ts` ha un TODO di marzo.', '`panchina.ts` ha due TODO senza nome.', 'Un TODO in `Giardino.swift` è già fatto: lo tolgo?'].map(
    (t, i): Seed => ({ id: `s-todo${i}`, botId: 'todo', project: 'cortex', kind: 'proposal', mins: 45 + i * 80, detail: `«${t}»`, draft: draft('Pulizia dei TODO', 'Toglie i TODO già fatti e dà un nome agli altri.') }),
  ),
  // Giardiniere: solo urgenti, e niente di urgente oggi.
  { id: 's-g1', botId: 'giardiniere', project: 'finance', kind: 'signal', mins: 75, title: 'Giardiniere: un promemoria', detail: '«È ora di seminare il basilico, al riparo.»' },
  { id: 's-g2', botId: 'giardiniere', project: 'finance', kind: 'signal', mins: 160, title: 'Giardiniere: un promemoria', detail: '«La salvia sul balcone ha sete.»' },
]

export function seedAttentions(bots: D.Bot[]): D.BotAttention[] {
  const name = (id: string) => bots.find((b) => b.id === id)?.name ?? 'Un bot'
  return SEEDS.map(({ mins, title, ...a }) => ({
    ...a,
    at: D.minsAgo(mins),
    status: 'open',
    title:
      title ??
      (a.kind === 'proposal'
        ? `${name(a.botId)} propone un Lavoro`
        : bots.find((b) => b.id === a.botId)?.enabled[a.project]
          ? `${name(a.botId)} ti segnala una cosa`
          : `${name(a.botId)} ha visto qualcosa, ma non può agire`),
  }))
}

/* ---------- Coda e limiti per progetto ---------- */

export const limitsSeed: Record<string, number> = { cortex: 3, gittana: 2, finance: 1 }
export const DEFAULT_LIMIT = 2

export const queueSeed: Record<string, D.QueueEntry[]> = {
  gittana: [
    { id: 'q1', botId: 'flaky', at: D.minsAgo(6), draft: draft('Prove che falliscono a volte', 'Rifà tre volte le prove sospette e tiene quelle che cambiano esito.') },
    { id: 'q2', botId: 'link', at: D.minsAgo(3), draft: D.roundDrafts[0] },
  ],
}

/* ---------- I file della cartella ---------- */

const pad = (n: number) => String(n).padStart(2, '0')
export const dayStamp = (t: number) => {
  const d = new Date(t)
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}
export const logPath = (t: number) => `registro/${dayStamp(t)}.md`
const hm = (t: number) => new Date(t).toLocaleTimeString('it-IT', { hour: '2-digit', minute: '2-digit' })
const longDay = (t: number) => new Date(t).toLocaleDateString('it-IT', { weekday: 'long', day: 'numeric', month: 'long' })

const dur = (ms: number) => {
  const s = Math.round(ms / 1000)
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min${s % 60 ? ` ${s % 60} s` : ''}`
}

/** Il registro dei giri, un file per giorno, dal più recente. */
export function logFiles(bot: D.Bot): { path: string; at: number; body: string }[] {
  const days = new Map<string, D.FeedItem[]>()
  for (const f of bot.feed) {
    const k = dayStamp(f.at)
    days.set(k, [...(days.get(k) ?? []), f])
  }
  return [...days.entries()].map(([, items]) => {
    const sorted = [...items].sort((a, b) => b.at - a.at)
    const at = sorted[0].at
    const rows = sorted.map((f) =>
      f.run
        ? `## ${hm(f.at)} · ${f.run.trigger}\n\n${[f.run.project && `**${f.run.project}**`, f.run.outcome, f.run.ms > 0 && dur(f.run.ms)].filter(Boolean).join(' · ')}\n\n${f.text}`
        : `## ${hm(f.at)} · evento\n\n${f.text}`,
    )
    return { path: logPath(at), at, body: `# Registro di ${bot.name} · ${longDay(at)}\n\n${rows.join('\n\n')}\n` }
  })
}

export const memoryText = (bot: D.Bot) =>
  `# Memoria di ${bot.name}\n\n${bot.memory.map((m) => `- ${m.text}${m.status === 'pending' ? ' *(in attesa)*' : ''}`).join('\n') || '*Ancora vuota.*'}\n`

const NOTIFY_KEY: Record<D.Notify, string> = { all: 'tutto', urgent: 'solo-urgenti', digest: 'riepilogo-giornaliero' }
const MODE_KEY: Record<D.BotMode, string> = { ask: 'chiedi', accept: 'accetta-modifiche', auto: 'approva-per-me', full: 'accesso-completo' }

/** `bot.json`: lo stesso stato del modulo Impostazioni, scritto come file. */
export function configText(bot: D.Bot, projects: { id: string }[]) {
  const cfg = {
    nome: bot.name,
    gruppo: bot.group,
    stato: bot.archived ? 'archiviato' : bot.paused ? 'in-pausa' : 'attivo',
    fissato: !!bot.pinned,
    piattaforma: bot.platform,
    permesso: MODE_KEY[bot.mode],
    progetti: Object.fromEntries(projects.map((p) => [p.id, !!bot.enabled[p.id]])),
    trigger: { chat: bot.triggers.chat, orari: bot.triggers.times.map((t) => `${t.days} ${t.at}`) },
    memoria: bot.memoryMode === 'propose' ? 'propone' : 'scrive-da-sola',
    budget: { giriAlGiorno: bot.budget.runs, usatiOggi: bot.budget.used },
    disturbo: NOTIFY_KEY[bot.notify],
  }
  return `${JSON.stringify(cfg, null, 2)}\n`
}

/** Il costo finto di un giro, per far vedere il budget anche in euro. */
export const RUN_COST = 0.06
export const euro = (n: number) => n.toLocaleString('it-IT', { style: 'currency', currency: 'EUR' })

export const slugify = (name: string) =>
  name
    .toLowerCase()
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '') || 'bot'
