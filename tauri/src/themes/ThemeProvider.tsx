// Mette il tema dell'app sulla radice del documento e segue il chiaro/scuro di macOS.
// Il riquadro e la barra 2 prendono il tema del progetto con `useThemeFor`.

import { useEffect, type ReactNode } from 'react'
import { useApp } from '../state/store'
import { effectiveThemeId, resolveTheme, type Resolved } from './theme'

export function useAppTheme(): Resolved {
  const themeId = useApp((s) => s.settings.themeId)
  const variant = useApp((s) => s.settings.variant)
  const dark = useApp((s) => s.prefersDark)
  return resolveTheme(effectiveThemeId(null, themeId), variant, dark)
}

/** Il tema di un progetto: il suo se c'è (e si sa disegnare), se no quello dell'app. */
export function useThemeFor(projectThemeId: string | null | undefined): Resolved {
  const themeId = useApp((s) => s.settings.themeId)
  const variant = useApp((s) => s.settings.variant)
  const dark = useApp((s) => s.prefersDark)
  return resolveTheme(effectiveThemeId(projectThemeId, themeId), variant, dark)
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const r = useAppTheme()
  const setPrefersDark = useApp((s) => s.setPrefersDark)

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
  }, [r.look, r.mode])

  return <>{children}</>
}
