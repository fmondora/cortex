// Impostazioni: si aprono dalla barra 1, a sezioni. Aspetto (temi con anteprima, import di un tema
// personalizzato), Chat, Terminale, Agenti (registro degli eseguibili), Dati.

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { MODE_LABEL } from '../chat/ChatFooter'
import type { AgentEntry, ChatMode, ChatSettingsView, ClaudeRenderer, CortexError, FullSettings, FullSettingsPatch, RealDataStatus, TerminalRenderer } from '../ipc/types'
import { ConfirmButton } from './ConfirmButton'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { webglBrokenReason } from '../terminal/renderer'
import { readonlyMessage } from './ReadOnlyBanner'
import { tempDataText } from './TempDataBanner'
import { ThemePicker } from './ThemePicker'
import { L } from '../ui/labels'
import { AGENT_IDLE_RANGE, DEFAULT_AGENT_IDLE_MINUTES, DEFAULT_MAX_LIVE_AGENTS, MAX_LIVE_AGENTS_RANGE } from '../ipc/types'
import { ANSI_KEYS, terminalLook, type TerminalColors } from '../terminal/palette'
import { useAppTheme, useCustomThemes } from '../themes/ThemeProvider'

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
    <section aria-label="Terminale">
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
        <span>Carattere</span>
        <input
          aria-label="Carattere del terminale"
          defaultValue={ts.fontName}
          key={ts.fontName}
          onBlur={(e) => {
            const v = e.target.value.trim()
            if (v && v !== ts.fontName) void useWork.getState().saveTerminalSettings({ ...ts, fontName: v })
          }}
          className="w-40 rounded-lg border border-line bg-bg px-2 py-0.5"
        />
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
      <TerminalColorsSettings />
      <AgentLimits />
    </section>
  )
}

const COLOR_CHOICES: { value: TerminalColors; label: string }[] = [
  { value: 'theme', label: L.colorsFromTheme },
  { value: 'classic', label: L.colorsClassic },
]

