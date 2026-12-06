// T10b: the terminal takes the theme (ANSI palette, contrast, «Classic», custom themes' `terminal`
// key) and the marks on your lines (shell OSC 133, Claude's `❯ ` fallback that turns itself off,
// ⌘↑/⌘↓, «only mine»), plus the items in Settings › Terminal. xterm is the real one, without `open()`
// (in jsdom the parser, markers and decorations work; drawing does not).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { Terminal } from '@xterm/xterm'
import { beforeEach, describe, expect, it } from 'vitest'
import type { DesignTokens, TerminalSettings } from '../ipc/types'
import { TerminalColorsSettings } from '../shell/Settings'
import { useApp } from '../state/store'
import { DEFAULT_TERMINAL_SETTINGS, useWork } from '../state/work'
import { keyAction } from '../terminal/keys'
import { findInLines, isUserLine, navTarget } from '../terminal/marks'
import { ANSI_KEYS, BUILT_IN_BASE, CLASSIC_ANSI, contrast, MIN_CONTRAST, terminalLook } from '../terminal/palette'
import { createEntry, xtermTheme } from '../terminal/registry'
import type { Look, Mode } from '../themes/theme'
import { L } from '../ui/labels'
import { fakeBackend, makeBoot, resetStore } from './helpers'

beforeEach(() => resetStore())

const themed = (look: string, mode: Mode, id?: string) => {
  const el = document.createElement('div')
  el.setAttribute('data-look', look)
  el.setAttribute('data-mode', mode)
  if (id) el.setAttribute('data-theme', id)
  document.body.appendChild(el)
  return el
}

const noop = () => undefined
const hooks = { input: noop, resize: noop, search: noop, zoom: noop, rendererChanged: noop }

/** A custom theme as Rust gives it (all keys present). */
function customTokens(over: Partial<DesignTokens> = {}): DesignTokens {
  const c = (light: string, dark: string | null = null) => ({ light, dark, opacity: null })
  const font = { textStyle: 'body', size: null, weight: null, uppercase: null, tracking: null }
  return {
    id: 'notte',
    name: 'Notte',
    colors: {
      accent: c('#7a3fd1', '#c9a6ff'),
      surface: c('#fffdf7', '#101418'),
      surfaceMuted: c('system:quaternary'),
      ink: c('#22201c', '#e6e2da'),
      ink2: c('system:secondary'),
      ink3: c('system:tertiary'),
      rule: c('system:separator'),
      success: c('system:green'),
      warning: c('system:orange'),
      danger: c('system:red'),
      info: c('system:blue'),
      tagBackground: c('system:purple'),
      tagForeground: c('system:purple'),
      wikilinkForeground: c('system:link'),
      badgeBackground: c('system:quaternary'),
      badgeForeground: c('system:secondary'),
    },
    typography: { family: null, fallbackFamilies: null, title: font, h1: font, h2: font, h3: font, body: font, small: font, caption: font, eyebrow: null },
    spacing: [4, 8],
    radii: { xs: 3, sm: 6, md: 10, lg: 16, pill: 999 },
    ...over,
  }
}

const write = (t: Terminal, data: string) => new Promise<void>((r) => t.write(data, r))

