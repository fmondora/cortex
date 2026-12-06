// «+ Nuovo bot»: foglio a passi. Da template o «Descrivilo a parole» (bozza di SOUL), poi nome e
// aspetto, piattaforma (con la tabella delle capacità), permessi e memoria, progetti (nessuno
// spuntato), trigger, anteprima del SOUL. Crea la cartella in `<data>/bots/<slug>/`.

import { useEffect, useState } from 'react'
import { X } from 'lucide-react'
import type { BotDraft, Cap, Capability, MemoryMode, PermissionMode, Schedule } from '../ipc/types'
import { PERMISSION_MODES } from '../ipc/types'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { BOT_COLORS, MODE_HELP, MODE_LABEL } from './model'
import { BotGlyph, SYMBOLS } from './BotIcon'
import { P } from '../ui/labels'

const STEPS = ['Inizio', 'Nome e aspetto', 'Piattaforma', 'Permessi e memoria', 'Progetti', 'Trigger', 'SOUL'] as const

const CAP_ROWS: { key: keyof Capability; label: string }[] = [
  { key: 'headless', label: 'Turno senza terminale' },
  { key: 'streamJson', label: 'Output strutturato' },
  { key: 'resume', label: 'Riprende la chat' },
  { key: 'mcpPerTurn', label: 'Strumenti Cortex per turno' },
  { key: 'readOnlyTurn', label: 'Turno in sola lettura' },
  { key: 'structuredDenials', label: 'Rifiuti leggibili' },
]
const CAP_TEXT: Record<Cap, string> = { yes: 'sì', toVerify: 'da verificare', no: 'no' }

const input = 'w-full rounded-lg border border-line bg-bg px-2.5 py-1.5 text-[13.5px] outline-none focus:border-fg/40'

