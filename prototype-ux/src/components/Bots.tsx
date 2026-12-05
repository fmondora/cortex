import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import {
  ArchiveRestore,
  Archive,
  ArrowLeft,
  ArrowRight,
  BookOpen,
  Bot as BotIcon,
  Brain,
  Check,
  Compass,
  Copy,
  Eye,
  Feather,
  FileText,
  FlaskConical,
  Minus,
  Pause,
  Play,
  Plus,
  Sparkles,
  Sprout,
  Trash2,
  TriangleAlert,
  Undo2,
  Wand2,
  X,
} from 'lucide-react'
import * as D from '../data'
import {
  capabilities,
  DAYS,
  draftFrom,
  draftFromWords,
  modeOf,
  modes,
  platforms,
  templates,
  tid,
  triggersLabel,
  withName,
  type BotDraft,
  type Cap,
  type TemplateKey,
} from '../bots'
import { useStore } from '../store'
import { Markdown } from './Markdown'
import { Segmented, Switch } from './ui'

/* ---------- Aspetto ---------- */

export const BOT_ICONS: Record<string, typeof BotIcon> = {
  flask: FlaskConical,
  eye: Eye,
  book: BookOpen,
  sparkles: Sparkles,
  sprout: Sprout,
  compass: Compass,
  feather: Feather,
  bot: BotIcon,
}
export const BOT_COLORS = ['indigo', 'teal', 'amber', 'pink', 'green', 'slate']

const SIZES = { sm: 'size-9 rounded-xl', md: 'size-10 rounded-2xl', lg: 'size-12 rounded-2xl' } as const

/** L'icona di un bot, nel suo colore. Senza riquadro (`bare`) per la barra stretta. */
export function BotGlyph({
  icon,
  color,
  size = 'md',
  bare,
  className = '',
}: {
  icon: string
  color: string
  size?: keyof typeof SIZES
  bare?: boolean
  className?: string
}) {
  const Icon = BOT_ICONS[icon] ?? BotIcon
  const c = `var(--bot-${color}, var(--accent))`
  if (bare) return <Icon className={`size-[18px] ${className}`} style={{ color: c }} aria-hidden />
  return (
    <span
      className={`grid shrink-0 place-items-center ${SIZES[size]} ${className}`}
      style={{ background: `color-mix(in oklab, ${c} 14%, transparent)` }}
    >
      <Icon className={size === 'lg' ? 'size-5' : 'size-4'} style={{ color: c }} aria-hidden />
    </span>
  )
}

/** Grassetto e `codice`: basta per le righe del registro e della memoria. */
export function Inline({ text }: { text: string }) {
  return (
    <>
      {text.split(/(\*\*[^*]+\*\*|`[^`]+`)/).map((part, i) =>
        part.startsWith('**') ? (
          <strong key={i} className="font-semibold">
            {part.slice(2, -2)}
          </strong>
        ) : part.startsWith('`') ? (
          <code key={i} className="rounded-md bg-bubble px-1.5 py-px font-mono text-[0.86em]">
            {part.slice(1, -1)}
          </code>
        ) : (
          part
        ),
      )}
    </>
  )
}

export function LookPicker({ icon, color, onChange }: { icon: string; color: string; onChange(p: { icon?: string; color?: string }): void }) {
  return (
    <div className="space-y-5">
      <div role="radiogroup" aria-label="Icona" className="flex flex-wrap gap-2">
        {Object.keys(BOT_ICONS).map((k) => {
          const on = k === icon
          return (
            <button
              key={k}
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={`Icona ${k}`}
              onClick={() => onChange({ icon: k })}
              className={`rounded-2xl p-1 transition-[box-shadow,transform] duration-150 active:scale-95 ${on ? 'ring-2 ring-[var(--ring)]' : 'hover:bg-hover'}`}
            >
              <BotGlyph icon={k} color={color} />
            </button>
          )
        })}
      </div>
      <div role="radiogroup" aria-label="Colore" className="flex flex-wrap gap-3">
        {BOT_COLORS.map((c) => {
          const on = c === color
          return (
            <button
              key={c}
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={`Colore ${c}`}
              onClick={() => onChange({ color: c })}
              className={`grid size-8 place-items-center rounded-full transition-transform duration-150 active:scale-90 ${on ? 'ring-2 ring-[var(--ring)] ring-offset-2 ring-offset-[var(--bg)]' : ''}`}
              style={{ background: `var(--bot-${c})` }}
            >
              {on && <Check className="check-pop size-4 text-[var(--bg)]" strokeWidth={3} aria-hidden />}
            </button>
          )
        })}
      </div>
    </div>
  )
}

/* ---------- Campi ---------- */

export function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="block">
      <span className="mb-1.5 block text-[13px] font-medium">{label}</span>
      {children}
      {hint && <span className="mt-1.5 block text-[12.5px] leading-5 text-muted">{hint}</span>}
    </label>
  )
}

const inputCls =
  'w-full rounded-xl border border-line bg-panel px-3.5 py-2.5 text-[15px] transition-colors duration-150 placeholder:text-muted/60 focus:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))] focus:outline-none'

/* ---------- Piattaforma ---------- */

