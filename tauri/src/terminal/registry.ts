// Istanze xterm vive per tutta la sessione dell'app, una per terminale: cambiare vista (Chat ·
// Terminale, altro progetto) sposta l'elemento, non chiude nulla e non perde lo scrollback. Il
// processo vive in Rust; chiudere la vista non lo termina mai.

import { FitAddon } from '@xterm/addon-fit'
import { SearchAddon } from '@xterm/addon-search'
import { WebglAddon } from '@xterm/addon-webgl'
import { Terminal } from '@xterm/xterm'
import type { TerminalRenderer, TerminalSettings } from '../ipc/types'
import { keyAction, swallowed } from './keys'
import { attachRenderer, type RendererState } from './renderer'

export type TermEntry = {
  projectId: string
  term: Terminal
  fit: FitAddon
  search: SearchAddon
  renderer: RendererState
  /** Elemento su cui xterm è stato aperto (si sposta fra i contenitori). */
  host: HTMLDivElement
  /** Id del terminale in Rust a cui va l'input (`null` finché non è aperto). */
  target: string | null
  /** Byte arrivati: il canale del processo corrente scrive qui (anche prima del montaggio). */
  write(bytes: Uint8Array): void
  /** Mette il terminale nel contenitore (lo apre la prima volta, poi lo sposta) e lo adatta. */
  mount(container: HTMLElement): void
  dispose(): void
}

export type EntryHooks = {
  input(id: string, data: string): void
  resize(id: string, cols: number, rows: number): void
  search(id: string | null): void
  zoom(delta: -1 | 0 | 1): void
  rendererChanged(state: RendererState): void
}

const entries = new Map<string, TermEntry>()

export const getEntry = (id: string) => entries.get(id)
export const setEntry = (id: string, e: TermEntry) => entries.set(id, e)
export function dropEntry(id: string) {
  entries.get(id)?.dispose()
  entries.delete(id)
}

/** Colori dal tema del riquadro (variabili CSS), sfondo pieno: niente trasparenza. */
export function xtermTheme(el: Element) {
  const css = getComputedStyle(el)
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback
  const accent = v('--accent', '#5250cc')
  return {
    background: v('--term-bg', '#121110'),
    foreground: v('--fg', '#e8e6e3'),
    cursor: accent,
    cursorAccent: v('--term-bg', '#121110'),
    selectionBackground: `color-mix(in srgb, ${accent} 30%, transparent)`,
  }
}

export function monoFont(el: Element) {
  return getComputedStyle(el).getPropertyValue('--mono-font').trim() || 'ui-monospace, "SF Mono", Menlo, monospace'
}

/** Le istanze di un progetto (per togliere quelle dei terminali chiusi). */
export const entriesOf = (projectId: string) => [...entries.entries()].filter(([, e]) => e.projectId === projectId).map(([id]) => id)

export function createEntry(projectId: string, settings: TerminalSettings, preference: TerminalRenderer, themeFrom: Element, hooks: EntryHooks): TermEntry {
  const host = document.createElement('div')
  host.className = 'h-full w-full'
  const term = new Terminal({
    fontSize: settings.fontSize,
    fontFamily: monoFont(themeFrom),
    scrollback: settings.scrollback,
    macOptionIsMeta: settings.optionAsMeta,
    allowTransparency: false,
    cursorBlink: true,
    allowProposedApi: true,
    theme: xtermTheme(themeFrom),
  })
  const fit = new FitAddon()
  const search = new SearchAddon()
  term.loadAddon(fit)
  term.loadAddon(search)
  const entry: TermEntry = {
    projectId,
    term,
    fit,
    search,
    host,
    target: null,
    renderer: { kind: 'dom', reason: null },
    write: (bytes) => term.write(bytes),
    mount: () => undefined,
    dispose: () => undefined,
  }
  term.attachCustomKeyEventHandler((e) => {
    const selection = term.hasSelection()
    // keypress/keyup della stessa combinazione: xterm non deve vederli (⇧Invio manderebbe CR).
    if (e.type !== 'keydown') return !swallowed(e, selection)
    const action = keyAction(e, selection)
    if (!action) return true
    e.preventDefault()
    switch (action.kind) {
      case 'send':
        if (entry.target) hooks.input(entry.target, action.data)
        break
      case 'copy':
        void navigator.clipboard?.writeText(term.getSelection()).catch(() => undefined)
        break
      case 'search':
        hooks.search(entry.target)
        break
      case 'zoom':
        hooks.zoom(action.delta)
        break
    }
    return false
  })
  const onData = term.onData((d) => entry.target && hooks.input(entry.target, d))
  const onResize = term.onResize(({ cols, rows }) => entry.target && hooks.resize(entry.target, cols, rows))
  let detach = () => undefined as void
  let opened = false
  entry.mount = (container) => {
    if (host.parentElement !== container) container.appendChild(host)
    if (!opened) {
      // xterm misura il carattere all'apertura: l'elemento deve essere già nel documento.
      opened = true
      term.open(host)
      const r = attachRenderer(term, preference, () => new WebglAddon(), (state) => {
        entry.renderer = state
        hooks.rendererChanged(state)
      })
      entry.renderer = r.state
      detach = r.detach
    }
    try {
      fit.fit()
    } catch {
      /* contenitore ancora senza dimensioni */
    }
  }
  entry.dispose = () => {
    onData.dispose()
    onResize.dispose()
    detach()
    term.dispose()
    host.remove()
  }
  return entry
}
