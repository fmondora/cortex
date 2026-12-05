import { useMemo, type ReactNode } from 'react'

// Markdown minimo: titoli, paragrafi, liste, citazioni, codice. Niente librerie.

type Block =
  | { t: 'h'; level: number; text: string }
  | { t: 'p'; text: string }
  | { t: 'quote'; text: string }
  | { t: 'ul' | 'ol'; items: string[] }
  | { t: 'code'; lang: string; text: string }

const BREAK = /^(```|#{1,3}\s|[-*]\s|\d+\.\s|>\s?)/

function parse(src: string): Block[] {
  const lines = src.split('\n')
  const out: Block[] = []
  let i = 0
  while (i < lines.length) {
    const l = lines[i]
    if (l.startsWith('```')) {
      const lang = l.slice(3).trim()
      const buf: string[] = []
      i++
      while (i < lines.length && !lines[i].startsWith('```')) buf.push(lines[i++])
      i++
      out.push({ t: 'code', lang, text: buf.join('\n') })
      continue
    }
    const h = /^(#{1,3})\s+(.*)$/.exec(l)
    if (h) {
      out.push({ t: 'h', level: h[1].length, text: h[2] })
      i++
      continue
    }
    if (/^[-*]\s+/.test(l) || /^\d+\.\s+/.test(l)) {
      const ordered = /^\d+\./.test(l)
      const re = ordered ? /^\d+\.\s+/ : /^[-*]\s+/
      const items: string[] = []
      while (i < lines.length && re.test(lines[i])) items.push(lines[i++].replace(re, ''))
      out.push({ t: ordered ? 'ol' : 'ul', items })
      continue
    }
    if (/^>\s?/.test(l)) {
      const buf: string[] = []
      while (i < lines.length && /^>\s?/.test(lines[i])) buf.push(lines[i++].replace(/^>\s?/, ''))
      out.push({ t: 'quote', text: buf.join(' ') })
      continue
    }
    if (!l.trim()) {
      i++
      continue
    }
    const buf: string[] = [l]
    i++
    while (i < lines.length && lines[i].trim() && !BREAK.test(lines[i])) buf.push(lines[i++])
    out.push({ t: 'p', text: buf.join(' ') })
  }
  return out
}

function inline(text: string): ReactNode[] {
  return text
    .split(/(\*\*[^*]+\*\*|`[^`]+`|\*[^*\s][^*]*\*)/g)
    .filter(Boolean)
    .map((part, i) => {
      if (part.length > 4 && part.startsWith('**') && part.endsWith('**')) return <strong key={i}>{part.slice(2, -2)}</strong>
      if (part.length > 2 && part.startsWith('`') && part.endsWith('`')) return <code key={i}>{part.slice(1, -1)}</code>
      if (part.length > 2 && part.startsWith('*') && part.endsWith('*')) return <em key={i}>{part.slice(1, -1)}</em>
      return part
    })
}

// Evidenziazione minima: parole chiave, stringhe, commenti.
const TOKENS = /(\/\/.*$)|('[^'\n]*'|"[^"\n]*")|\b(function|return|const|let|export|import|from|new|if|else)\b/gm

function highlight(code: string): ReactNode[] {
  const out: ReactNode[] = []
  let last = 0
  let k = 0
  for (const m of code.matchAll(TOKENS)) {
    const at = m.index ?? 0
    if (at > last) out.push(code.slice(last, at))
    const cls = m[1] ? 'cm' : m[2] ? 'str' : 'kw'
    out.push(
      <span key={k++} className={cls}>
        {m[0]}
      </span>,
    )
    last = at + m[0].length
  }
  if (last < code.length) out.push(code.slice(last))
  return out
}

export function Markdown({ text, tail }: { text: string; tail?: ReactNode }) {
  const blocks = useMemo(() => parse(text), [text])
  if (blocks.length === 0) return <p>{tail}</p>
  return (
    <>
      {blocks.map((b, i) => {
        const t = i === blocks.length - 1 ? tail : null
        switch (b.t) {
          case 'h': {
            const H = (`h${b.level}` as 'h1' | 'h2' | 'h3')
            return (
              <H key={i}>
                {inline(b.text)}
                {t}
              </H>
            )
          }
          case 'p':
            return (
              <p key={i}>
                {inline(b.text)}
                {t}
              </p>
            )
          case 'quote':
            return (
              <blockquote key={i}>
                {inline(b.text)}
                {t}
              </blockquote>
            )
          case 'ul':
          case 'ol': {
            const L = b.t
            return (
              <L key={i}>
                {b.items.map((it, j) => (
                  <li key={j}>
                    {inline(it)}
                    {j === b.items.length - 1 ? t : null}
                  </li>
                ))}
              </L>
            )
          }
          case 'code':
            return (
              <div key={i}>
                <pre>
                  <code>{highlight(b.text)}</code>
                </pre>
                {t}
              </div>
            )
        }
      })}
    </>
  )
}
