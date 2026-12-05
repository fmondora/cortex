import type { ReactNode } from 'react'
import { Braces, Check, FileCode2, FileText, Image as ImageIcon } from 'lucide-react'
import type { FileKind } from '../files'
import { useStore } from '../store'

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  size = 'md',
}: {
  value: T
  options: { value: T; label: string }[]
  onChange(v: T): void
  label: string
  size?: 'sm' | 'md'
}) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-full bg-hover p-0.5">
      {options.map((o) => {
        const on = o.value === value
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => onChange(o.value)}
            className={`rounded-full transition-[background-color,color,box-shadow] duration-150 ${
              size === 'sm' ? 'px-2.5 py-1 text-[12.5px]' : 'px-3.5 py-1.5 text-[13.5px]'
            } ${on ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
          >
            {o.label}
          </button>
        )
      })}
    </div>
  )
}

export function PageHeader({ left, right, center }: { left?: ReactNode; right?: ReactNode; center?: ReactNode }) {
  return (
    <header className="grid h-14 shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-4 px-6">
      <div className="min-w-0 truncate text-[13.5px] text-muted">{left}</div>
      <div>{center}</div>
      <div className="flex justify-end">{right}</div>
    </header>
  )
}

export function RunningDot({ label }: { label: string }) {
  return (
    <span className="relative inline-flex size-2 shrink-0" title={label}>
      <span className="pulse-soft size-2 rounded-full bg-run" />
      <span className="sr-only">{label}</span>
    </span>
  )
}

export function Switch({ checked, onChange, label }: { checked: boolean; onChange(): void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={onChange}
      className={`relative h-6 w-10 shrink-0 rounded-full transition-colors duration-200 ${checked ? 'bg-accent' : 'bg-[var(--line)]'}`}
    >
      <span
        className={`absolute top-0.5 left-0.5 size-5 rounded-full bg-white shadow-sm transition-transform duration-200 ${
          checked ? 'translate-x-4' : ''
        }`}
      />
    </button>
  )
}

export function Collapse({ open, children }: { open: boolean; children: ReactNode }) {
  return (
    <div
      inert={!open}
      className={`grid transition-[grid-template-rows,opacity] duration-200 ease-out ${
        open ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0'
      }`}
    >
      <div className="min-h-0 overflow-hidden">{children}</div>
    </div>
  )
}

export function FileIcon({ entry, className = 'size-4' }: { entry: { kind: FileKind }; className?: string }) {
  const Icon = entry.kind === 'md' ? FileText : entry.kind === 'json' ? Braces : entry.kind === 'image' ? ImageIcon : FileCode2
  return <Icon className={`${className} shrink-0 ${entry.kind === 'md' ? 'text-accent' : 'text-muted'}`} aria-hidden />
}

/**
 * La casella «questo bot può agire su questo progetto». Uno stato solo (`bot.enabled`), tre viste:
 * la barra del bot, la barra del progetto e il Profilo del bot. Spuntarla in una la spunta ovunque.
 */
export function AccessCheck({
  botId,
  project,
  label,
  roomy,
}: {
  botId: string
  project: string
  /** Cosa si legge accanto alla casella: il progetto (lato bot) o il bot (lato progetto). */
  label: ReactNode
  roomy?: boolean
}) {
  const s = useStore()
  const bot = s.bots.find((b) => b.id === botId)
  if (!bot) return null
  const on = !!bot.enabled[project]
  const pname = s.projects.find((p) => p.id === project)?.name ?? project
  return (
    <label
      className={`group flex cursor-pointer items-center gap-3 transition-colors duration-150 hover:bg-hover ${
        roomy ? 'px-5 py-3.5' : 'rounded-lg px-3 py-2'
      }`}
    >
      <input
        type="checkbox"
        checked={on}
        onChange={(e) => s.toggleBotProject(botId, project, e.target.checked)}
        aria-label={`${bot.name} può agire su ${pname}`}
        className="peer sr-only"
      />
      <span
        aria-hidden
        className={`grid size-[18px] shrink-0 place-items-center rounded-[6px] border-[1.5px] transition-[background-color,border-color] duration-150 peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-[var(--ring)] ${
          on ? 'border-accent bg-accent' : 'border-[color-mix(in_oklab,var(--muted)_55%,transparent)] bg-panel'
        }`}
      >
        {on && <Check className="check-pop size-3 text-on-accent" strokeWidth={3} />}
      </span>
      <span className="min-w-0 flex-1">
        <span className={`block truncate ${roomy ? 'text-[15px] font-medium' : 'text-[14px]'}`}>{label}</span>
        <span key={String(on)} className={`fade-in block text-muted ${roomy ? 'text-[13px]' : 'text-[12px]'}`}>
          {on ? 'può agire' : 'vede soltanto'}
        </span>
      </span>
    </label>
  )
}
