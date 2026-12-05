// Dati interamente di fantasia. I nomi dei progetti sono solo etichette.

export type ToolCall = { name: string; target: string }
/** La scheda «proposta per SOUL.md» che un bot allega alla risposta a un «d'ora in poi …». */
export type SoulCard = { kind: 'soul'; botId: string; rule: string; lines: DiffLine[]; status: 'open' | 'applied' | 'discarded' }
export type Message = { id: string; role: 'user' | 'assistant'; text: string; tools?: ToolCall[]; card?: SoulCard }
export type Reply = { text: string; tools?: ToolCall[]; card?: SoulCard }
export type ChatMeta = { id: string; project: string; title: string; lastActive: string }
/** Una nota è un file `.md` del progetto: `path` la colloca nell'albero dei File. */
/** `template`: la nota è nata da «Nuova nota da template» e si mostra nella sua cornice. */
export type Note = { id: string; project: string; path: string; title: string; body: string; template?: string }
export type JobStatus = 'running' | 'ready' | 'approved' | 'discarded'
export type DiffLine = ['ctx' | 'add' | 'del', string]
export type DiffFile = { path: string; oldStart: number; newStart: number; lines: DiffLine[] }
export type Job = {
  id: string
  project: string
  title: string
  summary: string
  status: JobStatus
  when: string
  steps?: { label: string; done: boolean }[]
  diff?: DiffFile[]
  by?: string
  /** Il bot che l'ha aperto: serve alla scheda Agenti del bot. */
  botId?: string
}
/** Le quattro modalità di permesso (come in Orca): Chiedi, Accetta modifiche, Approva per me, Accesso completo. */
export type BotMode = 'ask' | 'accept' | 'auto' | 'full'
export type Platform = 'claude' | 'codex' | 'qwen' | 'grok'
export type MemoryMode = 'auto' | 'propose'
/** Una riga del registro dei giri. Senza `run` è un evento (hai approvato, hai scartato…). */
export type FeedItem = {
  id: string
  at: number
  text: string
  run?: { trigger: string; project?: string; outcome: string; ms: number; jobId?: string; attId?: string }
}
export type TimeTrigger = { id: string; days: string; at: string }
export type Triggers = { chat: boolean; times: TimeTrigger[] }
/** Una voce di MEMORY.md. `pending`: proposta, aspetta il tuo sì. `undo`: scritta da sola, si può annullare. */
export type MemoryEntry = { id: string; at: number; text: string; status: 'ok' | 'pending'; undo?: boolean }
/** «Quanto può disturbarti»: tutto, solo le urgenti, o un riepilogo al giorno. */
export type Notify = 'all' | 'urgent' | 'digest'
/** Una versione di SOUL.md, come un commit piccolo. L'ultima è quella attuale. */
export type SoulVersion = { id: string; at: number; msg: string; soul: string }
export const GROUPS = ['Qualità', 'Documentazione', 'Casa', 'Ricerca', 'Ops'] as const
export type BotGroup = (typeof GROUPS)[number]
export type Bot = {
  id: string
  name: string
  role: string
  group: BotGroup
  /** Il nome della cartella: `~/Cortex/bots/<slug>/`. */
  slug: string
  /** Il contenuto di SOUL.md (markdown). */
  soul: string
  history: SoulVersion[]
  /** Fissato con lo spillo: resta sempre nella barra 1. */
  pinned?: boolean
  notify: Notify
  /** Budget di oggi, in giri. */
  budget: { runs: number; used: number }
  /** Giorni dall'ultimo giro: da 21 in su compare «archiviare?». */
  idleDays?: number
  idleDismissed?: boolean
  mode: BotMode
  platform: Platform
  icon: string
  color: string
  triggers: Triggers
  /** Progetti su cui può agire. Un progetto assente vale «spento». */
  enabled: Record<string, boolean>
  feed: FeedItem[]
  memory: MemoryEntry[]
  memoryMode: MemoryMode
  paused?: boolean
  archived?: boolean
}
export type JobDraft = { title: string; summary: string; steps: string[] }

/** Proposte, segnalazioni e risultati che arrivano dai bot. */
export type BotAttention = {
  id: string
  botId: string
  project: string
  kind: 'proposal' | 'signal' | 'result'
  title: string
  detail: string
  at: number
  urgent?: boolean
  draft?: JobDraft
  jobId?: string
  status: 'open' | 'approved' | 'discarded'
}

/** Un bot in attesa di un posto libero su un progetto. */
export type QueueEntry = { id: string; botId: string; draft: JobDraft; apply?: boolean; at: number }

/* ---------- Cartelle dei bot ---------- */

