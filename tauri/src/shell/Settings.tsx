// Impostazioni: si aprono dalla barra 1. Tema dell'app (con anteprime), temi personalizzati
// (solo elencati in T0), cartella dati.

import { useEffect, useRef } from 'react'
import { useApp } from '../state/store'
import { ThemePicker } from './ThemePicker'

export function Settings() {
  const ref = useRef<HTMLDivElement>(null)
  const boot = useApp((s) => s.boot)
  const setOpen = useApp((s) => s.setSettingsOpen)
  const sessionOnly = useApp((s) => s.sessionOnly)
  const writable = boot?.dataDir.writable ?? false
  const custom = boot?.themes.filter((t) => t.custom) ?? []

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const t = e.target as HTMLElement
      if (!ref.current?.contains(t) && !t.closest('[data-settings-toggle]')) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [setOpen])

  return (
    <div
      ref={ref}
      role="dialog"
      aria-label="Impostazioni"
      className="palette-enter absolute bottom-4 left-full z-40 ml-2 max-h-[calc(100vh-2rem)] w-[400px] overflow-y-auto rounded-2xl border border-line bg-panel p-5 text-left shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
    >
      <h2 className="mb-4 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Impostazioni</h2>
      <h3 className="mb-2 text-[13px] font-medium">Tema dell'app</h3>
      <ThemePicker />
      {custom.length > 0 && (
        <div className="mt-4">
          <h3 className="mb-1 text-[13px] font-medium">Temi personalizzati</h3>
          <ul className="text-[12.5px] text-muted">
            {custom.map((t) => (
              <li key={t.id}>
                <span className="text-fg">{t.name}</span> · personalizzato, arriva in T3
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="mt-5 border-t border-line pt-3 text-[12px] leading-5 text-muted">
        <p>
          Cartella dati: <span className="font-mono text-fg break-all">{boot?.dataDir.path || '—'}</span>
        </p>
        <p>
          {boot?.dataDir.isolated ? 'Isolata (CORTEX_DATA_DIR)' : 'Cartella reale'} · {writable ? 'scrivibile' : 'sola lettura'}
        </p>
        {!writable && sessionOnly && <p>Le modifiche valgono solo per questa sessione.</p>}
        <p className="mt-1">Il tema di un progetto si sceglie dalla sua barra (da T1). ⌘B apre e chiude la seconda barra.</p>
      </div>
    </div>
  )
}
