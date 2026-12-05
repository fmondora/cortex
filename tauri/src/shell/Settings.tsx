// Impostazioni: si aprono dalla barra 1. Tema dell'app (con anteprime), temi personalizzati
// (solo elencati in T0), Terminale (T2), cartella dati.

import { useEffect, useRef } from 'react'
import type { ClaudeRenderer, TerminalRenderer } from '../ipc/types'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { webglBrokenReason } from '../terminal/renderer'
import { ThemePicker } from './ThemePicker'

const CLAUDE_RENDERERS: { value: ClaudeRenderer; label: string }[] = [
  { value: 'auto', label: 'Automatico (decide Claude Code)' },
  { value: 'fullscreen', label: 'Schermo intero' },
  { value: 'classic', label: 'Classico (scorrimento)' },
]

/** Impostazioni › Terminale: disegno (WebGL o DOM), renderer di Claude, carattere. */
export function TerminalSettingsSection() {
  const renderer = useApp((s) => s.settings.terminalRenderer)
  const claude = useApp((s) => s.settings.claudeRenderer)
  const update = useApp((s) => s.updateSettings)
  const ts = useWork((s) => s.terminalSettings)
  const broken = webglBrokenReason()
  return (
    <section className="mt-5 border-t border-line pt-4" aria-label="Terminale">
      <h3 className="mb-2 text-[13px] font-medium">Terminale</h3>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          Disegno con WebGL
          <span className="block text-[11.5px] text-muted">{broken ?? 'Spento: disegno DOM, più lento ma sempre disponibile.'}</span>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-label="Disegno con WebGL"
          checked={renderer === 'webgl'}
          onChange={(e) => update({ terminalRenderer: (e.target.checked ? 'webgl' : 'dom') as TerminalRenderer })}
        />
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>Claude Code nel terminale</span>
        <select aria-label="Renderer di Claude Code" value={claude} onChange={(e) => update({ claudeRenderer: e.target.value as ClaudeRenderer })} className="rounded-lg border border-line bg-bg px-2 py-0.5">
          {CLAUDE_RENDERERS.map((r) => (
            <option key={r.value} value={r.value}>
              {r.label}
            </option>
          ))}
        </select>
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>Dimensione del carattere</span>
        <input
          type="number"
          aria-label="Dimensione del carattere del terminale"
          min={8}
          max={36}
          value={ts.fontSize}
          onChange={(e) => {
            const n = Number(e.target.value)
            if (Number.isFinite(n) && n >= 8 && n <= 36) void useWork.getState().saveTerminalSettings({ ...ts, fontSize: n })
          }}
          className="w-16 rounded-lg border border-line bg-bg px-2 py-0.5 text-right"
        />
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>Option come Meta</span>
        <input type="checkbox" aria-label="Option come Meta" checked={ts.optionAsMeta} onChange={(e) => void useWork.getState().saveTerminalSettings({ ...ts, optionAsMeta: e.target.checked })} />
      </label>
      <p className="mt-1 text-[11.5px] leading-4 text-muted">Il disegno vale per i terminali aperti da qui in poi; il renderer di Claude dal prossimo avvio di Claude Code.</p>
    </section>
  )
}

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
      <TerminalSettingsSection />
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
