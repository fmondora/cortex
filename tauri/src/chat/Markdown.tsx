// Message text: closed blocks memoized (not redrawn), the streaming tail as text.

import { createContext, memo, useContext, useMemo, useRef } from 'react'
import { BlockCache, citeNumbers, inline, parseAll, type Block } from './blocks'
import { citeLabel, openCitation, parseCite } from '../files/cite'
import { T } from '../ui/labels'

/** Project files mentioned in backticks in messages: a click opens them next to the chat. */
export type FileLinks = { has(path: string): boolean; open(path: string): void }
export const FileLinksContext = createContext<FileLinks | null>(null)

function Code({ text }: { text: string }) {
  const links = useContext(FileLinksContext)
  const path = text.replace(/^\.\//, '')
  if (links?.has(path))
    return (
      <button
        type="button"
        title={`Open ${path} beside the chat`}
        onClick={() => links.open(path)}
        className="rounded bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] px-1 py-px font-mono text-[0.9em] text-accent transition-colors duration-150 hover:bg-[color-mix(in_oklab,var(--accent)_24%,transparent)]"
      >
        {text}
      </button>
    )
  return <code className="rounded bg-hover px-1 py-px font-mono text-[0.9em]">{text}</code>
}

/** T18d: the citation numbers of the message being drawn (by first appearance). */
const CiteNumbersContext = createContext<Map<string, number> | null>(null)

function Cite({ label, href }: { label: string; href: string }) {
  const numbers = useContext(CiteNumbersContext)
  const c = parseCite(href)
  const n = numbers?.get(href)
  const plain = label.replace(/^\[|\]$/g, '').trim()
  const shown = n !== undefined ? `[${n}]` : /^\d+$/.test(plain) ? `[${plain}]` : plain || '[?]'
  const extra = n !== undefined && plain && !/^\d+$/.test(plain) ? `${plain} ` : ''
  if (!c) return <span>{`${extra}${shown}`}</span>
  const where = citeLabel(c)
  return (
    <>
      {extra}
      <button
        type="button"
        data-testid="citation"
        data-cite={href}
        aria-label={T.openCitation(n ?? (Number(plain) || 0), where)}
        title={where}
        onClick={() => openCitation(href)}
        className="rounded px-0.5 align-baseline font-mono text-[0.85em] text-accent transition-colors duration-150 hover:bg-[color-mix(in_oklab,var(--accent)_18%,transparent)]"
      >
        {shown}
      </button>
    </>
  )
}

function Inline({ text }: { text: string }) {
  return (
    <>
      {inline(text).map((p, i) =>
        p.kind === 'code' ? (
          <Code key={i} text={p.text} />
        ) : p.kind === 'bold' ? (
          <strong key={i}>{p.text}</strong>
        ) : p.kind === 'em' ? (
          <em key={i}>{p.text}</em>
        ) : p.kind === 'cite' ? (
          <Cite key={i} label={p.text} href={p.href} />
        ) : (
          <span key={i}>{p.text}</span>
        ),
      )}
    </>
  )
}

export const BlockView = memo(function BlockView({ block }: { block: Block }) {
  switch (block.kind) {
    case 'code':
      return (
        <pre className="my-2 overflow-x-auto rounded-lg border border-line bg-bubble px-3 py-2 font-mono text-[12.5px] leading-5" data-lang={block.lang || undefined}>
          <code>{block.text}</code>
        </pre>
      )
    case 'h': {
      const size = block.level <= 1 ? 'text-[18px]' : block.level === 2 ? 'text-[16px]' : 'text-[15px]'
      return (
        <p role="heading" aria-level={block.level} className={`mt-3 mb-1 font-semibold ${size}`}>
          <Inline text={block.text} />
        </p>
      )
    }
    case 'list': {
      const Tag = block.ordered ? 'ol' : 'ul'
      return (
        <Tag className={`my-1.5 pl-5 ${block.ordered ? 'list-decimal' : 'list-disc'}`}>
          {block.items.map((it, i) => (
            <li key={i} className="whitespace-pre-wrap">
              <Inline text={it} />
            </li>
          ))}
        </Tag>
      )
    }
    case 'quote':
      return (
        <blockquote className="my-1.5 border-l-2 border-line pl-3 whitespace-pre-wrap text-muted">
          <Inline text={block.text} />
        </blockquote>
      )
    case 'hr':
      return <hr className="my-3 border-line" />
    case 'table':
      // Cells only as text with inline formatting: no user HTML in the DOM.
      return (
        <div className="md-table my-2" data-testid="md-table">
          <table>
            <thead>
              <tr>
                {block.head.map((c, i) => (
                  <th key={i} style={block.align[i] ? { textAlign: block.align[i] ?? undefined } : undefined}>
                    <Inline text={c} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((r, j) => (
                <tr key={j}>
                  {r.map((c, i) => (
                    <td key={i} style={block.align[i] ? { textAlign: block.align[i] ?? undefined } : undefined}>
                      <Inline text={c} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )
    case 'p':
      return (
        <p className="my-1.5 whitespace-pre-wrap">
          <Inline text={block.text} />
        </p>
      )
  }
})

/** Streaming message: only new blocks are parsed, the tail stays plain text. */
export function StreamingText({ text }: { text: string }) {
  const cache = useRef<BlockCache | null>(null)
  cache.current ??= new BlockCache()
  const { closed, tail } = cache.current.update(text)
  const numbers = useMemo(() => citeNumbers(text), [text])
  return (
    <CiteNumbersContext.Provider value={numbers}>
    <div data-streaming>
      {closed.map((b, i) => (
        <BlockView key={i} block={b} />
      ))}
      {tail && (
        <p className="my-1.5 whitespace-pre-wrap" data-tail>
          {tail}
          <span aria-hidden className="ml-0.5 inline-block h-[1em] w-[2px] translate-y-[2px] animate-pulse bg-fg/60" />
        </p>
      )}
    </div>
    </CiteNumbersContext.Provider>
  )
}

/** Finished message: parsed once per text. */
export const FinishedText = memo(function FinishedText({ text }: { text: string }) {
  const blocks = useMemo(() => parseAll(text), [text])
  const numbers = useMemo(() => citeNumbers(text), [text])
  return (
    <CiteNumbersContext.Provider value={numbers}>
      <div>
        {blocks.map((b, i) => (
          <BlockView key={i} block={b} />
        ))}
      </div>
    </CiteNumbersContext.Provider>
  )
})
