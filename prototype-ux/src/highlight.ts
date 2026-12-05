// Evidenziazione minimale, fatta in casa: commenti, stringhe, numeri, parole chiave, tipi, chiavi JSON.
// Niente librerie: per un prototipo in sola lettura basta e pesa zero.

import type { Lang } from './files'

export type Tok = [cls: string, text: string]

const KW: Record<Lang, Set<string>> = {
  ts: new Set(
    'import export from as const let var function return if else for while of in new class interface type extends implements private public readonly get set async await try catch throw this typeof keyof void'.split(' '),
  ),
  swift: new Set(
    'import struct class enum protocol extension func var let init return if else guard for in while switch case default mutating private public static where self throws try async await some'.split(' '),
  ),
  json: new Set(),
}
const LITERAL = new Set(['true', 'false', 'null', 'undefined', 'nil'])

const RE = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)|(\b\d[\d_.]*\b)|([A-Za-z_$][\w$]*)/g

/** Il testo diviso in righe, ciascuna in pezzi `[classe, testo]`. */
export function highlightLines(code: string, lang: Lang): Tok[][] {
  const toks: Tok[] = []
  let last = 0
  for (const m of code.matchAll(RE)) {
    const at = m.index ?? 0
    if (at > last) toks.push(['', code.slice(last, at)])
    const [text, cm, str, num, word] = m
    let cls = ''
    if (cm) cls = 'tok-cm'
    else if (str) cls = lang === 'json' && /^\s*:/.test(code.slice(at + text.length, at + text.length + 4)) ? 'tok-key' : 'tok-str'
    else if (num) cls = 'tok-num'
    else if (word) cls = LITERAL.has(word) ? 'tok-num' : KW[lang].has(word) ? 'tok-kw' : /^[A-Z]/.test(word) ? 'tok-type' : ''
    toks.push([cls, text])
    last = at + text.length
  }
  if (last < code.length) toks.push(['', code.slice(last)])

  // Un token che va a capo (commento a blocco, template) si spezza sulle righe.
  const lines: Tok[][] = [[]]
  for (const [cls, text] of toks) {
    const parts = text.split('\n')
    parts.forEach((p, i) => {
      if (i > 0) lines.push([])
      if (p) lines[lines.length - 1].push([cls, p])
    })
  }
  if (lines.length > 1 && lines.at(-1)!.length === 0) lines.pop()
  return lines
}
