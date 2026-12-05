// Il sistema agentico «trovato» in una cartella. Tutto inventato: nessuna cartella vera viene letta.
// I percorsi sono finti e servono solo a far vedere da dove verrebbe ogni cosa.

export type Plat = 'claude' | 'codex' | 'qwen' | 'cursor'

/** Chi ha avviato qualcosa: un bot, una chat, tu da terminale, tu da un cancello, un orario, un altro agente. */
export type Starter =
  | { type: 'bot'; botId: string }
  | { type: 'chat'; chatId: string }
  | { type: 'terminal'; cmd: string }
  | { type: 'user' }
  | { type: 'schedule'; label: string }
  | { type: 'agent'; agentId: string }

export type RunStatus = 'running' | 'success' | 'failed' | 'stopped'

/** Un giro passato di un agente o di una pipeline. `failStep`/`failNode`: dove si è fermato. */
export type PastRun = { id: string; at: number; ms: number; status: Exclude<RunStatus, 'running'>; by: Starter; title?: string; failStep?: number; failNode?: string }

export type UsedBy = { type: 'bot'; botId: string } | { type: 'chat'; chatId: string } | { type: 'pipeline'; pipelineId: string } | { type: 'agent'; agentId: string }

export type AgentMemory = { id: string; at: number; text: string; path: string }

export type AgentDef = {
  id: string
  name: string
  path: string
  plats: Plat[]
  description: string
  model: string
  tools: string[]
  permission: string
  memory?: 'project' | 'user'
  body: string
  /** Se viene da un plugin: l'id del plugin. */
  plugin?: string
  usedBy: UsedBy[]
  memories: AgentMemory[]
  runs: PastRun[]
}

export type Instruction = { id: string; name: string; path: string; plats: Plat[]; lines: number; summary: string; nested?: boolean }
export type Command = { id: string; name: string; path: string; plats: Plat[]; description: string; plugin?: string }
export type Skill = { id: string; name: string; path: string; plats: Plat[]; description: string; plugin?: string }
export type Hook = { id: string; event: string; matcher?: string; command: string; path: string }
export type McpServer = {
  id: string
  name: string
  path: string
  plats: Plat[]
  transport: 'stdio' | 'http'
  command: string
  status: 'connected' | 'error'
  error?: string
  tools: string[]
  plugin?: string
}
/*
 * Una pipeline è cooperazione agentica, non CI: un grafo di passi, ognuno di un agente (del progetto,
 * di un plugin, un bot o un sotto-agente). Tra i passi: consegne e sfide. In mezzo: cancelli con un
 * proprietario e uno schema. A lato: la specifica viva, questions.md e il registro del notaio.
 */

/** HITL: decide una persona. HOTL: una persona guarda e può intervenire, altrimenti passa. COMMAND: decide un comando. */
export type GateSchema = 'HITL' | 'HOTL' | 'COMMAND'
/** Controlli sul passo: IN prima di partire, ON mentre lavora / sull'uscita. */
export type Check = { kind: 'IN' | 'ON'; label: string }
export type Actor = { type: 'agent'; agentId: string } | { type: 'bot'; botId: string } | { type: 'sub'; agentId: string; name: string }
export type GateOwner = { type: 'user' } | { type: 'agent'; agentId: string }

export type PipeNode =
  | { id: string; kind: 'step'; actor: Actor; role: string; col: number; row: number; checks?: Check[] }
  | { id: string; kind: 'gate'; label: string; schema: GateSchema; owner: GateOwner; rule: string; command?: string; col: number; row: number }

/** `handoff`: chi legge l'output di chi. `challenge`: chi mette in discussione chi. */
export type PipeEdge = { from: string; to: string; kind: 'handoff' | 'challenge'; label?: string }

export type NodeState = 'done' | 'running' | 'gate' | 'blocked' | 'pending' | 'rejected'
export type NodeRun = { state: NodeState; by?: Starter; at?: number; note?: string }

/** Una domanda bloccante di questions.md: ha sempre un default, e blocca un passo finché non rispondi. */
export type Question = { id: string; text: string; default: string; blocks: string; answer?: string; answeredAt?: number }

export type NotaryKind = 'passo' | 'cancello' | 'sfida' | 'richiesta' | 'dove'
export type NotaryEntry = { id: string; at: number; kind: NotaryKind; text: string; verdict?: 'accettata' | 'respinta'; nodeId?: string }
export type SealedEntry = NotaryEntry & { hash: string; prev: string }

export type Pipeline = {
  id: string
  name: string
  path: string
  /** A cosa serve, in una riga. */
  goal: string
  trigger: string
  nodes: PipeNode[]
  edges: PipeEdge[]
  spec?: { path: string; updated: number; by: string; lines: string[] }
  questionsPath?: string
  questions: Question[]
  notary?: { agentId: string; path: string; entries: NotaryEntry[] }
  /** Il giro in corso, come l'ha lasciato il seme (i cancelli decisi e le risposte stanno nello store). */
  current?: { runId: string; nodes: Record<string, NodeRun> }
  runs: PastRun[]
  /** Nata da «Leggi con l'AI». */
  proposed?: boolean
}

/** Cosa hai deciso tu, in questa sessione, su una pipeline: cancelli, risposte, voci nuove del notaio. */
export type PipeDecisions = {
  gates: Record<string, { verdict: 'approved' | 'rejected'; at: number }>
  answers: Record<string, { text: string; at: number }>
  log: NotaryEntry[]
}

export type System = {
  project: string
  root: string
  instructions: Instruction[]
  agents: AgentDef[]
  commands: Command[]
  skills: Skill[]
  hooks: Hook[]
  mcp: McpServer[]
  pipelines: Pipeline[]
  /** Il marketplace dichiarato nel repo, se c'è. */
  marketplaceFile?: string
  /** Un file di CI, se c'è: si mostra come badge, non è una pipeline. */
  ciFile?: string
}

export type MarketId = 'ufficiale' | 'team' | 'locale' | 'foundry'
export type Marketplace = { id: MarketId; name: string; source: string; description: string }
export type Plugin = {
  id: string
  name: string
  market: MarketId
  /** L'ultima versione pubblicata. */
  version: string
  author: string
  description: string
  agents: AgentDef[]
  skills: Skill[]
  commands: Command[]
  mcp: McpServer[]
}

/** Un giro in corso adesso: avanza da solo e finisce dopo `ms`. */
export type LiveRun = {
  id: string
  project: string
  title: string
  target: { type: 'agent'; agentId: string } | { type: 'pipeline'; pipelineId: string } | { type: 'session' }
  by: Starter
  startedAt: number
  ms: number
  /** Come andrà a finire. */
  outcome: 'success' | 'failed'
  failStep?: number
  status: RunStatus
  endedAt?: number
  /** Un fallimento visto («Ricevuto» in Attenzioni, o aperto). */
  acked?: boolean
}

/* ---------- Tempo finto ---------- */

const MIN = 60_000
const H = 60 * MIN
const ago = (ms: number) => Date.now() - ms

export const PLAT_LABEL: Record<Plat, string> = { claude: 'Claude', codex: 'Codex', qwen: 'Qwen', cursor: 'Cursor' }

/* ---------- Marketplace ---------- */

export const MARKETS: Marketplace[] = [
  { id: 'ufficiale', name: 'ufficiale', source: 'github:esempio/plugin-ufficiali', description: 'Il catalogo pubblico, curato. Aggiornato ogni settimana.' },
  { id: 'team', name: 'team', source: 'git@git.esempio.it:team/plugin-condivisi.git', description: 'I plugin della squadra: revisioni, rilasci, convenzioni.' },
  { id: 'locale', name: 'locale', source: './.claude-plugin/marketplace.json', description: 'Dichiarato in questo repo: plugin che vivono accanto al codice.' },
  { id: 'foundry', name: 'agentic-foundry', source: 'github:esempio/agentic-foundry', description: 'Il Foundry agentico: agenti che cooperano in pipeline, con cancelli e un notaio.' },
]

const PLUG = '~/.claude/plugins/cache'

function pAgent(plugin: string, market: string, id: string, description: string, model: string, tools: string[], body: string): AgentDef {
  return {
    id,
    name: id,
    path: `${PLUG}/${market}/${plugin}/agents/${id}.md`,
    plats: ['claude'],
    description,
    model,
    tools,
    permission: 'default',
    body,
    plugin,
    usedBy: [],
    memories: [],
    runs: [],
  }
}
const pSkill = (plugin: string, market: string, name: string, description: string): Skill => ({
  id: `${plugin}:${name}`,
  name,
  path: `${PLUG}/${market}/${plugin}/skills/${name}/SKILL.md`,
  plats: ['claude'],
  description,
  plugin,
})
const pCmd = (plugin: string, market: string, name: string, description: string): Command => ({
  id: `${plugin}:${name}`,
  name,
  path: `${PLUG}/${market}/${plugin}/commands/${name}.md`,
  plats: ['claude'],
  description,
  plugin,
})