/** Un bot si apre come un progetto: la sua «chiave di progetto» è `bot:<id>`. */
export const botKey = (id: string) => `bot:${id}`
export const botIdOf = (key?: string) => (key?.startsWith('bot:') ? key.slice(4) : undefined)
export const BOTS_ROOT = '~/Cortex/bots'

export type View =
  | { kind: 'attention' }
  /** `side`: un file aperto in split accanto alla chat. */
  | { kind: 'chat'; chatId: string; tab?: 'chat' | 'terminal'; side?: string }
  /** Il browser dei File; `dir` porta il fuoco su una cartella (dal breadcrumb). */
  | { kind: 'files'; project: string; dir?: string }
  /** Un file aperto a tutta larghezza. I `.md` si aprono nell'editor delle note. */
  | { kind: 'file'; project: string; path: string }
  | { kind: 'job'; jobId: string }
  | { kind: 'terminal'; project: string }
  /** «Tutti i bot»: l'elenco con ricerca e filtri. Un bot si apre poi come un progetto (`project: 'bot:<id>'`). */
  | { kind: 'bots' }
  /** La mappa del sistema agentico di un progetto (o della cartella di un bot), con le sue pagine. */
  | { kind: 'agents'; project: string; page?: AgentsPage }
  /** «In esecuzione ora» di tutti i progetti: chi sta facendo cosa. */
  | { kind: 'running' }

export type AgentsPage =
  | { type: 'agent'; id: string }
  | { type: 'market'; market?: string; plugin?: string }
  | { type: 'pipeline'; id: string; run?: string; node?: string }
  /** «Leggi con l'AI»: inventario degli agenti e pipeline proposta. */
  | { type: 'read' }

export const projects = [
  { id: 'cortex', name: 'cortex' },
  { id: 'gittana', name: 'gittana' },
  { id: 'finance', name: 'finance' },
]

/* ---------- Tempo finto, relativo al caricamento della pagina ---------- */

export const DAY = 86_400_000
export const minsAgo = (m: number) => Date.now() - m * 60_000
export const dayAt = (daysAgo: number, h: number, m = 0) => {
  const d = new Date()
  d.setDate(d.getDate() - daysAgo)
  d.setHours(h, m, 0, 0)
  return d.getTime()
}
const iso = (t: number) => new Date(t).toISOString()

/** Oltre questa inattività una chat va in «Archiviate». */
export const ARCHIVE_AFTER_DAYS = 4
/** Quante chat recenti si vedono per progetto. */
export const RECENT_MAX = 5

export const isStale = (lastActive: string, now = Date.now()) => now - Date.parse(lastActive) > ARCHIVE_AFTER_DAYS * DAY

export function daysAgo(t: number, now = Date.now()) {
  const a = new Date(t)
  const b = new Date(now)
  a.setHours(0, 0, 0, 0)
  b.setHours(0, 0, 0, 0)
  return Math.round((b.getTime() - a.getTime()) / DAY)
}

export function relDay(t: number) {
  const d = daysAgo(t)
  return d <= 0 ? 'oggi' : d === 1 ? 'ieri' : `${d} giorni fa`
}

export function clock(t: number) {
  const hm = new Date(t).toLocaleTimeString('it-IT', { hour: '2-digit', minute: '2-digit' })
  const d = daysAgo(t)
  return d <= 0 ? hm : d === 1 ? `ieri ${hm}` : `${d} giorni fa`
}

