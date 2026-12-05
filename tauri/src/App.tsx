import { useEffect, useRef } from 'react'
import type { IpcClient } from './ipc/client'
import { toCortexError } from './ipc/client'
import { useApp } from './state/store'
import { MainPane } from './shell/MainPane'
import { Rail } from './shell/Rail'
import { ReadOnlyBanner } from './shell/ReadOnlyBanner'
import { Sidebar2 } from './shell/Sidebar2'
import { ThemeProvider, useAppTheme } from './themes/ThemeProvider'

/** ⌘B (o Ctrl+B) apre e chiude la barra 2. */
export function useSidebarShortcut() {
  const toggle = useApp((s) => s.toggleSidebar2)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'b') {
        e.preventDefault()
        toggle()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [toggle])
}

/** Con CORTEX_SMOKE: dopo il primo disegno conta ciò che è davvero nel DOM e lo riporta a Rust. */
function useSmokeReport() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const theme = useAppTheme()
  const sent = useRef(false)
  useEffect(() => {
    if (!boot?.smoke || !api || sent.current) return
    sent.current = true
    // setTimeout e non requestAnimationFrame: con la finestra nascosta rAF può non arrivare mai.
    setTimeout(() => {
      const projects = document.querySelectorAll('[data-testid="project-tile"]').length
      const missing = document.querySelectorAll('[data-testid="missing-mark"]').length
      const rendered = document.querySelector('[aria-label="Navigazione"]') !== null
      void api.smokeReport({ rendered, theme: theme.id, projects, missing })
    }, 0)
  }, [boot, api, theme.id])
}

export function Shell() {
  useSidebarShortcut()
  useSmokeReport()
  return (
    <div className="flex h-full flex-col">
      <ReadOnlyBanner />
      <div className="flex min-h-0 flex-1">
        <Rail />
        <Sidebar2 />
        <MainPane />
      </div>
    </div>
  )
}

export default function App({ api }: { api: IpcClient }) {
  const boot = useApp((s) => s.boot)
  const bootError = useApp((s) => s.bootError)
  const init = useApp((s) => s.init)
  const failBoot = useApp((s) => s.failBoot)

  useEffect(() => {
    api.bootInfo().then(
      (b) => init(b, api),
      (e) => failBoot(toCortexError(e)),
    )
  }, [api, init, failBoot])

  return (
    <ThemeProvider>
      {bootError ? (
        <div role="alert" className="mx-auto max-w-[560px] px-8 py-24 text-[15px] leading-7">
          <h1 className="text-[22px] font-semibold">Cortex non è partito</h1>
          <p className="mt-2 text-muted">{bootError.message}</p>
        </div>
      ) : boot ? (
        <Shell />
      ) : (
        <div className="h-full" aria-busy="true" />
      )}
    </ThemeProvider>
  )
}