export const PLUGINS: Plugin[] = [
  {
    id: 'design-kit',
    name: 'design-kit',
    market: 'ufficiale',
    version: '1.5.0',
    author: 'esempio',
    description: 'Skill per interfacce curate: palette, tipografia, niente look da modello.',
    agents: [],
    skills: [pSkill('design-kit', 'ufficiale', 'frontend-look', 'Direzione estetica per UI nuove'), pSkill('design-kit', 'ufficiale', 'palette', 'Palette chiaro/scuro con contrasti verificati')],
    commands: [pCmd('design-kit', 'ufficiale', 'look', 'Rivede l\'aspetto della pagina aperta')],
    mcp: [],
  },
  {
    id: 'commit-garbati',
    name: 'commit-garbati',
    market: 'ufficiale',
    version: '1.2.0',
    author: 'esempio',
    description: 'Messaggi di commit e PR scritti come li scriverebbe una persona.',
    agents: [pAgent('commit-garbati', 'ufficiale', 'commit-writer', 'Scrive il messaggio di commit dal diff', 'haiku', ['Bash(git diff:*)', 'Bash(git log:*)'], 'Leggi il diff e scrivi un messaggio breve, al presente.')],
    skills: [],
    commands: [pCmd('commit-garbati', 'ufficiale', 'commit', 'Commit con messaggio scritto dal diff'), pCmd('commit-garbati', 'ufficiale', 'pr', 'Apre una PR con descrizione')],
    mcp: [],
  },
  {
    id: 'browser-finto',
    name: 'browser-finto',
    market: 'ufficiale',
    version: '0.8.0',
    author: 'esempio',
    description: 'Un server MCP che apre pagine e fa screenshot (finti).',
    agents: [],
    skills: [],
    commands: [],
    mcp: [
      {
        id: 'browser-finto:browser',
        name: 'browser',
        path: `${PLUG}/ufficiale/browser-finto/.mcp.json`,
        plats: ['claude'],
        transport: 'stdio',
        command: 'npx browser-finto-mcp',
        status: 'connected',
        tools: ['apri_pagina', 'screenshot', 'clicca'],
        plugin: 'browser-finto',
      },
    ],
  },
  {
    id: 'revisione-sicurezza',
    name: 'revisione-sicurezza',
    market: 'team',
    version: '0.9.2',
    author: 'squadra piattaforma',
    description: 'Un revisore di sicurezza e la checklist della squadra.',
    agents: [
      pAgent(
        'revisione-sicurezza',
        'team',
        'security-auditor',
        'Cerca segreti, permessi larghi e input non validati nel diff',
        'opus',
        ['Read', 'Grep', 'Glob'],
        'Rileggi il diff come farebbe un attaccante. Niente correzioni: solo segnalazioni, con riga e motivo.',
      ),
    ],
    skills: [pSkill('revisione-sicurezza', 'team', 'checklist-sicurezza', 'La checklist della squadra, in 12 punti')],
    commands: [pCmd('revisione-sicurezza', 'team', 'audit', 'Revisione di sicurezza del branch')],
    mcp: [],
  },
  {
    id: 'rilasci-team',
    name: 'rilasci-team',
    market: 'team',
    version: '1.1.0',
    author: 'squadra piattaforma',
    description: 'Note di rilascio e ticket, con un MCP verso il tracker (finto).',
    agents: [pAgent('rilasci-team', 'team', 'release-notes', 'Scrive le note di rilascio dai commit', 'sonnet', ['Read', 'Bash(git log:*)'], 'Raggruppa i commit per tema. Niente gergo.')],
    skills: [],
    commands: [pCmd('rilasci-team', 'team', 'release', 'Prepara il rilascio')],
    mcp: [
      {
        id: 'rilasci-team:tracker',
        name: 'tracker',
        path: `${PLUG}/team/rilasci-team/.mcp.json`,
        plats: ['claude'],
        transport: 'http',
        command: 'https://tracker.esempio.it/mcp',
        status: 'connected',
        tools: ['cerca_ticket', 'crea_ticket'],
        plugin: 'rilasci-team',
      },
    ],
  },
  {
    id: 'note-cortex',
    name: 'note-cortex',
    market: 'locale',
    version: '0.2.0',
    author: 'questo repo',
    description: 'Come si scrivono le note di Cortex: titoli, link, niente filler.',
    agents: [],
    skills: [pSkill('note-cortex', 'locale', 'note-cortex', 'Stile delle note di Cortex')],
    commands: [pCmd('note-cortex', 'locale', 'nota', 'Nuova nota nel posto giusto')],
    mcp: [],
  },
  {
    id: 'ai-native',
    name: 'ai-native',
    market: 'foundry',
    version: '2.3.0',
    author: 'agentic-foundry',
    description: 'Gli agenti del Foundry: pianificano, costruiscono, si sfidano e lasciano traccia dal notaio.',
    agents: [
      pAgent('ai-native', 'agentic-foundry', 'AIPlanner', 'Spezza l\'obiettivo in un piano e tiene viva la specifica', 'opus', ['Read', 'Grep', 'Write(spec.md)', 'Write(questions.md)'], 'Scrivi il piano e la specifica. Ogni dubbio va in questions.md con un default.'),
      pAgent('ai-native', 'agentic-foundry', 'AIEngineer', 'Disegna e scrive l\'architettura del piano approvato', 'opus', ['Read', 'Edit', 'Write', 'Bash(npm:*)'], 'Costruisci quello che il piano dice, niente di più. Accetta le sfide per iscritto.'),
      pAgent('ai-native', 'agentic-foundry', 'AIInformationArchitect', 'Modello dei dati, nomi e confini tra le parti', 'sonnet', ['Read', 'Write(docs/dati.md)'], 'Dai un nome a ogni cosa e un confine a ogni dato.'),
      pAgent('ai-native', 'agentic-foundry', 'AIUxer', 'Flussi, testi e stati dell\'interfaccia', 'sonnet', ['Read', 'Edit(src/ui/**)'], 'Disegna i flussi dal punto di vista di chi usa. Testi in italiano.'),
      pAgent('ai-native', 'agentic-foundry', 'AICyberSec', 'Sfida piano e codice come farebbe un attaccante', 'opus', ['Read', 'Grep', 'Glob'], 'Non correggi: sfidi. Ogni sfida ha un bersaglio, un rischio e una prova.'),
      pAgent('ai-native', 'agentic-foundry', 'AIAgentOps', 'Ambienti, deploy e osservabilità degli agenti', 'sonnet', ['Read', 'Bash(wrangler:*)'], 'Nessun deploy vero senza il cancello COMMAND.'),
      pAgent('ai-native', 'agentic-foundry', 'AIFinOps', 'Costo per utente, soglie di spesa, sfide sul budget', 'haiku', ['Read'], 'Stima il costo di ogni scelta. Sfida chi lo ignora.'),
      pAgent('ai-native', 'agentic-foundry', 'AIGreenOps', 'Impronta energetica delle scelte, sfide sugli sprechi', 'haiku', ['Read'], 'Chiedi conto di ciò che resta acceso senza motivo.'),
      pAgent('ai-native', 'agentic-foundry', 'AINotary', 'Registra ogni passo con hash incatenati; dice dove siamo', 'haiku', ['Read', 'Write(.notary/**)'], 'Una voce per passo, cancello, sfida e richiesta. Mai riscrivere una voce.'),
    ],
    skills: [pSkill('ai-native', 'agentic-foundry', 'questions-md', 'Domande bloccanti, sempre con un default')],
    commands: [pCmd('ai-native', 'agentic-foundry', 'fonderia', 'Avvia una pipeline del Foundry')],
    mcp: [],
  },
]

export const pluginById = (id?: string) => PLUGINS.find((p) => p.id === id)

/** Cosa è installato all'avvio, per progetto (versione installata). */
export const installedSeed: Record<string, Record<string, string>> = {
  cortex: { 'design-kit': '1.4.0', 'revisione-sicurezza': '0.9.2', 'note-cortex': '0.1.0', 'ai-native': '2.3.0' },
  gittana: {},
  finance: {},
}

/* ---------- Mattoni per le pipeline ---------- */

