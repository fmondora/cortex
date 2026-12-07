// Puts the app theme on the document root and follows macOS light/dark.
// The pane and sidebar 2 take the project's theme with `useThemeFor`.

import { useEffect, useMemo, type ReactNode } from 'react'
import { useShallow } from 'zustand/react/shallow'
import type { DesignTokens } from '../ipc/types'
import { useApp } from '../state/store'
import { terminalLook } from '../terminal/palette'
import { customThemeCss } from './custom'
import { effectiveThemeId, resolveTheme, type Resolved } from './theme'
import { applyEditorFont } from '../files/editorFont'

/** The custom themes that can be drawn (with valid tokens). */
export function useCustomThemes(): DesignTokens[] {
  return useApp(useShallow((s) => (s.boot?.themes ?? []).flatMap((t) => (t.custom && t.tokens ? [t.tokens] : []))))
}

const useCustomIds = () => useApp(useShallow((s) => (s.boot?.themes ?? []).filter((t) => t.custom && t.tokens).map((t) => t.id)))

export function useAppTheme(): Resolved {
  const themeId = useApp((s) => s.settings.themeId)
  const variant = useApp((s) => s.settings.variant)
  const dark = useApp((s) => s.prefersDark)
  const custom = useCustomIds()
  return resolveTheme(effectiveThemeId(null, themeId, custom), variant, dark)
}

/** A project's theme: its own if any (and drawable), otherwise the app's. */
export function useThemeFor(projectThemeId: string | null | undefined): Resolved {
  const themeId = useApp((s) => s.settings.themeId)
  const variant = useApp((s) => s.settings.variant)
  const dark = useApp((s) => s.prefersDark)
  const custom = useCustomIds()
  return resolveTheme(effectiveThemeId(projectThemeId, themeId, custom), variant, dark)
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const r = useAppTheme()
  const custom = useCustomThemes()
  const css = useMemo(() => custom.map(customThemeCss).join('\n'), [custom])
  const setPrefersDark = useApp((s) => s.setPrefersDark)
  const api = useApp((s) => s.api)

  useEffect(() => {
    if (typeof window.matchMedia !== 'function') return
    const mq = window.matchMedia('(prefers-color-scheme: dark)')
    const on = () => setPrefersDark(mq.matches)
    on()
    mq.addEventListener('change', on)
    return () => mq.removeEventListener('change', on)
  }, [setPrefersDark])

  // T19b: the note editor's font, at once in every open editor.
  const editorFont = useApp((s) => s.settings.editorFont)
  const editorFontSize = useApp((s) => s.settings.editorFontSize)
  useEffect(() => applyEditorFont(editorFont, editorFontSize), [editorFont, editorFontSize])

  useEffect(() => {
    const el = document.documentElement
    el.dataset.look = r.look
    el.dataset.mode = r.mode
    if (r.custom) el.dataset.theme = r.id
    else delete el.dataset.theme
  }, [r.look, r.mode, r.custom, r.id])

  // T10b: Rust picks Claude's theme (`light-ansi` / `dark-ansi`) from the effective variant.
  const tokens = r.custom ? (custom.find((t) => t.id === r.id) ?? null) : null
  useEffect(() => {
    if (!api) return
    const look = terminalLook({ look: r.look, mode: r.mode, tokens })
    void api.setTerminalAppearance({ dark: r.mode === 'dark', accent: look.accent, background: look.base.background }).catch(() => undefined)
  }, [api, r.look, r.mode, tokens])

  return (
    <>
      {css && <style data-testid="custom-themes">{css}</style>}
      {children}
    </>
  )
}
