// Selettore del tema dell'app: schede di anteprima dal vivo, disegnate con il tema vero
// (stessi attributi, stesse variabili), più la variante per TeamSystem e SacredSpace.

import { Check } from 'lucide-react'
import type { Variant } from '../ipc/types'
import { useApp } from '../state/store'
import { ThemeMark } from '../themes/marks'
import { useCustomThemes } from '../themes/ThemeProvider'
import { effectiveThemeId, resolveTheme, selectedChoice, themeAttrs, THEME_CHOICES, variantLabels, type Look, type Mode, type ThemeChoice } from '../themes/theme'

/** Una finestra in miniatura: barra 1, una riga di titolo, un testo, un pulsante d'accento. */
function MiniWindow({ look, mode, custom }: { look: Look; mode: Mode; custom?: string }) {
  return (
    <div {...themeAttrs(custom ? { look, mode, id: custom, custom: true } : { look, mode })} className="flex h-full w-full overflow-hidden bg-bg text-left">
      <div className="rail flex w-6 shrink-0 flex-col items-center gap-1 border-r border-line bg-side pt-1.5">
        {look === 'cortex' ? <span className="mb-0.5 size-2.5 rounded-full bg-fg/80" /> : <ThemeMark r={{ look, mode }} size={12} className="mb-0.5 size-3 text-fg" />}
        <span className="size-3 rounded-md bg-accent" />
        <span className="size-3 rounded-md bg-hover" />
      </div>
      <div className="min-w-0 flex-1 px-2 py-1.5">
        <p className="truncate text-[13px] leading-tight font-semibold" style={{ fontFamily: 'var(--display-font)' }}>
          Una nota
        </p>
        <p className="mt-0.5 truncate text-[10px] leading-snug text-muted" style={{ fontFamily: 'var(--text-font)' }}>
          Il testo lungo, da leggere
        </p>
        <div className="mt-1.5 flex items-center gap-1">
          <span className="rounded-full bg-bubble px-1.5 py-px text-[8.5px] text-fg">ciao</span>
          <span className="rounded-lg bg-accent px-1.5 py-px text-[8.5px] font-medium text-on-accent">Invia</span>
        </div>
      </div>
    </div>
  )
}

function ThemeCard({ choice, selected, onSelect }: { choice: ThemeChoice; selected: boolean; onSelect(): void }) {
  const variant = useApp((s) => s.settings.variant)
  const dark = useApp((s) => s.prefersDark)
  const r = resolveTheme(choice.themeId, choice.variant ?? variant, dark)
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      aria-label={`${choice.name}: ${choice.hint}`}
      title={`${choice.name} · ${choice.hint}`}
      onClick={onSelect}
      className="group flex min-w-0 flex-col gap-1.5 text-left"
    >
      <span
        className={`relative block h-[62px] w-full overflow-hidden rounded-xl border transition-[border-color,box-shadow] duration-150 ${
          selected ? 'border-transparent ring-2 ring-[var(--fg)] ring-offset-2 ring-offset-[var(--bg)]' : 'border-line group-hover:border-[var(--muted)]'
        }`}
      >
        {choice.key === 'auto' ? (
          <span className="flex h-full">
            <span className="block h-full w-1/2 overflow-hidden">
              <MiniWindow look="cortex" mode="light" />
            </span>
            <span className="block h-full w-1/2 overflow-hidden">
              <MiniWindow look="cortex" mode="dark" />
            </span>
          </span>
        ) : (
          <MiniWindow look={r.look} mode={r.mode} custom={r.custom ? r.id : undefined} />
        )}
        {selected && (
          <span className="absolute top-1 right-1 grid size-4 place-items-center rounded-full bg-fg text-bg">
            <Check className="size-3" strokeWidth={3} aria-hidden />
          </span>
        )}
      </span>
      <span className="min-w-0 px-0.5">
        <span className={`block truncate text-[12.5px] leading-tight text-fg ${selected ? 'font-semibold' : ''}`}>{choice.name}</span>
        <span className="block truncate text-[11px] leading-tight text-muted">{choice.hint}</span>
      </span>
    </button>
  )
}

function VariantPicker({ value, onChange, labels }: { value: Variant; onChange(v: Variant): void; labels: Record<Variant, string> }) {
  return (
    <div role="radiogroup" aria-label="Variante del tema" className="inline-flex rounded-full bg-hover p-0.5">
      {(['auto', 'light', 'dark'] as const).map((v) => (
        <button
          key={v}
          type="button"
          role="radio"
          aria-checked={value === v}
          onClick={() => onChange(v)}
          className={`rounded-full px-2.5 py-1 text-[12px] transition-colors duration-150 ${value === v ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
        >
          {labels[v]}
        </button>
      ))}
    </div>
  )
}

export function ThemePicker() {
  const settings = useApp((s) => s.settings)
  const update = useApp((s) => s.updateSettings)
  const custom = useCustomThemes()
  const ids = custom.map((t) => t.id)
  const current = selectedChoice(settings.themeId, settings.variant, ids)
  const id = effectiveThemeId(null, settings.themeId, ids)
  const isCustom = ids.includes(id)
  const look: Look = id === 'system' || isCustom ? 'cortex' : (id as Look)
  const choices: ThemeChoice[] = [...THEME_CHOICES, ...custom.map((t) => ({ key: `custom:${t.id}`, name: t.name, hint: 'Personalizzato', themeId: t.id }))]
  return (
    <div>
      <div role="radiogroup" aria-label="Tema dell'app" className="grid grid-cols-3 gap-x-2.5 gap-y-3">
        {choices.map((c) => (
          <ThemeCard
            key={c.key}
            choice={c}
            selected={current === c.key}
            onSelect={() => update(c.variant ? { themeId: c.themeId, variant: c.variant } : { themeId: c.themeId })}
          />
        ))}
      </div>
      {(look !== 'cortex' || isCustom) && (
        <div className="mt-3 flex items-center justify-between gap-2">
          <span className="text-[12.5px] text-muted">Variante</span>
          <VariantPicker value={settings.variant} onChange={(v) => update({ variant: v })} labels={variantLabels(look)} />
        </div>
      )}
    </div>
  )
}
