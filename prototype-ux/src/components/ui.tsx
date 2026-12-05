import type { ReactNode } from 'react'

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
