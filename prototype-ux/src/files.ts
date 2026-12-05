// File finti dei progetti. Contenuti interamente di fantasia; nessun file binario.
// I `.md` non stanno qui: sono le note dello store (modificabili), collocate nell'albero dal loro `path`.

import { botIdOf, type Bot, type Note } from './data'
import { configText, logFiles, memoryText } from './fleet'

export type Lang = 'ts' | 'swift' | 'json'
export type FileKind = 'md' | 'code' | 'json' | 'image'

type StaticFile = {
  path: string
  lang?: Lang
  content?: string
  image?: { w: number; h: number }
  /** File grande: si mostra subito solo l'inizio, generato al volo. */
  big?: { bytes: number; lines: number; head: () => string }
}

/** I file speciali della cartella di un bot: si aprono nella loro vista (SOUL con la cronologia, il modulo…). */
export type Special = 'soul' | 'memory' | 'config' | 'log'

export type FileEntry = {
  path: string
  name: string
  kind: FileKind
  bytes: number
  special?: Special
  lang?: Lang
  noteId?: string
  title?: string
  content?: string
  image?: { w: number; h: number }
  big?: StaticFile['big']
}

/* ---------- Il file grande: l'inizio si genera una volta, all'istante ---------- */

const AIUOLE = ['nord', 'sud', 'ombra', 'sole', 'serra']
const PAROLE = ['lorem', 'ipsum', 'dolor', 'sit', 'amet', 'tempor', 'magna', 'aliqua']
export const BIG_HEAD_LINES = 300

let bigHead: string | undefined
function registroHead() {
  if (bigHead) return bigHead
  const rows: string[] = ['[']
  for (let i = 1; rows.length < BIG_HEAD_LINES - 1; i++) {
    const id = String(i).padStart(5, '0')
    const d = String((i % 28) + 1).padStart(2, '0')
    rows.push(
      `  { "id": ${i}, "seme": "${PAROLE[i % 8]}-${id}", "aiuola": "${AIUOLE[i % 5]}", "annaffiato": "2026-03-${d}", "germogliato": ${i % 3 !== 0}, "altezza_cm": ${((i * 7) % 90) / 10} },`,
    )
  }
  rows.push('  …')
  bigHead = rows.join('\n')
  return bigHead
}

/* ---------- Contenuti ---------- */

