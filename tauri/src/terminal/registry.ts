// xterm instances live for the whole app session, one per terminal: switching view (Chat · Terminal,
// another project) moves the element, closes nothing and does not lose the scrollback. The process
// lives in Rust; closing the view never ends it.

import { FitAddon } from '@xterm/addon-fit'
import { SearchAddon } from '@xterm/addon-search'
import { WebglAddon } from '@xterm/addon-webgl'
import { Terminal } from '@xterm/xterm'
import type { TerminalRenderer, TerminalSettings } from '../ipc/types'
import { useApp } from '../state/store'
import type { Look, Mode } from '../themes/theme'
import { keyAction, swallowed } from './keys'
import { Marks } from './marks'
import { terminalLook, xtermThemeOf, type TerminalColors, type TerminalLook, type ThemeRef } from './palette'
import { attachRenderer, type RendererState } from './renderer'

export type TermEntry = {
  projectId: string
  term: Terminal
  fit: FitAddon
  search: SearchAddon
  renderer: RendererState
  /** T10b: the marks on your lines (shell and Claude), ⌘↑/⌘↓, «only mine». */
  marks: Marks
  /** T10b: the colors in use (from the theme or classic). */
  look: TerminalLook
  /** T10b: applies the pane's theme and colors (at every theme, variant or setting change). */
  applyTheme(themeFrom: Element, colors: TerminalColors): void
  /** Element xterm was opened on (it moves between containers). */
  host: HTMLDivElement
  /** Id of the Rust terminal the input goes to (`null` until it is open). */
  target: string | null
  /** Bytes arrived: the current process channel writes here (even before mounting). */
  write(bytes: Uint8Array): void
  /** Puts the terminal in the container (opens it the first time, then moves it) and fits it. */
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

const LOOKS: Look[] = ['cortex', 'teamsystem', 'sacredspace']

/** The container's theme (the nearest `data-look`/`data-mode`/`data-theme` attributes). A custom
 *  theme brings its tokens from startup. */
export function themeRefOf(el: Element): ThemeRef {
  const host = el.closest('[data-look]') ?? document.documentElement
  const look = (LOOKS as string[]).includes(host.getAttribute('data-look') ?? '') ? (host.getAttribute('data-look') as Look) : 'cortex'
  const mode: Mode = host.getAttribute('data-mode') === 'dark' ? 'dark' : 'light'
  const id = host.getAttribute('data-theme')
  const tokens = id ? (useApp.getState().boot?.themes.find((t) => t.id === id)?.tokens ?? null) : null
  return { look, mode, tokens }
}

/** T10b: the terminal's colors from the pane's theme: solid background (no transparency), text,
 *  cursor, selection, scrollbar and the 16 ANSI colors («From the theme»), or xterm's («Classic»). */
export function xtermTheme(el: Element, colors: TerminalColors = 'theme') {
  return xtermThemeOf(terminalLook(themeRefOf(el), colors))
}

export function monoFont(el: Element) {
  return getComputedStyle(el).getPropertyValue('--mono-font').trim() || 'ui-monospace, "SF Mono", Menlo, monospace'
}

/** A project's instances (to remove those of closed terminals). */
export const entriesOf = (projectId: string) => [...entries.entries()].filter(([, e]) => e.projectId === projectId).map(([id]) => id)

export function createEntry(projectId: string, settings: TerminalSettings, preference: TerminalRenderer, themeFrom: Element, hooks: EntryHooks): TermEntry {
  const host = document.createElement('div')
  host.className = 'h-full w-full'
  const look = terminalLook(themeRefOf(themeFrom), settings.colors ?? 'theme')
  const term = new Terminal({
    fontSize: settings.fontSize,
    fontFamily: monoFont(themeFrom),
    scrollback: settings.scrollback,
    macOptionIsMeta: settings.optionAsMeta,
    allowTransparency: false,
    cursorBlink: true,
    allowProposedApi: true,
    theme: xtermThemeOf(look),
    minimumContrastRatio: look.minimumContrastRatio,
    // The mark ticks next to the scrollbar.
    overviewRuler: { width: 8 },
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
    marks: null as unknown as Marks,
    look,
    applyTheme: () => undefined,
    write: (bytes) => term.write(bytes),
    mount: () => undefined,
    dispose: () => undefined,
  }
  entry.marks = new Marks(term, () => ({ accent: entry.look.accent, danger: entry.look.danger }))
  entry.marks.shellMarks = settings.shellMarks ?? true
  entry.applyTheme = (el, colors) => {
    entry.look = terminalLook(themeRefOf(el), colors)
    term.options.theme = xtermThemeOf(entry.look)
    term.options.minimumContrastRatio = entry.look.minimumContrastRatio
    entry.marks.recolor()
  }
  term.attachCustomKeyEventHandler((e) => {
    const selection = term.hasSelection()
    // keypress/keyup of the same combination: xterm must not see them (⇧Enter would send CR).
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
      case 'mark':
        entry.marks.navigate(action.dir)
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
      // xterm measures the font when opening: the element must already be in the document.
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
      /* container without a size yet */
    }
  }
  entry.dispose = () => {
    entry.marks.dispose()
    onData.dispose()
    onResize.dispose()
    detach()
    term.dispose()
    host.remove()
  }
  return entry
}
