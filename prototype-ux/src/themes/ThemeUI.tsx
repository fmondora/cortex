import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Check, ChevronDown, FilePlus2, Palette } from 'lucide-react'
import { useStore } from '../store'
import { resolveTheme, themeAttrs, themeName, THEMES, variantLabels, type Look, type Mode, type Resolved, type ThemeId, type Variant } from './theme'
import { templatesFor, type NoteTemplate } from './templates'
import tsLogoRaw from './teamsystem/teamsystem-logo.svg?raw'
import tsOrb from './teamsystem/orb-blue.jpg'
import ssSymbol from './sacredspace/logo/sacredspace-simbolo-piccolo.svg'
import ssSymbolInv from './sacredspace/logo/sacredspace-simbolo-piccolo-inverso.svg'
import ssLockup from './sacredspace/logo/sacredspace-logo-orizzontale.svg'
import ssLockupInv from './sacredspace/logo/sacredspace-logo-orizzontale-inverso.svg'
import ssLockupAnim from './sacredspace/logo/sacredspace-logo-orizzontale-animato.svg'
import ssLockupAnimInv from './sacredspace/logo/sacredspace-logo-orizzontale-inverso-animato.svg'

/* ---------- Risolvere il tema ---------- */

/** Il tema di una cosa aperta: quello del progetto (o della cartella bot) se c'è, se no quello dell'app. */
export function useThemeFor(key?: string): Resolved {
  const s = useStore()
  const id = (key && s.themeOf[key]) || s.theme
  return resolveTheme(id, s.themeVariant, s.prefersDark)
}

export function useAppTheme(): Resolved {
  return useThemeFor(undefined)
}

/* ---------- Loghi ---------- */

// Il lockup TeamSystem senza `fill`: con currentColor prende l'inchiostro intorno (come dice la guida).
const TS_INNER = tsLogoRaw.slice(tsLogoRaw.indexOf('>') + 1, tsLogoRaw.lastIndexOf('</svg>'))

export function TeamSystemLogo({ symbol, className = '', label = 'TeamSystem' }: { symbol?: boolean; className?: string; label?: string }) {
  return (
    <svg
      viewBox={symbol ? '66 20 96 94' : '62 18 470 98'}
      fill="currentColor"
      role="img"
      aria-label={label}
      className={`block ${className}`}
      dangerouslySetInnerHTML={{ __html: TS_INNER }}
    />
  )
}

/**
 * Il logo SacredSpace. `symbol`: il simbolo piccolo (sotto i 24 px). Senza: l'orizzontale, che nel file
 * porta lo spazio di rispetto (metà lato del simbolo per lato): il margine negativo lo riallinea.
 * `animate`: l'ingresso una volta sola, con il file statico se si preferisce meno movimento.
 */
export function SacredSpaceLogo({ symbol, mode, side = 18, animate, className = '' }: { symbol?: boolean; mode: Mode; side?: number; animate?: boolean; className?: string }) {
  const inv = mode === 'dark'
  if (symbol) return <img src={inv ? ssSymbolInv : ssSymbol} alt="SacredSpace" width={side} height={side} className={`block ${className}`} />
  const stat = inv ? ssLockupInv : ssLockup
  const style = { height: side * 2, width: 'auto', margin: -side / 2, maxWidth: 'none' }
  if (!animate) return <img src={stat} alt="SacredSpace" style={style} className={`block ${className}`} />
  return (
    <picture className={`block ${className}`}>
      <source media="(prefers-reduced-motion: reduce)" srcSet={stat} />
      <img src={inv ? ssLockupAnimInv : ssLockupAnim} alt="SacredSpace" style={style} className="block" />
    </picture>
  )
}

/** Il segno del tema, se il tema ne ha uno. */
export function ThemeMark({ r, size = 18, className = '' }: { r: Pick<Resolved, 'look' | 'mode'>; size?: number; className?: string }) {
  if (r.look === 'teamsystem') return <TeamSystemLogo symbol className={className} label="TeamSystem" />
  if (r.look === 'sacredspace') return <SacredSpaceLogo symbol mode={r.mode} side={size} className={className} />
  return null
}

/** La striscia di marca TeamSystem: otto bande fisse. */
export function BrandStripe({ className = '' }: { className?: string }) {
  return <div aria-hidden className={`ts-brand-stripe ${className}`} />
}

/* ---------- Schede di anteprima dal vivo ---------- */

