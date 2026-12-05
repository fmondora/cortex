// Bench di T4 (criteri 1 e 2), a parte come quello dello streaming: stato iniziale di CodeMirror e
// montaggio dell'editor per una nota da 200 KB e da 2 MB (< 100 ms), poi la mediana per tasto
// nella nota da 2 MB (< 16 ms). In jsdom non c'è layout: la misura vera, nel WebView, è lo smoke
// di T4 (`CORTEX_SMOKE=files`, scripts/smoke-t4.sh).
import { Compartment } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { describe, expect, it } from 'vitest'
import { noteState } from '../files/NoteEditor'

function bigNote(size: number) {
  const para = 'Un paragrafo di prova con *corsivo*, **grassetto**, `codice` e un [link](x.md).\n\n'
  const parts = ['# Nota grande\n\n']
  let n = parts[0].length
  for (let i = 0; n < size; i++) {
    const s = (i % 20 === 0 ? `## Sezione ${i}\n\n` : '') + para
    parts.push(s)
    n += s.length
  }
  return parts.join('')
}

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)]

function firstFrame(text: string) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const t0 = performance.now()
  const state = noteState(text, 'live', false, new Compartment())
  const tState = performance.now() - t0
  const view = new EditorView({ parent: host, state })
  const tMount = performance.now() - t0
  return { view, host, tState, tMount }
}

describe('bench CodeMirror (T4)', () => {
  for (const [label, size] of [['200 KB', 200 * 1024], ['2 MB', 2 * 1024 * 1024]] as const) {
    it(`primo fotogramma ${label}: stato e montaggio < 100 ms`, () => {
      const text = bigNote(size)
      firstFrame(bigNote(4096)).view.destroy() // riscaldamento (JIT)
      const runs = [0, 1, 2].map(() => {
        const r = firstFrame(text)
        expect(r.host.textContent).toContain('Nota grande')
        r.view.destroy()
        r.host.remove()
        return r
      })
      const state = median(runs.map((r) => r.tState))
      const mount = median(runs.map((r) => r.tMount))
      console.log(`T4 bench ${label}: stato ${state.toFixed(1)} ms, montaggio ${mount.toFixed(1)} ms`)
      expect(mount).toBeLessThan(100)
    })
  }

  it('tasti nella nota da 2 MB: mediana < 16 ms', () => {
    const { view, host } = firstFrame(bigNote(2 * 1024 * 1024))
    const times: number[] = []
    for (let i = 0; i < 60; i++) {
      const t = performance.now()
      view.dispatch({ changes: { from: i, insert: 'x' }, selection: { anchor: i + 1 }, userEvent: 'input.type' })
      times.push(performance.now() - t)
    }
    console.log(`T4 bench tasti 2 MB: mediana ${median(times).toFixed(2)} ms, massimo ${Math.max(...times).toFixed(2)} ms`)
    expect(median(times)).toBeLessThan(16)
    view.destroy()
    host.remove()
  })
})
