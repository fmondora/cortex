#!/usr/bin/env node
// T13b: the code speaks English. Scans the comments (and doc comments) of tauri/src, tauri/src-tauri
// (src, tests, Cargo.toml, build.rs) and tauri/scripts, the names of Rust functions and of vitest tests,
// and the messages the scripts print, and fails on anything that looks Italian.
// T13c: the docs too (tauri/README.md, PARITA.md, UI.md, docs/**/*.md): their prose, the comments of
// their shell blocks, and the links between them (files and #anchors must resolve).
//
// Looks Italian: an accented Italian letter, an elision («l'agente») or a common Italian word that is
// not an English word. Not checked: code spans in backticks (they name code, files or stored values)
// and the compatibility names in ALLOW (persisted or shared names kept on purpose, see
// README «Names kept for compatibility»). Fixture data (string literals, JSON, Markdown fixtures) is
// user data and is not checked.
//
// Usage: node scripts/check-english.mjs [--count] [--code | --docs]
//   exit 1 with one line per finding; --count: findings per file; --code / --docs: only that half.

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative, extname, basename } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(fileURLToPath(import.meta.url), '..', '..')

const ACCENTS = /[àèéìòùÀÈÉÌÒÙ]/
const ELISION = /^(?:l|un|dell|all|dall|nell|sull|quell|c|d|po|com|dov|anch|qualcos|cos|dev|tutt|quest|senz)['’]\p{L}/u

/** Common Italian words that are not English words (ambiguous ones like come, fine, data, solo, per,
 *  dove, a, in, no, ma, area, pronto stay out). */
const WORDS = new Set(
  `il lo gli di del della dello delle dei degli che non una uno nel nella nello nelle nei negli coi con
  sono questo questa questi queste quello quella quelli quelle niente nessun nessuno nessuna ancora
  cartella cartelle progetto progetti sessione sessioni chiudi apri salva annulla errore errori manca
  mancante mancano scegli nuovo nuova nuove nuovi tutti tutte tutto attenzione attenzioni cerca
  elimina rinomina aggiungi torna mostra leggi scrivi modifica copia sposta avvia ferma riprendi pausa
  terminale terminali agenti agente impostazioni dati valido valida lettere cifre oppure senza dopo
  prima sotto sopra fatto fatta turno turni giro giri passo passi cancello cancelli sfida sfide
  consegna consegne domanda domande risposta riga righe chiave tipo scrittura lettura sola ogni quando
  anche alla alle agli dal dalla dalle dai dagli sul sulla sulle sui tra fra tuo tua tuoi tue suo sua
  loro qui adesso oggi ieri domani giorno giorni minuti secondi trovato trovata trovati riuscito
  riuscita fallito fallita illeggibile percorso vuoto vuota servono deve devono essere stato
  stata stati esiste esistono aperta aperto chiusa chiuso finestra istanza prova disponibile sempre
  invece ecco grazie volta volte altro altra altri dentro fuori valgono aspetta aspettano consenti
  permesso permessi conferma indietro avanti pronta uscito lavoro proposta proposte inviato invia
  invio comando comandi scritto scritta letto letta aggiorna salvato salvata impossibile nota bozza
  bozze istruzioni registro memoria anima quindi mentre gennaio febbraio marzo aprile maggio giugno
  luglio agosto settembre ottobre novembre dicembre al se si ne ha hanno ho fa fanno va vanno sta
  stanno viene vengono resta restano poi ora qua cosa cose mai già può perché così finché però legge
  scrive apre chiude prende tiene manda crea controlla restituisce ritorna trova parte riparte usa
  usano basta lancia cambia segna conta chiama tocca toccano finto finta finti finte vero vera veri
  vere vecchio vecchia primo primi ultimo ultima ultimi nome nomi testo utente utenti stesso stessa
  stessi stesse tempo solito subito quale quali quanto quanti perche cioè ecc tranne fino dietro
  davanti lato accanto insieme altrimenti ossia sennò allora dunque infatti comunque soltanto almeno
  ciascuno ciascuna qualche alcuni alcune molto molti poco pochi troppo tutta nulla esempio scritti
  salvati letti aperti chiusi vivo vivi morto partito partita fermato fermata ripreso ripresa mandato
  mandata arriva arrivano esce escono entra tornano nasce succede sbagliato sbagliata giusto giusta
  vecchi cerchiamo facciamo usiamo teniamo lasciamo leggiamo scriviamo controlliamo proviamo mettiamo
  lascia mette metti metto prendi tieni dicono vuole vogliono puoi posso possono dovrebbe sarebbe sarà
  erano fosse siano sia abbia avere dire andare venire vedere sapere uscire entrare finire partire
  tornare restare diventa diventano diventare rimane rimangono passa passano fermano chiede chiedono
  risponde rispondono leggono scrivono aprono chiudono prendono tengono mandano creano salvano
  controllano aggiunge aggiungono toglie tolgono cambiano segnala segnalano contano porta portano
  mostrano nasconde nascondono spostano copiano eliminano rinominano riapre riaprono ripartono
  funziona funzionano gira girano ognuno ognuna più`
    .split(/\s+/)
    .filter(Boolean),
)

/** Compatibility names: persisted or shared Italian names that stay (README «Names kept for
 *  compatibility»). Matched as whole words, case-insensitive, outside backticks too. */
const ALLOW = new Set(
  `passaggio passaggio-dati esegui abilita disabilita ripristina accetta-avvisi backup-in
  verifica-dati illeggibile tauri-scrittura`
    .split(/\s+/)
    .filter(Boolean),
)

/** Italian phrases quoted on purpose in comments: values stored on disk or written by Swift, old inputs
 *  that are still accepted, fixture data the comment points at, examples of what the checks catch. */
const ALLOW_PHRASES = [
  'Nuova conversazione', // default chat title on disk (Swift)
  "l'agente", // example of an elision (ui/italian.ts)
  'Giro col revisore', // fixture chat title (smoke T6)
  'Validatore del piano', // fixture gate name (Fonderia)
  '- risposta il:', // questions.md keys (file format, written in Italian)
  '- risposta:',
  '- blocca:',
]

/** T18a: phrases allowed in one file only. The T17 go-ahead («Areas …») is translated in its spec and
 *  no longer allowed anywhere else; the T18 spec (PM, read-only here) still quotes it as the name of
 *  the entry to remove. */
const ALLOW_IN = {
  'docs/impl/T18-knowledge.md': ['Areas iniziamo con areas'],
}

function looksItalian(text, extra = []) {
  let t = text.replace(/`[^`]*`/g, ' ').replace(/(^|[\s(\[])--[\w-]+/g, '$1 ') // code spans and --flags are names
  for (const p of [...ALLOW_PHRASES, ...extra]) t = t.split(p).join(' ')
  const accent = ACCENTS.exec(t)
  if (accent) return `accent «${accent[0]}»`
  const lower = t.toLocaleLowerCase('en')
  for (const raw of lower.split(/[^\p{L}'’-]+/u)) {
    const w = raw.replace(/^['’-]+|['’-]+$/g, '')
    if (!w || ALLOW.has(w)) continue
    for (const part of [w, ...w.split('-')]) {
      if (ALLOW.has(part)) continue
      // English prefix: non-empty, non-zero; T32a: also before a code span (non-`file:`).
      if (part === 'non' && (w.startsWith('non-') || raw.startsWith('non-'))) continue
      if (WORDS.has(part)) return `word «${part}»`
      if (ELISION.test(part)) return `elision «${part}»`
    }
  }
  if (/(^|\s)e\s/.test(lower)) return 'word «e»'
  return null
}

// ---------- comment extraction ----------

/** Comments of C-like source (Rust, TS, TSX, JS, CSS, Swift): [{ line, text }]. A small lexer that
 *  skips strings, raw strings, template literals, char literals and regex literals. */
function cComments(src, lang) {
  const out = []
  let i = 0
  let line = 1
  const n = src.length
  let prevSig = '' // previous significant character, to tell a regex from a division
  let prevWord = ''
  const push = (start, text) => out.push({ line: start, text })
  while (i < n) {
    const c = src[i]
    const d = src[i + 1]
    if (c === '\n') { line++; i++; continue }
    if (c === '/' && d === '/') {
      const end = src.indexOf('\n', i)
      const stop = end === -1 ? n : end
      push(line, src.slice(i + 2, stop))
      i = stop
      continue
    }
    if (c === '/' && d === '*') {
      const end = src.indexOf('*/', i + 2)
      const stop = end === -1 ? n : end
      const body = src.slice(i + 2, stop)
      body.split('\n').forEach((l, k) => push(line + k, l))
      line += (body.match(/\n/g) || []).length
      i = stop + 2
      continue
    }
    if (lang === 'rs' && (c === 'r' || c === 'b') && /^(?:br|r)#*"/.test(src.slice(i, i + 40)) && !/[\w]/.test(src[i - 1] ?? '')) {
      const m = /^(?:br|r)(#*)"/.exec(src.slice(i, i + 40))
      const close = '"' + m[1]
      const end = src.indexOf(close, i + m[0].length)
      const stop = end === -1 ? n : end + close.length
      line += (src.slice(i, stop).match(/\n/g) || []).length
      i = stop
      prevSig = '"'
      continue
    }
    if (c === '"' || (c === "'" && lang !== 'rs' && lang !== 'swift') || (c === '`' && (lang === 'ts' || lang === 'js'))) {
      // Swift multi-line strings
      if (lang === 'swift' && src.startsWith('"""', i)) {
        const end = src.indexOf('"""', i + 3)
        const stop = end === -1 ? n : end + 3
        line += (src.slice(i, stop).match(/\n/g) || []).length
        i = stop
        prevSig = '"'
        continue
      }
      const q = c
      let j = i + 1
      let depth = 0
      while (j < n) {
        const e = src[j]
        if (e === '\\') { if (src[j + 1] === '\n') line++; j += 2; continue }
        if (e === '\n') {
          line++
          if (q !== '`' && lang !== 'rs') break // a ' or " string ends at the line (JSX text with an apostrophe)
        }
        if (q === '`' && e === '$' && src[j + 1] === '{') { depth++; j += 2; continue }
        if (q === '`' && depth > 0 && e === '}') { depth--; j++; continue }
        if (e === q && depth === 0) { j++; break }
        j++
      }
      i = j
      prevSig = '"'
      continue
    }
    if (c === "'" && lang === 'rs') {
      // char literal ('a', '\n', '\u{..}') or lifetime ('a)
      const m = /^'(?:\\.[^']*|[^\\'])'/u.exec(src.slice(i, i + 12))
      if (m) { i += m[0].length; prevSig = '"'; continue }
      i++
      continue
    }
    if (c === '/' && (lang === 'ts' || lang === 'js')) {
      const regexCtx = prevSig === '' || '(,=:[!&|?{};+-*%<>~^'.includes(prevSig) || ['return', 'typeof', 'case', 'of', 'in', 'yield', 'await'].includes(prevWord)
      if (regexCtx) {
        let j = i + 1
        let cls = false
        while (j < n && src[j] !== '\n') {
          const e = src[j]
          if (e === '\\') { j += 2; continue }
          if (e === '[') cls = true
          else if (e === ']') cls = false
          else if (e === '/' && !cls) break
          j++
        }
        if (src[j] === '/') {
          j++
          while (/[a-z]/.test(src[j] ?? '')) j++
          i = j
          prevSig = '"'
          continue
        }
      }
    }
    if (/\s/.test(c)) { i++; continue }
    if (/[\w$]/.test(c)) {
      let j = i
      while (j < n && /[\w$]/.test(src[j])) j++
      prevWord = src.slice(i, j)
      prevSig = 'a'
      i = j
      continue
    }
    prevSig = c
    prevWord = ''
    i++
  }
  return out
}