/** Una finestra in miniatura, disegnata con il tema vero: stessi attributi, stesse variabili. */
function MiniWindow({ r, tiny }: { r: Pick<Resolved, 'look' | 'mode'>; tiny?: boolean }) {
  return (
    <div {...themeAttrs(r)} className="flex h-full w-full overflow-hidden bg-bg text-left">
      <div className={`rail flex shrink-0 flex-col items-center gap-1 border-r border-line bg-side ${tiny ? 'w-3 pt-1' : 'w-6 pt-1.5'}`}>
        {!tiny && (r.look === 'cortex' ? <span className="mb-0.5 size-2.5 rounded-full bg-fg/80" /> : <ThemeMark r={r} size={12} className="mb-0.5 size-3 text-fg" />)}
        <span className={`rounded-md bg-accent ${tiny ? 'size-1.5' : 'size-3'}`} />
        <span className={`rounded-md bg-hover ${tiny ? 'size-1.5' : 'size-3'}`} />
        {!tiny && <span className="size-3 rounded-md bg-hover" />}
      </div>
      <div className={`min-w-0 flex-1 ${tiny ? 'p-1' : 'px-2 py-1.5'}`}>
        {tiny ? (
          <>
            <span className="block h-1 w-3/4 rounded-full bg-fg" />
            <span className="mt-1 block h-0.5 w-full rounded-full bg-muted/60" />
            <span className="mt-0.5 block h-0.5 w-2/3 rounded-full bg-muted/60" />
            <span className="mt-1 block h-1.5 w-1/2 rounded-md bg-accent" />
          </>
        ) : (
          <>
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
          </>
        )}
      </div>
    </div>
  )
}

/** Una scheda cliccabile che sembra già il tema. `system`: metà chiara e metà scura. */
export function ThemeCard({
  id,
  selected,
  onSelect,
  tiny,
  label,
  sub,
}: {
  id: ThemeId | 'app'
  selected: boolean
  onSelect(): void
  tiny?: boolean
  label?: string
  sub?: string
}) {
  const s = useStore()
  const actual: ThemeId = id === 'app' ? s.theme : id
  const r = resolveTheme(actual, s.themeVariant, s.prefersDark)
  const name = label ?? themeName(actual)
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      aria-label={sub ? `${name}: ${sub}` : name}
      title={sub ? `${name} · ${sub}` : name}
      onClick={onSelect}
      className="group flex min-w-0 flex-col gap-1.5 text-left"
    >
      <span
        className={`relative block w-full overflow-hidden rounded-xl border transition-[border-color,box-shadow] duration-150 ${
          tiny ? 'h-9' : 'h-[62px]'
        } ${selected ? 'border-transparent ring-2 ring-[var(--fg)] ring-offset-2 ring-offset-[var(--bg)]' : 'border-line group-hover:border-[var(--muted)]'}`}
      >
        {actual === 'system' ? (
          <span className="flex h-full">
            <span className="block h-full w-1/2 overflow-hidden">
              <MiniWindow r={{ look: 'cortex', mode: 'light' }} tiny={tiny} />
            </span>
            <span className="block h-full w-1/2 overflow-hidden">
              <MiniWindow r={{ look: 'cortex', mode: 'dark' }} tiny={tiny} />
            </span>
          </span>
        ) : (
          <MiniWindow r={r} tiny={tiny} />
        )}
        {selected && (
          <span className="absolute top-1 right-1 grid size-4 place-items-center rounded-full bg-fg text-bg">
            <Check className="size-3" strokeWidth={3} aria-hidden />
          </span>
        )}
      </span>
      {!tiny && (
        <span className="min-w-0 px-0.5">
          <span className={`block truncate text-[12.5px] leading-tight ${selected ? 'font-semibold text-fg' : 'text-fg'}`}>{name}</span>
          {sub && <span className="block truncate text-[11px] leading-tight text-muted">{sub}</span>}
        </span>
      )}
    </button>
  )
}

/** Il selettore globale, in Impostazioni: schede dal vivo e, per TeamSystem e SacredSpace, la variante. */
export function ThemeGallery({ compact }: { compact?: boolean }) {
  const s = useStore()
  const r = useAppTheme()
  const labels = variantLabels(r.look)
  return (
    <div>
      <div role="radiogroup" aria-label="Tema dell'app" className={compact ? 'grid grid-cols-5 gap-1.5' : 'grid grid-cols-3 gap-x-2.5 gap-y-3'}>
        {THEMES.map((t) => (
          <ThemeCard key={t.id} id={t.id} tiny={compact} selected={s.theme === t.id} onSelect={() => s.setTheme(t.id)} sub={compact ? undefined : t.hint} />
        ))}
      </div>
      {compact && (
        <p className="mt-1.5 text-[12px] text-muted">
          <span className="text-fg">{themeName(s.theme)}</span> · {THEMES.find((t) => t.id === s.theme)?.hint}
        </p>
      )}
      {r.look !== 'cortex' && (
        <div className="mt-3 flex items-center justify-between gap-2">
          <span className="text-[12.5px] text-muted">Variante</span>
          <VariantPicker value={s.themeVariant} onChange={s.setThemeVariant} labels={labels} />
        </div>
      )}
    </div>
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
          {v === 'auto' ? 'Auto' : labels[v]}
        </button>
      ))}
    </div>
  )
}