const STATIC: Record<string, StaticFile[]> = {
  cortex: [
    {
      path: 'src/app/Giardino.swift',
      lang: 'swift',
      content: `import Foundation

/// Il giardino tiene le aiuole e sa quale è in cima. Codice finto.
struct Giardino {
    var aiuole: [Aiuola] = []
    let nome: String

    init(nome: String = "Giardino lorem") {
        self.nome = nome
    }

    /// Le aiuole annaffiate di recente vengono prima.
    func inCima(limite: Int = 3) -> [Aiuola] {
        aiuole
            .sorted { $0.ultimaVolta > $1.ultimaVolta }
            .prefix(limite)
            .map { $0 }
    }

    mutating func pianta(_ idea: String, in nome: String) {
        guard let i = aiuole.firstIndex(where: { $0.nome == nome }) else {
            aiuole.append(Aiuola(nome: nome, idee: [idea]))
            return
        }
        aiuole[i].idee.append(idea)
    }
}
`,
    },
    {
      path: 'src/app/Aiuola.swift',
      lang: 'swift',
      content: `import Foundation

/// Un gruppo di idee che crescono insieme. Codice finto.
struct Aiuola: Identifiable, Hashable {
    let id = UUID()
    var nome: String
    var idee: [String]
    var ultimaVolta = Date()

    var incolta: Bool { idee.isEmpty }

    // Più di sette giorni senz'acqua: l'annaffiatoio la rimette in cima.
    func dimenticata(oggi: Date = .now) -> Bool {
        oggi.timeIntervalSince(ultimaVolta) > 7 * 86_400
    }
}
`,
    },
    {
      path: 'src/web/annaffiatoio.ts',
      lang: 'ts',
      content: `// L'annaffiatoio: rimette in circolo le note dimenticate. Codice finto.
import { giorniFa } from './util/tempo'

export interface Nota {
  id: string
  titolo: string
  toccata: number
}

const SOGLIA_GIORNI = 7

/** Le note ferme da più di una settimana, dalla più vecchia. */
export function daAnnaffiare(note: Nota[], oggi = Date.now()): Nota[] {
  return note
    .filter((n) => giorniFa(n.toccata, oggi) > SOGLIA_GIORNI)
    .sort((a, b) => a.toccata - b.toccata)
}

export async function giro(note: Nota[]): Promise<string> {
  const secche = daAnnaffiare(note)
  if (secche.length === 0) return 'Tutto annaffiato, lorem ipsum.'
  return \`Da rivedere: \${secche.map((n) => n.titolo).join(', ')}\`
}
`,
    },
    {
      path: 'src/web/panchina.ts',
      lang: 'ts',
      content: `// La panchina: il posto dove ci si ferma a decidere. Codice finto.
export type Decisione = { titolo: string; stato: 'aperta' | 'presa'; quando?: string }

export class Panchina {
  private decisioni: Decisione[] = []

  siedi(titolo: string): Decisione {
    const d: Decisione = { titolo, stato: 'aperta' }
    this.decisioni.push(d)
    return d
  }

  decidi(titolo: string, quando = new Date().toISOString()) {
    const d = this.decisioni.find((x) => x.titolo === titolo)
    if (d) Object.assign(d, { stato: 'presa', quando })
    return d ?? null
  }

  get aperte() {
    return this.decisioni.filter((d) => d.stato === 'aperta').length
  }
}
`,
    },
    {
      path: 'src/web/util/tempo.ts',
      lang: 'ts',
      content: `// Piccole utilità sul tempo. Codice finto.
const GIORNO = 86_400_000

export const giorniFa = (t: number, oggi = Date.now()) => Math.floor((oggi - t) / GIORNO)

export function etichetta(t: number): string {
  const g = giorniFa(t)
  if (g <= 0) return 'oggi'
  if (g === 1) return 'ieri'
  return \`\${g} giorni fa\`
}
`,
    },
    {
      path: 'config/impostazioni.json',
      lang: 'json',
      content: `{
  "nome": "giardino-lorem",
  "versione": "0.0.1",
  "annaffiatoio": {
    "attivo": true,
    "ora": "07:30",
    "sogliaGiorni": 7
  },
  "aiuole": ["nord", "sud", "ombra", "sole", "serra"],
  "panchina": { "posti": 3, "coperta": false },
  "note": null
}
`,
    },
    {
      path: 'data/registro-semi.json',
      lang: 'json',
      big: { bytes: 2_202_009, lines: 18_412, head: registroHead },
    },
    { path: 'assets/logo-fittizio.png', image: { w: 512, h: 512 } },
    { path: 'assets/schizzo-cassetto.jpg', image: { w: 1600, h: 1000 } },
  ],
  gittana: [
    {
      path: 'percorsi/anello-lorem.json',
      lang: 'json',
      content: `{
  "nome": "Anello lorem",
  "km": 11.4,
  "dislivello": 620,
  "tappe": ["fontana", "colle ipsum", "rifugio dolor"],
  "acqua": true
}
`,
    },
    {
      path: 'src/sentieri.ts',
      lang: 'ts',
      content: `// Ordina i sentieri per fatica. Codice finto.
export type Sentiero = { nome: string; km: number; dislivello: number }

export const fatica = (s: Sentiero) => s.km + s.dislivello / 100

export function perFatica(lista: Sentiero[]) {
  return [...lista].sort((a, b) => fatica(a) - fatica(b))
}
`,
    },
    { path: 'foto/cima.jpg', image: { w: 1200, h: 800 } },
  ],
  finance: [
    {
      path: 'fogli/budget-finto.json',
      lang: 'json',
      content: `{
  "mese": "lorem",
  "voci": [
    { "nome": "barattolo dei centesimi", "importo": 0 },
    { "nome": "salvadanaio", "importo": 0 }
  ],
  "nota": "nessun numero qui è vero"
}
`,
    },
    {
      path: 'script/somma.ts',
      lang: 'ts',
      content: `// Somma le voci di un foglio finto.
type Voce = { nome: string; importo: number }

export const somma = (voci: Voce[]) => voci.reduce((t, v) => t + v.importo, 0)
`,
    },
  ],
}

const enc = new TextEncoder()
const baseName = (p: string) => p.slice(p.lastIndexOf('/') + 1)

/** La cartella di un bot: SOUL.md, MEMORY.md, bot.json, istruzioni/ e registro/. Si rigenera dallo stato. */
function botFiles(bot: Bot, notes: Note[], projects: { id: string }[]): FileEntry[] {
  const md = (path: string, body: string, special: Special, title?: string): FileEntry => ({
    path,
    name: baseName(path),
    kind: 'md',
    bytes: enc.encode(body).length,
    special,
    content: body,
    title,
  })
  const cfg = configText(bot, projects)
  return [
    md('SOUL.md', bot.soul, 'soul', 'Anima'),
    md('MEMORY.md', memoryText(bot), 'memory', 'Memoria'),
    { path: 'bot.json', name: 'bot.json', kind: 'json' as const, lang: 'json' as const, bytes: enc.encode(cfg).length, special: 'config' as const, content: cfg, title: 'Impostazioni bot' },
    ...logFiles(bot).map((f) => md(f.path, f.body, 'log')),
    ...notes
      .filter((n) => n.project === `bot:${bot.id}`)
      .map((n) => ({ path: n.path, name: baseName(n.path), kind: 'md' as const, bytes: enc.encode(n.body).length, noteId: n.id, title: n.title })),
  ].sort((a, b) => a.path.localeCompare(b.path))
}

