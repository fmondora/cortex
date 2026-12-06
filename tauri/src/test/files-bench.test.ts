// T4 bench (criteria 1 and 2), separate like the streaming one: CodeMirror's initial state and the
// editor mount for a 200 KB and a 2 MB note (< 100 ms), then the median per key in the 2 MB note
// (< 16 ms). jsdom has no layout: the real measurement, in the WebView, is the T4 smoke
// (`CORTEX_SMOKE=files`, scripts/smoke-t4.sh).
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
    it(`first frame ${label}: state and mount < 100 ms`, () => {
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

  it('keys in the 2 MB note: median < 16 ms', () => {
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