/* ---------- Il tema di un progetto o di una cartella bot ---------- */

const OVERRIDES: ThemeId[] = ['light', 'dark', 'teamsystem', 'sacredspace']

/** Le schede «Come l'app» + i quattro temi. `cols`: quante per riga. */
export function ThemeOverrideGrid({ target, cols = 5 }: { target: string; cols?: 3 | 5 }) {
  const s = useStore()
  const cur = s.themeOf[target]
  return (
    <div role="radiogroup" aria-label="Tema" className={`grid gap-x-2.5 gap-y-3 ${cols === 5 ? 'grid-cols-5' : 'grid-cols-3'}`}>
      <ThemeCard id="app" label="Come l'app" sub={themeName(s.theme)} selected={!cur} onSelect={() => s.setThemeOf(target, undefined)} />
      {OVERRIDES.map((id) => (
        <ThemeCard key={id} id={id} selected={cur === id} onSelect={() => s.setThemeOf(target, id)} sub={THEMES.find((t) => t.id === id)?.hint.split(',')[0]} />
      ))}
    </div>
  )
}

/** Versione stretta, per la barra 2: una riga «Tema: …» che si apre sulle schede. */
export function ThemeOverrideCompact({ target, what }: { target: string; what: string }) {
  const s = useStore()
  const [open, setOpen] = useState(false)
  const cur = s.themeOf[target]
  const r = useThemeFor(target)
  return (
    <div>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        title={`Il tema di ${what}: vale per il riquadro principale e per questa barra`}
        className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] transition-colors duration-150 hover:bg-hover"
      >
        <Palette className="size-3.5 text-muted" aria-hidden />
        <span className="flex-1 text-muted">Tema</span>
        <span className="flex items-center gap-1.5 text-fg">
          {r.look !== 'cortex' && <ThemeMark r={r} size={12} className="size-3" />}
          {cur ? themeName(cur) : `Come l'app`}
        </span>
        <ChevronDown className={`size-3.5 text-muted transition-transform duration-200 ${open ? 'rotate-180' : ''}`} aria-hidden />
      </button>
      {open && (
        <div className="fade-in px-2 pt-2 pb-1">
          <ThemeOverrideGrid target={target} cols={3} />
        </div>
      )}
    </div>
  )
}

/* ---------- Nuova nota da template ---------- */

export function NewNoteFromTemplate({ project, compact }: { project: string; compact?: boolean }) {
  const s = useStore()
  const r = useThemeFor(project)
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  const { mine, rest } = templatesFor(r.look)
  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setOpen(false)
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [open])
  const pick = (t: NoteTemplate) => {
    setOpen(false)
    s.newNoteFromTemplate(project, t.id)
  }
  const item = (t: NoteTemplate) => (
    <li key={t.id}>
      <button
        type="button"
        role="menuitem"
        onClick={() => pick(t)}
        className="flex w-full items-start gap-3 rounded-xl px-3 py-2.5 text-left transition-colors duration-150 hover:bg-hover"
      >
        <TemplateSwatch look={t.look} mode={r.mode} />
        <span className="min-w-0 flex-1">
          <span className="block text-[14px] font-medium">{t.name}</span>
          <span className="block text-[12.5px] leading-snug text-muted">{t.hint}</span>
        </span>
      </button>
    </li>
  )
  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className={
          compact
            ? 'flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg'
            : 'flex items-center gap-1.5 rounded-full bg-accent px-3.5 py-1.5 text-[13px] font-medium text-on-accent transition-opacity duration-150 hover:opacity-90'
        }
      >
        <FilePlus2 className="size-3.5" aria-hidden />
        <span className={compact ? 'flex-1' : ''}>Nuova nota da template</span>
      </button>
      {open && (
        <div
          role="menu"
          aria-label="Template per una nota nuova"
          // Nella barra 2 il menu si apre sotto, dentro la barra (che scorre): niente popover tagliato.
          className={
            compact
              ? 'fade-in mt-1 rounded-xl border border-line bg-panel p-1'
              : 'palette-enter absolute right-0 z-40 mt-2 w-[340px] rounded-2xl border border-line bg-panel p-2 shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]'
          }
        >
          <p className="px-3 pt-1.5 pb-1 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">
            {r.look === 'cortex' ? 'Per Chiaro e Scuro' : `Per ${themeName(r.id)}`}
          </p>
          <ul>{mine.map(item)}</ul>
          {rest.length > 0 && (
            <>
              <p className="mt-1 border-t border-line px-3 pt-2.5 pb-1 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Altri template</p>
              <ul>{rest.map(item)}</ul>
            </>
          )}
          <p className="px-3 pt-1 pb-1.5 text-[11.5px] leading-snug text-muted">Le cornici sono letture dei design system, non file ufficiali.</p>
        </div>
      )}
    </div>
  )
}