/** Tutti i file del progetto (o della cartella del bot): note (`.md`) + file statici, in ordine di percorso. */
export function projectFiles(project: string, notes: Note[], bots: Bot[] = [], projects: { id: string }[] = []): FileEntry[] {
  const botId = botIdOf(project)
  if (botId) {
    const bot = bots.find((b) => b.id === botId)
    return bot ? botFiles(bot, notes, projects) : []
  }
  const md: FileEntry[] = notes
    .filter((n) => n.project === project)
    .map((n) => ({ path: n.path, name: baseName(n.path), kind: 'md', bytes: enc.encode(n.body).length, noteId: n.id, title: n.title }))
  const rest: FileEntry[] = (STATIC[project] ?? []).map((f) => ({
    path: f.path,
    name: baseName(f.path),
    kind: f.image ? 'image' : f.lang === 'json' ? 'json' : 'code',
    // Le immagini non esistono: una dimensione plausibile basta per l'etichetta.
    bytes: f.big?.bytes ?? (f.image ? Math.round(f.image.w * f.image.h * 0.18) : enc.encode(f.content ?? '').length),
    lang: f.lang,
    content: f.content,
    image: f.image,
    big: f.big,
  }))
  return [...md, ...rest].sort((a, b) => a.path.localeCompare(b.path))
}

export const recentSeed: Record<string, string[]> = {
  cortex: ['notes/glossario-lorem.md', 'src/web/annaffiatoio.ts', 'config/impostazioni.json'],
}

const nf1 = new Intl.NumberFormat('it-IT', { maximumFractionDigits: 1 })
export const fmtInt = (n: number) => n.toLocaleString('it-IT')

export function fmtBytes(b: number) {
  if (b < 1024) return `${b} B`
  if (b < 1024 * 1024) return `${nf1.format(b / 1024)} kB`
  return `${nf1.format(b / (1024 * 1024))} MB`
}

/* ---------- Albero ---------- */

export type Dir = { name: string; path: string; dirs: Dir[]; files: FileEntry[] }

export function buildTree(entries: FileEntry[]): Dir {
  const root: Dir = { name: '', path: '', dirs: [], files: [] }
  for (const e of entries) {
    const parts = e.path.split('/')
    let d = root
    for (let i = 0; i < parts.length - 1; i++) {
      const path = parts.slice(0, i + 1).join('/')
      let next = d.dirs.find((x) => x.path === path)
      if (!next) {
        next = { name: parts[i], path, dirs: [], files: [] }
        d.dirs.push(next)
      }
      d = next
    }
    d.files.push(e)
  }
  const sort = (d: Dir) => {
    d.dirs.sort((a, b) => a.name.localeCompare(b.name))
    d.files.sort((a, b) => a.name.localeCompare(b.name))
    d.dirs.forEach(sort)
  }
  sort(root)
  return root
}

/** Le cartelle che contengono `path` (esclusa la radice). */
export function ancestors(path: string) {
  const parts = path.split('/')
  return parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join('/'))
}

/* ---------- Ricerca fuzzy, minima ---------- */

const SEP = /[/\-_. ]/

/** Sottosequenza con premi per lettere consecutive e inizi di parola. `null` se non combacia. */
export function fuzzy(query: string, text: string): { score: number; idx: number[] } | null {
  const q = query.toLowerCase().replace(/\s+/g, '')
  if (!q) return { score: 0, idx: [] }
  const t = text.toLowerCase()
  const idx: number[] = []
  let score = 0
  let ti = 0
  for (const ch of q) {
    const at = t.indexOf(ch, ti)
    if (at < 0) return null
    const prev = idx.at(-1)
    score += 1
    if (prev !== undefined && at === prev + 1) score += 5
    if (at === 0 || SEP.test(t[at - 1])) score += 4
    idx.push(at)
    ti = at + 1
  }
  // Premio se le lettere cadono nel nome del file, piccola penalità per i percorsi lunghi.
  const nameStart = t.lastIndexOf('/') + 1
  score += idx.filter((i) => i >= nameStart).length * 2 - t.length * 0.05
  if (idx.includes(nameStart)) score += 6
  return { score, idx }
}

export type Ranked = { entry: FileEntry; idx: number[]; score: number }

/** Classifica i file per percorso o, per le note, anche per titolo. */
export function rank(query: string, entries: FileEntry[], max = 12): Ranked[] {
  const out: Ranked[] = []
  for (const entry of entries) {
    const byPath = fuzzy(query, entry.path)
    const byTitle = entry.title ? fuzzy(query, entry.title) : null
    if (!byPath && !byTitle) continue
    const best = byPath && (!byTitle || byPath.score >= byTitle.score - 1) ? byPath : null
    out.push({ entry, idx: best?.idx ?? [], score: best?.score ?? byTitle!.score })
  }
  return out.sort((a, b) => b.score - a.score).slice(0, max)
}