const step = (id: string, actor: Actor | string, role: string, col: number, row: number, checks?: Check[]): PipeNode => ({
  id,
  kind: 'step',
  actor: typeof actor === 'string' ? { type: 'agent', agentId: actor } : actor,
  role,
  col,
  row,
  checks,
})
const gate = (id: string, label: string, schema: GateSchema, owner: GateOwner | 'tu', rule: string, col: number, row: number, command?: string): PipeNode => ({
  id,
  kind: 'gate',
  label,
  schema,
  owner: owner === 'tu' ? { type: 'user' } : owner,
  rule,
  col,
  row,
  command,
})
/** Una catena di consegne: a → b → c. */
const chain = (...ids: string[]): PipeEdge[] => ids.slice(1).map((to, i) => ({ from: ids[i], to, kind: 'handoff' }))
const hand = (from: string, to: string): PipeEdge => ({ from, to, kind: 'handoff' })
const dare = (from: string, to: string, label: string): PipeEdge => ({ from, to, kind: 'challenge', label })

/* ---------- cortex: un po' di tutto ---------- */

const C = '~/wip/personal/cortex'

const reviewer: AgentDef = {
  id: 'reviewer',
  name: 'reviewer',
  path: `${C}/.claude/agents/reviewer.md`,
  plats: ['claude'],
  description: 'Revisione avversariale del diff finito. Cerca bug veri, non stile.',
  model: 'opus',
  tools: ['Read', 'Grep', 'Glob', 'Bash(git diff:*)', 'Bash(git log:*)'],
  permission: 'default',
  memory: 'project',
  body: `Sei il revisore. Leggi il diff come se dovessi trovarci un bug che domani costa caro.

- Prima i bug, poi le regole del CLAUDE.md, mai lo stile.
- Ogni segnalazione: file, riga, scenario concreto che rompe.
- Report su file, risposta corta.`,
  usedBy: [
    { type: 'bot', botId: 'revisore' },
    { type: 'chat', chatId: 'cortex-c1' },
    { type: 'pipeline', pipelineId: 'review-notturna' },
    { type: 'agent', agentId: 'orchestrator' },
  ],
  memories: [
    { id: 'rv1', at: ago(26 * H), text: 'In prototype-ux lo stato vive solo in memoria: non segnalare la mancanza di persistenza.', path: `${C}/.claude/agent-memory/reviewer/MEMORY.md` },
    { id: 'rv2', at: ago(3 * 24 * H), text: 'I testi dell\'interfaccia sono in italiano: un testo inglese in UI è un bug.', path: `${C}/.claude/agent-memory/reviewer/MEMORY.md` },
    { id: 'rv3', at: ago(6 * 24 * H), text: 'Cortex/ e CortexTests/ non si toccano dai Lavori del prototipo.', path: `${C}/.claude/agent-memory/reviewer/MEMORY.md` },
    { id: 'rv4', at: ago(9 * 24 * H), text: 'Le specifiche devono pesare meno del codice: se non è così, dillo.', path: `${C}/.claude/agent-memory/reviewer/MEMORY.md` },
    { id: 'rv5', at: ago(14 * 24 * H), text: 'Un setTimeout senza cleanup in un effetto React va segnalato.', path: `${C}/.claude/agent-memory/reviewer/MEMORY.md` },
  ],
  runs: [
    { id: 'rv-r1', at: ago(2 * H), ms: 94_000, status: 'success', by: { type: 'bot', botId: 'revisore' }, title: 'Diff di Files.tsx' },
    { id: 'rv-r2', at: ago(20 * H), ms: 151_000, status: 'success', by: { type: 'schedule', label: 'review notturna · 02:00' } },
    { id: 'rv-r3', at: ago(27 * H), ms: 38_000, status: 'failed', by: { type: 'chat', chatId: 'cortex-c3' }, title: 'Glossario: contesto troppo lungo' },
    { id: 'rv-r4', at: ago(2 * 24 * H), ms: 120_000, status: 'success', by: { type: 'agent', agentId: 'orchestrator' } },
  ],
}

const testRunner: AgentDef = {
  id: 'test-runner',
  name: 'test-runner',
  path: `${C}/.claude/agents/test-runner.md`,
  plats: ['claude'],
  description: 'Lancia le prove, legge i fallimenti e propone la correzione più piccola.',
  model: 'sonnet',
  tools: ['Read', 'Edit', 'Bash(npm test:*)', 'Bash(xcodebuild test:*)'],
  permission: 'acceptEdits',
  memory: 'project',
  body: `Lancia le prove del pezzo toccato, non tutte.
Se una fallisce: leggi l'errore, trova la causa, proponi la correzione più piccola. Mai disattivare una prova.`,
  usedBy: [
    { type: 'bot', botId: 'tester' },
    { type: 'pipeline', pipelineId: 'review-notturna' },
  ],
  memories: [
    { id: 'tr1', at: ago(5 * H), text: 'Su cortex le prove del prototipo si lanciano con `npm run build` (tsc), non c\'è vitest.', path: `${C}/.claude/agent-memory/test-runner/MEMORY.md` },
    { id: 'tr2', at: ago(4 * 24 * H), text: 'CortexTests gira solo da Xcode 17: da terminale serve `-destination platform=macOS`.', path: `${C}/.claude/agent-memory/test-runner/MEMORY.md` },
  ],
  runs: [
    { id: 'tr-r1', at: ago(50 * MIN), ms: 41_000, status: 'success', by: { type: 'bot', botId: 'tester' } },
    { id: 'tr-r2', at: ago(25 * H), ms: 63_000, status: 'failed', by: { type: 'bot', botId: 'tester' }, title: '2 prove rosse su ChatView' },
  ],
}

const planner: AgentDef = {
  id: 'planner',
  name: 'planner',
  path: `${C}/.claude/agents/planner.md`,
  plats: ['claude'],
  description: 'Spezza una richiesta in passi piccoli e dimensiona il processo sul problema.',
  model: 'opus',
  tools: ['Read', 'Grep', 'Glob'],
  permission: 'plan',
  body: `Prima di pianificare, stima le righe di codice attese.
Sotto le 2.000 righe: un implementer per pezzo coerente e una revisione. Niente ledger.`,
  usedBy: [
    { type: 'agent', agentId: 'orchestrator' },
    { type: 'chat', chatId: 'cortex-c2' },
  ],
  memories: [{ id: 'pl1', at: ago(2 * 24 * H), text: 'Francesco vuole il costo in dispatch, non in minuti.', path: `${C}/.claude/agent-memory/planner/MEMORY.md` }],
  runs: [{ id: 'pl-r1', at: ago(3 * H), ms: 22_000, status: 'success', by: { type: 'agent', agentId: 'orchestrator' } }],
}

const orchestrator: AgentDef = {
  id: 'orchestrator',
  name: 'orchestrator',
  path: `${C}/.claude/agents/orchestrator.md`,
  plats: ['claude'],
  description: 'Coordina planner, implementer e reviewer su un Lavoro lungo.',
  model: 'opus',
  tools: ['Task', 'Read', 'TodoWrite'],
  permission: 'default',
  body: `Chiama il planner, poi un implementer per pezzo, poi il reviewer sul diff finito.
Non scrivere codice tu.`,
  usedBy: [{ type: 'bot', botId: 'indicizzatore' }],
  memories: [],
  runs: [{ id: 'or-r1', at: ago(3 * H), ms: 412_000, status: 'success', by: { type: 'terminal', cmd: 'claude --agent orchestrator' } }],
}

const docWriter: AgentDef = {
  id: 'doc-writer',
  name: 'doc-writer',
  path: `${C}/.codex/agents/doc-writer.toml`,
  plats: ['codex'],
  description: 'Tiene allineati README e commenti quando il codice cambia.',
  model: 'gpt-5-codex',
  tools: ['shell', 'apply_patch'],
  permission: 'on-request',
  body: 'Aggiorna solo la documentazione toccata dal diff. Italiano, frasi brevi.',
  usedBy: [{ type: 'bot', botId: 'documentarista' }],
  memories: [],
  runs: [{ id: 'dw-r1', at: ago(30 * H), ms: 75_000, status: 'success', by: { type: 'bot', botId: 'documentarista' } }],
}

const traduttore: AgentDef = {
  id: 'traduttore',
  name: 'traduttore',
  path: `${C}/.qwen/agents/traduttore.md`,
  plats: ['qwen'],
  description: 'Porta in inglese le pagine del README, senza cambiare il tono.',
  model: 'qwen3-coder',
  tools: ['read_file', 'write_file'],
  permission: 'default',
  body: 'Traduci tenendo il registro. Niente parole che l\'originale non dice.',
  usedBy: [{ type: 'bot', botId: 'traduttore' }],
  memories: [{ id: 'tt1', at: ago(12 * 24 * H), text: '«Attenzioni» resta «Attenzioni» anche in inglese: è un nome proprio.', path: `${C}/.qwen/memory/traduttore.md` }],
  runs: [],
}

