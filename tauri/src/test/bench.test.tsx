// 13. Bench dello streaming: 20 KB in 400 delta. Per ogni delta si misura il lavoro completo
// (evento applicato alla chat + render della coda) con performance.now; i blocchi già chiusi
// non si rianalizzano (contatore delle chiamate al parser).
import { act, render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { BlockCache, parseAll, parserStats } from '../chat/blocks'
import { MessageRow, type MessageActions } from '../chat/Messages'
import { applyEvent } from '../state/chats'
import { conversation } from './helpers'

const TOTAL = 20 * 1024
const DELTAS = 400

/** Testo realistico: paragrafi, un elenco e un blocco di codice, ripetuti fino a 20 KB. */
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
  // Soglie invariate; un picco isolato (GC, macchina carica) ripete la misura fino a due volte.
  it('20 KB in 400 delta: media < 2 ms, massimo < 8 ms, nessuna rianalisi', { retry: 2 }, () => {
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
    // Ogni blocco chiuso analizzato una volta sola, la coda mai.
    expect(parserStats.calls).toBe(closed)
    expect(mean).toBeLessThan(2)
    expect(max).toBeLessThan(8)
    expect(container.querySelector('[data-streaming]')).not.toBeNull()
  })

  it('la cache riparte se il testo viene sostituito', () => {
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

  it('un blocco di codice aperto resta nella coda finché non si chiude', () => {
    const c = new BlockCache()
    expect(c.update('prima\n\n```js\nlet a\n\nlet b').closed).toHaveLength(1)
    const r = c.update('prima\n\n```js\nlet a\n\nlet b\n```\n')
    expect(r.closed).toHaveLength(2)
    expect(r.closed[1]).toMatchObject({ kind: 'code', text: 'let a\n\nlet b' })
  })
})
