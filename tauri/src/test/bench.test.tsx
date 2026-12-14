// 13. Streaming bench: 20 KB in 400 deltas. For each delta the whole work is measured (event applied to
// the chat + render of the tail) with performance.now; closed blocks are not parsed again (counter of
// the parser calls).
import { act, render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { BlockCache, parseAll, parserStats } from '../chat/blocks'
import { MessageRow, type MessageActions } from '../chat/Messages'
import { applyEvent } from '../state/chats'
import { conversation } from './helpers'

const TOTAL = 20 * 1024
const DELTAS = 400

/** Realistic text: paragraphs, a list and a code block, repeated up to 20 KB. */
function sampleText(): string {
  const unit = [
    'Ho letto il file e il punto è questo: il parser riceve le righe una alla volta e le passa al modello. ',
    'Ogni riga può contenere un evento parziale, quindi serve un buffer che tenga i pezzi.\n\n',
    '- primo punto da sistemare\n- secondo punto, più lungo, con `codice` in linea\n- terzo\n\n',
    '```rust\nfn main() {\n    println!("ciao");\n}\n```\n\n',
    'Riassumendo, **la coda** si aggiorna e i blocchi chiusi restano fermi.\n\n',
  ].join('')
  let t = ''
  while (t.length < TOTAL) t += unit
  return t.slice(0, TOTAL)
}

const noop: MessageActions = { retry() {}, restart() {}, allow() {}, dismiss() {}, suggestions: async () => [], mainFolder: true }

describe('13. bench streaming', () => {
  // Thresholds unchanged; an isolated spike (GC, busy machine) repeats the measurement up to twice.
  it('20 KB in 400 deltas: mean < 2 ms, max < 8 ms, no reparse', { retry: 2 }, () => {
    const text = sampleText()
    const size = Math.ceil(text.length / DELTAS)
    let conv = conversation('C', 'P')
    conv = applyEvent(conv, { type: 'textDelta', messageId: 'A', text: '', replace: false })
    const view = (c: typeof conv) => <MessageRow item={{ kind: 'msg', message: c.messages[0] }} last busy actions={noop} />
    const { rerender, container } = render(view(conv))
    const closed = new BlockCache().update(text).closed.length
    parserStats.calls = 0
    const times: number[] = []
    for (let i = 0; i < DELTAS; i++) {
      const chunk = text.slice(i * size, (i + 1) * size)
      const t0 = performance.now()
      conv = applyEvent(conv, { type: 'textDelta', messageId: 'A', text: chunk, replace: false })
      act(() => rerender(view(conv)))
      times.push(performance.now() - t0)
    }
    expect(conv.messages[0].text).toBe(text)
    const mean = times.reduce((a, b) => a + b, 0) / times.length
    const max = Math.max(...times)
    console.log(`bench streaming: ${DELTAS} delta, ${text.length} byte, media ${mean.toFixed(3)} ms, massimo ${max.toFixed(3)} ms, analisi ${parserStats.calls} per ${closed} blocchi chiusi`)
    // Each closed block parsed only once, the tail never.
    expect(parserStats.calls).toBe(closed)
    // Hosted CI runners (the Windows one above all) are several times slower than a dev machine: the
    // thresholds hold there with room. The reparse check above is the part that does not depend on speed.
    // On a shared runner the single slowest delta measures the VM (one stall of 30–120 ms seen on
    // windows-latest, with a mean under 4.1 ms): there the 95th percentile stands in for the maximum.
    const slack = process.env.CI ? 3 : 1
    const sorted = [...times].sort((a, b) => a - b)
    const worst = process.env.CI ? sorted[Math.floor(sorted.length * 0.95)] : max
    expect(mean).toBeLessThan(2 * slack)
    expect(worst).toBeLessThan(8 * slack)
    expect(container.querySelector('[data-streaming]')).not.toBeNull()
  })

  it('the cache starts over if the text is replaced', () => {
    const c = new BlockCache()
    c.update('uno\n\ndue\n\ntre')
    parserStats.calls = 0
    const r = c.update('altro\n\nfine')
    expect(r.closed).toHaveLength(1)
    expect(r.tail).toBe('fine')
    expect(parserStats.calls).toBe(1)
  })

  it('i blocchi', () => {
    const b = parseAll('# Titolo\n\ntesto *em* e **forte**\n\n- a\n- b\n\n1. uno\n2. due\n\n> citazione\n\n```ts\nconst x = 1\n\nconst y = 2\n```\n\n---')
    expect(b.map((x) => x.kind)).toEqual(['h', 'p', 'list', 'list', 'quote', 'code', 'hr'])
    expect(b[5]).toEqual({ kind: 'code', lang: 'ts', text: 'const x = 1\n\nconst y = 2' })
  })

  it('an open code block stays in the tail until it closes', () => {
    const c = new BlockCache()
    expect(c.update('prima\n\n```js\nlet a\n\nlet b').closed).toHaveLength(1)
    const r = c.update('prima\n\n```js\nlet a\n\nlet b\n```\n')
    expect(r.closed).toHaveLength(2)
    expect(r.closed[1]).toMatchObject({ kind: 'code', text: 'let a\n\nlet b' })
  })
})