const cortexSystem: System = {
  project: 'cortex',
  root: C,
  marketplaceFile: `${C}/.claude-plugin/marketplace.json`,
  ciFile: `${C}/.github/workflows/ci.yml`,
  instructions: [
    { id: 'i1', name: 'CLAUDE.md', path: `${C}/CLAUDE.md`, plats: ['claude'], lines: 84, summary: 'Regole del repo: niente push, italiano, cosa non toccare.' },
    { id: 'i2', name: 'AGENTS.md', path: `${C}/AGENTS.md`, plats: ['codex', 'qwen'], lines: 41, summary: 'Le stesse regole per Codex e Qwen, più corte.' },
    { id: 'i3', name: '.cursor/rules/stile.mdc', path: `${C}/.cursor/rules/stile.mdc`, plats: ['cursor'], lines: 18, summary: 'Stile TypeScript e Tailwind del prototipo.' },
    { id: 'i4', name: 'prototype-ux/CLAUDE.md', path: `${C}/prototype-ux/CLAUDE.md`, plats: ['claude'], lines: 22, summary: 'Solo dati finti; non accendere Vite.', nested: true },
    { id: 'i5', name: 'Cortex/CLAUDE.md', path: `${C}/Cortex/CLAUDE.md`, plats: ['claude'], lines: 35, summary: 'SwiftUI, niente dipendenze nuove.', nested: true },
  ],
  agents: [reviewer, testRunner, planner, orchestrator, docWriter, traduttore],
  commands: [
    { id: 'c1', name: 'review', path: `${C}/.claude/commands/review.md`, plats: ['claude'], description: 'Chiama il reviewer sul diff corrente' },
    { id: 'c2', name: 'ship', path: `${C}/.claude/commands/ship.md`, plats: ['claude'], description: 'Build, prove, commit (senza push)' },
    { id: 'c3', name: 'prompt-prototipo', path: `${C}/.claude/commands/prompt-prototipo.md`, plats: ['claude'], description: 'Salva il prompt in .cortex-prompts/' },
    { id: 'c4', name: 'changelog', path: `${C}/.claude/commands/changelog.md`, plats: ['claude'], description: 'Changelog dalla settimana di commit' },
  ],
  skills: [
    { id: 's1', name: 'swift-build', path: `${C}/.claude/skills/swift-build/SKILL.md`, plats: ['claude'], description: 'Come si compila Cortex senza aprire Xcode' },
    { id: 's2', name: 'ux-italiano', path: `${C}/.claude/skills/ux-italiano/SKILL.md`, plats: ['claude'], description: 'Testi d\'interfaccia in italiano, brevi e gentili' },
    { id: 's3', name: 'regole-cursor', path: `${C}/.cursor/rules/`, plats: ['cursor'], description: 'Le regole di Cursor, viste come skill' },
  ],
  hooks: [
    { id: 'h1', event: 'PreToolUse', matcher: 'Bash', command: 'scripts/blocca-push.sh', path: `${C}/.claude/settings.json` },
    { id: 'h2', event: 'PostToolUse', matcher: 'Edit|Write', command: 'swiftformat --quiet "$FILE"', path: `${C}/.claude/settings.json` },
    { id: 'h3', event: 'SessionStart', command: 'cat .cortex-prompts/indice.md', path: `${C}/.claude/settings.json` },
    { id: 'h4', event: 'Stop', command: 'scripts/avvisa-fine.sh', path: `${C}/.claude/settings.json` },
  ],
  mcp: [
    {
      id: 'm1',
      name: 'filesystem',
      path: `${C}/.mcp.json`,
      plats: ['claude', 'cursor'],
      transport: 'stdio',
      command: 'npx mcp-filesystem-finto ./',
      status: 'connected',
      tools: ['leggi_file', 'elenca_cartella', 'cerca', 'scrivi_file'],
    },
    {
      id: 'm2',
      name: 'github',
      path: `${C}/.mcp.json`,
      plats: ['claude', 'codex'],
      transport: 'http',
      command: 'https://mcp.esempio.it/github',
      status: 'connected',
      tools: ['elenca_pr', 'leggi_diff', 'commenta_pr', 'crea_issue', 'stato_ci'],
    },
    {
      id: 'm3',
      name: 'xcode-build',
      path: `${C}/.mcp.json`,
      plats: ['claude'],
      transport: 'stdio',
      command: 'xcode-build-mcp --project Cortex.xcodeproj',
      status: 'error',
      error: 'spawn xcode-build-mcp ENOENT: comando non trovato nel PATH',
      tools: ['compila', 'prove', 'simulatori'],
    },
  ],
  pipelines: [
    {
      id: 'fonderia-cloudflare',
      name: 'Fonderia: portare un progetto su Cloudflare multiutente',
      path: `${C}/.cortex/pipelines/fonderia-cloudflare.yml`,
      goal: 'cortex servito da Cloudflare a 50 utenti finti, ognuno con il suo spazio, senza che uno veda i dati dell\'altro.',
      trigger: 'a mano: /fonderia, o un bot che la propone',
      nodes: [
        step('plan', 'AIPlanner', 'Piano e specifica viva', 0, 0, [{ kind: 'IN', label: 'obiettivo e vincoli in spec.md' }]),
        gate('g-valida', 'Validatore del piano', 'HITL', 'tu', 'Il piano copre utenti, dati, costi e uscita? Decidi tu.', 1, 0),
        step('eng', 'AIEngineer', 'Worker, Durable Object per spazio, D1', 2, 0, [{ kind: 'ON', label: 'nessun segreto nel diff' }]),
        step('ia', 'AIInformationArchitect', 'Modello dei dati e confini tra utenti', 3, 0),
        step('ux', 'AIUxer', 'Accesso e scelta dello spazio di lavoro', 4, 0, [{ kind: 'IN', label: 'testi in italiano' }]),
        gate('g-ux', 'Revisione dei flussi', 'HOTL', 'tu', 'Guardi tu: se non intervieni entro 30 minuti, passa.', 5, 0),
        step('sec', 'AICyberSec', 'Isolamento, segreti, permessi', 2, 1, [{ kind: 'ON', label: 'ogni query filtra per tenant_id' }]),
        gate('g-sec', 'Sicurezza multiutente', 'HITL', 'tu', 'Nessun dato di un utente visibile a un altro. Decidi tu.', 3, 1),
        step('ops', 'AIAgentOps', 'Ambiente di prova e osservabilità', 5, 2),
        gate('g-deploy', 'Deploy di prova', 'COMMAND', { type: 'agent', agentId: 'AIAgentOps' }, 'Passa se il comando esce 0.', 4, 2, 'wrangler deploy --dry-run'),
        step('fin', 'AIFinOps', 'Costo per utente e soglie di spesa', 3, 2),
        gate('g-costi', 'Budget mensile', 'HITL', 'tu', 'Sotto i 40 € al mese per 50 utenti finti. Decidi tu.', 2, 2),
      ],
      edges: [
        ...chain('plan', 'g-valida', 'eng', 'ia', 'ux', 'g-ux', 'ops'),
        ...chain('eng', 'sec', 'g-sec', 'ops'),
        ...chain('ops', 'g-deploy', 'fin', 'g-costi'),
        dare('sec', 'eng', 'chiave KV condivisa tra utenti'),
        dare('fin', 'plan', 'costo per utente non stimato'),
      ],
      spec: {
        path: `${C}/.cortex/pipelines/fonderia/spec.md`,
        updated: ago(12 * MIN),
        by: 'AIPlanner',
        lines: [
          'Obiettivo: cortex su Cloudflare per 50 utenti finti, uno spazio ciascuno.',
          'Fuori: pagamenti, app native, dati veri.',
          'Vincoli: niente chiavi nel repo; tutto in italiano; sotto i 40 € al mese.',
          'Deciso: un Worker solo; un Durable Object per spazio di lavoro.',
          'Corretto dopo la sfida di AICyberSec: niente chiave KV condivisa.',
          'Aperto: le domande di questions.md.',
        ],
      },
      questionsPath: `${C}/.cortex/pipelines/fonderia/questions.md`,
      questions: [
        { id: 'q1', text: 'Un database D1 per utente, o uno solo con tenant_id?', default: 'Uno solo, con tenant_id in ogni tabella e il controllo ON di AICyberSec.', blocks: 'ops' },
        { id: 'q2', text: 'Accesso con link via email o con un fornitore d\'identità?', default: 'Link via email: meno dipendenze per 50 utenti.', blocks: 'g-ux' },
        { id: 'q3', text: 'Ogni spazio su un sottodominio o su un percorso?', default: 'Percorso (/s/<nome>): un certificato solo.', blocks: 'ops' },
      ],
      notary: {
        agentId: 'AINotary',
        path: `${C}/.notary/fonderia-cloudflare.log`,
        entries: [
          { id: 'n1', at: ago(52 * MIN), kind: 'passo', nodeId: 'plan', text: 'AIPlanner parte, avviato da te da terminale. Piano in 7 passi, 3 domande aperte.' },
          { id: 'n2', at: ago(49 * MIN), kind: 'dove', text: 'Dove siamo: piano scritto, aspetta il validatore.' },
          { id: 'n3', at: ago(47 * MIN), kind: 'cancello', nodeId: 'g-valida', text: 'Validatore del piano: approvato da te.' },
          { id: 'n4', at: ago(41 * MIN), kind: 'richiesta', nodeId: 'eng', verdict: 'accettata', text: 'AIEngineer chiede un Worker solo per tutti gli spazi: meno superficie, accettata.' },
          { id: 'n5', at: ago(38 * MIN), kind: 'passo', nodeId: 'eng', text: 'AIEngineer consegna lo schema: Worker, Durable Object per spazio, D1.' },
          { id: 'n6', at: ago(30 * MIN), kind: 'sfida', nodeId: 'sec', text: 'AICyberSec sfida AIEngineer: la chiave KV è condivisa tra utenti. AIEngineer corregge.' },
          { id: 'n7', at: ago(24 * MIN), kind: 'passo', nodeId: 'ia', text: 'AIInformationArchitect consegna il modello dei dati: 6 tabelle, tutte con tenant_id.' },
          { id: 'n8', at: ago(21 * MIN), kind: 'passo', nodeId: 'sec', text: 'AICyberSec: isolamento verificato su 14 query. Chiede il cancello.' },
          { id: 'n9', at: ago(20 * MIN), kind: 'dove', text: 'Dove siamo: il ramo sicurezza aspetta te; parte il ramo dei flussi.' },
          { id: 'n10', at: ago(5 * MIN), kind: 'richiesta', nodeId: 'ux', verdict: 'respinta', text: 'AIUxer chiede di scrivere wrangler.toml: fuori dal suo ruolo, respinta. Lo chiede ad AIAgentOps.' },
        ],
      },
      current: {
        runId: 'live-fonderia',
        nodes: {
          plan: { state: 'done', by: { type: 'terminal', cmd: 'claude /fonderia "cortex su Cloudflare"' }, at: ago(52 * MIN) },
          'g-valida': { state: 'done', by: { type: 'user' }, at: ago(47 * MIN) },
          eng: { state: 'done', by: { type: 'agent', agentId: 'orchestrator' }, at: ago(38 * MIN) },
          ia: { state: 'done', by: { type: 'bot', botId: 'indicizzatore' }, at: ago(24 * MIN) },
          sec: { state: 'done', by: { type: 'bot', botId: 'revisore' }, at: ago(21 * MIN) },
          'g-sec': { state: 'gate', at: ago(21 * MIN) },
          ux: { state: 'running', by: { type: 'chat', chatId: 'cortex-c1' }, at: ago(7 * MIN) },
        },
      },
      runs: [
        { id: 'fo-r2', at: ago(26 * H), ms: 38 * MIN, status: 'failed', failNode: 'sec', by: { type: 'chat', chatId: 'cortex-c2' }, title: 'AICyberSec ferma il giro: segreti in wrangler.toml' },
        { id: 'fo-r1', at: ago(3 * 24 * H), ms: 9 * MIN, status: 'stopped', by: { type: 'terminal', cmd: 'claude /fonderia' }, title: 'Primo giro: solo il piano, fermato da te' },
      ],
    },
    {
      id: 'review-notturna',
      name: 'Review notturna',
      path: `${C}/.cortex/pipelines/review-notturna.yml`,
      goal: 'Il diff del giorno passa da prove, revisione e sicurezza; il riepilogo arriva in Attenzioni.',
      trigger: 'ogni notte alle 02:00',
      nodes: [
        step('diff', { type: 'sub', agentId: 'orchestrator', name: 'diff-del-giorno' }, 'Raccoglie il diff delle ultime 24 ore', 0, 0),
        step('test', 'test-runner', 'Prove del pezzo toccato', 1, 0),
        step('rev', 'reviewer', 'Revisione avversariale', 2, 0, [{ kind: 'ON', label: 'ogni segnalazione ha file e riga' }]),
        step('aud', 'security-auditor', 'Segreti e permessi larghi', 1, 1),
        gate('g-att', 'Riepilogo in Attenzioni', 'HOTL', 'tu', 'Lo leggi al mattino; intervieni solo se serve.', 3, 0),
      ],
      edges: [...chain('diff', 'test', 'rev', 'g-att'), hand('diff', 'aud'), hand('aud', 'g-att'), dare('aud', 'rev', 'segnalazione senza riga')],
      questions: [],
      runs: [
        { id: 'rn-r1', at: ago(9 * H), ms: 640_000, status: 'success', by: { type: 'schedule', label: 'ogni notte · 02:00' } },
        { id: 'rn-r2', at: ago(33 * H), ms: 702_000, status: 'failed', failNode: 'rev', by: { type: 'schedule', label: 'ogni notte · 02:00' }, title: 'reviewer: contesto troppo lungo' },
        { id: 'rn-r3', at: ago(57 * H), ms: 655_000, status: 'success', by: { type: 'schedule', label: 'ogni notte · 02:00' } },
      ],
    },
  ],
}

