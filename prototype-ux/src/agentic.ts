// Il sistema agentico «trovato» in una cartella. Tutto inventato: nessuna cartella vera viene letta.
// I percorsi sono finti e servono solo a far vedere da dove verrebbe ogni cosa.

export type Plat = 'claude' | 'codex' | 'qwen' | 'cursor'

/** Chi ha avviato qualcosa: un bot, una chat, tu da terminale, un orario, un push, un altro agente. */
export type Starter =
  | { type: 'bot'; botId: string }
  | { type: 'chat'; chatId: string }
  | { type: 'terminal'; cmd: string }
  | { type: 'schedule'; label: string }
  | { type: 'ci'; label: string }
  | { type: 'agent'; agentId: string }

export type RunStatus = 'running' | 'success' | 'failed' | 'stopped'

/** Un giro passato di un agente o di una pipeline. `failStep`: il passo dove si è fermata. */
export type PastRun = { id: string; at: number; ms: number; status: Exclude<RunStatus, 'running'>; by: Starter; title?: string; failStep?: number }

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
export type Pipeline = {
  id: string
  name: string
  kind: 'github' | 'cortex'
  path: string
  trigger: string
  steps: string[]
  runs: PastRun[]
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
}

export type MarketId = 'ufficiale' | 'team' | 'locale'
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
]

export const pluginById = (id?: string) => PLUGINS.find((p) => p.id === id)

/** Cosa è installato all'avvio, per progetto (versione installata). */
export const installedSeed: Record<string, Record<string, string>> = {
  cortex: { 'design-kit': '1.4.0', 'revisione-sicurezza': '0.9.2', 'note-cortex': '0.1.0' },
  gittana: {},
  finance: {},
}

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
      id: 'ci',
      name: 'CI',
      kind: 'github',
      path: `${C}/.github/workflows/ci.yml`,
      trigger: 'push e pull request su main e ux-*',
      steps: ['Checkout', 'Xcode 17', 'Build', 'Test', 'Artefatti'],
      runs: [
        { id: 'ci-r1', at: ago(70 * MIN), ms: 312_000, status: 'success', by: { type: 'ci', label: 'push su ux-prototipo · de8befb' } },
        { id: 'ci-r2', at: ago(5 * H), ms: 288_000, status: 'failed', failStep: 3, by: { type: 'ci', label: 'push su ux-prototipo · d1e25d5' } },
        { id: 'ci-r3', at: ago(26 * H), ms: 301_000, status: 'success', by: { type: 'ci', label: 'pull request #12' } },
      ],
    },
    {
      id: 'prototipo',
      name: 'Build prototipo',
      kind: 'github',
      path: `${C}/.github/workflows/prototipo.yml`,
      trigger: 'push che tocca prototype-ux/**',
      steps: ['Checkout', 'npm ci', 'tsc', 'vite build'],
      runs: [
        { id: 'pr-r1', at: ago(70 * MIN), ms: 48_000, status: 'success', by: { type: 'ci', label: 'push su ux-prototipo · de8befb' } },
        { id: 'pr-r2', at: ago(5 * H), ms: 51_000, status: 'success', by: { type: 'ci', label: 'push su ux-prototipo · d1e25d5' } },
      ],
    },
    {
      id: 'review-notturna',
      name: 'Review notturna',
      kind: 'cortex',
      path: `${C}/.cortex/pipelines/review-notturna.yml`,
      trigger: 'ogni notte alle 02:00',
      steps: ['Diff del giorno', 'test-runner', 'reviewer', 'security-auditor', 'Riepilogo in Attenzioni'],
      runs: [
        { id: 'rn-r1', at: ago(9 * H), ms: 640_000, status: 'success', by: { type: 'schedule', label: 'ogni notte · 02:00' } },
        { id: 'rn-r2', at: ago(33 * H), ms: 702_000, status: 'failed', failStep: 3, by: { type: 'schedule', label: 'ogni notte · 02:00' } },
        { id: 'rn-r3', at: ago(57 * H), ms: 655_000, status: 'success', by: { type: 'schedule', label: 'ogni notte · 02:00' } },
      ],
    },
    {
      id: 'indice-orario',
      name: 'Indice delle note',
      kind: 'cortex',
      path: `${C}/.cortex/pipelines/indice-orario.yml`,
      trigger: 'ogni ora, ai :00',
      steps: ['Note cambiate', 'Indicizza', 'Aggiorna l\'indice'],
      runs: [
        { id: 'io-r1', at: ago(60 * MIN), ms: 31_000, status: 'success', by: { type: 'schedule', label: 'ogni ora · :00' } },
        { id: 'io-r2', at: ago(2 * H), ms: 29_000, status: 'success', by: { type: 'schedule', label: 'ogni ora · :00' } },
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
      id: 'test',
      name: 'Test',
      kind: 'github',
      path: `${G}/.github/workflows/test.yml`,
      trigger: 'pull request',
      steps: ['Checkout', 'Node 22', 'npm test'],
      runs: [{ id: 'gt-r1', at: ago(26 * H), ms: 44_000, status: 'success', by: { type: 'ci', label: 'pull request #13' } }],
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

/** Il sistema di un progetto, con dentro anche ciò che portano i plugin installati. */
export function systemOf(project: string, installed: Record<string, string> = {}): System {
  const base = SYSTEMS[project] ?? empty(project)
  const plugs = PLUGINS.filter((p) => installed[p.id])
  return {
    ...base,
    agents: [...base.agents, ...plugs.flatMap((p) => p.agents.map((a) => (a.id === 'security-auditor' ? withAuditorLinks(a) : a)))],
    skills: [...base.skills, ...plugs.flatMap((p) => p.skills)],
    commands: [...base.commands, ...plugs.flatMap((p) => p.commands)],
    mcp: [...base.mcp, ...plugs.flatMap((p) => p.mcp)],
  }
}

/** Il revisore di sicurezza su cortex: lo usa la review notturna. */
const withAuditorLinks = (a: AgentDef): AgentDef => ({
  ...a,
  usedBy: [{ type: 'pipeline', pipelineId: 'review-notturna' }, { type: 'agent', agentId: 'orchestrator' }],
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
    { ...base, id: 'live-3', project: 'cortex', title: 'CI · push su ux-prototipo', target: { type: 'pipeline', pipelineId: 'ci' }, by: { type: 'ci', label: 'push su ux-prototipo · 7c41e0a' }, startedAt: now - 14_000, ms: 58_000, outcome: 'failed', failStep: 3 },
    { ...base, id: 'live-4', project: 'cortex', title: 'Piano per la scheda Agenti', target: { type: 'agent', agentId: 'planner' }, by: { type: 'agent', agentId: 'orchestrator' }, startedAt: now - 3_000, ms: 34_000, outcome: 'success' },
    { ...base, id: 'live-5', project: 'cortex', title: 'Sessione: riordina le prove', target: { type: 'session' }, by: { type: 'terminal', cmd: 'claude -p "riordina le prove"' }, startedAt: now - 2 * MIN, ms: 7 * MIN, outcome: 'success' },
    { ...base, id: 'live-6', project: 'cortex', title: 'Indice delle note', target: { type: 'pipeline', pipelineId: 'indice-orario' }, by: { type: 'schedule', label: 'ogni ora · :00' }, startedAt: now - 4_000, ms: 31_000, outcome: 'success' },
    { ...base, id: 'live-7', project: 'gittana', title: 'Test · pull request #14', target: { type: 'pipeline', pipelineId: 'test' }, by: { type: 'ci', label: 'pull request #14' }, startedAt: now - 5_000, ms: 44_000, outcome: 'success' },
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
