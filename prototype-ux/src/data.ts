// Dati interamente di fantasia. I nomi dei progetti sono solo etichette.

export type ToolCall = { name: string; target: string }
export type Message = { id: string; role: 'user' | 'assistant'; text: string; tools?: ToolCall[] }
export type Reply = { text: string; tools?: ToolCall[] }
export type ChatMeta = { id: string; project: string; title: string }
export type Note = { id: string; project: string; title: string; body: string }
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
}
export type Bot = { id: string; name: string; role: string }

export type View =
  | { kind: 'attention' }
  | { kind: 'chat'; chatId: string; tab?: 'chat' | 'terminal' }
  | { kind: 'note'; noteId: string }
  | { kind: 'job'; jobId: string }
  | { kind: 'terminal'; project: string }
  | { kind: 'bot'; botId: string }

export const projects = [
  { id: 'cortex', name: 'cortex' },
  { id: 'gittana', name: 'gittana' },
  { id: 'finance', name: 'finance' },
]

export const bots: Bot[] = [
  { id: 'tester', name: 'Tester', role: 'Prova i lavori prima che arrivino a te e ti dice cosa si è rotto.' },
  { id: 'revisore', name: 'Revisore', role: 'Rilegge i diff con calma e fa domande quando qualcosa non torna.' },
]

export const chats: ChatMeta[] = [
  { id: 'cortex-c1', project: 'cortex', title: 'Bozze del manifesto lorem' },
  { id: 'cortex-c2', project: 'cortex', title: 'Palette per il quaderno' },
  { id: 'cortex-c3', project: 'cortex', title: 'Domande sul glossario' },
  { id: 'gittana-c1', project: 'gittana', title: 'Percorso del sabato' },
  { id: 'gittana-c2', project: 'gittana', title: 'Lista per il rifugio' },
  { id: 'finance-c1', project: 'finance', title: 'Budget immaginario di marzo' },
  { id: 'finance-c2', project: 'finance', title: 'Due salvadanai a confronto' },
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
  'bot:tester': [
    {
      id: 'm1',
      role: 'assistant',
      text: 'Ho fatto girare le prove sul lavoro **Indicizzazione delle note**: 41 su 42 passano. Quella che fallisce cerca un file `lorem.md` che non esiste più. Te lo segnalo quando il lavoro finisce.',
    },
  ],
  'bot:revisore': [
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
    title: 'Regole del salvadanaio',
    body: `# Regole del salvadanaio

1. Si apre solo a fine mese.
2. Le monete da un centesimo vanno nel barattolo a parte.
3. Ogni prelievo si scrive qui sotto, con un motivo.

Lorem ipsum: nessun numero in questa nota è vero.`,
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