/** Un francobollo del template, nel suo tema. */
function TemplateSwatch({ look, mode }: { look: Look; mode: Mode }) {
  return (
    <span {...themeAttrs({ look, mode })} className="mt-0.5 flex h-10 w-8 shrink-0 flex-col overflow-hidden rounded-md border border-line bg-bg">
      {look === 'teamsystem' ? (
        <>
          <span className="block h-4 w-full bg-cover bg-center" style={{ backgroundImage: `url(${tsOrb})` }} />
          <span className="mx-1 mt-1 block h-0.5 rounded-full bg-fg/70" />
          <span className="mx-1 mt-0.5 block h-0.5 w-4 rounded-full bg-muted/60" />
          <span className="ts-brand-stripe mt-auto !h-1" />
        </>
      ) : look === 'sacredspace' ? (
        <>
          <SacredSpaceLogo symbol mode={mode} side={7} className="mt-1 ml-1" />
          <span className="mx-1 mt-1.5 block h-0.5 w-5 bg-fg/70" />
          <span className="mx-1 mt-0.5 block h-0.5 w-4 bg-muted/60" />
          <span className="mx-1 mt-0.5 block h-0.5 w-5 bg-muted/60" />
        </>
      ) : (
        <>
          <span className="mx-1 mt-1.5 block h-1 w-4 rounded-full bg-fg/70" />
          <span className="mx-1 mt-1 block h-0.5 w-5 rounded-full bg-muted/60" />
          <span className="mx-1 mt-0.5 block h-0.5 w-4 rounded-full bg-muted/60" />
        </>
      )}
    </span>
  )
}

/**
 * La cornice di una nota nata da template. La carta resta della sua famiglia: una pagina SacredSpace
 * è SacredSpace anche in un progetto TeamSystem, e viceversa. Chiaro/scuro segue chi la guarda.
 */
export function TemplateFrame({ template, mode, space, title, children }: { template?: string; mode: Mode; space: string; title: string; children: ReactNode }) {
  if (template === 'ts-copertina')
    return (
      <div {...themeAttrs({ look: 'teamsystem', mode })} className="bg-bg">
        <div className="relative overflow-hidden" style={{ backgroundImage: `url(${tsOrb})`, backgroundSize: 'cover', backgroundPosition: 'center', backgroundColor: '#12448b' }}>
          {/* La linguetta: l'argomento in alto a destra, eyebrow on-brand su brand-900. */}
          <span className="absolute top-0 right-8 rounded-b-[6px] bg-[#0d2b6b] px-3 py-1.5 text-[11px] font-bold tracking-[0.08em] text-white uppercase">{space}</span>
          <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-16 pb-10">
            <TeamSystemLogo className="h-5 w-auto text-white" />
            <p className="mt-8 max-w-[560px] text-[32px] leading-[38px] font-bold text-white">{title}</p>
          </div>
          <BrandStripe />
        </div>
        <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-8 pb-10">{children}</div>
        <BrandStripe />
      </div>
    )
  if (template === 'ss-carta')
    return (
      <div {...themeAttrs({ look: 'sacredspace', mode })} className="bg-bg">
        <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-12 pb-16">
          {/* Carta intestata: logo in alto a sinistra, il testo comincia sotto. */}
          <SacredSpaceLogo mode={mode} side={26} animate />
          <div className="mt-14">{children}</div>
          <p className="mt-16 border-t border-line pt-3 text-[12.8px] text-muted">SacredSpace · {space}</p>
        </div>
      </div>
    )
  return <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-10 pb-24">{children}</div>
}