const CAP_CELL: Record<Cap, ReactNode> = {
  sì: (
    <span className="inline-flex items-center gap-1 text-[var(--add-fg)]">
      <Check className="size-3.5" strokeWidth={2.5} aria-hidden /> sì
    </span>
  ),
  no: (
    <span className="inline-flex items-center gap-1 text-[var(--del-fg)]">
      <Minus className="size-3.5" strokeWidth={2.5} aria-hidden /> no
    </span>
  ),
  'da verificare': <span className="text-[12px] text-muted italic">da verificare</span>,
}

export function PlatformPicker({ value, onChange }: { value: D.Platform; onChange(p: D.Platform): void }) {
  return (
    <div className="space-y-5">
      <div role="radiogroup" aria-label="Piattaforma" className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {platforms.map((p) => {
          const on = p.id === value
          return (
            <button
              key={p.id}
              type="button"
              role="radio"
              aria-checked={on}
              onClick={() => onChange(p.id)}
              className={`rounded-2xl border px-4 py-3 text-left transition-[border-color,background-color,box-shadow] duration-150 ${
                on ? 'border-[color-mix(in_oklab,var(--accent)_55%,var(--line))] bg-panel shadow-sm' : 'border-line hover:bg-hover'
              }`}
            >
              <span className="block text-[15px] font-medium">{p.label}</span>
              <span className="block truncate font-mono text-[11.5px] text-muted">{p.cli}</span>
            </button>
          )
        })}
      </div>
      <div className="overflow-x-auto rounded-2xl border border-line bg-panel">
        <table className="w-full text-[13px]">
          <caption className="sr-only">Capacità per piattaforma</caption>
          <thead>
            <tr className="text-left text-[12px] text-muted">
              <th className="px-4 py-2.5 font-medium">Capacità</th>
              {platforms.map((p) => (
                <th key={p.id} className={`px-3 py-2.5 font-medium transition-colors duration-150 ${p.id === value ? 'text-fg' : ''}`}>
                  {p.label}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {capabilities.map((c) => (
              <tr key={c.label} className="border-t border-line">
                <th scope="row" className="px-4 py-2 text-left font-normal" title={c.note}>
                  {c.label}
                  <span className="block text-[11.5px] leading-4 text-muted">{c.note}</span>
                </th>
                {platforms.map((p) => (
                  <td
                    key={p.id}
                    className={`px-3 py-2 whitespace-nowrap transition-colors duration-150 ${
                      p.id === value ? 'bg-[color-mix(in_oklab,var(--accent)_7%,transparent)]' : ''
                    }`}
                  >
                    {CAP_CELL[c.v[p.id]]}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="text-[12.5px] leading-5 text-muted">
        Dal README di Cortex: «sì» e «no» sono stati provati a mano a fine novembre 2026 su un Mac; il resto resta «da verificare».
        Nel prototipo la piattaforma è solo un'etichetta.
      </p>
    </div>
  )
}

/* ---------- Permesso ---------- */

export function PermissionPicker({ value, onChange }: { value: D.BotMode; onChange(m: D.BotMode): void }) {
  return (
    <div role="radiogroup" aria-label="Modalità di permesso" className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-panel">
      {modes.map((m) => {
        const on = m.id === value
        return (
          <button
            key={m.id}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => onChange(m.id)}
            className="flex w-full items-start gap-3.5 px-5 py-3.5 text-left transition-colors duration-150 hover:bg-hover"
          >
            <span
              aria-hidden
              className={`mt-1 grid size-[18px] shrink-0 place-items-center rounded-full border-[1.5px] transition-colors duration-150 ${
                on ? (m.danger ? 'border-[var(--del-fg)]' : 'border-accent') : 'border-[color-mix(in_oklab,var(--muted)_55%,transparent)]'
              }`}
            >
              {on && <span className={`check-pop size-2 rounded-full ${m.danger ? 'bg-[var(--del-fg)]' : 'bg-accent'}`} />}
            </span>
            <span className="min-w-0 flex-1">
              <span className={`flex items-center gap-1.5 text-[15px] font-medium ${m.danger && on ? 'text-[var(--del-fg)]' : ''}`}>
                {m.label}
                {m.danger && <TriangleAlert className="size-3.5 text-[var(--del-fg)]" aria-label="attenzione" />}
              </span>
              <span className="block text-[13px] leading-5 text-muted">{m.help}</span>
            </span>
          </button>
        )
      })}
    </div>
  )
}

/* ---------- Trigger ---------- */

export function TriggerEditor({ value, onChange }: { value: D.Triggers; onChange(t: D.Triggers): void }) {
  const setTime = (id: string, patch: Partial<D.TimeTrigger>) =>
    onChange({ ...value, times: value.times.map((t) => (t.id === id ? { ...t, ...patch } : t)) })
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-4 rounded-2xl border border-line bg-panel px-5 py-3.5">
        <span className="min-w-0 flex-1">
          <span className="block text-[15px] font-medium">Messaggi in chat</span>
          <span className="block text-[13px] leading-5 text-muted">Un tuo messaggio nella sua chat lo fa partire.</span>
        </span>
        <Switch checked={value.chat} onChange={() => onChange({ ...value, chat: !value.chat })} label="Parte dai messaggi in chat" />
      </div>
      <div className="rounded-2xl border border-line bg-panel px-5 py-3.5">
        <span className="block text-[15px] font-medium">Orari</span>
        {value.times.length === 0 ? (
          <span className="block text-[13px] leading-5 text-muted">Nessun orario: si sveglia solo quando gli scrivi o con «Fai un giro adesso».</span>
        ) : (
          <ul className="mt-2.5 space-y-2">
            {value.times.map((t) => (
              <li key={t.id} className="item-enter flex items-center gap-2">
                <select
                  value={t.days}
                  aria-label="Quando"
                  onChange={(e) => setTime(t.id, { days: e.target.value })}
                  className="rounded-xl border border-line bg-bg px-3 py-1.5 text-[14px] focus:outline-none focus-visible:border-[var(--ring)]"
                >
                  {DAYS.map((d) => (
                    <option key={d} value={d}>
                      {d.charAt(0).toUpperCase() + d.slice(1)}
                    </option>
                  ))}
                </select>
                <span className="text-[14px] text-muted">alle</span>
                <input
                  type="time"
                  step={300}
                  value={t.at}
                  aria-label="Ora"
                  onChange={(e) => e.target.value && setTime(t.id, { at: e.target.value })}
                  className="rounded-xl border border-line bg-bg px-3 py-1.5 text-[14px] tabular-nums focus:outline-none focus-visible:border-[var(--ring)]"
                />
                <button
                  type="button"
                  aria-label={`Togli l'orario ${t.days} alle ${t.at}`}
                  onClick={() => onChange({ ...value, times: value.times.filter((x) => x.id !== t.id) })}
                  className="ml-auto grid size-8 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
                >
                  <X className="size-4" aria-hidden />
                </button>
              </li>
            ))}
          </ul>
        )}
        <button
          type="button"
          onClick={() => onChange({ ...value, times: [...value.times, { id: tid(), days: 'ogni giorno', at: '09:00' }] })}
          className="mt-2.5 -ml-2 flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13.5px] text-accent transition-colors duration-150 hover:bg-hover"
        >
          <Plus className="size-3.5" aria-hidden /> Aggiungi un orario
        </button>
      </div>
      <p className="text-[12.5px] text-muted">Parte da: {triggersLabel(value)}.</p>
    </div>
  )
}

/* ---------- SOUL.md ---------- */

export function SoulEditor({ value, onChange, label, start = 'read' }: { value: string; onChange(v: string): void; label: string; start?: 'read' | 'edit' }) {
  const [mode, setMode] = useState<'read' | 'edit'>(start)
  const ref = useRef<HTMLTextAreaElement>(null)
  useLayoutEffect(() => {
    const t = ref.current
    if (!t) return
    t.style.height = '0px'
    t.style.height = `${t.scrollHeight}px`
  }, [value, mode])
  return (
    <div className="overflow-hidden rounded-2xl border border-line bg-panel">
      <div className="flex items-center justify-between gap-3 border-b border-line px-5 py-2.5">
        <span className="flex items-center gap-2 font-mono text-[13px]">
          <FileText className="size-3.5 text-accent" aria-hidden /> SOUL.md
        </span>
        <Segmented<'read' | 'edit'>
          label={`Modalità di ${label}`}
          size="sm"
          value={mode}
          onChange={setMode}
          options={[
            { value: 'read', label: 'Anteprima' },
            { value: 'edit', label: 'Modifica' },
          ]}
        />
      </div>
      <div className="px-7 py-6">
        {mode === 'read' ? (
          <div key="read" className="md fade-in">
            <Markdown text={value} />
          </div>
        ) : (
          <textarea
            key="edit"
            ref={ref}
            value={value}
            aria-label={label}
            onChange={(e) => onChange(e.target.value)}
            spellCheck
            className="fade-in block w-full resize-none overflow-hidden bg-transparent font-mono text-[14.5px] leading-[1.8] focus:outline-none"
          />
        )}
      </div>
    </div>
  )
}

/* ---------- MEMORY.md ---------- */

export function MemorySection({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const pending = bot.memory.filter((m) => m.status === 'pending').length
  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-3">
        <Segmented<D.MemoryMode>
          label={`Memoria di ${bot.name}`}
          value={bot.memoryMode}
          onChange={(m) => s.updateBot(bot.id, { memoryMode: m })}
          options={[
            { value: 'propose', label: 'Memoria: propone e approvo io' },
            { value: 'auto', label: 'Memoria: scrive da sola' },
          ]}
        />
      </div>
      <p key={bot.memoryMode} className="fade-in -mt-1 text-[13px] leading-5 text-muted">
        {bot.memoryMode === 'propose'
          ? 'Una voce nuova resta «in attesa» finché non la approvi, qui o in Attenzioni.'
          : 'Una voce nuova entra subito; puoi annullarla.'}
      </p>
      <div className="overflow-hidden rounded-2xl border border-line bg-panel">
        <div className="flex items-center justify-between gap-3 border-b border-line px-5 py-2.5">
          <span className="flex items-center gap-2 font-mono text-[13px]">
            <Brain className="size-3.5 text-accent" aria-hidden /> MEMORY.md
            <span className="font-sans text-[12px] text-muted">
              · {bot.memory.length - pending} {bot.memory.length - pending === 1 ? 'voce' : 'voci'}
              {pending > 0 && `, ${pending} in attesa`}
            </span>
          </span>
          <button
            type="button"
            onClick={() => s.simulateMemory(bot.id)}
            className="flex items-center gap-1.5 rounded-full px-3 py-1 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <Wand2 className="size-3.5" aria-hidden /> Simula un ricordo
          </button>
        </div>
        {bot.memory.length === 0 ? (
          <p className="px-5 py-5 text-[14px] text-muted">Ancora vuota. I ricordi arrivano dai giri; prova «Simula un ricordo».</p>
        ) : (
          <ul className="divide-y divide-line" aria-live="polite">
            {bot.memory.map((m) => (
              <li
                key={m.id}
                className={`item-enter group flex items-start gap-3 px-5 py-3 ${m.status === 'pending' ? 'bg-[color-mix(in_oklab,var(--accent)_6%,transparent)]' : ''}`}
              >
                <span className={`mt-2.5 size-1.5 shrink-0 rounded-full ${m.status === 'pending' ? 'border border-accent' : 'bg-muted/60'}`} aria-hidden />
                <span className="min-w-0 flex-1">
                  <span className="block text-[15px] leading-7">
                    <Inline text={m.text} />
                  </span>
                  <span className="block text-[12px] text-muted">
                    {m.status === 'pending' ? 'in attesa del tuo sì' : m.undo ? 'scritta da sola' : 'approvata'} · {D.clock(m.at)}
                  </span>
                </span>
                {m.status === 'pending' ? (
                  <span className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      onClick={() => s.resolveMemory(bot.id, m.id, 'discard')}
                      className="flex items-center gap-1 rounded-full px-2.5 py-1 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
                    >
                      <X className="size-3.5" aria-hidden /> Scarta
                    </button>
                    <button
                      type="button"
                      onClick={() => s.resolveMemory(bot.id, m.id, 'approve')}
                      className="flex items-center gap-1 rounded-full bg-accent px-3 py-1 text-[13px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
                    >
                      <Check className="size-3.5" aria-hidden /> Approva
                    </button>
                  </span>
                ) : m.undo ? (
                  <button
                    type="button"
                    onClick={() => s.resolveMemory(bot.id, m.id, 'undo')}
                    className="flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-[13px] text-fg transition-colors duration-150 hover:bg-hover"
                  >
                    <Undo2 className="size-3.5" aria-hidden /> Annulla
                  </button>
                ) : (
                  <button
                    type="button"
                    aria-label={`Togli dalla memoria: ${m.text}`}
                    onClick={() => s.resolveMemory(bot.id, m.id, 'remove')}
                    className="grid size-7 shrink-0 place-items-center rounded-full text-muted opacity-0 transition-[opacity,background-color] duration-150 group-hover:opacity-100 hover:bg-hover hover:text-fg focus-visible:opacity-100"
                  >
                    <X className="size-3.5" aria-hidden />
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  )
}

/* ---------- Azioni: pausa, duplica, archivia, elimina ---------- */

const actionCls =
  'flex items-center gap-1.5 rounded-full border border-line bg-panel px-3.5 py-1.5 text-[13.5px] transition-[background-color,border-color,transform] duration-150 hover:bg-hover active:scale-[0.98]'

export function BotActions({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const [confirm, setConfirm] = useState(false)
  return (
    <div className="flex flex-wrap items-center gap-2">
      {!bot.archived && (
        <button type="button" onClick={() => s.setPaused(bot.id, !bot.paused)} className={actionCls}>
          {bot.paused ? <Play className="size-3.5" aria-hidden /> : <Pause className="size-3.5" aria-hidden />}
          {bot.paused ? 'Riprendi' : 'Metti in pausa'}
        </button>
      )}
      <button type="button" onClick={() => s.duplicateBot(bot.id)} className={actionCls}>
        <Copy className="size-3.5" aria-hidden /> Duplica
      </button>
      <button type="button" onClick={() => s.setArchived(bot.id, !bot.archived)} className={actionCls}>
        {bot.archived ? <ArchiveRestore className="size-3.5" aria-hidden /> : <Archive className="size-3.5" aria-hidden />}
        {bot.archived ? 'Ripristina' : 'Archivia'}
      </button>
      <button
        type="button"
        onClick={() => setConfirm(true)}
        className={`${actionCls} text-[var(--del-fg)] hover:border-[color-mix(in_oklab,var(--del-fg)_35%,var(--line))] hover:bg-[var(--del-bg)]`}
      >
        <Trash2 className="size-3.5" aria-hidden /> Elimina
      </button>
      {confirm && <ConfirmDelete bot={bot} onClose={() => setConfirm(false)} />}
    </div>
  )
}

function ConfirmDelete({ bot, onClose }: { bot: D.Bot; onClose(): void }) {
  const s = useStore()
  const cancelRef = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    cancelRef.current?.focus()
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])
  return (
    <div className="backdrop-enter fixed inset-0 z-50 grid place-items-center bg-black/30 p-6" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="del-title"
        aria-describedby="del-desc"
        className="palette-enter w-full max-w-[420px] rounded-3xl border border-line bg-panel p-7 shadow-[0_24px_60px_-20px_rgb(0_0_0/0.4)]"
      >
        <span className="grid size-11 place-items-center rounded-full bg-[var(--del-bg)]">
          <Trash2 className="size-5 text-[var(--del-fg)]" aria-hidden />
        </span>
        <h2 id="del-title" className="mt-4 text-[19px] font-semibold tracking-tight">
          Eliminare {bot.name}?
        </h2>
        <p id="del-desc" className="mt-2 text-[14.5px] leading-6 text-muted">
          Spariscono SOUL.md, MEMORY.md, la chat e il registro dei giri. Le sue Attenzioni aperte si chiudono. I Lavori che ha già
          aperto restano. Non si può annullare: se vuoi solo toglierlo di mezzo, archivialo.
        </p>
        <div className="mt-6 flex justify-end gap-2">
          <button
            ref={cancelRef}
            type="button"
            onClick={onClose}
            className="rounded-full px-4 py-2 text-[14.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            Annulla
          </button>
          <button
            type="button"
            onClick={() => s.deleteBot(bot.id)}
            className="flex items-center gap-1.5 rounded-full bg-[var(--del-fg)] px-5 py-2 text-[14.5px] font-medium text-[var(--panel)] transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
          >
            <Trash2 className="size-4" aria-hidden /> Elimina
          </button>
        </div>
      </div>
    </div>
  )
}

/** «In pausa» o «Archiviato», con il pulsante per tornare indietro. */
export function StatusBanner({ bot }: { bot: D.Bot }) {
  const s = useStore()
  if (!bot.paused && !bot.archived) return null
  const archived = !!bot.archived
  return (
    <div role="status" className="fade-in mb-8 flex items-center gap-3 rounded-2xl border border-dashed border-line px-5 py-3 text-[14px]">
      {archived ? <Archive className="size-4 text-muted" aria-hidden /> : <Pause className="size-4 text-muted" aria-hidden />}
      <span className="flex-1 text-muted">
        {archived ? 'Archiviato: non compare nella barra, non si sveglia e non fa giri.' : 'In pausa: niente sveglia e niente giri. La chat risponde lo stesso.'}
      </span>
      <button
        type="button"
        onClick={() => (archived ? s.setArchived(bot.id, false) : s.setPaused(bot.id, false))}
        className="flex items-center gap-1.5 rounded-full px-3 py-1 font-medium text-accent transition-colors duration-150 hover:bg-hover"
      >
        {archived ? <ArchiveRestore className="size-3.5" aria-hidden /> : <Play className="size-3.5" aria-hidden />}
        {archived ? 'Ripristina' : 'Riprendi'}
      </button>
    </div>
  )
}

/** I bot archiviati: nella barra (popover) o nella sidebar unica (sezione richiudibile). */
export function ArchivedBotsList({ onOpen }: { onOpen?(): void }) {
  const s = useStore()
  const list = s.bots.filter((b) => b.archived)
  if (list.length === 0) return <p className="px-3 py-2 text-[13px] text-muted">Nessun bot archiviato.</p>
  return (
    <ul className="space-y-0.5">
      {list.map((b) => (
        <li key={b.id} className="flex items-center gap-1 rounded-xl pr-1 transition-colors duration-150 hover:bg-hover">
          <button
            type="button"
            onClick={() => {
              s.go({ kind: 'bot', botId: b.id, tab: 'profile' })
              onOpen?.()
            }}
            className="flex min-w-0 flex-1 items-center gap-2.5 px-2 py-1.5 text-left text-[14px] text-muted"
          >
            <BotGlyph icon={b.icon} color={b.color} size="sm" className="opacity-60" />
            <span className="truncate">{b.name}</span>
          </button>
          <button
            type="button"
            onClick={() => s.setArchived(b.id, false)}
            className="flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-[12.5px] text-accent transition-colors duration-150 hover:bg-active"
          >
            <ArchiveRestore className="size-3.5" aria-hidden /> Ripristina
          </button>
        </li>
      ))}
    </ul>
  )
}

/* ---------- La scheda «proposta per SOUL.md» nella chat del bot ---------- */

export function SoulCardView({ convKey, m }: { convKey: string; m: D.Message }) {
  const s = useStore()
  const card = m.card
  if (!card) return null
  const adds = card.lines.filter((l) => l[0] === 'add').length
  const dels = card.lines.filter((l) => l[0] === 'del').length
  return (
    <div className="item-enter mt-4 overflow-hidden rounded-2xl border border-line bg-panel">
      <header className="flex items-center justify-between px-4 py-2.5 text-[13px]">
        <span className="flex items-center gap-2">
          <FileText className="size-3.5 text-accent" aria-hidden />
          <span className="font-medium">Proposta per</span> <span className="font-mono">SOUL.md</span>
        </span>
        <span className="text-muted">
          <span className="text-[var(--add-fg)]">+{adds}</span> <span className="text-[var(--del-fg)]">−{dels}</span>
        </span>
      </header>
      <div className={`overflow-x-auto border-t border-line py-1.5 font-mono text-[13px] leading-[1.75] transition-opacity duration-150 ${card.status === 'discarded' ? 'opacity-50' : ''}`}>
        {card.lines.map(([kind, text], i) => (
          <div
            key={i}
            className={`grid grid-cols-[1.75rem_1fr] ${
              kind === 'add' ? 'bg-[var(--add-bg)] text-[var(--add-fg)]' : kind === 'del' ? 'bg-[var(--del-bg)] text-[var(--del-fg)]' : 'text-muted'
            }`}
          >
            <span className="text-center select-none" aria-hidden>
              {kind === 'add' ? '+' : kind === 'del' ? '−' : ''}
            </span>
            <span className="pr-4 whitespace-pre">
              {kind !== 'ctx' && <span className="sr-only">{kind === 'add' ? 'aggiunta: ' : 'rimossa: '}</span>}
              {text || ' '}
            </span>
          </div>
        ))}
      </div>
      <footer className="flex min-h-12 items-center justify-end gap-2 border-t border-line px-3 py-2">
        {card.status === 'open' ? (
          <>
            <button
              type="button"
              onClick={() => s.setCard(convKey, m.id, 'discarded')}
              className="flex items-center gap-1 rounded-full px-3 py-1.5 text-[13.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
            >
              <X className="size-3.5" aria-hidden /> Scarta
            </button>
            <button
              type="button"
              onClick={() => {
                s.applySoulRule(card.botId, card.rule)
                s.setCard(convKey, m.id, 'applied')
              }}
              className="flex items-center gap-1 rounded-full bg-accent px-4 py-1.5 text-[13.5px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
            >
              <Check className="size-3.5" aria-hidden /> Applica
            </button>
          </>
        ) : (
          <span role="status" className="fade-in flex items-center gap-2 px-2 text-[13.5px] text-muted">
            {card.status === 'applied' ? (
              <>
                <Check className="size-3.5 text-[var(--run)]" aria-hidden /> Applicata: SOUL.md è aggiornato.
                <button
                  type="button"
                  onClick={() => s.go({ kind: 'bot', botId: card.botId, tab: 'profile' })}
                  className="rounded-full px-2.5 py-1 font-medium text-accent transition-colors duration-150 hover:bg-hover"
                >
                  Vedi nel Profilo
                </button>
              </>
            ) : (
              'Scartata: SOUL.md non è cambiato.'
            )}
          </span>
        )}
      </footer>
    </div>
  )
}

/* ---------- Il foglio «Nuovo bot» ---------- */

const STEPS = ['Nome e aspetto', 'Piattaforma', 'Permesso e memoria', 'Progetti abilitati', 'Trigger', 'SOUL.md'] as const

export function NewBotSheet() {
  const s = useStore()
  const [draft, setDraft] = useState<BotDraft | null>(null)
  const [origin, setOrigin] = useState('')
  const [step, setStep] = useState(0) // 0: da dove parti; 1–6: i passi
  const [words, setWords] = useState('')
  const [generating, setGenerating] = useState(false)
  const [generated, setGenerated] = useState(false)
  const { openNewBot } = s
  const close = () => openNewBot(false)
  const panelRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && openNewBot(false)
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [openNewBot])
  useEffect(() => {
    panelRef.current?.querySelector<HTMLElement>('[data-autofocus]')?.focus()
    panelRef.current?.querySelector('.sheet-body')?.scrollTo({ top: 0 })
  }, [step])

  const patch = (p: Partial<BotDraft>) => setDraft((d) => (d ? { ...d, ...p } : d))
  const pick = (k: TemplateKey) => {
    setDraft(draftFrom(k))
    setOrigin(k === 'vuoto' ? 'foglio bianco' : `modello ${templates[k].label}`)
    setStep(1)
  }
  const generate = () => {
    if (!words.trim() || generating) return
    setGenerating(true)
    setTimeout(() => {
      setDraft(draftFromWords(words))
      setOrigin('descritto a parole')
      setGenerating(false)
      setGenerated(true)
    }, 900)
  }
  // Arrivando all'anteprima, il titolo di SOUL.md prende il nome scelto.
  const goto = (n: number) => {
    if (!draft) return
    if (n === 6) patch({ soul: withName(draft.soul, draft.name.trim()) })
    setStep(Math.max(0, Math.min(6, n)))
  }
  const next = () => goto(step + 1)
  const canNext = step !== 1 || !!draft?.name.trim()
  const on = draft ? s.projects.filter((p) => draft.enabled[p.id]).length : 0

  return (
    <div className="fixed inset-0 z-50 flex justify-end">
      <div className="backdrop-enter absolute inset-0 bg-black/25" onMouseDown={close} aria-hidden />
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-label="Nuovo bot"
        className="sheet-enter relative flex h-full w-[min(660px,100vw)] flex-col border-l border-line bg-bg shadow-[0_0_80px_-20px_rgb(0_0_0/0.4)]"
      >
        <header className="flex items-center gap-3 px-8 pt-6 pb-4">
          <div className="min-w-0 flex-1">
            <p className="text-[12.5px] text-muted">{step === 0 ? 'Nuovo bot' : `Passo ${step} di 6${origin ? ` · ${origin}` : ''}`}</p>
            <h2 className="text-[22px] font-semibold tracking-tight">{step === 0 ? 'Da dove parti?' : STEPS[step - 1]}</h2>
          </div>
          <button
            type="button"
            onClick={close}
            aria-label="Chiudi senza creare"
            className="grid size-9 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <X className="size-[18px]" aria-hidden />
          </button>
        </header>
        {step > 0 && (
          <ol className="flex gap-1.5 px-8 pb-2" aria-label="Passi">
            {STEPS.map((label, i) => (
              <li key={label} className="flex-1">
                <button
                  type="button"
                  aria-label={`Passo ${i + 1}: ${label}`}
                  aria-current={step === i + 1 ? 'step' : undefined}
                  disabled={i + 1 > step && !canNext}
                  onClick={() => goto(i + 1)}
                  className={`block h-1.5 w-full rounded-full transition-colors duration-200 ${i + 1 <= step ? 'bg-accent' : 'bg-[var(--line)] hover:bg-muted/40'}`}
                />
              </li>
            ))}
          </ol>
        )}

        <div className="sheet-body min-h-0 flex-1 overflow-y-auto px-8 pt-6 pb-10">
          <div key={step} className="fade-in">
            {step === 0 && (
              <div className="space-y-10">
                <section>
                  <h3 className="mb-3 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Da un modello</h3>
                  <div className="grid grid-cols-2 gap-3">
                    {(Object.keys(templates) as TemplateKey[]).map((k) => {
                      const t = templates[k]
                      return (
                        <button
                          key={k}
                          type="button"
                          data-autofocus={k === 'tester' ? '' : undefined}
                          onClick={() => pick(k)}
                          className="group flex items-start gap-3.5 rounded-2xl border border-line bg-panel px-4 py-4 text-left transition-[border-color,box-shadow,transform] duration-150 hover:-translate-y-px hover:shadow-md"
                        >
                          <BotGlyph icon={t.icon} color={t.color} />
                          <span className="min-w-0">
                            <span className="block text-[15.5px] font-medium">{t.label}</span>
                            <span className="block text-[13px] leading-5 text-muted">{t.blurb}</span>
                          </span>
                        </button>
                      )
                    })}
                  </div>
                </section>
                <section>
                  <h3 className="mb-3 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Oppure descrivilo a parole</h3>
                  <textarea
                    value={words}
                    onChange={(e) => {
                      setWords(e.target.value)
                      setGenerated(false)
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) generate()
                    }}
                    rows={3}
                    aria-label="Descrivi il bot a parole"
                    placeholder="Es.: ogni venerdì guarda le note della settimana e mi propone cosa buttare."
                    className={`${inputCls} resize-none leading-7`}
                  />
                  <div className="mt-3 flex items-center justify-between gap-3">
                    <span className="text-[12.5px] text-muted">La bozza è finta: nessun modello viene chiamato. ⌘Invio genera.</span>
                    <button
                      type="button"
                      onClick={generate}
                      disabled={!words.trim() || generating}
                      className="flex items-center gap-1.5 rounded-full bg-accent px-4 py-2 text-[14px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98] disabled:opacity-35"
                    >
                      <Sparkles className={`size-4 ${generating ? 'animate-pulse' : ''}`} aria-hidden />
                      {generating ? 'Scrivo la bozza…' : 'Genera una bozza di SOUL.md'}
                    </button>
                  </div>
                  {generated && draft && (
                    <div className="item-enter mt-5">
                      <div className="max-h-64 overflow-y-auto rounded-2xl border border-line bg-panel px-6 py-5">
                        <div className="md text-[15px]">
                          <Markdown text={withName(draft.soul, draft.name)} />
                        </div>
                      </div>
                      <div className="mt-3 flex justify-end">
                        <button
                          type="button"
                          onClick={() => setStep(1)}
                          className="flex items-center gap-1.5 rounded-full bg-accent px-4 py-2 text-[14px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
                        >
                          Parti da questa bozza <ArrowRight className="size-4" aria-hidden />
                        </button>
                      </div>
                    </div>
                  )}
                </section>
              </div>
            )}

            {draft && step === 1 && (
              <div className="space-y-8">
                <Field label="Nome">
                  <input
                    data-autofocus
                    value={draft.name}
                    onChange={(e) => patch({ name: e.target.value })}
                    onKeyDown={(e) => e.key === 'Enter' && canNext && next()}
                    placeholder="Es.: Giardiniere"
                    className={inputCls}
                  />
                </Field>
                <Field label="Cosa fa, in una riga" hint="Si legge sotto il nome, nella pagina del bot.">
                  <input value={draft.role} onChange={(e) => patch({ role: e.target.value })} placeholder="Es.: Pota le note vecchie ogni venerdì." className={inputCls} />
                </Field>
                <div>
                  <span className="mb-3 block text-[13px] font-medium">Icona e colore</span>
                  <LookPicker icon={draft.icon} color={draft.color} onChange={patch} />
                </div>
                <div className="flex items-center gap-4 rounded-2xl border border-dashed border-line px-5 py-4">
                  <BotGlyph icon={draft.icon} color={draft.color} size="lg" />
                  <span className="min-w-0">
                    <span className="block text-[17px] font-semibold tracking-tight">{draft.name || 'Senza nome'}</span>
                    <span className="block truncate text-[14px] text-muted">{draft.role || 'Cosa fa, in una riga'}</span>
                  </span>
                </div>
              </div>
            )}

            {draft && step === 2 && (
              <div className="space-y-4">
                <p className="text-[14.5px] leading-6 text-muted">Con quale agente gira. Si può cambiare dopo, dal Profilo.</p>
                <PlatformPicker value={draft.platform} onChange={(p) => patch({ platform: p })} />
              </div>
            )}

            {draft && step === 3 && (
              <div className="space-y-10">
                <section className="space-y-3">
                  <p className="text-[14.5px] leading-6 text-muted">Quanto può fare senza chiederti. Vale solo sui progetti abilitati.</p>
                  <PermissionPicker value={draft.mode} onChange={(m) => patch({ mode: m })} />
                </section>
                <section className="space-y-3">
                  <h3 className="text-[13px] font-medium">Memoria</h3>
                  <Segmented<D.MemoryMode>
                    label="Memoria"
                    value={draft.memoryMode}
                    onChange={(m) => patch({ memoryMode: m })}
                    options={[
                      { value: 'propose', label: 'Propone e approvo io' },
                      { value: 'auto', label: 'Scrive da sola' },
                    ]}
                  />
                  <p className="text-[13px] leading-5 text-muted">
                    {draft.memoryMode === 'propose' ? 'Ogni ricordo nuovo aspetta il tuo sì.' : 'I ricordi entrano subito; puoi annullarli.'}
                  </p>
                </section>
              </div>
            )}

            {draft && step === 4 && (
              <div className="space-y-4">
                <p className="text-[14.5px] leading-6 text-muted">
                  Li vede tutti, agisce solo su quelli spuntati. Si parte senza spunte: sono le stesse caselle della barra dei progetti.
                </p>
                <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-panel">
                  {s.projects.map((p) => (
                    <li key={p.id}>
                      <CheckRow
                        checked={!!draft.enabled[p.id]}
                        label={p.name}
                        onChange={(v) => patch({ enabled: { ...draft.enabled, [p.id]: v } })}
                        aria={`${draft.name || 'Il bot'} può agire su ${p.name}`}
                      />
                    </li>
                  ))}
                </ul>
                <p className="text-[12.5px] text-muted tabular-nums">
                  {on} di {s.projects.length} spuntati{on === 0 ? ': per ora guarda e basta.' : '.'}
                </p>
              </div>
            )}

            {draft && step === 5 && (
              <div className="space-y-4">
                <p className="text-[14.5px] leading-6 text-muted">Quando parte da solo. «Fai un giro adesso» funziona sempre, salvo in pausa.</p>
                <TriggerEditor value={draft.triggers} onChange={(t) => patch({ triggers: t })} />
              </div>
            )}

            {draft && step === 6 && (
              <div className="space-y-6">
                <p className="text-[14.5px] leading-6 text-muted">L'anima del bot. Correggila qui, o dopo dalla chat con «d'ora in poi …».</p>
                <SoulEditor value={draft.soul} onChange={(v) => patch({ soul: v })} label="SOUL.md del nuovo bot" />
                <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 rounded-2xl border border-dashed border-line px-5 py-4 text-[13.5px]">
                  <dt className="text-muted">Nome</dt>
                  <dd>{draft.name}</dd>
                  <dt className="text-muted">Piattaforma</dt>
                  <dd>{platforms.find((p) => p.id === draft.platform)?.label}</dd>
                  <dt className="text-muted">Permesso</dt>
                  <dd>{modeOf(draft.mode).label}</dd>
                  <dt className="text-muted">Memoria</dt>
                  <dd>{draft.memoryMode === 'propose' ? 'propone e approvo io' : 'scrive da sola'}</dd>
                  <dt className="text-muted">Progetti</dt>
                  <dd>{s.projects.filter((p) => draft.enabled[p.id]).map((p) => p.name).join(', ') || 'nessuno: guarda e basta'}</dd>
                  <dt className="text-muted">Parte da</dt>
                  <dd>{triggersLabel(draft.triggers)}</dd>
                </dl>
              </div>
            )}
          </div>
        </div>

        {step > 0 && draft && (
          <footer className="flex items-center justify-between border-t border-line px-8 py-4">
            <button
              type="button"
              onClick={() => setStep((n) => n - 1)}
              className="flex items-center gap-1.5 rounded-full px-4 py-2 text-[14.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
            >
              <ArrowLeft className="size-4" aria-hidden /> {step === 1 ? 'Cambia partenza' : 'Indietro'}
            </button>
            {step < 6 ? (
              <button
                type="button"
                onClick={next}
                disabled={!canNext}
                title={canNext ? undefined : 'Dagli un nome'}
                className="flex items-center gap-1.5 rounded-full bg-accent px-5 py-2 text-[14.5px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98] disabled:opacity-35"
              >
                Avanti <ArrowRight className="size-4" aria-hidden />
              </button>
            ) : (
              <button
                type="button"
                onClick={() => s.createBot(draft)}
                className="flex items-center gap-1.5 rounded-full bg-accent px-5 py-2 text-[14.5px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
              >
                <Check className="size-4" aria-hidden /> Crea bot
              </button>
            )}
          </footer>
        )}
      </div>
    </div>
  )
}

/** Stesso aspetto della casella bot ↔ progetto, per un bot che non esiste ancora. */
function CheckRow({ checked, label, onChange, aria }: { checked: boolean; label: string; onChange(v: boolean): void; aria: string }) {
  return (
    <label className="group flex cursor-pointer items-center gap-3 px-5 py-3.5 transition-colors duration-150 hover:bg-hover">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} aria-label={aria} className="peer sr-only" />
      <span
        aria-hidden
        className={`grid size-[18px] shrink-0 place-items-center rounded-[6px] border-[1.5px] transition-[background-color,border-color] duration-150 peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-[var(--ring)] ${
          checked ? 'border-accent bg-accent' : 'border-[color-mix(in_oklab,var(--muted)_55%,transparent)] bg-panel'
        }`}
      >
        {checked && <Check className="check-pop size-3 text-on-accent" strokeWidth={3} />}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[15px] font-medium">{label}</span>
        <span key={String(checked)} className="fade-in block text-[13px] text-muted">
          {checked ? 'può agire' : 'vede soltanto'}
        </span>
      </span>
    </label>
  )
}
