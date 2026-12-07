// T13a: the data the tests put on screen (project names, chat messages, file contents, notary entries
// of old runs…) may be Italian, like the user's data. This is the allowlist for the «no Italian on
// screen» check in `setup.ts`: every string literal of the test helpers and test files (not the test
// titles) and every string of `ipc-samples/`. A UI string never comes from here: the UI text lives in
// `src/`, outside the tests.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { saysProject } from '../ui/areaWords'

function literals(src: string): string[] {
  const out: string[] = []
  // Test titles are not data: drop `it('…'`, `describe('…'`, `it.each(...)('…'`.
  const code = src.replace(/\b(?:it|describe|test)(?:\.\w+)?(?:\([^)]*\))?\(\s*(['"`])(?:\\.|(?!\1)[^\\])*\1/g, '').replace(/^\s*\/\/.*$/gm, '')
  for (const m of code.matchAll(/'((?:\\.|[^'\\\n])*)'|"((?:\\.|[^"\\\n])*)"|`((?:\\.|[^`\\])*)`/g)) {
    const raw = m[1] ?? m[2] ?? m[3] ?? ''
    for (const piece of raw.split(/\$\{[^}]*\}/)) {
      const t = piece.replace(/\\n/g, '\n').replace(/\\(.)/g, '$1')
      for (const line of t.split('\n')) if (line.trim()) out.push(line.trim())
    }
  }
  return out
}

function leaves(v: unknown, out: string[]) {
  if (typeof v === 'string') for (const line of v.split('\n')) line.trim() && out.push(line.trim())
  else if (Array.isArray(v)) for (const x of v) leaves(x, out)
  else if (v && typeof v === 'object') for (const x of Object.values(v)) leaves(x, out)
}

let cache: string[] | null = null
export function fixtureData(): string[] {
  if (cache) return cache
  const out: string[] = []
  const tests = join(process.cwd(), 'src', 'test')
  for (const f of readdirSync(tests)) if (/\.tsx?$/.test(f) && f !== 'fixtureData.ts') out.push(...literals(readFileSync(join(tests, f), 'utf8')))
  const samples = join(process.cwd(), 'ipc-samples')
  for (const f of readdirSync(samples)) if (f.endsWith('.json')) leaves(JSON.parse(readFileSync(join(samples, f), 'utf8')), out)
  cache = [...new Set(out)]
  return cache
}

/** T17: the allowlist of the «no Project on screen» check. Stricter: test data that itself says
 *  «project» does not count, otherwise a bare «project» literal in any test would hide every UI phrase
 *  containing the word (the allowlist matches substrings). */
export function areaFixtureData(): string[] {
  return fixtureData().filter((s) => !saysProject(s))
}
