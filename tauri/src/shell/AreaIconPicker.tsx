// T22c (I17): the area icon picker, from the area's menu in sidebar 1 («Change icon…») and the Icon row of
// sidebar 2. Tabs Emoji · Icons · Image (← → between tabs), a search, a grid of choices (arrow keys move,
// Enter or a click picks and closes), «Remove icon» back to the initials. Esc closes; focus returns
// where it was. A read-only data folder shows the choices disabled.

import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { ImagePlus, Search, X } from 'lucide-react'
import type { Project } from '../ipc/types'
import { useAreaIcon, useAreaIcons } from '../state/areaIcons'
import { useApp } from '../state/store'
import { AREA_EMOJI, AREA_LUCIDE, isOneEmoji, matches } from '../ui/areaIcons'
import { L, P, T } from '../ui/labels'
import { AreaMark } from './AreaMark'

export type PickerTab = 'emoji' | 'icons' | 'image'
const TABS: PickerTab[] = ['emoji', 'icons', 'image']
const TAB_LABEL: Record<PickerTab, string> = { emoji: L.iconEmoji, icons: L.iconIcons, image: L.iconImage }
const COLS = 8

/** Arrow keys inside a grid of buttons: the focus moves by one, or by a row. */
function onGridKey(e: ReactKeyboardEvent<HTMLDivElement>) {
  const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: COLS, ArrowUp: -COLS }[e.key]
  if (!step) return
  const items = [...e.currentTarget.querySelectorAll<HTMLButtonElement>('button[data-choice]')]
  const at = items.indexOf(document.activeElement as HTMLButtonElement)
  if (at < 0) return
  e.preventDefault()
  items[Math.max(0, Math.min(items.length - 1, at + step))]?.focus()
}

