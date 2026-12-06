// Mette il tema dell'app sulla radice del documento e segue il chiaro/scuro di macOS.
// Il riquadro e la barra 2 prendono il tema del progetto con `useThemeFor`.

import { useEffect, useMemo, type ReactNode } from 'react'
import { useShallow } from 'zustand/react/shallow'
import type { DesignTokens } from '../ipc/types'
import { useApp } from '../state/store'
import { terminalLook } from '../terminal/palette'
import { customThemeCss } from './custom'
import { effectiveThemeId, resolveTheme, type Resolved } from './theme'

/** I temi personalizzati che si sanno disegnare (con token validi). */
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

/** Il tema di un progetto: il suo se c'è (e si sa disegnare), se no quello dell'app. */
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

  useEffect(() => {
    const el = document.documentElement
    el.dataset.look = r.look
    el.dataset.mode = r.mode
    if (r.custom) el.dataset.theme = r.id
    else delete el.dataset.theme
  }, [r.look, r.mode, r.custom, r.id])

  // T10b: Rust sceglie il tema di Claude (`light-ansi` / `dark-ansi`) dalla variante effettiva.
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