describe('criterion 1: palette from the theme', () => {
  const LOOKS: Look[] = ['cortex', 'teamsystem', 'sacredspace']
  for (const look of LOOKS)
    for (const mode of ['light', 'dark'] as Mode[])
      it(`${look} ${mode}: 16 colors with contrast ≥ 4.5 on the background (except the one with the background color)`, () => {
        const t = xtermTheme(themed(look, mode)) as Record<string, string>
        expect(t.background).toBe(BUILT_IN_BASE[look][mode].background)
        // On light themes white is the surface, on dark ones black: they are there for backgrounds.
        const exempt = mode === 'light' ? 'white' : 'black'
        for (const k of ANSI_KEYS) {
          expect(t[k], k).toMatch(/^#[0-9a-f]{6}$/)
          if (k !== exempt) expect(contrast(t[k], t.background), `${look} ${mode} ${k}`).toBeGreaterThanOrEqual(MIN_CONTRAST)
        }
        // The mapping: red = the theme's error, magenta = accent (if already readable).
        const base = BUILT_IN_BASE[look][mode]
        if (contrast(base.danger, base.background) >= MIN_CONTRAST) expect(t.red).toBe(base.danger)
        if (contrast(base.accent, base.background) >= MIN_CONTRAST) expect(t.magenta).toBe(base.accent)
        // Bright: lighter on dark themes, darker on light ones.
        const lum = (c: string) => contrast(c, '#000000')
        if (mode === 'dark') expect(lum(t.brightRed)).toBeGreaterThanOrEqual(lum(t.red))
        else expect(lum(t.brightRed)).toBeLessThanOrEqual(lum(t.red))
      })

  it('a custom theme: its colors, and the `terminal` key wins over the mapping', () => {
    const plain = customTokens()
    const withTerminal = customTokens({ id: 'notte2', terminal: { red: { light: '#b00020', dark: '#ff8a80', opacity: null }, brightBlue: { light: '#123456', dark: null, opacity: null } } })
    act(() => useApp.setState({ boot: makeBoot({ themes: [{ id: 'notte', name: 'Notte', custom: true, tokens: plain }, { id: 'notte2', name: 'Notte 2', custom: true, tokens: withTerminal }] }) }))
    const a = xtermTheme(themed('cortex', 'light', 'notte')) as Record<string, string>
    expect(a.magenta).toBe('#7a3fd1')
    // Background: 5% ink over the surface, like custom themes' `--term-bg`.
    expect(a.background).toBe('#f4f2ec')
    for (const k of ANSI_KEYS) if (k !== 'white') expect(contrast(a[k], a.background)).toBeGreaterThanOrEqual(MIN_CONTRAST)
    const b = xtermTheme(themed('cortex', 'light', 'notte2')) as Record<string, string>
    expect(b.red).toBe('#b00020')
    expect(b.brightBlue).toBe('#123456')
    const d = xtermTheme(themed('cortex', 'dark', 'notte2')) as Record<string, string>
    expect(d.red).toBe('#ff8a80')
    expect(d.background).toBe('#1b1e22')
  })

  it('«Classic» restores xterm\'s palette; minimumContrastRatio 4.5 with the theme, 1 with classic', () => {
    const el = themed('cortex', 'light')
    const c = xtermTheme(el, 'classic') as Record<string, string>
    for (const k of ANSI_KEYS) expect(c[k]).toBe(CLASSIC_ANSI[k])
    expect(terminalLook({ look: 'cortex', mode: 'light' }).minimumContrastRatio).toBe(4.5)
    const e = createEntry('P', DEFAULT_TERMINAL_SETTINGS, 'dom', el, hooks)
    expect(e.term.options.minimumContrastRatio).toBe(4.5)
    expect((e.term.options.theme as Record<string, string>).red).toBe(BUILT_IN_BASE.cortex.light.danger)
    e.applyTheme(el, 'classic')
    expect(e.term.options.minimumContrastRatio).toBe(1)
    expect((e.term.options.theme as Record<string, string>).red).toBe(CLASSIC_ANSI.red)
    // Variant change: the palette is recomputed at once.
    el.setAttribute('data-mode', 'dark')
    e.applyTheme(el, 'theme')
    expect(e.term.options.theme?.background).toBe(BUILT_IN_BASE.cortex.dark.background)
    e.dispose()
  })
})

/** As zsh writes it with Cortex's integration (A in precmd, B at the end of the prompt, C, D). */
const prompt = '\x1b]133;A\x07alfa % \x1b]133;B\x07'
const run = (cmd: string, out: string, code: number) => `${cmd}\r\n\x1b]133;C\x07${out}\x1b]133;D;${code}\x07`

function shell(settings: Partial<TerminalSettings> = {}) {
  const e = createEntry('P', { ...DEFAULT_TERMINAL_SETTINGS, ...settings }, 'dom', themed('cortex', 'light'), hooks)
  e.marks.setProgram('shell')
  return e
}

describe('criterion 3 (view): shell OSC 133 marks', () => {
  it('two commands = two marks, the second with an error; an empty Enter marks nothing', async () => {
    const e = shell()
    await write(e.term, prompt + run('echo a', 'a\r\n', 0) + prompt + '\r\n' + prompt + run('false', '', 1) + prompt)
    const marks = e.marks.list('shell')
    expect(marks).toHaveLength(2)
    expect(marks.map((m) => m.error)).toEqual([false, true])
    // The bar is on the command's line.
    expect(e.term.buffer.active.getLine(marks[0].marker.line)?.translateToString(true)).toBe('alfa % echo a')
    expect(e.term.buffer.active.getLine(marks[1].marker.line)?.translateToString(true)).toBe('alfa % false')
    e.dispose()
  })

  it('switch off: no marks', async () => {
    const e = shell({ shellMarks: false })
    await write(e.term, prompt + run('echo a', 'a\r\n', 0) + prompt)
    expect(e.marks.list()).toHaveLength(0)
    e.dispose()
  })

  it('OSC 8 links and URLs take the accent color', async () => {
    const e = shell()
    const decorations: { x?: number; width?: number; foregroundColor?: string }[] = []
    const reg = e.term.registerDecoration.bind(e.term)
    e.term.registerDecoration = (o) => (decorations.push(o), reg(o))
    await write(e.term, 'vedi \x1b]8;;https://example.invalid/a\x07il sito\x1b]8;;\x07 e https://example.invalid/b.\r\n')
    e.marks.scan()
    const accent = e.look.accent
    expect(decorations.filter((d) => d.foregroundColor === accent).map((d) => [d.x, d.width])).toEqual([
      [5, 7],
      [15, 25],
    ])
    e.dispose()
  })
})

describe('criterion 4: Claude, fallback on «❯ » lines', () => {
  it("the fake's ❯ lines have the mark; the input box does not", async () => {
    const e = shell()
    e.marks.setProgram('claude')
    await write(e.term, 'claude-finto pronto> ciao\r\n❯ ciao\r\neco: ciao\r\n────────\r\n❯ \r\n❯ scrivi qui\r\n────────\r\n')
    e.marks.scan()
    const claude = e.marks.list('claude')
    expect(claude).toHaveLength(1)
    expect(e.term.buffer.active.getLine(claude[0].marker.line)?.translateToString(true)).toBe('❯ ciao')
    e.marks.promptSubmitted(0)
    await new Promise((r) => setTimeout(r, 10))
    // The message was there: the fallback stays on.
    expect(e.marks.claude).toBe('on')
    e.dispose()
  })

  it('FAKE_CLAUDE_NO_ECHO: after the first UserPromptSubmit without lines the fallback turns off', async () => {
    const e = shell()
    e.marks.setProgram('claude')
    let off = 0
    e.marks.onClaudeDisabled = () => off++
    await write(e.term, 'claude-finto pronto> ciao\r\neco: ciao\r\nclaude-finto pronto> ')
    e.marks.promptSubmitted(0)
    await new Promise((r) => setTimeout(r, 10))
    expect(e.marks.claude).toBe('disabled')
    expect(off).toBe(1)
    // Off: later ❯ lines stay without a mark too.
    await write(e.term, '\r\n❯ dopo\r\n')
    e.marks.scan()
    expect(e.marks.list('claude')).toHaveLength(0)
    e.dispose()
  })

  it('isUserLine: prefix, box between two rules, empty text', () => {
    expect(isUserLine('❯ ciao', 'eco', 'eco: ciao')).toBe(true)
    expect(isUserLine('❯ ciao', '─────', '─────')).toBe(false)
    expect(isUserLine('❯ ', '', '')).toBe(false)
    expect(isUserLine('> ciao', '', '')).toBe(false)
  })
})

describe('criterion 5: navigation and «only mine»', () => {
  it('navTarget and findInLines', () => {
    expect(navTarget([3, 10, 20], 15, -1)).toBe(10)
    expect(navTarget([3, 10, 20], 15, 1)).toBe(20)
    expect(navTarget([3, 10, 20], 3, -1)).toBeNull()
    const rows = [
      { line: 2, text: 'alfa % echo uno' },
      { line: 9, text: 'alfa % ls' },
      { line: 14, text: 'alfa % echo due' },
    ]
    expect(findInLines(rows, 'ECHO', null, 1)).toEqual({ line: 2, col: 7 })
    expect(findInLines(rows, 'echo', 2, 1)).toEqual({ line: 14, col: 7 })
    expect(findInLines(rows, 'echo', 14, 1)).toEqual({ line: 2, col: 7 })
    expect(findInLines(rows, 'echo', 2, -1)).toEqual({ line: 14, col: 7 })
    expect(findInLines(rows, 'nulla', null, 1)).toBeNull()
  })

  it('⌘↑/⌘↓ go to the marks in the right order, with the line at the top', async () => {
    const e = shell()
    const out = (n: number, tag: string) => Array.from({ length: n }, (_, i) => `${tag} ${i}\r\n`).join('')
    await write(e.term, prompt + run('echo uno', out(40, 'uno'), 0) + prompt + run('echo due', out(40, 'due'), 0) + prompt + run('echo tre', out(40, 'tre'), 0) + prompt)
    const lines = e.marks.list().map((m) => m.marker.line)
    expect(lines).toHaveLength(3)
    const b = () => e.term.buffer.active
    expect(b().viewportY).toBe(b().baseY)
    expect(keyAction({ type: 'keydown', key: 'ArrowUp', metaKey: true, shiftKey: false, ctrlKey: false, altKey: false }, false)).toEqual({ kind: 'mark', dir: -1 })
    expect(keyAction({ type: 'keydown', key: 'ArrowDown', metaKey: true, shiftKey: false, ctrlKey: false, altKey: false }, false)).toEqual({ kind: 'mark', dir: 1 })
    expect(e.marks.navigate(-1)).toBe(true)
    expect(b().viewportY).toBe(lines[2])
    e.marks.navigate(-1)
    expect(b().viewportY).toBe(lines[1])
    e.marks.navigate(-1)
    expect(b().viewportY).toBe(lines[0])
    expect(e.marks.navigate(-1)).toBe(false)
    e.marks.navigate(1)
    expect(b().viewportY).toBe(lines[1])
    e.marks.navigate(1)
    expect(b().viewportY).toBe(lines[2])
    // After the last one: at the bottom.
    expect(e.marks.navigate(1)).toBe(false)
    expect(b().viewportY).toBe(b().baseY)
    e.dispose()
  })

  it('«only mine» finds only the marked lines', async () => {
    const e = shell()
    await write(e.term, prompt + run('echo uno', 'uno\r\necho finto nell’output\r\n', 0) + prompt + run('echo due', 'due\r\n', 0) + prompt)
    const marked = new Set(e.marks.list().map((m) => m.marker.line))
    const seen: number[] = []
    for (let i = 0; i < 3; i++) {
      expect(e.marks.find('echo', 1)).toBe(true)
      seen.push(e.marks.foundLine ?? -1)
    }
    expect(seen.every((l) => marked.has(l))).toBe(true)
    expect(new Set(seen).size).toBe(2)
    expect(e.marks.find('finto', 1)).toBe(false)
    e.dispose()
  })
})

describe('criterion 6: Settings › Terminal › Colors', () => {
  function setup(over: Partial<TerminalSettings> = {}) {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    act(() => {
      useApp.getState().init(boot, be.api)
      useWork.getState().setApi(be.api)
      useWork.setState({ terminalSettings: { ...DEFAULT_TERMINAL_SETTINGS, ...over } })
    })
    render(<TerminalColorsSettings />)
    return be
  }

  it('preview of the 16 colors on the theme background, sample line, «From the theme» ⇄ «Classic»', async () => {
    const be = setup()
    const box = screen.getByTestId('terminal-colors')
    const group = within(box).getByRole('radiogroup', { name: L.terminalColors })
    expect(within(group).getByRole('radio', { name: L.colorsFromTheme })).toHaveAttribute('aria-checked', 'true')
    const swatches = () => screen.getAllByTestId('ansi-swatch').map((s) => s.getAttribute('data-color'))
    expect(swatches()).toHaveLength(16)
    expect(swatches()[1]).toBe(BUILT_IN_BASE.cortex.light.danger)
    expect(screen.getByTestId('terminal-preview')).toHaveStyle({ background: BUILT_IN_BASE.cortex.light.background })
    expect(screen.getByTestId('preview-error')).toHaveTextContent('error')
    expect(screen.getByTestId('preview-mine')).toHaveTextContent('❯')
    fireEvent.click(within(group).getByRole('radio', { name: L.colorsClassic }))
    await waitFor(() => expect(be.api.setTerminalSettings).toHaveBeenCalledWith(expect.objectContaining({ colors: 'classic' })))
    await waitFor(() => expect(swatches()[1]).toBe(CLASSIC_ANSI.red))
  })

  it('switches: Claude uses the theme colors, marks on your lines (on by default)', async () => {
    const be = setup()
    const claude = screen.getByRole('switch', { name: L.claudeThemeColors })
    const marks = screen.getByRole('switch', { name: L.shellMarks })
    expect(claude).toBeChecked()
    expect(marks).toBeChecked()
    fireEvent.click(claude)
    await waitFor(() => expect(be.api.setTerminalSettings).toHaveBeenCalledWith(expect.objectContaining({ claudeThemeColors: false })))
    fireEvent.click(screen.getByRole('switch', { name: L.shellMarks }))
    await waitFor(() => expect(be.api.setTerminalSettings).toHaveBeenCalledWith(expect.objectContaining({ shellMarks: false })))
  })

  it('the labels come from the glossary', () => {
    for (const k of ['terminalColors', 'colorsFromTheme', 'colorsClassic', 'claudeThemeColors', 'shellMarks', 'onlyMine'] as const) expect(L[k]).toBeTruthy()
  })
})

describe("Claude's theme: Rust receives the effective variant", () => {
  it("setTerminalAppearance with dark and the theme's accent", async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    const { ThemeProvider } = await import('../themes/ThemeProvider')
    act(() => useApp.getState().init(boot, be.api))
    render(
      <ThemeProvider>
        <span />
      </ThemeProvider>,
    )
    await waitFor(() => expect(be.api.setTerminalAppearance).toHaveBeenCalledWith({ dark: false, accent: expect.stringMatching(/^#/), background: BUILT_IN_BASE.cortex.light.background }))
    act(() => useApp.getState().setPrefersDark(true))
    await waitFor(() => expect(be.api.setTerminalAppearance).toHaveBeenLastCalledWith(expect.objectContaining({ dark: true, background: BUILT_IN_BASE.cortex.dark.background })))
  })
})