/* ---------- gittana: minimale ---------- */

const G = '~/wip/personal/gittana'

const gittanaSystem: System = {
  project: 'gittana',
  root: G,
  instructions: [{ id: 'gi1', name: 'CLAUDE.md', path: `${G}/CLAUDE.md`, plats: ['claude'], lines: 12, summary: 'Commenti in italiano; la lista attrezzi resta in ordine alfabetico.' }],
  agents: [
    {
      id: 'ordinatore',
      name: 'ordinatore',
      path: `${G}/.claude/agents/ordinatore.md`,
      plats: ['claude'],
      description: 'Tiene in ordine liste e percorsi, senza cambiare il contenuto.',
      model: 'haiku',
      tools: ['Read', 'Edit'],
      permission: 'acceptEdits',
      body: 'Riordina, non riscrivere. Se l\'ordine è ambiguo, chiedi.',
      usedBy: [
        { type: 'bot', botId: 'revisore' },
        { type: 'chat', chatId: 'gittana-c2' },
      ],
      memories: [{ id: 'go1', at: ago(4 * 24 * H), text: 'La lista del rifugio va per peso, non per nome.', path: `${G}/.claude/agent-memory/ordinatore/MEMORY.md` }],
      runs: [{ id: 'go-r1', at: ago(22 * H), ms: 12_000, status: 'success', by: { type: 'chat', chatId: 'gittana-c2' } }],
    },
  ],
  commands: [],
  skills: [],
  hooks: [],
  mcp: [],
  pipelines: [
    {
      id: 'riordino-rifugio',
      name: 'Lista del rifugio in ordine',
      path: `${G}/.cortex/pipelines/riordino-rifugio.yml`,
      goal: 'La lista attrezzi riordinata, senza perdere niente per strada.',
      trigger: 'quando cambia attrezzi.md',
      nodes: [
        step('ord', 'ordinatore', 'Riordina la lista', 0, 0, [{ kind: 'IN', label: 'nessuna voce tolta' }]),
        gate('g-tu', 'Va bene così?', 'HITL', 'tu', 'Controlli tu che non sia sparito niente.', 1, 0),
        step('rev', { type: 'bot', botId: 'revisore' }, 'Rilegge e propone correzioni', 2, 0),
      ],
      edges: [...chain('ord', 'g-tu', 'rev'), dare('rev', 'ord', 'la giacca sparita da «Se piove»')],
      questionsPath: `${G}/.cortex/pipelines/riordino-rifugio/questions.md`,
      questions: [{ id: 'q1', text: 'Ordine per peso o alfabetico?', default: 'Per peso, come dice la memoria dell\'ordinatore.', blocks: 'rev' }],
      current: {
        runId: 'live-rifugio',
        nodes: {
          ord: { state: 'done', by: { type: 'chat', chatId: 'gittana-c2' }, at: ago(14 * MIN) },
          'g-tu': { state: 'gate', at: ago(14 * MIN) },
        },
      },
      runs: [{ id: 'gr-r1', at: ago(26 * H), ms: 4 * MIN, status: 'success', by: { type: 'chat', chatId: 'gittana-c2' } }],
    },
  ],
}

const SYSTEMS: Record<string, System> = { cortex: cortexSystem, gittana: gittanaSystem }

const empty = (project: string): System => ({
  project,
  root: `~/wip/personal/${project}`,
  instructions: [],
  agents: [],
  commands: [],
  skills: [],
  hooks: [],
  mcp: [],
  pipelines: [],
})

/**
 * Il sistema di un progetto, con dentro anche ciò che portano i plugin installati e le pipeline accettate
 * da «Leggi con l'AI». «Usato da» si completa con le pipeline che hanno un passo dell'agente.
 */