/** Titolo dalla prima frase: poche parole, tagliate a fine parola. */
export function titleFrom(text: string, max = 38) {
  const clean = text.replace(/\s+/g, ' ').trim()
  const cap = (t: string) => t.charAt(0).toUpperCase() + t.slice(1)
  if (clean.length <= max) return cap(clean.replace(/[\s.,;:!?…]+$/, '')) || 'Nuova chat'
  const cut = clean.slice(0, max + 1)
  const sp = cut.lastIndexOf(' ')
  const head = (sp >= 12 ? cut.slice(0, sp) : clean.slice(0, max)).replace(/[\s.,;:!?\-–—'«(]+$/, '')
  return `${cap(head)}…`
}

/* ---------- Bot ---------- */

export const RULES_HEADING = '## Regole dalla chat'
export const RULES_EMPTY = "*Ancora nessuna: scrivi «d'ora in poi …» nella chat del bot.*"

const TESTER_SOUL = `# Tester

Sono pignolo ma gentile. Il mio obiettivo è che niente arrivi a Francesco senza essere stato provato almeno una volta. Preferisco una prova in più a una sorpresa in meno.

## Cosa faccio

- Faccio girare le prove sui Lavori pronti.
- Ti dico cosa si è rotto, con il passo per rifarlo.

## Cosa non faccio

- Non correggo il codice degli altri: propongo un Lavoro.
- Non tocco i progetti che non sono spuntati.

## Come parlo

- Corto. Prima l'esito, poi i dettagli.

${RULES_HEADING}

${RULES_EMPTY}
`

const TESTER_V2 = TESTER_SOUL.replace('- Non tocco i progetti che non sono spuntati.\n', '')
const TESTER_V1 = TESTER_V2.replace("## Come parlo\n\n- Corto. Prima l'esito, poi i dettagli.\n\n", '')

export const bots: Bot[] = [
  {
    id: 'tester',
    name: 'Tester',
    role: 'Prova i lavori prima che arrivino a te e ti dice cosa si è rotto.',
    group: 'Qualità',
    slug: 'tester',
    soul: TESTER_SOUL,
    history: [
      { id: 'th1', at: dayAt(12, 10, 4), msg: 'Prima versione, dal modello Tester', soul: TESTER_V1 },
      { id: 'th2', at: dayAt(6, 18, 20), msg: 'Aggiunto «Come parlo»: prima l\'esito, poi i dettagli', soul: TESTER_V2 },
      { id: 'th3', at: dayAt(2, 9, 41), msg: 'Non tocca i progetti che non sono spuntati', soul: TESTER_SOUL },
    ],
    pinned: true,
    notify: 'all',
    budget: { runs: 12, used: 3 },
    mode: 'ask',
    platform: 'claude',
    icon: 'flask',
    color: 'indigo',
    triggers: { chat: true, times: [{ id: 'tt1', days: 'ogni giorno', at: '08:00' }] },
    enabled: { cortex: true, gittana: true, finance: false },
    feed: [
      {
        id: 'tf2',
        at: dayAt(1, 8, 2),
        text: 'Ha fatto girare le prove su **Indicizzazione delle note**: 41 su 42 passano.',
        run: { trigger: 'dopo un Lavoro pronto', project: 'cortex', outcome: 'prove fatte', ms: 74_000 },
      },
      {
        id: 'tf1',
        at: dayAt(1, 8, 0),
        text: 'Si è svegliato e ha controllato 3 progetti. Niente di nuovo su gittana.',
        run: { trigger: 'sveglia · 8:00', outcome: 'niente da fare', ms: 21_000 },
      },
      {
        id: 'tf0',
        at: dayAt(2, 8, 0),
        text: 'Si è svegliato: su cortex una prova lenta (38 s). Te l\'ha scritto in chat.',
        run: { trigger: 'sveglia · 8:00', project: 'cortex', outcome: 'segnalazione', ms: 46_000 },
      },
    ],
    memory: [
      { id: 'tm1', at: dayAt(6, 8, 4), status: 'ok', text: 'Su cortex le prove si lanciano con `npm test`, non con `make`.' },
      { id: 'tm2', at: dayAt(3, 8, 1), status: 'ok', text: 'Il file `lorem.md` non esiste più: non cercarlo.' },
      { id: 'tm3', at: dayAt(1, 8, 3), status: 'ok', text: 'Le prove lente (oltre 30 secondi) vanno segnalate a parte.' },
    ],
    memoryMode: 'propose',
  },
  {
    id: 'revisore',
    name: 'Revisore',
    role: 'Rilegge i diff con calma e fa domande quando qualcosa non torna.',
    group: 'Qualità',
    slug: 'revisore',
    pinned: true,
    notify: 'all',
    budget: { runs: 10, used: 6 },
    history: [],
    soul: `# Revisore

Leggo piano e chiedo prima di giudicare. Cerco le cose che tra un mese nessuno ricorderà perché sono state fatte così.

## Cosa faccio

- Rileggo i diff dei Lavori pronti.
- Faccio una domanda alla volta, in chat.

## Cosa non faccio

- Non approvo al posto tuo.

${RULES_HEADING}

${RULES_EMPTY}
`,
    mode: 'ask',
    platform: 'codex',
    icon: 'eye',
    color: 'teal',
    triggers: { chat: true, times: [] },
    enabled: { gittana: true },
    feed: [
      {
        id: 'rf1',
        at: minsAgo(20),
        text: 'Ha riletto **Riordino della lista attrezzi** e ti ha lasciato una domanda.',
        run: { trigger: 'dopo un Lavoro pronto', project: 'gittana', outcome: 'domanda in chat', ms: 68_000, jobId: 'gittana-j1' },
      },
    ],
    memory: [{ id: 'rm1', at: dayAt(4, 15, 20), status: 'ok', text: 'In gittana i commenti nel codice sono in italiano.' }],
    memoryMode: 'propose',
  },
]
// La cronologia del Revisore: due versioni, l'ultima è quella attuale.
bots[1].history = [
  { id: 'rh1', at: dayAt(20, 11, 0), msg: 'Prima versione, dal modello Revisore', soul: bots[1].soul.replace(' Cerco le cose che tra un mese nessuno ricorderà perché sono state fatte così.', '') },
  { id: 'rh2', at: dayAt(9, 16, 12), msg: 'Una frase in più su cosa cerca', soul: bots[1].soul },
]

/** La sveglia della demo, pochi secondi dopo l'avvio. Usa la preimpostazione del Tester. */
export const wakeDemo = {
  botId: 'tester',
  proposal: {
    project: 'cortex',
    title: 'Il Tester propone un Lavoro',
    detail: '«Due note non hanno un titolo: aggiungo una prova che se ne accorga da sola.»',
    draft: {
      title: 'Prova per le note senza titolo',
      summary: 'Aggiunge una prova che fallisce se una nota non comincia con un titolo. Non tocca le note esistenti.',
      steps: ['Elenco delle note senza titolo', 'Scrittura della prova', 'Prove del Tester'],
    } satisfies JobDraft,
  },
  signal: {
    project: 'finance',
    title: 'Il Tester ha visto qualcosa, ma non può agire',
    detail: '«Su finance il totale di aprile non torna con le tre buste. Non ho il permesso su questo progetto: te lo segnalo e basta.»',
    /** Se al risveglio finance è spuntato, la segnalazione diventa una proposta con questo Lavoro. */
    draft: {
      title: 'Controllo del totale di aprile',
      summary: 'Aggiunge una prova che somma le tre buste finte e la confronta con il totale. Non cambia i fogli.',
      steps: ['Lettura delle tre buste', 'Scrittura della prova', 'Prove del Tester'],
    } satisfies JobDraft,
  },
}

/** Il diff finto con cui finisce un lavoro aperto da un bot. */
export function botDiff(draft: JobDraft): DiffFile[] {
  return [
    {
      path: 'prove/note.test.ts',
      oldStart: 12,
      newStart: 12,
      lines: [
        ['ctx', "describe('note', () => {"],
        ['add', `  it('${draft.title.toLowerCase()}', () => {`],
        ['add', "    expect(controlla('appunti/')).toEqual([])"],
        ['add', '  })'],
        ['ctx', '})'],
      ],
    },
  ]
}

/** Proposte di riserva per i giri fatti a mano. */
export const roundDrafts: JobDraft[] = [
  {
    title: 'Link interni che non portano da nessuna parte',
    summary: 'Cerca i rimandi tra note che puntano a file spariti e propone di correggerli.',
    steps: ['Raccolta dei link', 'Controllo dei file', 'Proposta di correzione'],
  },
  {
    title: 'Doppioni negli appunti',
    summary: 'Trova i paragrafi ripetuti in più note e li segnala, senza cancellare niente.',
    steps: ['Confronto delle note', 'Elenco dei doppioni', 'Prove del Tester'],
  },
  {
    title: 'Prova per le date scritte male',
    summary: 'Aggiunge una prova che riconosce le date in formati diversi nello stesso file.',
    steps: ['Ricerca delle date', 'Scrittura della prova', 'Prove del Tester'],
  },
]

/* ---------- Chat ---------- */

export const chats: ChatMeta[] = [
  { id: 'cortex-c1', project: 'cortex', title: 'Bozze del manifesto lorem', lastActive: iso(minsAgo(25)) },
  { id: 'cortex-c2', project: 'cortex', title: 'Palette per il quaderno', lastActive: iso(minsAgo(170)) },
  { id: 'cortex-c4', project: 'cortex', title: 'Nomi per le aiuole', lastActive: iso(dayAt(1, 17, 40)) },
  { id: 'cortex-c3', project: 'cortex', title: 'Domande sul glossario', lastActive: iso(dayAt(1, 10, 15)) },
  { id: 'cortex-c5', project: 'cortex', title: 'Ricetta del pane di prova', lastActive: iso(dayAt(6, 19, 5)) },
  { id: 'cortex-c6', project: 'cortex', title: 'Elenco dei semi di primavera', lastActive: iso(dayAt(9, 11, 30)) },
  { id: 'cortex-c7', project: 'cortex', title: 'Vecchio indice delle idee', lastActive: iso(dayAt(15, 9, 0)) },
  { id: 'gittana-c1', project: 'gittana', title: 'Percorso del sabato', lastActive: iso(minsAgo(90)) },
  { id: 'gittana-c2', project: 'gittana', title: 'Lista per il rifugio', lastActive: iso(dayAt(1, 21, 10)) },
  { id: 'finance-c1', project: 'finance', title: 'Budget immaginario di marzo', lastActive: iso(dayAt(1, 9, 45)) },
  { id: 'finance-c2', project: 'finance', title: 'Due salvadanai a confronto', lastActive: iso(dayAt(7, 16, 20)) },
  // Le chat di un bot stanno nella sua cartella: stesso modello leggero dei progetti.
  { id: 'bot:tester-c1', project: 'bot:tester', title: 'Prove su Indicizzazione', lastActive: iso(dayAt(1, 8, 5)) },
  { id: 'bot:tester-c2', project: 'bot:tester', title: 'Una prova lenta su cortex', lastActive: iso(dayAt(2, 8, 3)) },
  { id: 'bot:revisore-c1', project: 'bot:revisore', title: 'Ordine della lista attrezzi', lastActive: iso(minsAgo(20)) },
]

export const messages: Record<string, Message[]> = {
  'cortex-c1': [
    {
      id: 'm1',
      role: 'user',
      text: 'Mi riassumi le tre bozze del manifesto lorem e mi dici quale regge meglio?',
    },
    {
      id: 'm2',
      role: 'assistant',
      tools: [
        { name: 'Glob', target: 'bozze/manifesto-*.md' },
        { name: 'Read', target: 'bozze/manifesto-b.md' },
        { name: 'Edit', target: 'bozze/sintesi.md' },
      ],
      text: `Ho letto le tre bozze. In breve:

- **Bozza A** parte dal giardino condiviso e arriva alle regole solo alla fine. Calda, ma lunga.
- **Bozza B** mette subito le tre promesse in fila: semplice, leggibile, si ricorda.
- **Bozza C** è la più ambiziosa, però cambia tono a metà e si perde nei dettagli dell'annaffiatoio.

Quella che regge meglio è la **B**: ha una struttura chiara e ogni paragrafo fa una cosa sola. Ho scritto una sintesi in \`bozze/sintesi.md\` con le frasi migliori delle altre due, così non le perdiamo.`,
    },
    { id: 'm3', role: 'user', text: 'Ok, tieni la B e rendila più breve. Massimo dieci righe.' },
    {
      id: 'm4',
      role: 'assistant',
      text: `Ecco la versione corta:

> Lorem ipsum è un posto dove si coltiva piano. Promettiamo tre cose: ascoltare prima di rispondere, lasciare gli attrezzi dove li abbiamo trovati, festeggiare anche i pomodori storti.

Ho tolto la parte sulla storia del cancello: era bella ma rallentava. Se vuoi la rimetto come nota a piè di pagina.`,
    },
    { id: 'm5', role: 'user', text: 'Perfetto. E un titolo?' },
    {
      id: 'm6',
      role: 'assistant',
      text: `Tre proposte, dalla più sobria alla più giocosa:

1. *Piano, insieme*
2. Il giardino che ascolta
3. Pomodori storti, promesse dritte

Io terrei la seconda: dice cosa succede senza spiegarlo troppo.`,
    },
  ],
  'cortex-c2': [
    { id: 'm1', role: 'user', text: 'Mi servono quattro colori tenui per le copertine del quaderno.' },
    {
      id: 'm2',
      role: 'assistant',
      text: `Prova questi, stanno bene insieme e reggono anche in bianco e nero:

\`\`\`css
--salvia: #b7c4a8;
--sabbia: #e6d5b8;
--lavanda: #c9c3e3;
--nebbia: #cfd8dc;
\`\`\`

Se ne vuoi uno più deciso per i titoli, scurisci la lavanda del trenta per cento.`,
    },
  ],
  'cortex-c3': [],
  'cortex-c4': [
    { id: 'm1', role: 'user', text: 'Tre nomi corti per le aiuole nuove.' },
    { id: 'm2', role: 'assistant', text: 'Menta, Sasso e Ritorno. Il terzo è per l\'aiuola vicino al cancello.' },
  ],
  'cortex-c5': [
    { id: 'm1', role: 'user', text: 'Quanta acqua per mezzo chilo di farina immaginaria?' },
    { id: 'm2', role: 'assistant', text: 'Circa 350 grammi. Se l\'impasto si appiccica alle mani, sei sulla strada giusta.' },
  ],
  'cortex-c6': [
    { id: 'm1', role: 'user', text: 'Quali semi metto a marzo?' },
    { id: 'm2', role: 'assistant', text: 'Basilico al riparo, lattuga fuori, e i girasoli solo se ti senti ottimista.' },
  ],
  'cortex-c7': [
    { id: 'm1', role: 'user', text: 'Mi ricordi com\'era il vecchio indice?' },
    { id: 'm2', role: 'assistant', text: 'Tre sezioni: *Aiuole*, *Attrezzi*, *Promesse*. Le Promesse sono poi diventate il manifesto.' },
  ],
  'gittana-c1': [
    { id: 'm1', role: 'user', text: 'Un giro a piedi di tre ore, con una sosta panoramica.' },
    {
      id: 'm2',
      role: 'assistant',
      text: 'Ti propongo l\'anello del Sentiero Immaginario: si parte dal lavatoio, si sale tra i castagni e si arriva alla panchina delle nuvole. Il ritorno è tutto in ombra.',
    },
  ],
  'gittana-c2': [
    { id: 'm1', role: 'user', text: 'Cosa porto per una notte al rifugio?' },
    {
      id: 'm2',
      role: 'assistant',
      text: `L'essenziale:

- sacco lenzuolo
- frontale con pile di scorta
- borraccia e un thermos
- un libro corto`,
    },
  ],
  'finance-c1': [
    { id: 'm1', role: 'user', text: 'Divido il budget di marzo in tre buste?' },
    {
      id: 'm2',
      role: 'assistant',
      text: 'Sì: spese fisse, spese vive, piccoli piaceri. Con i numeri finti che mi hai dato vengono 60, 30 e 10. Ricontrolla a metà mese.',
    },
  ],
  'finance-c2': [],
  'bot:tester-c2': [
    { id: 'm1', role: 'assistant', text: 'Su cortex la prova `indice.test.ts` ci mette 38 secondi. Non è rotta, è solo lenta: la segno a parte.' },
    { id: 'm2', role: 'user', text: 'Va bene, non bloccare niente per questo.' },
    { id: 'm3', role: 'assistant', text: 'Ricevuto: le prove lente le segnalo e basta.' },
  ],
  'bot:tester-c1': [
    {
      id: 'm1',
      role: 'assistant',
      text: 'Ho fatto girare le prove sul lavoro **Indicizzazione delle note**: 41 su 42 passano. Quella che fallisce cerca un file `lorem.md` che non esiste più. Te lo segnalo quando il lavoro finisce.',
    },
  ],
  'bot:revisore-c1': [
    {
      id: 'm1',
      role: 'assistant',
      text: 'Sto rileggendo **Riordino della lista attrezzi** in gittana. Una domanda prima di chiudere: teniamo l\'ordine alfabetico o li mettiamo per peso, dal più pesante al più leggero?',
    },
  ],
}

export const chatReplies: Reply[] = [
  {
    tools: [
      { name: 'Read', target: 'appunti/indice.md' },
      { name: 'Glob', target: 'appunti/**/*.md' },
    ],
    text: `Ho dato un'occhiata agli appunti. Lorem ipsum dolor sit amet, la parte che conta è questa: le idee sono già lì, mancano solo un ordine e un nome per ciascuna.

Ti proporrei di procedere così:

1. Raccogliamo le note sparse in un solo file, senza riscriverle.
2. Diamo a ogni gruppo un titolo di due o tre parole.
3. Buttiamo quello che non ci serve più, senza rimpianti.

Un esempio di come verrebbe l'intestazione:

\`\`\`md
# Idee di marzo
- il giardino che ascolta
- la panchina delle nuvole
\`\`\`

Consectetur adipiscing elit: se ti va, comincio dal primo passo e ti mostro il risultato prima di toccare altro. Nel frattempo puoi salire a rileggere: non ti riporto giù da solo.`,
  },
  {
    text: `Certo. Sed do eiusmod tempor incididunt ut labore: la versione breve è che conviene fare una cosa alla volta.

Prima sistemiamo i titoli, poi l'ordine, poi i dettagli. Ogni passo si può annullare, e nessuno dei tre tocca file fuori dalla cartella.

Ut enim ad minim veniam, quis nostrud exercitation. Dimmi tu da dove partire.`,
  },
  {
    text: `Buona domanda. Duis aute irure dolor in reprehenderit: secondo me la risposta dipende da quanto spesso riaprirai questa cosa.

- Se la apri ogni giorno, tienila corta e in alto.
- Se la apri una volta al mese, scrivila per bene, con un esempio.

Excepteur sint occaecat cupidatat non proident. Io sceglierei la prima.`,
  },
]

export const botReplies: Record<string, Reply[]> = {
  /** Per i bot nuovi: risposte generiche che suggeriscono il «d'ora in poi». */
  default: [
    { text: 'Ricevuto. Lo tengo a mente per il prossimo giro.' },
    { text: 'Fatto. Se vuoi cambiare il mio modo di lavorare, scrivimi «d\'ora in poi …»: ti propongo la modifica al mio SOUL.md.' },
  ],
  tester: [
    { text: 'Ricevuto. Rilancio le prove tra un attimo e ti scrivo solo se qualcosa cambia.' },
    { text: 'Fatto: ora sono 42 su 42. Il file mancante era solo un riferimento vecchio.' },
  ],
  revisore: [
    { text: 'Chiaro, grazie. Allora aggiorno la mia nota sul diff e lo segno come pronto per te.' },
    { text: 'Ho riletto di nuovo: niente altro da segnalare. Lorem ipsum, tutto in ordine.' },
  ],
}

export const notes: Note[] = [
  {
    id: 'cortex-n1',
    project: 'cortex',
    path: 'notes/glossario-lorem.md',
    title: 'Glossario lorem',
    body: `# Glossario lorem

Parole che usiamo spesso, con una definizione corta. Se una voce supera le tre righe, probabilmente va spezzata.

## Voci

- **Aiuola**: un gruppo di idee che crescono insieme.
- **Annaffiatoio**: lo strumento che rimette in circolo le note dimenticate.
- **Panchina**: il posto dove ci si ferma a decidere.

## Come si aggiunge una voce

1. Scrivila qui sotto, in ordine alfabetico.
2. Metti un esempio d'uso.
3. Chiedi a qualcuno se si capisce.

## Un frammento

\`\`\`ts
// conta le voci del glossario (codice finto)
function contaVoci(testo: string): number {
  return testo.split('\\n').filter((r) => r.startsWith('- ')).length
}
\`\`\`

> Lorem ipsum dolor sit amet: le parole semplici durano di più.`,
  },
  {
    id: 'cortex-n2',
    project: 'cortex',
    path: 'notes/idee-sparse.md',
    title: 'Idee sparse',
    body: `# Idee sparse

- una sezione che si apre come un cassetto
- i colori del quaderno anche nell'app
- chiedere meno, fare di più

Consectetur adipiscing elit, sed do eiusmod tempor.`,
  },
  {
    id: 'gittana-n1',
    project: 'gittana',
    path: 'notes/attrezzatura.md',
    title: 'Attrezzatura',
    body: `# Attrezzatura

## Sempre

- scarponi
- giacca leggera
- cartina di carta

## Se piove

- ghette
- copri zaino`,
  },
  {
    id: 'finance-n1',
    project: 'finance',
    path: 'notes/regole-del-salvadanaio.md',
    title: 'Regole del salvadanaio',
    body: `# Regole del salvadanaio

1. Si apre solo a fine mese.
2. Le monete da un centesimo vanno nel barattolo a parte.
3. Ogni prelievo si scrive qui sotto, con un motivo.

Lorem ipsum: nessun numero in questa nota è vero.`,
  },
  {
    id: 'cortex-readme',
    project: 'cortex',
    path: 'README.md',
    title: 'Giardino lorem',
    body: `# Giardino lorem

Un orto di idee finto, per provare l'interfaccia. Niente qui dentro funziona davvero.

## Dove guardare

- \`src/app\`: le schermate, in Swift immaginario.
- \`src/web\`: gli attrezzi, in TypeScript immaginario.
- \`docs\`: come è fatto e perché.
- \`notes\`: le note di tutti i giorni.

> Dolor sit amet: se un file sembra vero, è una coincidenza.`,
  },
  {
    id: 'cortex-doc1',
    project: 'cortex',
    path: 'docs/architettura.md',
    title: 'Architettura del giardino',
    body: `# Architettura del giardino

Tre parti che si parlano poco e bene.

## Aiuole

Ogni aiuola tiene un gruppo di idee. Non sa niente delle altre.

## Annaffiatoio

Passa ogni mattina, rimette in cima le note dimenticate da più di una settimana.

## Panchina

È dove si decide. Una decisione presa sulla panchina finisce in \`docs/decisioni\`.

\`\`\`ts
// il giro del mattino (codice finto)
export function giroDelMattino(aiuole: string[]) {
  return aiuole.filter((a) => a !== 'incolta')
}
\`\`\``,
  },
  {
    id: 'cortex-adr1',
    project: 'cortex',
    path: 'docs/decisioni/0001-cassetti.md',
    title: '0001 · Sezioni a cassetto',
    body: `# 0001 · Sezioni a cassetto

**Stato:** accettata, lorem ipsum.

## Contesto

Le sezioni lunghe stancano. Si legge meglio una cosa alla volta.

## Decisione

Ogni sezione si apre e si chiude come un cassetto, con un'animazione breve.

## Conseguenze

- meno scorrimento
- un clic in più, ma uno solo`,
  },
]

export const jobs: Job[] = [
  {
    id: 'cortex-j1',
    project: 'cortex',
    title: 'Indicizzazione delle note',
    summary: 'Rilegge tutte le note del progetto e costruisce un indice per parole chiave. Non modifica i file.',
    status: 'running',
    when: 'iniziato 4 minuti fa',
    by: 'Indicizzatore',
    botId: 'indicizzatore',
    steps: [
      { label: 'Elenco delle note trovate', done: true },
      { label: 'Lettura e pulizia del testo', done: true },
      { label: 'Costruzione dell\'indice', done: false },
      { label: 'Prove del Tester', done: false },
    ],
  },
  {
    id: 'cortex-j2',
    project: 'cortex',
    title: 'Titoli più corti',
    summary: 'Accorcia i titoli delle note oltre le sei parole, senza cambiare il nome del file.',
    status: 'ready',
    when: 'finito ieri',
    diff: [
      {
        path: 'appunti/idee-sparse.md',
        oldStart: 1,
        newStart: 1,
        lines: [
          ['del', '# Idee sparse raccolte durante la settimana di prova'],
          ['add', '# Idee sparse'],
          ['ctx', ''],
          ['ctx', '- una sezione che si apre come un cassetto'],
        ],
      },
    ],
  },
  {
    id: 'gittana-j1',
    project: 'gittana',
    title: 'Riordino della lista attrezzi',
    summary: 'Raggruppa la lista attrezzi per occasione e toglie i doppioni. Il Revisore ha una domanda aperta.',
    status: 'ready',
    when: 'finito 20 minuti fa',
    diff: [
      {
        path: 'note/attrezzatura.md',
        oldStart: 3,
        newStart: 3,
        lines: [
          ['ctx', '## Sempre'],
          ['ctx', ''],
          ['del', '- giacca leggera'],
          ['ctx', '- scarponi'],
          ['add', '- giacca leggera'],
          ['ctx', '- cartina di carta'],
          ['del', '- cartina di carta'],
          ['ctx', ''],
          ['add', '## Se piove'],
          ['add', ''],
          ['add', '- ghette'],
        ],
      },
      {
        path: 'note/indice.ts',
        oldStart: 10,
        newStart: 10,
        lines: [
          ['ctx', 'export function ordina(voci: string[]) {'],
          ['del', '  return voci'],
          ['add', '  return [...new Set(voci)].sort()'],
          ['ctx', '}'],
        ],
      },
    ],
  },
  {
    id: 'gittana-j2',
    project: 'gittana',
    title: 'Tipi delle tappe',
    summary: 'Stringe il tipo `Sentiero` perché una tappa non possa avere chilometri negativi.',
    status: 'running',
    when: 'iniziato 9 minuti fa',
    by: 'Guardiano dei tipi',
    botId: 'tipi',
    steps: [
      { label: 'Lettura dei tipi', done: true },
      { label: 'Proposta del tipo nuovo', done: false },
      { label: 'Prove del Tester', done: false },
    ],
  },
  {
    id: 'gittana-j3',
    project: 'gittana',
    title: 'Prove dei percorsi lunghi',
    summary: 'Misura le prove sui percorsi oltre i dieci chilometri e segna quelle oltre i 30 secondi.',
    status: 'running',
    when: 'iniziato 2 minuti fa',
    by: 'Prove lente',
    botId: 'lente',
    steps: [
      { label: 'Elenco dei percorsi lunghi', done: true },
      { label: 'Misura delle prove', done: false },
    ],
  },
  {
    id: 'finance-j1',
    project: 'finance',
    title: 'Arrotondamento dei totali',
    summary: 'Arrotonda i totali delle buste al centesimo nella tabella di esempio.',
    status: 'approved',
    when: 'finito lunedì',
    diff: [
      {
        path: 'buste/marzo.csv',
        oldStart: 2,
        newStart: 2,
        lines: [
          ['del', 'fisse;60.004'],
          ['add', 'fisse;60.00'],
          ['ctx', 'vive;30.00'],
        ],
      },
    ],
  },
]

export const terminalIntro: Record<string, string[]> = {
  cortex: [
    '~/prove/cortex $ ls',
    'appunti/   bozze/   README.md',
    '~/prove/cortex $ git status',
    'Sul branch prova-lorem',
    'niente da committare, albero di lavoro pulito',
  ],
  gittana: ['~/prove/gittana $ cat note/attrezzatura.md | head -3', '# Attrezzatura', '', '## Sempre'],
  finance: ['~/prove/finance $ ls buste', 'aprile.csv   marzo.csv'],
}