export function AreaIconPicker({ area, onClose, initialTab }: { area: Pick<Project, 'id' | 'name'>; onClose(): void; initialTab?: PickerTab }) {
  const icon = useAreaIcon(area.id)
  const api = useAreaIcons((s) => s.api)
  const error = useAreaIcons((s) => s.error)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [tab, setTab] = useState<PickerTab>(initialTab ?? (icon?.kind === 'lucide' ? 'icons' : icon?.kind === 'image' ? 'image' : 'emoji'))
  const [q, setQ] = useState('')
  const [typed, setTyped] = useState('')
  const [busy, setBusy] = useState(false)
  const back = useRef<Element | null>(document.activeElement)
  const search = useRef<HTMLInputElement>(null)

  useEffect(() => {
    useAreaIcons.getState().clearError()
    return () => {
      if (back.current instanceof HTMLElement && back.current.isConnected) back.current.focus()
    }
  }, [])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        e.stopPropagation()
        onClose()
      }
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [onClose])
  // The search has the focus when the picker opens; ← → on the tabs keep it on the tabs.
  useEffect(() => search.current?.focus(), [])

  const emoji = useMemo(() => AREA_EMOJI.filter((x) => matches(q, x.words, x.emoji)), [q])
  const lucide = useMemo(() => AREA_LUCIDE.filter((x) => matches(q, x.name, x.words)), [q])

  /** Applies a change; closes on success, stays open with the reason on refusal. */
  const apply = async (run: () => Promise<boolean>) => {
    if (!writable || busy) return
    setBusy(true)
    const ok = await run()
    setBusy(false)
    if (ok) onClose()
  }
  const s = useAreaIcons.getState()
  const pickImage = async () => {
    if (!api || !writable) return
    const path = await api.pickIconImage()
    if (path) await apply(() => s.setImage(area.id, path))
  }

  const onTabsKey = (e: ReactKeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
    if (!d) return
    e.preventDefault()
    const next = TABS[(TABS.indexOf(tab) + d + TABS.length) % TABS.length]
    setTab(next)
    document.getElementById(`icon-tab-${next}`)?.focus()
  }

  const choice = 'grid size-9 place-items-center rounded-lg text-[20px] hover:bg-hover focus-visible:bg-hover focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-40'
  return (
    <div className="fixed inset-0 z-50" role="presentation">
      <div className="absolute inset-0 bg-black/15" onMouseDown={onClose} aria-hidden />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={T.iconOf(area.name)}
        data-testid="icon-picker"
        className="palette-enter absolute top-[12vh] left-1/2 flex max-h-[76vh] w-[min(420px,94vw)] -translate-x-1/2 flex-col overflow-hidden rounded-2xl border border-line bg-panel text-fg shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
      >
        <div className="flex items-center gap-3 px-4 pt-4 pb-2">
          <AreaMark area={area} size={28} fallback="initials" />
          <h2 className="min-w-0 flex-1 truncate text-[14px] font-semibold">{T.iconOf(area.name)}</h2>
          <button type="button" onClick={onClose} aria-label={L.close} className="grid size-7 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
            <X className="size-4" aria-hidden />
          </button>
        </div>
        <div role="tablist" aria-label={L.iconKinds} onKeyDown={onTabsKey} className="mx-4 flex gap-0.5 rounded-full bg-hover p-0.5">
          {TABS.map((t) => (
            <button
              key={t}
              id={`icon-tab-${t}`}
              type="button"
              role="tab"
              aria-selected={tab === t}
              aria-controls="icon-panel"
              tabIndex={tab === t ? 0 : -1}
              onClick={() => setTab(t)}
              className={`flex-1 rounded-full px-3 py-0.5 text-[12.5px] ${tab === t ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
            >
              {TAB_LABEL[t]}
            </button>
          ))}
        </div>

        <div id="icon-panel" role="tabpanel" aria-labelledby={`icon-tab-${tab}`} className="min-h-0 flex-1 overflow-y-auto px-4 pt-3 pb-2">
          {tab !== 'image' && (
            <label className="mb-2 flex items-center gap-2 rounded-lg border border-line bg-bg px-2.5 py-1">
              <Search className="size-3.5 shrink-0 text-muted" aria-hidden />
              <input
                ref={search}
                value={q}
                onChange={(e) => setQ(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowDown') {
                    e.preventDefault()
                    document.querySelector<HTMLButtonElement>('[data-testid="icon-picker"] button[data-choice]')?.focus()
                  }
                }}
                aria-label={L.searchIcons}
                placeholder={L.search}
                className="min-w-0 flex-1 bg-transparent text-[13px] outline-none"
              />
            </label>
          )}
          {tab === 'emoji' && (
            <>
              <div role="group" aria-label={L.iconEmoji} onKeyDown={onGridKey} className="grid grid-cols-8 gap-0.5">
                {emoji.map((x) => (
                  <button
                    key={x.emoji}
                    type="button"
                    data-choice
                    data-emoji={x.emoji}
                    aria-label={`${x.emoji} ${x.words}`}
                    aria-pressed={icon?.kind === 'emoji' && icon.value === x.emoji}
                    disabled={!writable}
                    onClick={() => void apply(() => s.setEmoji(area.id, x.emoji))}
                    className={choice}
                  >
                    {x.emoji}
                  </button>
                ))}
              </div>
              {emoji.length === 0 && <p className="py-3 text-center text-[12.5px] text-muted">{T.noIconMatch(q.trim())}</p>}
              <form
                className="mt-3 flex items-center gap-2"
                onSubmit={(e) => {
                  e.preventDefault()
                  const v = typed.trim()
                  if (isOneEmoji(v)) void apply(() => s.setEmoji(area.id, v))
                }}
              >
                <input
                  value={typed}
                  onChange={(e) => setTyped(e.target.value)}
                  aria-label={P.typeEmoji}
                  placeholder={P.typeEmoji}
                  disabled={!writable}
                  className="min-w-0 flex-1 rounded-lg border border-line bg-bg px-2.5 py-1 text-[13px] outline-none"
                />
                <button type="submit" disabled={!writable || !isOneEmoji(typed.trim())} className="rounded-full bg-accent px-3 py-0.5 text-[12.5px] text-on-accent disabled:opacity-40">
                  {L.useEmoji}
                </button>
              </form>
              {typed.trim() && !isOneEmoji(typed.trim()) && <p className="mt-1 text-[12px] text-muted">{P.oneEmoji}</p>}
            </>
          )}
          {tab === 'icons' && (
            <>
              <div role="group" aria-label={L.iconIcons} onKeyDown={onGridKey} className="grid grid-cols-8 gap-0.5">
                {lucide.map(({ name, Icon }) => (
                  <button
                    key={name}
                    type="button"
                    data-choice
                    data-icon={name}
                    aria-label={name}
                    title={name}
                    aria-pressed={icon?.kind === 'lucide' && icon.value === name}
                    disabled={!writable}
                    onClick={() => void apply(() => s.setLucide(area.id, name))}
                    className={choice}
                  >
                    <Icon className="size-[18px]" aria-hidden />
                  </button>
                ))}
              </div>
              {lucide.length === 0 && <p className="py-3 text-center text-[12.5px] text-muted">{T.noIconMatch(q.trim())}</p>}
            </>
          )}
          {tab === 'image' && (
            <div className="flex flex-col items-start gap-2 py-2">
              <button
                type="button"
                data-testid="choose-icon-image"
                disabled={!writable || busy}
                onClick={() => void pickImage()}
                className="flex items-center gap-2 rounded-full border border-line px-3 py-1 text-[13px] hover:border-fg/40 disabled:opacity-40"
              >
                <ImagePlus className="size-4" aria-hidden />
                {L.chooseImage}
              </button>
              <p className="text-[12px] text-muted">{P.iconImageHint}</p>
            </div>
          )}
          {error && (
            <p role="alert" data-testid="icon-error" className="mt-2 rounded-lg bg-bubble px-3 py-1.5 text-[12.5px]">
              {error}
            </p>
          )}
        </div>

        <div className="flex items-center justify-between gap-2 border-t border-line px-4 py-2.5">
          {!writable ? <span className="text-[12px] text-muted">{L.readOnly}</span> : <span />}
          {icon && (
            <button
              type="button"
              data-testid="picker-remove-icon"
              disabled={!writable || busy}
              onClick={() => void apply(() => s.remove(area.id))}
              className="rounded-full border border-line px-3 py-0.5 text-[12.5px] text-muted hover:border-fg/40 hover:text-fg disabled:opacity-40"
            >
              {L.removeIcon}
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