export function systemOf(project: string, installed: Record<string, string> = {}, extra: Pipeline[] = []): System {
  const base = SYSTEMS[project] ?? empty(project)
  const plugs = PLUGINS.filter((p) => installed[p.id])
  const pipelines = [...base.pipelines, ...extra]
  const agents = [...base.agents, ...plugs.flatMap((p) => p.agents.map((a) => (a.id === 'security-auditor' ? withAuditorLinks(a) : a)))].map((a) => {
    const more = pipelines
      .filter((p) => agentsIn(p).includes(a.id) && !a.usedBy.some((u) => u.type === 'pipeline' && u.pipelineId === p.id))
      .map((p): UsedBy => ({ type: 'pipeline', pipelineId: p.id }))
    return more.length ? { ...a, usedBy: [...more, ...a.usedBy] } : a
  })
  return {
    ...base,
    agents,
    pipelines,
    skills: [...base.skills, ...plugs.flatMap((p) => p.skills)],
    commands: [...base.commands, ...plugs.flatMap((p) => p.commands)],
    mcp: [...base.mcp, ...plugs.flatMap((p) => p.mcp)],
  }
}

/** Gli agenti che hanno un passo (o un cancello, o il notaio) in una pipeline. */
export function agentsIn(p: Pipeline): string[] {
  const ids = new Set<string>()
  for (const n of p.nodes) {
    if (n.kind === 'step' && n.actor.type !== 'bot') ids.add(n.actor.agentId)
    if (n.kind === 'gate' && n.owner.type === 'agent') ids.add(n.owner.agentId)
  }
  if (p.notary) ids.add(p.notary.agentId)
  return [...ids]
}

/** Il revisore di sicurezza su cortex: lo usa la review notturna. */
const withAuditorLinks = (a: AgentDef): AgentDef => ({
  ...a,
  usedBy: [{ type: 'agent', agentId: 'orchestrator' }],
  memories: [{ id: 'sa1', at: ago(8 * 24 * H), text: 'I file in .cortex-prompts/ possono contenere percorsi, mai chiavi: segnalare se compaiono token.', path: '~/.claude/agent-memory/security-auditor/MEMORY.md' }],
  runs: [{ id: 'sa-r1', at: ago(9 * H), ms: 98_000, status: 'success', by: { type: 'schedule', label: 'review notturna · 02:00' } }],
})

export const hasSystem = (s: System) =>
  s.instructions.length + s.agents.length + s.commands.length + s.skills.length + s.hooks.length + s.mcp.length + s.pipelines.length > 0

export const marketsFor = (s: System) => MARKETS.filter((m) => m.id !== 'locale' || !!s.marketplaceFile)

export const platsOf = (s: System): Plat[] => {
  const all = new Set<Plat>()
  for (const x of [...s.instructions, ...s.agents, ...s.commands, ...s.skills, ...s.mcp]) x.plats.forEach((p) => all.add(p))
  return (['claude', 'codex', 'qwen', 'cursor'] as const).filter((p) => all.has(p))
}

/** Il file grezzo di un agente: frontmatter + corpo (Codex: TOML). */
export function rawOf(a: AgentDef): string {
  if (a.path.endsWith('.toml'))
    return `name = "${a.name}"
description = "${a.description}"
model = "${a.model}"
tools = "${a.tools.join(', ')}"
approval_policy = "${a.permission}"

instructions = """
${a.body}
"""
`
  return `---
name: ${a.name}
description: ${a.description}
model: ${a.model}
tools: ${a.tools.join(', ')}
permissionMode: ${a.permission}${a.memory ? `\nmemory: ${a.memory}` : ''}
---

${a.body}
`
}

/** Rilegge i campi principali dal file grezzo (anche modificato a mano). */
export function parseRaw(raw: string): Record<string, string> {
  const out: Record<string, string> = {}
  const fm = /^---\n([\s\S]*?)\n---/.exec(raw)
  const head = fm ? fm[1] : raw.split(/\ninstructions\s*=/)[0]
  for (const line of head.split('\n')) {
    const m = /^([A-Za-z_]+)\s*[:=]\s*"?(.*?)"?\s*$/.exec(line)
    if (m && m[2]) out[m[1]] = m[2]
  }
  return out
}

/* ---------- In esecuzione ora: il seme ---------- */

export function liveSeed(now = Date.now()): LiveRun[] {
  const base = { status: 'running' as const }
  return [
    { ...base, id: 'live-1', project: 'cortex', title: 'Prove dopo il cambio di Files.tsx', target: { type: 'agent', agentId: 'test-runner' }, by: { type: 'bot', botId: 'tester' }, startedAt: now - 6_000, ms: 40_000, outcome: 'success' },
    { ...base, id: 'live-2', project: 'cortex', title: 'Rilettura del manifesto', target: { type: 'agent', agentId: 'reviewer' }, by: { type: 'chat', chatId: 'cortex-c1' }, startedAt: now - 9_000, ms: 50_000, outcome: 'success' },
    { ...base, id: 'live-fonderia', project: 'cortex', title: 'Fonderia: cortex su Cloudflare', target: { type: 'pipeline', pipelineId: 'fonderia-cloudflare' }, by: { type: 'terminal', cmd: 'claude /fonderia "cortex su Cloudflare"' }, startedAt: now - 52 * MIN, ms: 12 * H, outcome: 'success' },
    { ...base, id: 'live-4', project: 'cortex', title: 'Piano per la scheda Agenti', target: { type: 'agent', agentId: 'planner' }, by: { type: 'agent', agentId: 'orchestrator' }, startedAt: now - 3_000, ms: 34_000, outcome: 'success' },
    { ...base, id: 'live-5', project: 'cortex', title: 'Sessione: riordina le prove', target: { type: 'session' }, by: { type: 'terminal', cmd: 'claude -p "riordina le prove"' }, startedAt: now - 2 * MIN, ms: 7 * MIN, outcome: 'success' },
    { ...base, id: 'live-rifugio', project: 'gittana', title: 'Lista del rifugio in ordine', target: { type: 'pipeline', pipelineId: 'riordino-rifugio' }, by: { type: 'chat', chatId: 'gittana-c2' }, startedAt: now - 14 * MIN, ms: 12 * H, outcome: 'success' },
  ]
}

export const runProgress = (r: LiveRun, now: number) =>
  r.status === 'running' ? Math.min(0.99, Math.max(0, (now - r.startedAt) / r.ms)) : Math.min(1, ((r.endedAt ?? r.startedAt + r.ms) - r.startedAt) / r.ms)

export function elapsed(ms: number) {
  const s = Math.max(0, Math.round(ms / 1000))
  if (s < 60) return `${s} s`
  const m = Math.floor(s / 60)
  if (m < 60) return `${m} min ${String(s % 60).padStart(2, '0')} s`
  return `${Math.floor(m / 60)} h ${m % 60} min`
}

/** Un giro finito di una sessione dal vivo, come giro passato. */
export const asPast = (r: LiveRun): PastRun => ({
  id: r.id,
  at: r.startedAt,
  ms: (r.endedAt ?? r.startedAt + r.ms) - r.startedAt,
  status: r.status === 'running' ? 'success' : r.status,
  by: r.by,
  title: r.title,
  failStep: r.failStep,
})

/* ---------- Pipeline: ordine, stato del giro, notaio ---------- */

/** I nodi in ordine di consegna (le sfide non contano). A pari merito, l'ordine del file. */
export function orderOf(p: Pipeline): PipeNode[] {
  const indeg = new Map(p.nodes.map((n) => [n.id, 0]))
  const hand = p.edges.filter((e) => e.kind === 'handoff' && indeg.has(e.from) && indeg.has(e.to))
  for (const e of hand) indeg.set(e.to, (indeg.get(e.to) ?? 0) + 1)
  const out: PipeNode[] = []
  const left = [...p.nodes]
  while (left.length) {
    const i = left.findIndex((n) => (indeg.get(n.id) ?? 0) === 0)
    const n = left.splice(i < 0 ? 0 : i, 1)[0]
    out.push(n)
    for (const e of hand) if (e.from === n.id) indeg.set(e.to, (indeg.get(e.to) ?? 1) - 1)
  }
  return out
}

/** La linea del tempo: prima ciò che è successo, in ordine di orario; poi il resto, in ordine di consegna. */
export function timelineOf(p: Pipeline, nodes: Record<string, NodeRun>): PipeNode[] {
  const ord = orderOf(p)
  const timed = ord.filter((n) => nodes[n.id]?.at !== undefined).sort((a, b) => (nodes[a.id].at ?? 0) - (nodes[b.id].at ?? 0))
  return [...timed, ...ord.filter((n) => nodes[n.id]?.at === undefined)]
}

export const predsOf = (p: Pipeline, id: string) => p.edges.filter((e) => e.kind === 'handoff' && e.to === id).map((e) => e.from)

