// Testo dei messaggi: blocchi chiusi memorizzati (non si ridisegnano), coda in streaming come testo.

import { memo, useMemo, useRef } from 'react'
import { BlockCache, inline, parseAll, type Block } from './blocks'

function Inline({ text }: { text: string }) {
  return (
    <>
      {inline(text).map((p, i) =>
        p.kind === 'code' ? (
          <code key={i} className="rounded bg-hover px-1 py-px font-mono text-[0.9em]">
            {p.text}
          </code>
        ) : p.kind === 'bold' ? (
          <strong key={i}>{p.text}</strong>
        ) : p.kind === 'em' ? (
          <em key={i}>{p.text}</em>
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
    case 'p':
      return (
        <p className="my-1.5 whitespace-pre-wrap">
          <Inline text={block.text} />
        </p>
      )
  }
})

/** Messaggio in streaming: solo i blocchi nuovi si analizzano, la coda resta testo semplice. */
export function StreamingText({ text }: { text: string }) {
  const cache = useRef<BlockCache | null>(null)
  cache.current ??= new BlockCache()
  const { closed, tail } = cache.current.update(text)
  return (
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
  )
}

/** Messaggio finito: analizzato una volta per testo. */
export const FinishedText = memo(function FinishedText({ text }: { text: string }) {
  const blocks = useMemo(() => parseAll(text), [text])
  return (
    <div>
      {blocks.map((b, i) => (
        <BlockView key={i} block={b} />
      ))}
    </div>
  )
})