/** Shell: comments (from an unquoted #) and, unless `commentsOnly` (fixtures: their output is test
 *  data), the literal text of echo/print/printf lines. */
function shComments(src, commentsOnly = false) {
  const out = []
  src.split('\n').forEach((l, k) => {
    if (k === 0 && l.startsWith('#!')) return
    let q = ''
    let heredoc = false
    for (let j = 0; j < l.length; j++) {
      const e = l[j]
      if (e === '\\' && q !== "'") { j++; continue }
      if (q) { if (e === q) q = ''; continue }
      if (e === "'" || e === '"') { q = e; continue }
      if (e === '#' && (j === 0 || /[\s;({]/.test(l[j - 1])) && !/^\$#|^#\}/.test(l.slice(j - 1, j + 1))) {
        if (l[j - 1] === '$' || l[j + 1] === '}' || l.slice(j - 2, j) === '${') continue // $#, ${#name}
        out.push({ line: k + 1, text: l.slice(j + 1) })
        return
      }
      if (e === '<' && l[j + 1] === '<') heredoc = true
    }
    void heredoc
  })
  if (commentsOnly) return out
  // messages: echo / print / printf / fail helpers with a literal argument
  src.split('\n').forEach((l, k) => {
    const m = /\b(?:echo|print(?:f)?(?: -r)?(?: --)?|say|die|fail|note|ok)\s+(["'])(.*?)\1/.exec(l)
    // A literal redirected into a file writes fixture data, not a message.
    const toFile = m && /^\s*>>?\s*\S/.test(l.slice(m.index + m[0].length))
    if (m && !toFile && !/^\s*#/.test(l)) out.push({ line: k + 1, text: m[2].replace(/\$\{?[\w:#%/*?@.\[\]-]+\}?|\$\([^)]*\)/g, ' ') })
  })
  return out
}

/** TOML: # comments. */
function tomlComments(src) {
  const out = []
  src.split('\n').forEach((l, k) => {
    const m = /^\s*#(.*)$/.exec(l) || /^[^"#]*"[^"]*"[^#]*#(.*)$/.exec(l)
    if (m) out.push({ line: k + 1, text: m[1] })
  })
  return out
}

// ---------- identifiers and test names ----------

function rustFnNames(src) {
  const out = []
  src.split('\n').forEach((l, k) => {
    for (const m of l.matchAll(/\bfn\s+([a-z_][a-z0-9_]*)/g)) out.push({ line: k + 1, text: m[1].replace(/(^|_)non_/g, '$1non-').replace(/_/g, ' '), what: `fn ${m[1]}` })
  })
  return out
}

function testTitles(src) {
  const out = []
  src.split('\n').forEach((l, k) => {
    for (const m of l.matchAll(/\b(?:it|test|describe)(?:\.\w+)?\(\s*(['"`])((?:\\.|(?!\1).)*)\1/g)) {
      out.push({ line: k + 1, text: m[2], what: 'test title' })
    }
  })
  return out
}

// ---------- walk ----------

const SKIP_DIRS = new Set(['node_modules', 'target', 'gen', 'dist', 'icons', 'capabilities'])
const DIRS = ['src', 'src-tauri/src', 'src-tauri/tests', 'scripts']
const FILES = ['src-tauri/Cargo.toml', 'src-tauri/build.rs', 'vite.config.ts', 'index.html']

function walk(dir, acc) {
  if (!existsSync(dir)) return acc
  for (const name of readdirSync(dir)) {
    const p = join(dir, name)
    const st = statSync(p)
    if (st.isDirectory()) {
      if (!SKIP_DIRS.has(name)) walk(p, acc)
    } else acc.push(p)
  }
  return acc
}

function itemsOf(path) {
  const ext = extname(path)
  const name = basename(path)
  let src
  try { src = readFileSync(path, 'utf8') } catch { return [] }
  if (ext === '.rs') return [...cComments(src, 'rs'), ...rustFnNames(src)]
  if (['.ts', '.tsx', '.js', '.mjs'].includes(ext)) return [...cComments(src, 'ts'), ...(/\.test\.tsx?$/.test(name) ? testTitles(src) : [])]
  if (ext === '.css') return cComments(src, 'css')
  if (ext === '.swift') return cComments(src, 'swift')
  if (ext === '.toml') return tomlComments(src)
  if (ext === '.html') return [...src.matchAll(/<!--([\s\S]*?)-->/g)].map((m) => ({ line: src.slice(0, m.index).split('\n').length, text: m[1] }))
  if (ext === '.sh' || ext === '.zsh' || src.startsWith('#!/bin/sh') || src.startsWith('#!/bin/zsh') || src.startsWith('#!/bin/bash') || src.startsWith('#!/usr/bin/env bash') || src.startsWith('#!/usr/bin/env zsh')) return shComments(src, /\/tests\/fixtures\//.test(path))
  return [] // data: JSON, Markdown, logs
}

// ---------- docs (T13c) ----------

/** Blank out a match but keep its newlines, so that line numbers stay right. */
const blank = (s) => s.replace(/[^\n]/g, ' ')

/** Prose of a Markdown file: [{ line, text }]. Fenced code blocks are commands and stay as they are,
 *  except the `#` comments of shell blocks (prose). Code spans, link targets, URLs and paths are names.
 *  Italian quoted on purpose (Francesco's words, the user's data) is accepted only with its English
 *  translation right after it, in parentheses and curly quotes: `«…» (“…”)`, as in
 *  `«d'ora in poi rispondi corto» (“from now on, answer briefly”)`. */
function mdItems(src) {
  const out = []
  const lines = src.split('\n')
  let fence = null // { marker, lang, start, body: [] }
  const prose = []
  lines.forEach((l, k) => {
    const m = /^\s*(```+|~~~+)\s*([\w-]*)/.exec(l)
    if (fence) {
      if (m && m[1][0] === fence.marker[0] && m[1].length >= fence.marker.length && !m[2]) {
        if (['', 'sh', 'zsh', 'bash', 'shell', 'console'].includes(fence.lang)) {
          for (const c of shComments(fence.body.join('\n'), true)) out.push({ line: fence.start + c.line, text: c.text })
        }
        fence = null
      } else fence.body.push(l)
      prose.push('')
      return
    }
    if (m) { fence = { marker: m[1], lang: m[2].toLowerCase(), start: k + 1, body: [] }; prose.push(''); return }
    prose.push(l)
  })
  let text = prose.join('\n')
  text = text
    .replace(/<!--[\s\S]*?-->/g, blank)
    .replace(/(`+)(?:(?!\n\s*\n)[\s\S])*?\1/g, blank) // code spans, also across a line break
    .replace(/«[^«»]*»\s*\(“([^”]*)”\)/g, (all, en) => blank(all.slice(0, all.length - en.length - 3)) + ' ' + en + '  ')
    .replace(/\]\([^)\s]*(?:\s+"[^"]*")?\)/g, (s) => ']' + blank(s.slice(1)))
    .replace(/<?https?:\/\/[^\s>)]+>?/g, blank)
    .replace(/(^|[\s(«“"'])[~.]?[\w.@~<>*$-]*\/[\w./@~<>*$:{}-]*/g, (s, pre) => pre + blank(s.slice(pre.length))) // paths
    .replace(/\b[\w-]+\.(?:md|json|jsonl|sh|rs|ts|tsx|mjs|swift|toml|log|txt|plist|app|yml|yaml|lock)\b/g, blank) // file names
  text.split('\n').forEach((l, k) => { if (l.trim()) out.push({ line: k + 1, text: l }) })
  return out
}

/** GitHub's heading anchor. */
function slug(h) {
  return h.trim().replace(/`/g, '').replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-')
}

function headings(path) {
  const set = new Set()
  let inFence = false
  for (const l of readFileSync(path, 'utf8').split('\n')) {
    if (/^\s*(```|~~~)/.test(l)) inFence = !inFence
    const m = !inFence && /^#{1,6}\s+(.*?)\s*#*\s*$/.exec(l)
    if (m) {
      let s = slug(m[1])
      for (let n = 1; set.has(s); n++) s = `${slug(m[1])}-${n}`
      set.add(s)
    }
  }
  return set
}

/** Paths a spec names as the output of a future round: they do not exist yet. */
const FUTURE_DOCS = new Set(['docs/impl/T14-review.md'])

/** Links between docs: every relative Markdown link (and its #anchor) and every backticked doc path
 *  (`../piano-tauri.md`, `docs/impl/…`, `impl/…`, `tauri/…`) must resolve. */
function linkFindings(path, repo) {
  const out = []
  const src = readFileSync(path, 'utf8')
  const dir = join(path, '..')
  let inFence = false
  src.split('\n').forEach((l, k) => {
    if (/^\s*(```|~~~)/.test(l)) { inFence = !inFence; return }
    if (inFence) return
    for (const m of l.matchAll(/\]\(([^)\s]+)\)/g)) {
      const target = m[1]
      if (/^(?:https?|mailto):/.test(target)) continue
      const [file, anchor] = target.split('#')
      const p = file ? join(dir, file) : path
      if (!existsSync(p)) { out.push(`${k + 1}: broken link «${target}»`); continue }
      if (anchor && p.endsWith('.md') && !headings(p).has(anchor)) out.push(`${k + 1}: missing anchor «${target}»`)
    }
    for (const m of l.replace(/\]\([^)]*\)/g, ']').matchAll(/`((?:\.\.\/)*(?:docs\/|impl\/|tauri\/)?[\w./-]*\.md)`/g)) {
      const ref = m[1]
      if (!/^(?:\.\.\/|docs\/|impl\/|tauri\/)/.test(ref) || FUTURE_DOCS.has(ref)) continue
      if (![join(dir, ref), join(repo, ref), join(repo, 'docs', ref)].some((p) => existsSync(p))) {
        out.push(`${k + 1}: doc path does not resolve «${ref}»`)
      }
    }
  })
  return out
}

const docsOnly = process.argv.includes('--docs')
const codeOnly = process.argv.includes('--code')
/** The repository root (docs live in ../docs); a copy of the checker without it checks only tauri/. */
const REPO = join(ROOT, '..')
const DOCS = docsOnly || !codeOnly
  ? [
      ...['README.md', 'PARITA.md', 'UI.md'].map((f) => join(ROOT, f)),
      ...(existsSync(join(REPO, 'docs')) && existsSync(join(REPO, 'tauri')) ? walk(join(REPO, 'docs'), []) : []),
    ].filter((p) => p.endsWith('.md') && existsSync(p))
  : []

const files = (docsOnly ? [] : [...DIRS.flatMap((d) => walk(join(ROOT, d), [])), ...FILES.map((f) => join(ROOT, f)).filter((p) => existsSync(p))])
  // fixtures are data, except the code that builds them (Swift generators, fake CLIs, scripts)
  .filter((p) => !/\/tests\/fixtures\//.test(p) || /\.(swift|sh)$/.test(p) || basename(p) === 'fake-claude')
  .filter((p) => !/\/tests\/fixtures\/pipelines\//.test(p))

const findings = []
for (const f of files) {
  for (const it of itemsOf(f)) {
    const why = looksItalian(it.text)
    if (why) findings.push(`${relative(ROOT, f)}:${it.line}: ${why}${it.what ? ` (${it.what})` : ''}: ${it.text.trim().slice(0, 110)}`)
  }
}
for (const f of DOCS) {
  const src = readFileSync(f, 'utf8')
  const extra = ALLOW_IN[relative(REPO, f)] ?? []
  for (const it of mdItems(src)) {
    const why = looksItalian(it.text, extra)
    if (why) findings.push(`${relative(ROOT, f)}:${it.line}: ${why}: ${it.text.trim().slice(0, 110)}`)
  }
  for (const l of linkFindings(f, REPO)) findings.push(`${relative(ROOT, f)}:${l}`)
}
files.push(...DOCS)

if (process.argv.includes('--count')) {
  const per = new Map()
  for (const l of findings) { const f = l.split(':')[0]; per.set(f, (per.get(f) ?? 0) + 1) }
  for (const [f, c] of [...per].sort((a, b) => b[1] - a[1])) console.log(String(c).padStart(5), f)
}
if (findings.length) {
  if (!process.argv.includes('--count')) for (const l of findings) console.log(l)
  console.log(`check-english: ${findings.length} Italian-looking comment lines or names in ${files.length} files`)
  process.exit(1)
}
console.log(`check-english: ok, ${files.length} files, no Italian in comments, names or script messages`)