const actorAsStarter = (a: Actor): Starter => (a.type === 'bot' ? { type: 'bot', botId: a.botId } : { type: 'agent', agentId: a.agentId })

/**
 * Lo stato del giro in corso: il seme, più i cancelli che hai deciso e le domande a cui hai risposto.
 * Un passo parte quando tutti quelli che gli consegnano sono fatti e nessuna domanda bloccante lo ferma.
 */
export function deriveRun(p: Pipeline, dec?: PipeDecisions): { nodes: Record<string, NodeRun>; questions: Question[] } {
  const questions = p.questions.map((q) => (dec?.answers[q.id] ? { ...q, answer: dec.answers[q.id].text, answeredAt: dec.answers[q.id].at } : q))
  const out: Record<string, NodeRun> = {}
  if (!p.current) return { nodes: out, questions }
  for (const n of p.nodes) out[n.id] = { ...(p.current.nodes[n.id] ?? { state: 'pending' }) }
  for (const [id, g] of Object.entries(dec?.gates ?? {}))
    if (out[id]) out[id] = { state: g.verdict === 'approved' ? 'done' : 'rejected', by: { type: 'user' }, at: g.at }
  for (const n of orderOf(p)) {
    const cur = out[n.id]
    if (cur.state !== 'pending' && cur.state !== 'blocked') continue
    const q = questions.find((x) => x.blocks === n.id && !x.answer)
    if (q) {
      out[n.id] = { state: 'blocked', note: `aspetta la risposta a ${q.id} di questions.md` }
      continue
    }
    const ps = predsOf(p, n.id)
    if (ps.length && ps.every((id) => out[id]?.state === 'done')) {
      const at = Math.max(...ps.map((id) => out[id].at ?? 0))
      if (n.kind === 'gate')
        out[n.id] = n.owner.type === 'user' ? { state: 'gate', at } : { state: 'running', by: { type: 'agent', agentId: n.owner.agentId }, at, note: n.command ? `$ ${n.command}` : undefined }
      else out[n.id] = { state: 'running', by: actorAsStarter(n.actor), at }
    } else if (ps.some((id) => out[id]?.state === 'rejected')) out[n.id] = { state: 'blocked', note: 'un cancello prima di lui è stato respinto' }
    else out[n.id] = { state: 'pending' }
  }
  return { nodes: out, questions }
}

/** Gli stati di un giro passato, ricostruiti dall'esito. */
export function pastStates(p: Pipeline, r: PastRun): Record<string, NodeRun> {
  const ord = orderOf(p)
  const fail = r.failNode ? ord.findIndex((n) => n.id === r.failNode) : -1
  const out: Record<string, NodeRun> = {}
  ord.forEach((n, i) => {
    if (r.status === 'success') out[n.id] = { state: 'done' }
    else if (r.status === 'failed' && fail >= 0) out[n.id] = i < fail ? { state: 'done' } : i === fail ? { state: 'blocked', note: 'il giro si è fermato qui' } : { state: 'pending' }
    else out[n.id] = i === 0 ? { state: 'done' } : { state: 'pending' }
  })
  return out
}

export const progressOf = (p: Pipeline, nodes: Record<string, NodeRun>) => (p.nodes.length ? p.nodes.filter((n) => nodes[n.id]?.state === 'done').length / p.nodes.length : 0)

/** Un hash finto ma stabile (FNV-1a, due giri): basta per far vedere la catena. */
function fnv(s: string, seed = 0x811c9dc5) {
  let h = seed
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i)
    h = Math.imul(h, 0x01000193)
  }
  return (h >>> 0).toString(16).padStart(8, '0')
}

/** Il registro del notaio: ogni voce porta l'hash della precedente. */
export function seal(entries: NotaryEntry[]): SealedEntry[] {
  let prev = '000000000000'
  return entries.map((e) => {
    const body = `${prev}|${e.kind}|${e.nodeId ?? ''}|${e.verdict ?? ''}|${e.text}`
    const hash = (fnv(body) + fnv(body, 0x01000193)).slice(0, 12)
    const sealed = { ...e, hash, prev }
    prev = hash
    return sealed
  })
}

/* ---------- Modifica in memoria di una pipeline proposta ---------- */

/** Toglie un nodo e ricuce le consegne: chi gli consegnava ora consegna a chi lui consegnava. */
export function withoutNode(p: Pipeline, id: string): Pipeline {
  const ins = p.edges.filter((e) => e.kind === 'handoff' && e.to === id).map((e) => e.from)
  const outs = p.edges.filter((e) => e.kind === 'handoff' && e.from === id).map((e) => e.to)
  const kept = p.edges.filter((e) => e.from !== id && e.to !== id)
  const stitched = ins.flatMap((a) => outs.map((b): PipeEdge => ({ from: a, to: b, kind: 'handoff' }))).filter((e) => !kept.some((k) => k.kind === 'handoff' && k.from === e.from && k.to === e.to))
  return { ...p, nodes: p.nodes.filter((n) => n.id !== id), edges: [...kept, ...stitched], questions: p.questions.filter((q) => q.blocks !== id) }
}

/** Aggiunge in coda un passo di un agente, dopo l'ultimo nodo. */
export function withStep(p: Pipeline, agentId: string, role: string): Pipeline {
  const ord = orderOf(p)
  const last = ord[ord.length - 1]
  let id = `passo-${agentId.toLowerCase()}`
  for (let i = 2; p.nodes.some((n) => n.id === id); i++) id = `passo-${agentId.toLowerCase()}-${i}`
  const free = (c: number, r: number) => c >= 0 && r >= 0 && !p.nodes.some((n) => n.col === c && n.row === r)
  const maxCol = Math.max(0, ...p.nodes.map((n) => n.col))
  const spots: [number, number][] = last ? [[last.col + 1, last.row], [last.col - 1, last.row], [last.col, last.row + 1], [maxCol + 1, last.row]] : [[0, 0]]
  const [col, row] = spots.find(([c, r]) => free(c, r)) ?? [maxCol + 1, 0]
  return { ...p, nodes: [...p.nodes, step(id, agentId, role, col, row)], edges: last ? [...p.edges, hand(last.id, id)] : p.edges }
}

/* ---------- «Leggi con l'AI»: una lettura finta di ciò che c'è nel mock ---------- */

export type Inventory = { id: string; name: string; origin: string; role: string; data: string; tools: string; trigger: string; output: string }
export type Reading = { read: string[]; inventory: Inventory[]; proposal?: Pipeline; weaknesses: string[]; note: string }

const HINTS: Record<string, { data: string; trigger: string; output: string }> = {
  reviewer: { data: 'il diff, CLAUDE.md, la sua memoria di progetto', trigger: 'bot Revisore, /review, review notturna, orchestrator', output: 'segnalazioni con file e riga, su file' },
  'test-runner': { data: 'i file toccati, i log delle prove', trigger: 'bot Tester, review notturna', output: 'esito delle prove e la correzione più piccola' },
  planner: { data: 'la richiesta e il codice', trigger: 'orchestrator, una chat', output: 'piano in passi, con le righe stimate' },
  orchestrator: { data: 'il piano e i Lavori', trigger: 'da terminale, bot Indicizzatore', output: 'chiamate a planner, implementer e reviewer' },
  'doc-writer': { data: 'il diff e il README', trigger: 'bot Documentarista', output: 'README e commenti aggiornati' },
  traduttore: { data: 'le pagine del README', trigger: 'bot Traduttore', output: 'le pagine in inglese' },
  'security-auditor': { data: 'il diff', trigger: 'review notturna, /audit', output: 'segnalazioni di sicurezza, senza correzioni' },
  ordinatore: { data: 'liste e percorsi', trigger: 'bot Revisore, una chat', output: 'la stessa lista, in ordine' },
  AIPlanner: { data: 'obiettivo e vincoli', trigger: '/fonderia', output: 'piano, spec.md, questions.md' },
  AIEngineer: { data: 'il piano approvato, la spec', trigger: 'dopo il validatore', output: 'codice e schema dell\'architettura' },
  AIInformationArchitect: { data: 'lo schema di AIEngineer', trigger: 'consegna di AIEngineer', output: 'docs/dati.md' },
  AIUxer: { data: 'il modello dei dati', trigger: 'consegna di AIInformationArchitect', output: 'flussi e testi in src/ui/' },
  AICyberSec: { data: 'piano e codice', trigger: 'consegna di AIEngineer', output: 'sfide con bersaglio, rischio e prova' },
  AIAgentOps: { data: 'codice e configurazione', trigger: 'dopo i cancelli di sicurezza e flussi', output: 'ambiente di prova, deploy simulato' },
  AIFinOps: { data: 'l\'architettura e i prezzi (finti)', trigger: 'dopo il deploy di prova', output: 'costo per utente, sfide sul budget' },
  AIGreenOps: { data: 'l\'architettura', trigger: 'nessuno, per ora', output: 'sfide sugli sprechi' },
  AINotary: { data: 'ogni passo, cancello e richiesta', trigger: 'sempre, a lato', output: 'registro con hash incatenati' },
}