/** T10b: Colori (dal tema o classici) con l'anteprima, il tema di Claude e i segni sulle righe tue. */
export function TerminalColorsSettings() {
  const ts = useWork((s) => s.terminalSettings)
  const app = useAppTheme()
  const custom = useCustomThemes()
  const colors = ts.colors ?? 'theme'
  const tokens = app.custom ? (custom.find((t) => t.id === app.id) ?? null) : null
  const look = terminalLook({ look: app.look, mode: app.mode, tokens }, colors)
  const { ansi, base } = look
  const save = (patch: Partial<typeof ts>) => void useWork.getState().saveTerminalSettings({ ...ts, ...patch })
  const bar = (color: string) => ({ boxShadow: `inset 3px 0 0 ${color}`, paddingLeft: 10 })
  return (
    <div className="mt-3 border-t border-line pt-2" data-testid="terminal-colors">
      <div className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>{L.terminalColors}</span>
        <div role="radiogroup" aria-label={L.terminalColors} className="inline-flex rounded-full bg-hover p-0.5">
          {COLOR_CHOICES.map((c) => (
            <button
              key={c.value}
              type="button"
              role="radio"
              aria-checked={colors === c.value}
              onClick={() => save({ colors: c.value })}
              className={`rounded-full px-2.5 py-0.5 ${colors === c.value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
            >
              {c.label}
            </button>
          ))}
        </div>
      </div>
      <div className="mt-1 rounded-[var(--radius-lg)] px-3 py-2 font-[family-name:var(--mono-font)] text-[12px] leading-5" style={{ background: base.background, color: base.foreground }} data-testid="terminal-preview">
        <div className="mb-1.5 grid grid-cols-8 gap-1" aria-label="I 16 colori del terminale" role="img">
          {ANSI_KEYS.map((k) => (
            <span key={k} title={k} data-testid="ansi-swatch" data-color={ansi[k]} className="h-3.5 rounded-sm" style={{ background: ansi[k] }} />
          ))}
        </div>
        <div style={bar(look.accent)} data-testid="preview-prompt">
          <span style={{ color: ansi.blue }}>~/alfa</span> <span style={{ color: ansi.magenta }}>%</span> git status
        </div>
        <div style={{ paddingLeft: 10 }}>
          Sul branch <span style={{ color: ansi.green }}>main</span>, <span style={{ color: ansi.brightBlack }}>niente da committare</span>
        </div>
        <div style={bar(look.danger)}>
          <span style={{ color: ansi.blue }}>~/alfa</span> <span style={{ color: ansi.magenta }}>%</span> git push
        </div>
        <div style={{ paddingLeft: 10, color: ansi.red }} data-testid="preview-error">
          errore: nessun remoto configurato
        </div>
        <div style={bar(look.accent)} data-testid="preview-mine">
          ❯ rifai i test e dimmi cosa fallisce
        </div>
        <div style={{ paddingLeft: 10, color: ansi.brightBlack }}>Claude: due test falliscono in auth.rs</div>
      </div>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          {L.claudeThemeColors}
          <span className="block text-[11.5px] text-muted">Spento, Claude Code usa il tuo tema. Vale dal prossimo avvio di Claude (Riapri).</span>
        </span>
        <input type="checkbox" role="switch" aria-label={L.claudeThemeColors} checked={ts.claudeThemeColors ?? true} onChange={(e) => save({ claudeThemeColors: e.target.checked })} />
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          {L.shellMarks}
          <span className="block text-[11.5px] text-muted">Una barretta sui comandi della shell (rossa se il comando fallisce) e sui tuoi messaggi a Claude. ⌘↑ / ⌘↓ per saltare fra le righe tue. Vale per le shell aperte da qui in poi.</span>
        </span>
        <input type="checkbox" role="switch" aria-label={L.shellMarks} checked={ts.shellMarks ?? true} onChange={(e) => save({ shellMarks: e.target.checked })} />
      </label>
    </div>
  )
}

/** T10a: pausa degli agenti fermi e tetto degli agenti vivi (chiavi solo di Tauri). */
export function AgentLimits() {
  const ts = useWork((s) => s.terminalSettings)
  const idle = ts.agentIdleMinutes ?? DEFAULT_AGENT_IDLE_MINUTES
  const max = ts.maxLiveAgents ?? DEFAULT_MAX_LIVE_AGENTS
  const save = (patch: Partial<typeof ts>) => void useWork.getState().saveTerminalSettings({ ...ts, ...patch })
  return (
    <div className="mt-3 border-t border-line pt-2" data-testid="agent-limits">
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>{L.agentIdle}</span>
        <span className="flex items-center gap-2">
          <input
            type="number"
            aria-label="Minuti prima della pausa"
            min={AGENT_IDLE_RANGE[0]}
            max={AGENT_IDLE_RANGE[1]}
            disabled={idle === 0}
            value={idle === 0 ? DEFAULT_AGENT_IDLE_MINUTES : idle}
            onChange={(e) => {
              const n = Number(e.target.value)
              if (Number.isFinite(n) && n >= AGENT_IDLE_RANGE[0] && n <= AGENT_IDLE_RANGE[1]) save({ agentIdleMinutes: n })
            }}
            className="w-16 rounded-lg border border-line bg-bg px-2 py-0.5 text-right disabled:opacity-50"
          />
          <span className="text-muted">min</span>
          <label className="flex items-center gap-1 text-muted">
            <input type="checkbox" aria-label="Mai in pausa" checked={idle === 0} onChange={(e) => save({ agentIdleMinutes: e.target.checked ? 0 : DEFAULT_AGENT_IDLE_MINUTES })} />
            mai
          </label>
        </span>
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>{L.maxLiveAgents}</span>
        <input
          type="number"
          aria-label="Tetto degli agenti vivi"
          min={MAX_LIVE_AGENTS_RANGE[0]}
          max={MAX_LIVE_AGENTS_RANGE[1]}
          value={max}
          onChange={(e) => {
            const n = Number(e.target.value)
            if (Number.isFinite(n) && n >= MAX_LIVE_AGENTS_RANGE[0] && n <= MAX_LIVE_AGENTS_RANGE[1]) save({ maxLiveAgents: n })
          }}
          className="w-16 rounded-lg border border-line bg-bg px-2 py-0.5 text-right"
        />
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          {L.reopenLiveTerminals}
          <span className="block text-[11.5px] text-muted">All'apertura del progetto, fino al tetto. Spento: restano «in pausa · riavvio», con Riapri.</span>
        </span>
        <input type="checkbox" role="switch" aria-label={L.reopenLiveTerminals} checked={ts.reopenLiveTerminals ?? false} onChange={(e) => save({ reopenLiveTerminals: e.target.checked })} />
      </label>
      <p className="mt-1 text-[11.5px] leading-4 text-muted">
        Un agente che ti aspetta da tanti minuti, in un tab che non guardi, va in pausa: il processo si chiude, la conversazione no. Riapri e Claude riprende da dove era. Oltre il tetto va in pausa il più fermo; se lavorano tutti non si chiude niente.
      </p>
    </div>
  )
}

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
const row = 'flex items-center justify-between gap-3 py-1 text-[12.5px]'
const input = 'rounded-lg border border-line bg-bg px-2 py-0.5 disabled:opacity-50'
const button = 'rounded-full border border-line px-3 py-0.5 text-[12px] text-muted transition-colors hover:border-fg/40 hover:text-fg disabled:opacity-40'

function Note({ children, alert }: { children: ReactNode; alert?: boolean }) {
  return (
    <p role={alert ? 'alert' : undefined} className={`mt-2 text-[11.5px] leading-4 ${alert ? 'text-[var(--del-fg)]' : 'text-muted'}`}>
      {children}
    </p>
  )
}

/** Aspetto: i temi incorporati e personalizzati (con anteprima) e l'import di un tema JSON. */
function AppearanceSection({ full, writable, onSaved }: { full: FullSettings | null; writable: boolean; onSaved(): void }) {
  const api = useApp((s) => s.api)
  const [error, setError] = useState<string | null>(null)
  const [imported, setImported] = useState<string | null>(null)
  const importTheme = async () => {
    if (!api) return
    setError(null)
    setImported(null)
    try {
      const path = await api.pickThemeFile()
      if (!path) return
      const meta = await api.importTheme(path)
      const list = await api.listThemes()
      useApp.getState().setThemes(list.themes)
      setImported(meta.name)
      onSaved()
    } catch (e) {
      setError(msg(e))
    }
  }
  const loadErrors = full?.themes.errors ?? []
  return (
    <section aria-label="Aspetto">
      <ThemePicker />
      <div className="mt-4 flex items-center justify-between gap-2">
        <span className="text-[12px] text-muted">Un tema JSON come quelli dell'app Swift (Themes/&lt;id&gt;.json).</span>
        <button type="button" className={button} disabled={!writable} onClick={() => void importTheme()}>
          Importa tema…
        </button>
      </div>
      {imported && <Note>Tema «{imported}» importato: lo trovi fra le schede.</Note>}
      {error && <Note alert>{error}</Note>}
      {loadErrors.length > 0 && (
        <div className="mt-2">
          <Note>Temi non caricati:</Note>
          <ul className="mt-1 list-disc pl-4 text-[11.5px] leading-4 text-muted">
            {loadErrors.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        </div>
      )}
    </section>
  )
}

/** Chat: modo di partenza, avviso di inattività, archiviazione automatica (dopo N giorni). */
function ChatSection({ full, writable, save }: { full: FullSettings | null; writable: boolean; save(p: FullSettingsPatch): Promise<boolean> }) {
  const [draft, setDraft] = useState<ChatSettingsView | null>(full?.chat ?? null)
  useEffect(() => setDraft(full?.chat ?? null), [full?.chat])
  if (!draft) return <Note>Caricamento…</Note>
  const commit = (next: ChatSettingsView) => {
    setDraft(next)
    void save({ chat: next })
  }
  return (
    <section aria-label="Chat">
      <label className={row}>
        <span>Modo delle chat nuove</span>
        <select aria-label="Modo delle chat nuove" disabled={!writable} value={draft.defaultMode} onChange={(e) => commit({ ...draft, defaultMode: e.target.value as ChatMode })} className={input}>
          {(Object.keys(MODE_LABEL) as ChatMode[]).map((m) => (
            <option key={m} value={m}>
              {MODE_LABEL[m]}
            </option>
          ))}
        </select>
      </label>
      <label className={row}>
        <span>
          Avviso di inattività (secondi)
          <span className="block text-[11.5px] text-muted">Da 30 a 3600: poi la chat chiede se aspettare ancora.</span>
        </span>
        <input
          type="number"
          aria-label="Avviso di inattività"
          min={30}
          max={3600}
          disabled={!writable}
          value={draft.inactivityTimeout}
          onChange={(e) => setDraft({ ...draft, inactivityTimeout: Number(e.target.value) })}
          onBlur={() => void save({ chat: draft })}
          className={`w-20 text-right ${input}`}
        />
      </label>
      <label className={row}>
        <span>
          Archivia le chat dopo (giorni)
          <span className="block text-[11.5px] text-muted">0: mai. Le archiviate restano in fondo all'elenco.</span>
        </span>
        <input
          type="number"
          aria-label="Archivia le chat dopo"
          min={0}
          max={365}
          disabled={!writable}
          value={draft.autoArchiveDays}
          onChange={(e) => setDraft({ ...draft, autoArchiveDays: Number(e.target.value) })}
          onBlur={() => void save({ chat: draft })}
          className={`w-20 text-right ${input}`}
        />
      </label>
    </section>
  )
}

const lines = (v: string[]) => v.join('\n')
const unlines = (v: string) => v.split('\n').map((x) => x.trim()).filter(Boolean)

function AgentCard({ a, writable, save }: { a: AgentEntry; writable: boolean; save(p: FullSettingsPatch): Promise<boolean> }) {
  const [name, setName] = useState(a.name)
  const [exe, setExe] = useState(a.executable)
  const [args, setArgs] = useState(lines(a.arguments))
  const [cont, setCont] = useState(lines(a.continueArguments))
  useEffect(() => {
    setName(a.name)
    setExe(a.executable)
    setArgs(lines(a.arguments))
    setCont(lines(a.continueArguments))
  }, [a])
  const dirty = name !== a.name || exe !== a.executable || args !== lines(a.arguments) || cont !== lines(a.continueArguments)
  const d = a.detection
  return (
    <li data-testid="agent-card" className="rounded-xl border border-line px-3 py-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[13px] font-medium">{a.name}</span>
        <span className="text-[11.5px] text-muted">
          {d === null ? 'non rilevato' : d.state === 'available' ? `trovato${d.version ? ` · ${d.version}` : ''}` : `non trovato · ${d.reason}`}
          {a.isDefault ? '' : ' · modificato'}
        </span>
      </div>
      {a.kind === 'custom' && (
        <label className={row}>
          <span>Nome</span>
          <input aria-label={`Nome di ${a.name}`} disabled={!writable} value={name} onChange={(e) => setName(e.target.value)} className={`w-52 ${input}`} />
        </label>
      )}
      <label className={row}>
        <span>Eseguibile</span>
        <input aria-label={`Eseguibile di ${a.name}`} disabled={!writable} value={exe} onChange={(e) => setExe(e.target.value)} className={`w-52 font-mono text-[12px] ${input}`} />
      </label>
      <label className="block py-1 text-[12.5px]">
        <span>Argomenti (uno per riga, {'{prompt}'} per il testo)</span>
        <textarea aria-label={`Argomenti di ${a.name}`} disabled={!writable} rows={2} value={args} onChange={(e) => setArgs(e.target.value)} className={`mt-1 w-full font-mono text-[12px] ${input}`} />
      </label>
      <label className="block py-1 text-[12.5px]">
        <span>Argomenti per continuare</span>
        <textarea aria-label={`Argomenti per continuare di ${a.name}`} disabled={!writable} rows={2} value={cont} onChange={(e) => setCont(e.target.value)} className={`mt-1 w-full font-mono text-[12px] ${input}`} />
      </label>
      {a.environmentNames.length > 0 && <Note>Variabili d'ambiente: {a.environmentNames.join(', ')} (i valori restano in agents.json, qui non si mostrano).</Note>}
      {[...a.issues, ...a.dangerous.map((x) => `Argomento pericoloso: ${x}`)].map((x) => (
        <Note key={x} alert>
          {x}
        </Note>
      ))}
      <div className="mt-2 flex justify-end gap-2">
        <button type="button" className={button} disabled={!writable || a.isDefault} onClick={() => void save({ resetAgent: a.kind })}>
          Ripristina
        </button>
        <button
          type="button"
          className="rounded-full bg-accent px-3 py-0.5 text-[12px] text-on-accent disabled:opacity-40"
          disabled={!writable || !dirty || !exe.trim()}
          onClick={() => void save({ agent: { kind: a.kind, name: name.trim() || a.name, executable: exe.trim(), arguments: unlines(args), continueArguments: unlines(cont) } })}
        >
          Salva
        </button>
      </div>
    </li>
  )
}

/** Agenti: il registro di agents.json (eseguibile, argomenti), con rilevamento. */
function AgentsSection({ full, writable, save, reload }: { full: FullSettings | null; writable: boolean; save(p: FullSettingsPatch): Promise<boolean>; reload(detect: boolean): Promise<void> }) {
  if (!full) return <Note>Caricamento…</Note>
  return (
    <section aria-label="Agenti">
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="min-w-0 truncate text-[11.5px] text-muted" title={full.searchPath ?? ''}>
          Cercati in: <span className="font-mono">{full.searchPath ?? 'PATH di sistema'}</span>
        </span>
        <button type="button" className={button} onClick={() => void reload(true)}>
          Rileva di nuovo
        </button>
      </div>
      {full.agentsWarning && <Note alert>{full.agentsWarning}</Note>}
      <ul className="flex flex-col gap-2">
        {full.agents.map((a) => (
          <AgentCard key={a.kind} a={a} writable={writable} save={save} />
        ))}
      </ul>
    </section>
  )
}

/** «Scrivi sui dati reali» (T8): acceso solo dallo script del passaggio (backup verificato) o da
 * `CORTEX_WRITE_REAL_DATA=1`; da qui si può soltanto spegnere. Sulla cartella isolata non conta. */
function RealDataSwitch() {
  const api = useApp((s) => s.api)
  const d = useApp((s) => s.boot?.dataDir)
  const [st, setSt] = useState<RealDataStatus | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (!api) return
    api.realDataStatus().then(setSt, (e) => setError(msg(e)))
  }, [api])
  if (!st || !d) return error ? <Note alert>{error}</Note> : null
  const markerOn = st.marker?.enabled === true
  const on = !st.isolated && (st.source === 'env' || (st.source === 'passaggio' && markerOn && d.writable))
  const canTurnOff = on && st.source === 'passaggio'
  const turnOff = async () => {
    if (!api) return
    setError(null)
    try {
      setSt(await api.disableRealDataWriting())
      useApp.getState().setDataDir({ ...d, writable: false, readonlyReason: { kind: 'realDataProtected' } })
    } catch (e) {
      setError(msg(e))
    }
  }
  let note: ReactNode
  if (st.isolated) note = "Cartella isolata (CORTEX_DATA_DIR): qui si scrive sempre. L'interruttore vale solo per i dati reali."
  else if (st.source === 'env') note = 'Accesa da CORTEX_WRITE_REAL_DATA=1, solo per questa apertura.'
  else if (st.source === 'passaggio' && markerOn && !d.writable)
    // Il marcatore è acceso ma adesso non si scrive (es. app Swift aperta): non è «spenta».
    note = (
      <>
        Accesa dal passaggio del {st.marker?.enabledAt}, ma adesso Cortex Tauri è in sola lettura (vedi sopra): tornerà a scrivere quando lo riapri con l'app Swift chiusa. Per spegnerla del tutto: chiudi l'app Swift, riapri Cortex Tauri e usa «Spegni la scrittura», oppure lancia <span className="font-mono">scripts/passaggio-dati.sh --esegui --disabilita</span>.
      </>
    )
  else if (on)
    note = (
      <>
        Accesa dal passaggio del {st.marker?.enabledAt}. Backup: <span className="font-mono break-all">{st.marker?.backup}</span>
        {!st.backupExists && ' (non lo trovo più)'}
      </>
    )
  else
    note = (
      <>
        Spenta: Cortex Tauri legge i tuoi dati ma non li cambia. Per accenderla chiudi l'app Swift e, dalla cartella <span className="font-mono">tauri/</span> del repo, lancia <span className="font-mono">{st.enableCommand}</span>: fa un backup completo, lo verifica e solo allora accende la scrittura. Prima, senza <span className="font-mono">--esegui</span>, vedi che cosa farebbe.
        {st.marker && !markerOn && (
          <>
            {' '}
            Ultimo backup: <span className="font-mono break-all">{st.marker.backup}</span>.
          </>
        )}
      </>
    )
  return (
    <div className="mt-3 border-t border-line pt-3">
      <div className={row}>
        <span>Scrivi sui dati reali</span>
        <input type="checkbox" role="switch" aria-label="Scrivi sui dati reali" checked={on} disabled readOnly />
      </div>
      <Note>{note}</Note>
      {canTurnOff && (
        <div className="mt-2 flex justify-end">
          <ConfirmButton
            label="Spegni la scrittura"
            question="Torna in sola lettura subito?"
            confirmLabel="Spegni"
            onConfirm={() => void turnOff()}
            className={button}
            danger
          />
        </div>
      )}
      {error && <Note alert>{error}</Note>}
    </div>
  )
}

function DataSection({ full }: { full: FullSettings | null }) {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const sessionOnly = useApp((s) => s.sessionOnly)
  const [revealError, setRevealError] = useState<string | null>(null)
  const d = boot?.dataDir ?? full?.data
  return (
    <section aria-label="Dati" className="text-[12.5px] leading-5">
      <p className="flex items-start gap-2">
        <span className="min-w-0 flex-1">
          {L.dataFolder}: <span className="font-mono break-all">{d?.path || '—'}</span>
        </span>
        {d?.path && (
          <button type="button" className={button} onClick={() => void api?.revealDataDir().then(() => setRevealError(null), (e) => setRevealError(msg(e)))}>
            {L.showInFinder}
          </button>
        )}
      </p>
      {boot?.tempDataDir && d?.path && (
        <p role="note" data-testid="temp-data-row" className="mt-1 rounded-lg bg-[var(--warn-bg,rgb(250_204_21/0.18))] px-2 py-1 text-[11.5px] leading-4">
          {tempDataText(d.path)}
        </p>
      )}
      {revealError && <Note alert>{revealError}</Note>}
      <p className="text-muted">
        {d?.isolated ? 'Isolata (CORTEX_DATA_DIR)' : 'Cartella reale'} · {d?.writable ? 'scrivibile' : 'sola lettura'}
      </p>
      {d && !d.writable && d.readonlyReason && <Note>{readonlyMessage(d.readonlyReason)}</Note>}
      {d && !d.writable && sessionOnly && <Note>Le modifiche valgono solo per questa apertura.</Note>}
      <RealDataSwitch />
      <Note>Il tema di un progetto si sceglie dalla sua barra. ⌘B apre e chiude la seconda barra.</Note>
    </section>
  )
}

export type SettingsTab = 'appearance' | 'chat' | 'terminal' | 'agents' | 'data'
const TABS: { value: SettingsTab; label: string }[] = [
  { value: 'appearance', label: 'Aspetto' },
  { value: 'chat', label: 'Chat' },
  { value: 'terminal', label: 'Terminale' },
  { value: 'agents', label: 'Agenti' },
  { value: 'data', label: 'Dati' },
]

export function Settings() {
  const ref = useRef<HTMLDivElement>(null)
  const api = useApp((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const setOpen = useApp((s) => s.setSettingsOpen)
  const [tab, setTab] = useState<SettingsTab>('appearance')
  const [full, setFull] = useState<FullSettings | null>(null)
  const [error, setError] = useState<string | null>(null)

  const reload = useCallback(
    async (detect = false) => {
      if (!api) return
      try {
        if (detect) await api.detectAgents()
        setFull(await api.getAppSettings())
      } catch (e) {
        setError(msg(e))
      }
    },
    [api],
  )
  useEffect(() => void reload(), [reload])

  const save = useCallback(
    async (patch: FullSettingsPatch) => {
      if (!api) return false
      try {
        const next = await api.setAppSettings(patch)
        setFull(next)
        setError(null)
        useApp.getState().applySettings(next.app)
        if (patch.agent || patch.resetAgent) void useWork.getState().loadAgents(false, true)
        return true
      } catch (e) {
        setError(msg(e))
        return false
      }
    },
    [api],
  )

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
      aria-label={L.settings}
      className="palette-enter absolute bottom-4 left-full z-40 ml-2 max-h-[calc(100vh-2rem)] w-[440px] overflow-y-auto rounded-2xl border border-line bg-panel p-5 text-left shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
    >
      <h2 className="mb-3 text-[15px] font-semibold">{L.settings}</h2>
      <div role="tablist" aria-label="Sezioni delle Impostazioni" className="mb-4 flex flex-wrap gap-0.5 rounded-full bg-hover p-0.5">
        {TABS.map((t) => (
          <button
            key={t.value}
            type="button"
            role="tab"
            aria-selected={tab === t.value}
            onClick={() => setTab(t.value)}
            className={`flex-1 rounded-full px-2 py-0.5 text-[12px] transition-colors ${tab === t.value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
          >
            {t.label}
          </button>
        ))}
      </div>
      {error && <Note alert>{error}</Note>}
      <div role="tabpanel" aria-label={TABS.find((t) => t.value === tab)?.label} className="mt-2">
        {tab === 'appearance' && <AppearanceSection full={full} writable={writable} onSaved={() => void reload()} />}
        {tab === 'chat' && <ChatSection full={full} writable={writable} save={save} />}
        {tab === 'terminal' && <TerminalSettingsSection />}
        {tab === 'agents' && <AgentsSection full={full} writable={writable} save={save} reload={reload} />}
        {tab === 'data' && <DataSection full={full} />}
      </div>
    </div>
  )
}