export const newScheduleId = () => (globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random()}`).toUpperCase()

export function ScheduleEditor({ schedules, onChange, disabled }: { schedules: Schedule[]; onChange(s: Schedule[]): void; disabled?: boolean }) {
  const set = (i: number, patch: Partial<Schedule>) => onChange(schedules.map((s, j) => (j === i ? { ...s, ...patch } : s)))
  return (
    <div className="space-y-2">
      {schedules.map((s, i) => (
        <div key={s.id} className="rounded-lg border border-line p-2" data-testid="schedule-row">
          <div className="flex items-center gap-2">
            <input aria-label="Orario (cron)" value={s.cron} disabled={disabled} onChange={(e) => set(i, { cron: e.target.value })} className={`${input} w-40 font-mono text-[12.5px]`} />
            <label className="flex items-center gap-1 text-[12.5px] text-muted">
              <input type="checkbox" checked={s.enabled} disabled={disabled} onChange={(e) => set(i, { enabled: e.target.checked })} /> attivo
            </label>
            <button type="button" disabled={disabled} onClick={() => onChange(schedules.filter((_, j) => j !== i))} className="ml-auto text-[12.5px] text-muted hover:text-fg">
              Togli
            </button>
          </div>
          <input aria-label="Cosa fa a quell'ora" value={s.prompt} disabled={disabled} onChange={(e) => set(i, { prompt: e.target.value })} placeholder="Cosa deve fare" className={`${input} mt-1.5`} />
        </div>
      ))}
      <div className="flex flex-wrap gap-1.5 text-[12.5px]">
        {[
          ['Ogni giorno alle 8', '0 8 * * *'],
          ['Feriali alle 9', '0 9 * * 1-5'],
          ['Ogni ora', '0 * * * *'],
        ].map(([label, cron]) => (
          <button key={cron} type="button" disabled={disabled} onClick={() => onChange([...schedules, { id: newScheduleId(), cron, prompt: '', enabled: true }])} className="rounded-full border border-line px-2.5 py-0.5 hover:bg-hover">
            + {label}
          </button>
        ))}
      </div>
      <p className="text-[12px] text-muted">Formato cron a 5 campi (minuto ora giorno mese giorno-della-settimana), ora locale. Se il Mac dormiva, l'orario perso parte una volta sola.</p>
    </div>
  )
}

export function NewBotSheet() {
  const open = useBots((s) => s.newOpen)
  const caps = useBots((s) => s.caps)
  const templates = useBots((s) => s.templates)
  const error = useBots((s) => s.error)
  const { setNewOpen, create } = useBots.getState()
  const api = useBots((s) => s.api)
  const projects = useApp((s) => s.boot?.projects.projects ?? [])
  const select = useApp((s) => s.select)
  const [step, setStep] = useState(0)
  const [draft, setDraft] = useState<BotDraft | null>(null)
  const [words, setWords] = useState('')
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (!open) {
      setStep(0)
      setDraft(null)
      setWords('')
    }
  }, [open])
  useEffect(() => {
    if (!open) return
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setNewOpen(false)
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [open, setNewOpen])
  if (!open) return null

  const patch = (p: Partial<BotDraft>) => draft && setDraft({ ...draft, ...p })
  const start = (d: BotDraft) => {
    // Nessun progetto spuntato: si abilita dopo, uno per uno.
    setDraft({ ...d, enabledProjects: [] })
    setStep(1)
  }
  const fromWords = async () => {
    if (!api || !words.trim()) return
    start(await api.botDraftFromWords(words.trim()))
  }
  const cap = draft ? caps.find((c) => c.provider === draft.agent.provider) : undefined
  const canNext = step === 0 ? false : step === 1 ? !!draft?.name.trim() : step === 2 ? !!cap?.runs : true
  const finish = async () => {
    if (!draft) return
    setBusy(true)
    const v = await create(draft)
    setBusy(false)
    if (v) {
      setNewOpen(false)
      select({ kind: 'bot', id: v.config.id })
    }
  }

  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/30 p-6" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && setNewOpen(false)}>
      <div role="dialog" aria-modal="true" aria-label="Nuovo bot" className="flex max-h-full w-full max-w-[640px] flex-col rounded-2xl border border-line bg-panel text-fg shadow-xl">
        <header className="flex items-center gap-3 border-b border-line px-5 py-3">
          <h2 className="flex-1 text-[16px] font-semibold">Nuovo bot</h2>
          <ol className="flex gap-1" aria-label="Passi">
            {STEPS.map((s, i) => (
              <li key={s} title={s} aria-current={i === step ? 'step' : undefined} className={`size-2 rounded-full ${i === step ? 'bg-fg' : i < step ? 'bg-fg/40' : 'bg-line'}`} />
            ))}
          </ol>
          <button type="button" aria-label="Chiudi" onClick={() => setNewOpen(false)} className="grid size-7 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
            <X className="size-4" aria-hidden />
          </button>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          <h3 className="mb-3 text-[13px] font-semibold text-muted">{STEPS[step]}</h3>
          {step === 0 && (
            <div className="space-y-4">
              <div className="grid grid-cols-2 gap-2">
                {templates.map((t) => (
                  <button key={t.key} type="button" data-testid="bot-template" onClick={() => start(t.draft)} className="flex items-start gap-3 rounded-xl border border-line p-3 text-left hover:bg-hover">
                    <BotGlyph symbol={t.draft.symbol} color={t.draft.color} size={30} />
                    <span>
                      <span className="block text-[14px] font-medium">{t.label}</span>
                      <span className="block text-[12.5px] leading-5 text-muted">{t.blurb}</span>
                    </span>
                  </button>
                ))}
              </div>
              <div>
                <label className="text-[13px] font-medium" htmlFor="bot-words">
                  Descrivilo a parole
                </label>
                <textarea id="bot-words" value={words} onChange={(e) => setWords(e.target.value)} rows={3} placeholder="Es.: rilegge i diff delle Sessioni e mi fa domande sulle parti strane" className={`${input} mt-1`} />
                <button type="button" disabled={!words.trim()} onClick={() => void fromWords()} className="mt-2 rounded-full bg-accent px-3 py-1 text-[13px] text-on-accent disabled:opacity-40">
                  Prepara la bozza
                </button>
              </div>
            </div>
          )}
          {draft && step === 1 && (
            <div className="space-y-3">
              <label className="block text-[13px]">
                Nome
                <input aria-label="Nome" value={draft.name} onChange={(e) => patch({ name: e.target.value })} className={`${input} mt-1`} />
              </label>
              <label className="block text-[13px]">
                Ruolo (una riga)
                <input aria-label="Ruolo" value={draft.role} onChange={(e) => patch({ role: e.target.value })} className={`${input} mt-1`} />
              </label>
              <label className="block text-[13px]">
                Gruppo
                <input aria-label="Gruppo" value={draft.group} onChange={(e) => patch({ group: e.target.value })} className={`${input} mt-1`} />
              </label>
              <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label="Simbolo">
                {Object.keys(SYMBOLS).map((s) => (
                  <button key={s} type="button" role="radio" aria-checked={draft.symbol === s} aria-label={s} onClick={() => patch({ symbol: s })} className={`rounded-full p-0.5 ${draft.symbol === s ? 'ring-2 ring-fg' : ''}`}>
                    <BotGlyph symbol={s} color={draft.color} size={28} />
                  </button>
                ))}
              </div>
              <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label="Colore">
                {Object.entries(BOT_COLORS).map(([name, hex]) => (
                  <button key={name} type="button" role="radio" aria-checked={draft.color === name} aria-label={name} onClick={() => patch({ color: name })} className={`size-6 rounded-full ${draft.color === name ? 'ring-2 ring-fg ring-offset-2 ring-offset-[var(--panel)]' : ''}`} style={{ background: hex }} />
                ))}
              </div>
            </div>
          )}
          {draft && step === 2 && (
            <div>
              <table className="w-full text-[12.5px]">
                <thead>
                  <tr className="text-left text-muted">
                    <th className="py-1 font-normal">Piattaforma</th>
                    {CAP_ROWS.map((r) => (
                      <th key={r.key} className="px-1 py-1 font-normal">
                        {r.label}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {caps.map((c) => (
                    <tr key={c.provider} className={`border-t border-line ${c.runs ? '' : 'text-muted'}`}>
                      <td className="py-1.5">
                        <label className="flex items-center gap-1.5">
                          <input type="radio" name="provider" disabled={!c.runs} checked={draft.agent.provider === c.provider} onChange={() => patch({ agent: { ...draft.agent, provider: c.provider } })} />
                          {c.label}
                          {!c.runs && <span className="text-[11px]">(da verificare)</span>}
                        </label>
                      </td>
                      {CAP_ROWS.map((r) => (
                        <td key={r.key} className="px-1 py-1.5">
                          {CAP_TEXT[c[r.key] as Cap]}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="mt-2 text-[12px] text-muted">Per ora i bot girano solo con Claude Code; le altre piattaforme si sbloccano quando le loro capacità sono verificate.</p>
              <label className="mt-3 block text-[13px]">
                Modello (vuoto = quello predefinito)
                <input aria-label="Modello" value={draft.agent.model ?? ''} onChange={(e) => patch({ agent: { ...draft.agent, model: e.target.value.trim() || null } })} className={`${input} mt-1`} />
              </label>
            </div>
          )}
          {draft && step === 3 && (
            <div className="space-y-4">
              <fieldset className="space-y-1.5">
                <legend className="mb-1 text-[13px] font-medium">Che cosa può fare nei progetti abilitati</legend>
                {PERMISSION_MODES.map((m: PermissionMode) => (
                  <label key={m} className="flex items-start gap-2 rounded-lg px-2 py-1 hover:bg-hover">
                    <input type="radio" name="mode" className="mt-1" checked={draft.permissionMode === m} onChange={() => patch({ permissionMode: m })} />
                    <span>
                      <span className="block text-[13.5px]">{MODE_LABEL[m]}</span>
                      <span className="block text-[12.5px] text-muted">{MODE_HELP[m]}</span>
                    </span>
                  </label>
                ))}
                <p className="px-2 text-[12px] text-muted">{P.sessionsWaitForApproval}</p>
              </fieldset>
              <fieldset className="space-y-1.5">
                <legend className="mb-1 text-[13px] font-medium">Memoria</legend>
                {(
                  [
                    ['propose', 'Propone, approvo io', 'Ogni cosa da ricordare aspetta il tuo sì (Attenzioni).'],
                    ['auto', 'Scrive da sola', 'Scrive in MEMORY.md e puoi annullare ogni voce.'],
                  ] as [MemoryMode, string, string][]
                ).map(([m, label, help]) => (
                  <label key={m} className="flex items-start gap-2 rounded-lg px-2 py-1 hover:bg-hover">
                    <input type="radio" name="memory" className="mt-1" checked={draft.memoryMode === m} onChange={() => patch({ memoryMode: m })} />
                    <span>
                      <span className="block text-[13.5px]">{label}</span>
                      <span className="block text-[12.5px] text-muted">{help}</span>
                    </span>
                  </label>
                ))}
              </fieldset>
            </div>
          )}
          {draft && step === 4 && (
            <div>
              <p className="mb-2 text-[13px] text-muted">Fuori dai progetti abilitati il bot vede solo titoli e stati. Nessuno è spuntato: scegli tu.</p>
              {projects.length === 0 && <p className="text-[13px] text-muted">Nessun progetto.</p>}
              {projects.map((p) => (
                <label key={p.id} className="flex items-center gap-2 rounded-lg px-2 py-1 text-[13.5px] hover:bg-hover">
                  <input
                    type="checkbox"
                    checked={draft.enabledProjects.includes(p.id)}
                    onChange={(e) => patch({ enabledProjects: e.target.checked ? [...draft.enabledProjects, p.id] : draft.enabledProjects.filter((x) => x !== p.id) })}
                  />
                  {p.name}
                </label>
              ))}
            </div>
          )}
          {draft && step === 5 && (
            <div className="space-y-3">
              <label className="flex items-center gap-2 text-[13.5px]">
                <input type="checkbox" checked={draft.triggers.chat} onChange={(e) => patch({ triggers: { ...draft.triggers, chat: e.target.checked } })} />
                Risponde in chat
              </label>
              <ScheduleEditor schedules={draft.triggers.schedules} onChange={(schedules) => patch({ triggers: { ...draft.triggers, schedules } })} />
            </div>
          )}
          {draft && step === 6 && (
            <div>
              <p className="mb-2 text-[13px] text-muted">Il carattere del bot, in SOUL.md. Lo puoi cambiare quando vuoi; ogni versione resta in cronologia.</p>
              <textarea aria-label="SOUL" value={draft.soul} onChange={(e) => patch({ soul: e.target.value })} rows={14} className={`${input} font-mono text-[12.5px] leading-5`} />
            </div>
          )}
          {error && (
            <p role="alert" className="mt-3 text-[12.5px]">
              {error}
            </p>
          )}
        </div>
        <footer className="flex items-center gap-2 border-t border-line px-5 py-3">
          {step > 0 && (
            <button type="button" onClick={() => setStep(step - 1)} className="rounded-full px-3 py-1 text-[13px] text-muted hover:text-fg">
              Indietro
            </button>
          )}
          <span className="flex-1" />
          {step > 0 && step < STEPS.length - 1 && (
            <button type="button" disabled={!canNext} onClick={() => setStep(step + 1)} className="rounded-full bg-fg px-4 py-1 text-[13px] text-bg disabled:opacity-40">
              Avanti
            </button>
          )}
          {step === STEPS.length - 1 && (
            <button type="button" disabled={busy} onClick={() => void finish()} className="rounded-full bg-accent px-4 py-1 text-[13px] text-on-accent disabled:opacity-40">
              Crea il bot
            </button>
          )}
        </footer>
      </div>
    </div>
  )
}