function inventoryOf(sys: System): Inventory[] {
  return sys.agents.map((a) => {
    const h = HINTS[a.id]
    const trig = a.usedBy.length ? `${a.usedBy.length} fonti: ${[...new Set(a.usedBy.map((u) => u.type))].join(', ')}` : 'nessuno lo chiama'
    return {
      id: a.id,
      name: a.name,
      origin: a.plugin ? `plugin ${a.plugin}` : a.path.replace(sys.root + '/', ''),
      role: a.description,
      data: h?.data ?? 'i file del repo',
      tools: a.tools.join(', '),
      trigger: h?.trigger ?? trig,
      output: h?.output ?? 'testo in chat',
    }
  })
}

export function readWithAI(sys: System): Reading {
  const has = (id: string) => sys.agents.some((a) => a.id === id)
  const plugins = [...new Set(sys.agents.filter((a) => a.plugin).map((a) => `plugin ${a.plugin}`))]
  const scripts = sys.hooks.map((h) => h.command.split(' ')[0]).filter((c) => c.startsWith('scripts/'))
  const read = [
    ...sys.instructions.map((i) => i.path.replace(sys.root + '/', '')),
    ...sys.agents.filter((a) => !a.plugin).map((a) => a.path.replace(sys.root + '/', '')),
    ...plugins,
    ...sys.commands.filter((c) => !c.plugin).map((c) => c.path.replace(sys.root + '/', '')),
    ...scripts,
    ...sys.pipelines.map((p) => p.path.replace(sys.root + '/', '')),
  ]
  const inventory = inventoryOf(sys)
  const weaknesses: string[] = []
  let proposal: Pipeline | undefined
  let note = ''

  if (!sys.agents.length) {
    return {
      read,
      inventory,
      weaknesses,
      note: 'Qui non ci sono agenti, plugin né script da leggere. Non invento una pipeline dal nulla: aggiungi un agente in .claude/agents/ o installa ai-native dal Marketplace, poi rileggi.',
    }
  }

  if (sys.project === 'cortex') {
    const nodes: PipeNode[] = [
      step('plan', 'planner', 'Piano e stima delle righe', 0, 0),
      gate('g-piano', 'Il piano ti torna?', 'HITL', 'tu', 'Sotto le 2.000 righe: un implementer per pezzo. Decidi tu.', 1, 0),
      step('orc', 'orchestrator', 'Un implementer per pezzo coerente', 2, 0),
      step('test', 'test-runner', 'Prove del pezzo toccato', 3, 0, [{ kind: 'ON', label: 'nessuna prova disattivata' }]),
      step('rev', 'reviewer', 'Revisione avversariale del diff finito', 4, 0),
      gate('g-build', 'Build verde', 'COMMAND', { type: 'agent', agentId: 'test-runner' }, 'Passa se il comando esce 0.', 5, 0, 'npm run build'),
      step('doc', 'doc-writer', 'README e commenti', 5, 2),
      step('tr', 'traduttore', 'Le pagine in inglese', 4, 2),
    ]
    const edges: PipeEdge[] = [...chain('plan', 'g-piano', 'orc', 'test', 'rev', 'g-build', 'doc', 'tr'), dare('rev', 'plan', 'pezzo più grande del piano')]
    if (has('security-auditor')) {
      nodes.push(step('aud', 'security-auditor', 'Sfida il diff: segreti e permessi', 3, 1))
      edges.push(hand('orc', 'aud'), hand('aud', 'g-build'), dare('aud', 'rev', 'segreti nel diff'))
    }
    proposal = {
      id: 'dal-piano-al-commit',
      name: 'Dal piano alla build verde',
      path: `${sys.root}/.cortex/pipelines/dal-piano-al-commit.yml`,
      goal: 'Una richiesta diventa piano, codice, prove, revisione e documentazione, con te a un cancello solo.',
      trigger: 'a mano, da una chat o da un Lavoro',
      nodes,
      edges,
      questionsPath: `${sys.root}/.cortex/pipelines/dal-piano-al-commit/questions.md`,
      questions: [{ id: 'q1', text: 'Il commit lo fa la pipeline o lo lasci a te?', default: 'Lo lascio a te: la pipeline si ferma alla build verde.', blocks: 'doc' }],
      notary: has('AINotary') ? { agentId: 'AINotary', path: `${sys.root}/.notary/dal-piano-al-commit.log`, entries: [] } : undefined,
      runs: [],
      proposed: true,
    }
    note = 'La Fonderia è già tra le pipeline. Dagli agenti del progetto deduco un\'altra cooperazione: dal piano alla build verde.'
    if (sys.mcp.some((m) => m.status === 'error')) weaknesses.push('Il server MCP xcode-build è in errore: test-runner può lanciare solo `npm run build`, non CortexTests.')
    weaknesses.push('doc-writer (Codex) e traduttore (Qwen) non ricevono consegne da nessuno: li ho messi in coda, dopo la build.')
    weaknesses.push('planner lavora in modalità plan ma nessuno lo valida: ho aggiunto un cancello HITL subito dopo.')
    weaknesses.push('orchestrator ha `Task` senza limiti: può chiamare sotto-agenti che non sono dichiarati da nessuna parte.')
    if (has('AIGreenOps')) weaknesses.push('AIGreenOps è installato ma nessuna pipeline lo usa: nessuno sfida i Durable Object sempre accesi della Fonderia.')
    if (sys.pipelines.some((p) => !p.notary)) weaknesses.push('La Review notturna non ha un notaio: i suoi passi non lasciano una traccia incatenata.')
    if (sys.hooks.some((h) => h.command.includes('blocca-push'))) weaknesses.push('L\'hook blocca-push copre Bash, ma non il server MCP github (commenta_pr, crea_issue).')
    if (!has('security-auditor')) weaknesses.push('Nessun revisore di sicurezza: senza revisione-sicurezza nessuno sfida il reviewer.')
  } else if (sys.project === 'gittana') {
    proposal = {
      id: 'ordine-verificato',
      name: 'Lista in ordine, verificata',
      path: `${sys.root}/.cortex/pipelines/ordine-verificato.yml`,
      goal: 'L\'ordinatore riordina, le prove dicono se è sparito qualcosa, il Revisore rilegge.',
      trigger: 'quando cambia una lista',
      nodes: [
        step('ord', 'ordinatore', 'Riordina, non riscrive', 0, 0, [{ kind: 'IN', label: 'ordine scelto in CLAUDE.md' }]),
        gate('g-test', 'Prove verdi', 'COMMAND', { type: 'agent', agentId: 'ordinatore' }, 'Passa se il comando esce 0.', 1, 0, 'npm test'),
        step('rev', { type: 'bot', botId: 'revisore' }, 'Rilegge la lista', 2, 0),
      ],
      edges: chain('ord', 'g-test', 'rev'),
      questionsPath: `${sys.root}/.cortex/pipelines/ordine-verificato/questions.md`,
      questions: [{ id: 'q1', text: 'Vince CLAUDE.md (alfabetico) o la memoria dell\'ordinatore (per peso)?', default: 'La memoria: per peso.', blocks: 'ord' }],
      runs: [],
      proposed: true,
    }
    note = 'Un agente solo e un bot: la cooperazione possibile è piccola.'
    weaknesses.push('Un agente solo: nessuno può sfidarlo, a parte il bot Revisore.')
    weaknesses.push('CLAUDE.md dice ordine alfabetico, la memoria dell\'ordinatore dice per peso: le regole si contraddicono.')
    weaknesses.push('Nessun notaio: AINotary sta nel plugin ai-native, che qui non è installato.')
  } else {
    const ids = sys.agents.slice(0, 5).map((a) => a.id)
    const nodes = ids.map((id, i) => step(`p${i}`, id, sys.agents[i].description, i, 0))
    nodes.push(gate('g-fine', 'Va bene così?', 'HITL', 'tu', 'Decidi tu alla fine.', ids.length, 0))
    proposal = {
      id: 'catena-dedotta',
      name: 'Catena dedotta',
      path: `${sys.root}/.cortex/pipelines/catena-dedotta.yml`,
      goal: 'Gli agenti trovati, in fila, con un cancello alla fine.',
      trigger: 'a mano',
      nodes,
      edges: chain(...nodes.map((n) => n.id)),
      questions: [],
      runs: [],
      proposed: true,
    }
    note = 'Non so come cooperano: li metto in fila, nell\'ordine del file.'
    weaknesses.push('Nessuna sfida: ogni agente si fida di quello prima.')
  }
  return { read, inventory, proposal, weaknesses, note }
}
