// Settings: opened from the rail, in sections. Appearance (themes with preview, import of a custom
// theme, the note editor's font since T19b), Chat, Terminal, Agents (registry of executables), Data.

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { MODE_LABEL } from '../chat/ChatFooter'
import { DEFAULT_MODES } from '../ui/labels'
import type { AgentEntry, ChatMode, ChatSettingsView, ClaudeRenderer, CortexError, FullSettings, FullSettingsPatch, RealDataStatus, TerminalRenderer, UpdateView } from '../ipc/types'
import { FinishedText } from '../chat/Markdown'
import { useUpdates } from '../state/updates'
import { ConfirmButton } from './ConfirmButton'
import { useMcp } from '../state/mcp'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { webglBrokenReason } from '../terminal/renderer'
import { readonlyMessage } from './ReadOnlyBanner'
import { tempDataText } from './TempDataBanner'
import { ThemePicker } from './ThemePicker'
import { L, P, UPDATES } from '../ui/labels'
import { AGENT_IDLE_RANGE, DEFAULT_AGENT_IDLE_MINUTES, DEFAULT_MAX_LIVE_AGENTS, MAX_LIVE_AGENTS_RANGE } from '../ipc/types'
import { ANSI_KEYS, terminalLook, type TerminalColors } from '../terminal/palette'
import { useAppTheme, useCustomThemes } from '../themes/ThemeProvider'
import { clampEditorFontSize, EDITOR_FONT_PRESETS, EDITOR_FONT_SIZE_RANGE, editorFontStack } from '../files/editorFont'
import { platform, shortcutText } from '../ui/platform'

const CLAUDE_RENDERERS: { value: ClaudeRenderer; label: string }[] = [
  { value: 'auto', label: 'Automatic (Claude Code decides)' },
  { value: 'fullscreen', label: 'Full screen' },
  { value: 'classic', label: 'Classic (scrolling)' },
]

/** Settings › Terminal: drawing (WebGL or DOM), Claude renderer, font. */
export function TerminalSettingsSection() {
  const renderer = useApp((s) => s.settings.terminalRenderer)
  const claude = useApp((s) => s.settings.claudeRenderer)
  const update = useApp((s) => s.updateSettings)
  const ts = useWork((s) => s.terminalSettings)
  const broken = webglBrokenReason()
  return (
    <section aria-label={L.terminal}>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          Draw with WebGL
          <span className="block text-[11.5px] text-muted">{broken ?? 'Off: DOM drawing, slower but always available.'}</span>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-label="Draw with WebGL"
          checked={renderer === 'webgl'}
          onChange={(e) => update({ terminalRenderer: (e.target.checked ? 'webgl' : 'dom') as TerminalRenderer })}
        />
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>Claude Code in the terminal</span>
        <select aria-label="Claude Code renderer" value={claude} onChange={(e) => update({ claudeRenderer: e.target.value as ClaudeRenderer })} className="rounded-lg border border-line bg-bg px-2 py-0.5">
          {CLAUDE_RENDERERS.map((r) => (
            <option key={r.value} value={r.value}>
              {r.label}
            </option>
          ))}
        </select>
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>Font</span>
        <input
          aria-label="Terminal font"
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
        <span>Font size</span>
        <input
          type="number"
          aria-label="Terminal font size"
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
        <span>Option as Meta</span>
        <input type="checkbox" aria-label="Option as Meta" checked={ts.optionAsMeta} onChange={(e) => void useWork.getState().saveTerminalSettings({ ...ts, optionAsMeta: e.target.checked })} />
      </label>
      <p className="mt-1 text-[11.5px] leading-4 text-muted">Drawing applies to terminals opened from now on; the Claude renderer from the next start of Claude Code.</p>
      <TerminalColorsSettings />
      <AgentLimits />
    </section>
  )
}

const COLOR_CHOICES: { value: TerminalColors; label: string }[] = [
  { value: 'theme', label: L.colorsFromTheme },
  { value: 'classic', label: L.colorsClassic },
]

/** T10b: Colors (from the theme or classic) with the preview, Claude's theme and the marks on your lines. */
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
        <div className="mb-1.5 grid grid-cols-8 gap-1" aria-label="The 16 terminal colors" role="img">
          {ANSI_KEYS.map((k) => (
            <span key={k} title={k} data-testid="ansi-swatch" data-color={ansi[k]} className="h-3.5 rounded-sm" style={{ background: ansi[k] }} />
          ))}
        </div>
        <div style={bar(look.accent)} data-testid="preview-prompt">
          <span style={{ color: ansi.blue }}>~/alfa</span> <span style={{ color: ansi.magenta }}>%</span> git status
        </div>
        <div style={{ paddingLeft: 10 }}>
          On branch <span style={{ color: ansi.green }}>main</span>, <span style={{ color: ansi.brightBlack }}>nothing to commit</span>
        </div>
        <div style={bar(look.danger)}>
          <span style={{ color: ansi.blue }}>~/alfa</span> <span style={{ color: ansi.magenta }}>%</span> git push
        </div>
        <div style={{ paddingLeft: 10, color: ansi.red }} data-testid="preview-error">
          error: no remote configured
        </div>
        <div style={bar(look.accent)} data-testid="preview-mine">
          ❯ rerun the tests and tell me what fails
        </div>
        <div style={{ paddingLeft: 10, color: ansi.brightBlack }}>Claude: two tests fail in auth.rs</div>
      </div>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          {L.claudeThemeColors}
          <span className="block text-[11.5px] text-muted">Off: Claude Code uses your theme. Applies from the next start of Claude (Reopen).</span>
        </span>
        <input type="checkbox" role="switch" aria-label={L.claudeThemeColors} checked={ts.claudeThemeColors ?? true} onChange={(e) => save({ claudeThemeColors: e.target.checked })} />
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>
          {L.shellMarks}
          <span className="block text-[11.5px] text-muted">{shortcutText('A small bar on shell commands (red if the command fails) and on your messages to Claude. ⌘↑ / ⌘↓ to jump between your lines. Applies to shells opened from now on.')}</span>
        </span>
        <input type="checkbox" role="switch" aria-label={L.shellMarks} checked={ts.shellMarks ?? true} onChange={(e) => save({ shellMarks: e.target.checked })} />
      </label>
    </div>
  )
}

/** T10a: pause of idle agents and limit of live agents (Tauri-only keys). */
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
            aria-label="Minutes before the pause"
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
            <input type="checkbox" aria-label="Never pause" checked={idle === 0} onChange={(e) => save({ agentIdleMinutes: e.target.checked ? 0 : DEFAULT_AGENT_IDLE_MINUTES })} />
            never
          </label>
        </span>
      </label>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>{L.maxLiveAgents}</span>
        <input
          type="number"
          aria-label="Limit of live agents"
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
          <span className="block text-[11.5px] text-muted">{P.reopenWhenAreaOpens}</span>
        </span>
        <input type="checkbox" role="switch" aria-label={L.reopenLiveTerminals} checked={ts.reopenLiveTerminals ?? false} onChange={(e) => save({ reopenLiveTerminals: e.target.checked })} />
      </label>
      <p className="mt-1 text-[11.5px] leading-4 text-muted">
        An agent that has been waiting for you for many minutes, in a tab you are not looking at, is paused: the process closes, the chat does not. Reopen and Claude picks up where it was. Over the limit, the idlest one is paused; if all are working, nothing closes.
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

const CUSTOM_FONT = 'custom'

/** T19b: the note editor's font, family (presets or a typed one) and size; applied at once (`editorFont.ts`). */
export function EditorFontSettings() {
  const font = useApp((s) => s.settings.editorFont)
  const size = useApp((s) => s.settings.editorFontSize)
  const update = useApp((s) => s.updateSettings)
  const preset = (EDITOR_FONT_PRESETS as readonly string[]).includes(font)
  const [custom, setCustom] = useState(!preset)
  const [lo, hi] = EDITOR_FONT_SIZE_RANGE
  return (
    <div role="group" aria-label={L.editor} className="mt-5 border-t border-line pt-4">
      <h3 className="mb-1 text-[12.5px] font-semibold">{L.editor}</h3>
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>{L.editorFont}</span>
        <select
          aria-label={L.editorFont}
          value={custom || !preset ? CUSTOM_FONT : font}
          onChange={(e) => {
            const v = e.target.value
            setCustom(v === CUSTOM_FONT)
            if (v !== CUSTOM_FONT) update({ editorFont: v })
          }}
          className="rounded-lg border border-line bg-bg px-2 py-0.5"
        >
          {EDITOR_FONT_PRESETS.map((f) => (
            <option key={f} value={f}>
              {f}
            </option>
          ))}
          <option value={CUSTOM_FONT}>{L.customFont}</option>
        </select>
      </label>
      {(custom || !preset) && (
        <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
          <span>{L.customFontFamily}</span>
          <input
            aria-label={L.customFontFamily}
            defaultValue={preset ? '' : font}
            key={font}
            placeholder="JetBrains Mono"
            onKeyDown={(e) => {
              if (e.key === 'Enter') (e.target as HTMLInputElement).blur()
            }}
            onBlur={(e) => {
              const v = e.target.value.trim()
              if (v && v !== font) update({ editorFont: v })
            }}
            className="w-44 rounded-lg border border-line bg-bg px-2 py-0.5"
          />
        </label>
      )}
      <label className="flex items-center justify-between gap-3 py-1 text-[12.5px]">
        <span>{L.editorFontSize}</span>
        <input
          type="number"
          aria-label={L.editorFontSize}
          min={lo}
          max={hi}
          value={size}
          onChange={(e) => {
            const n = Number(e.target.value)
            if (Number.isFinite(n) && n >= lo && n <= hi) update({ editorFontSize: Math.round(n) })
          }}
          className="w-16 rounded-lg border border-line bg-bg px-2 py-0.5 text-right"
        />
      </label>
      <p data-testid="editor-font-preview" className="mt-1 rounded-lg bg-bubble px-3 py-2" style={{ fontFamily: editorFontStack(font), fontSize: `${clampEditorFontSize(size)}px` }}>
        <strong># Heading</strong> · [[link]] · - [x] task
      </p>
      <Note>{P.editorFontHint}</Note>
    </div>
  )
}

/** Appearance: built-in and custom themes (with preview) and the import of a JSON theme. */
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
    <section aria-label={L.appearance}>
      <ThemePicker />
      <div className="mt-4 flex items-center justify-between gap-2">
        <span className="text-[12px] text-muted">A JSON theme like the Swift app's (Themes/&lt;id&gt;.json).</span>
        <button type="button" className={button} disabled={!writable} onClick={() => void importTheme()}>
          Import theme…
        </button>
      </div>
      {imported && <Note>Theme “{imported}” imported: you will find it among the cards.</Note>}
      {error && <Note alert>{error}</Note>}
      {loadErrors.length > 0 && (
        <div className="mt-2">
          <Note>Themes not loaded:</Note>
          <ul className="mt-1 list-disc pl-4 text-[11.5px] leading-4 text-muted">
            {loadErrors.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        </div>
      )}
      <EditorFontSettings />
    </section>
  )
}

/** Chat: starting mode, inactivity warning, automatic archiving (after N days). */
/** T31b: Settings › Bots: the watchdog's default (a bot's own value in its settings wins). */
function BotsSection({ full, writable, save }: { full: FullSettings | null; writable: boolean; save(p: FullSettingsPatch): Promise<boolean> }) {
  const saved = full?.app.botNoOutputMinutes ?? 5
  const [draft, setDraft] = useState(saved)
  useEffect(() => setDraft(saved), [saved])
  if (!full) return <Note>{L.loading}</Note>
  return (
    <section aria-label={L.bots}>
      <label className={row}>
        <span>
          No output limit (minutes)
          <span className="block text-[11.5px] text-muted">A bot turn that writes nothing and calls no Cortex tool for this long is stopped, with an Attention. 0: never. A bot's own value wins.</span>
        </span>
        <input
          type="number"
          aria-label="No output limit"
          min={0}
          max={1440}
          disabled={!writable}
          value={draft}
          onChange={(e) => setDraft(Math.max(0, Math.min(1440, Math.round(Number(e.target.value) || 0))))}
          onBlur={() => void save({ app: { botNoOutputMinutes: draft } })}
          className={`w-20 text-right ${input}`}
        />
      </label>
    </section>
  )
}

function ChatSection({ full, writable, save }: { full: FullSettings | null; writable: boolean; save(p: FullSettingsPatch): Promise<boolean> }) {
  const [draft, setDraft] = useState<ChatSettingsView | null>(full?.chat ?? null)
  useEffect(() => setDraft(full?.chat ?? null), [full?.chat])
  if (!draft) return <Note>{L.loading}</Note>
  const commit = (next: ChatSettingsView) => {
    setDraft(next)
    void save({ chat: next })
  }
  return (
    <section aria-label="Chat">
      <label className={row}>
        <span>Mode of new chats</span>
        <select aria-label="Mode of new chats" disabled={!writable} value={draft.defaultMode} onChange={(e) => commit({ ...draft, defaultMode: e.target.value as ChatMode })} className={input}>
          {DEFAULT_MODES.map((m) => (
            <option key={m} value={m}>
              {MODE_LABEL[m]}
            </option>
          ))}
        </select>
      </label>
      <label className={row}>
        <span>
          Inactivity warning (seconds)
          <span className="block text-[11.5px] text-muted">From 30 to 3600: then the chat asks whether to keep waiting.</span>
        </span>
        <input
          type="number"
          aria-label="Inactivity warning"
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
          Archive chats after (days)
          <span className="block text-[11.5px] text-muted">0: never. Archived chats stay at the bottom of the list.</span>
        </span>
        <input
          type="number"
          aria-label="Archive chats after"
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
          {d === null ? 'not detected' : d.state === 'available' ? `found${d.version ? ` · ${d.version}` : ''}` : `not found · ${d.reason}`}
          {a.isDefault ? '' : ' · modified'}
        </span>
      </div>
      {a.kind === 'custom' && (
        <label className={row}>
          <span>Name</span>
          <input aria-label={`Name of ${a.name}`} disabled={!writable} value={name} onChange={(e) => setName(e.target.value)} className={`w-52 ${input}`} />
        </label>
      )}
      <label className={row}>
        <span>Executable</span>
        <input aria-label={`Executable of ${a.name}`} disabled={!writable} value={exe} onChange={(e) => setExe(e.target.value)} className={`w-52 font-mono text-[12px] ${input}`} />
      </label>
      <label className="block py-1 text-[12.5px]">
        <span>Arguments (one per line, {'{prompt}'} for the text)</span>
        <textarea aria-label={`Arguments of ${a.name}`} disabled={!writable} rows={2} value={args} onChange={(e) => setArgs(e.target.value)} className={`mt-1 w-full font-mono text-[12px] ${input}`} />
      </label>
      <label className="block py-1 text-[12.5px]">
        <span>Arguments to continue</span>
        <textarea aria-label={`Arguments to continue of ${a.name}`} disabled={!writable} rows={2} value={cont} onChange={(e) => setCont(e.target.value)} className={`mt-1 w-full font-mono text-[12px] ${input}`} />
      </label>
      {a.environmentNames.length > 0 && <Note>Environment variables: {a.environmentNames.join(', ')} (the values stay in agents.json and are not shown here).</Note>}
      {[...a.issues, ...a.dangerous.map((x) => `Dangerous argument: ${x}`)].map((x) => (
        <Note key={x} alert>
          {x}
        </Note>
      ))}
      <div className="mt-2 flex justify-end gap-2">
        <button type="button" className={button} disabled={!writable || a.isDefault} onClick={() => void save({ resetAgent: a.kind })}>
          Reset
        </button>
        <button
          type="button"
          className="rounded-full bg-accent px-3 py-0.5 text-[12px] text-on-accent disabled:opacity-40"
          disabled={!writable || !dirty || !exe.trim()}
          onClick={() => void save({ agent: { kind: a.kind, name: name.trim() || a.name, executable: exe.trim(), arguments: unlines(args), continueArguments: unlines(cont) } })}
        >
          {L.save}
        </button>
      </div>
    </li>
  )
}

/** Agents: the agents.json registry (executable, arguments), with detection. */
function AgentsSection({ full, writable, save, reload }: { full: FullSettings | null; writable: boolean; save(p: FullSettingsPatch): Promise<boolean>; reload(detect: boolean): Promise<void> }) {
  if (!full) return <Note>{L.loading}</Note>
  return (
    <section aria-label={L.agents}>
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="min-w-0 truncate text-[11.5px] text-muted" title={full.searchPath ?? ''}>
          Looked up in: <span className="font-mono">{full.searchPath ?? 'system PATH'}</span>
        </span>
        <button type="button" className={button} onClick={() => void reload(true)}>
          Detect again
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

/** «Write to real data» (T8): turned on only by the switch-over script (verified backup) or by
 * `CORTEX_WRITE_REAL_DATA=1`; from here it can only be turned off. It does not count on the isolated folder. */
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
  if (st.isolated) note = 'Isolated folder (CORTEX_DATA_DIR): writing is always on here. The switch applies only to the real data.'
  else if (st.source === 'env') note = 'On from CORTEX_WRITE_REAL_DATA=1, only for this launch.'
  else if (st.source === 'passaggio' && markerOn && !d.writable)
    // The marker is on but nothing is written right now (e.g. the Swift app is open): it is not «off».
    note = (
      <>
        On since the switch-over of {st.marker?.enabledAt}, but Cortex Tauri is read-only right now (see above): it will write again when you reopen it with the Swift app closed. To turn it off completely: close the Swift app, reopen Cortex Tauri and use “Turn off writing”, or run <span className="font-mono">scripts/passaggio-dati.sh --esegui --disabilita</span>.
      </>
    )
  else if (on)
    note = (
      <>
        On since the switch-over of {st.marker?.enabledAt}. Backup: <span className="font-mono break-all">{st.marker?.backup}</span>
        {!st.backupExists && ' (no longer found)'}
      </>
    )
  else
    note = (
      <>
        Off: Cortex Tauri reads your data but does not change it. To turn it on, close the Swift app and, from the repo's <span className="font-mono">tauri/</span> folder, run <span className="font-mono">{st.enableCommand}</span>: it makes a full backup, verifies it and only then turns writing on. First, without <span className="font-mono">--esegui</span>, you see what it would do.
        {st.marker && !markerOn && (
          <>
            {' '}
            Last backup: <span className="font-mono break-all">{st.marker.backup}</span>.
          </>
        )}
      </>
    )
  return (
    <div className="mt-3 border-t border-line pt-3">
      <div className={row}>
        <span>Write to real data</span>
        <input type="checkbox" role="switch" aria-label="Write to real data" checked={on} disabled readOnly />
      </div>
      <Note>{note}</Note>
      {canTurnOff && (
        <div className="mt-2 flex justify-end">
          <ConfirmButton
            label="Turn off writing"
            question="Go back to read-only now?"
            confirmLabel="Turn off"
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
    <section aria-label={L.data} className="text-[12.5px] leading-5">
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
        {d?.isolated ? 'Isolated (CORTEX_DATA_DIR)' : 'Real folder'} · {d?.writable ? 'writable' : 'read-only'}
      </p>
      {d && !d.writable && d.readonlyReason && <Note>{readonlyMessage(d.readonlyReason)}</Note>}
      {d && !d.writable && sessionOnly && <Note>Changes last only for this launch.</Note>}
      <RealDataSwitch />
      <Note>{P.areaThemeNote}</Note>
    </section>
  )
}

/** T18b (I13): which MCP servers agents created from now on get. Never widens an existing agent. */
function McpPolicySection({ writable }: { writable: boolean }) {
  const api = useApp((s) => s.api)
  const policy = useMcp((s) => s.policy)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (!api) return
    useMcp.getState().setApi(api)
    void useMcp.getState().loadPolicy()
  }, [api])
  if (!policy) return null
  const set = (p: Partial<typeof policy>) =>
    void useMcp
      .getState()
      .setPolicy({ ...policy, ...p })
      .then(
        () => setError(null),
        (e: unknown) => setError(msg(e)),
      )
  return (
    <section aria-label={L.mcpPolicy} className="mt-5 border-t border-line pt-4">
      <h3 className="mb-1 text-[12.5px] font-medium">{L.mcpPolicy}</h3>
      <label className={row}>
        <span>{P.mcpPolicyOwn}</span>
        <input type="checkbox" role="switch" aria-label={P.mcpPolicyOwn} disabled={!writable} checked={policy.ownAgentsGetAreaMcps} onChange={(e) => set({ ownAgentsGetAreaMcps: e.target.checked })} />
      </label>
      <label className={row}>
        <span>{P.mcpPolicyMarket}</span>
        <input type="checkbox" role="switch" aria-label={P.mcpPolicyMarket} disabled={!writable} checked={policy.marketplaceAgentsGetAreaMcps} onChange={(e) => set({ marketplaceAgentsGetAreaMcps: e.target.checked })} />
      </label>
      <Note>{P.mcpPolicyNote}</Note>
      {error && <Note alert>{error}</Note>}
    </section>
  )
}

/**
 * T25a: Settings › Updates as it looks for a given state. The current version always; Install only
 * when an update was found (and nothing is downloaded without that click); «Restart to finish» only
 * after an install.
 */
export function UpdatesPanel({
  view,
  error,
  onCheck,
  onInstall,
  onRestart,
  onInstallAndRestart,
}: {
  view: UpdateView | null
  error: string | null
  onCheck(): void
  onInstall(): void
  onRestart(): void
  /** T30c (Windows): the second click. */
  onInstallAndRestart?(): void
}) {
  if (!view) return <section aria-label={L.updates} />
  const s = view.state
  const busy = s.kind === 'checking' || s.kind === 'downloading'
  const canInstall = !!view.update && (s.kind === 'available' || s.kind === 'refused' || s.kind === 'failed')
  // T30c: on Windows the installer replaces Cortex while it is closed: «Ready to install», then «Install and restart».
  const closing = s.kind === 'readyToInstall' || s.kind === 'installing'
  return (
    <section aria-label={L.updates} className="text-[12.5px]" data-testid="updates">
      <p className="py-1" data-testid="current-version">
        {UPDATES.currentVersion(view.currentVersion)}
      </p>
      {!view.configured ? (
        <>
          <p className="py-1" data-testid="updates-state">
            {UPDATES.notConfigured}
          </p>
          <Note>{UPDATES.notConfiguredHint}</Note>
        </>
      ) : (
        <>
          <p className="py-1" role="status" data-testid="updates-state">
            {s.kind === 'idle' && UPDATES.idle}
            {s.kind === 'checking' && UPDATES.checking}
            {s.kind === 'upToDate' && UPDATES.upToDate}
            {s.kind === 'available' && view.update && UPDATES.available(view.update.version)}
            {s.kind === 'downloading' && UPDATES.downloading(s.received, s.total)}
            {s.kind === 'refused' && s.message}
            {s.kind === 'failed' && s.message}
            {s.kind === 'restartToFinish' && (view.recordsOnly ? UPDATES.recorded : UPDATES.installed)}
            {s.kind === 'readyToInstall' && view.update && UPDATES.readyToInstall(view.update.version)}
            {s.kind === 'installing' && UPDATES.installing}
          </p>
          {view.update && s.kind !== 'available' && s.kind !== 'restartToFinish' && !closing && <p className="py-1 text-muted">{UPDATES.available(view.update.version)}</p>}
          {view.update?.notes && s.kind !== 'restartToFinish' && s.kind !== 'installing' && (
            <div className="my-1 max-h-48 overflow-y-auto rounded-lg border border-line bg-bubble px-3 py-2" data-testid="release-notes">
              <FinishedText text={view.update.notes} />
            </div>
          )}
          <div className="mt-2 flex flex-wrap gap-2">
            {canInstall && (
              <button type="button" onClick={onInstall} className="rounded-full bg-accent px-3 py-0.5 text-on-accent">
                {L.install}
              </button>
            )}
            {s.kind === 'restartToFinish' && !view.recordsOnly && (
              <button type="button" onClick={onRestart} className="rounded-full bg-accent px-3 py-0.5 text-on-accent">
                {L.restartToFinish}
              </button>
            )}
            {s.kind === 'readyToInstall' && (
              <button type="button" onClick={onInstallAndRestart} className="rounded-full bg-accent px-3 py-0.5 text-on-accent">
                {L.installAndRestart}
              </button>
            )}
            {s.kind !== 'restartToFinish' && !closing && (
              <button type="button" disabled={busy} onClick={onCheck} className="rounded-full border border-line px-3 py-0.5 hover:bg-hover disabled:opacity-40">
                {L.checkForUpdates}
              </button>
            )}
          </div>
          {canInstall && platform() === 'windows' && <Note>{UPDATES.windowsInstall}</Note>}
          {view.recordsOnly && <Note>{UPDATES.recordsOnly}</Note>}
          <Note>{UPDATES.network}</Note>
        </>
      )}
      {error && <Note alert>{error}</Note>}
    </section>
  )
}

function UpdatesSection() {
  const api = useApp((s) => s.api)
  const view = useUpdates((s) => s.view)
  const error = useUpdates((s) => s.error)
  useEffect(() => {
    if (api) void useUpdates.getState().load(api)
  }, [api])
  if (!api) return null
  const u = useUpdates.getState()
  return (
    <UpdatesPanel
      view={view}
      error={error}
      onCheck={() => void u.check(api)}
      onInstall={() => void u.install(api)}
      onRestart={() => void u.restart(api)}
      onInstallAndRestart={() => void u.installAndRestart(api)}
    />
  )
}

export type SettingsTab = 'appearance' | 'chat' | 'bots' | 'terminal' | 'agents' | 'data' | 'updates'
const TABS: { value: SettingsTab; label: string }[] = [
  { value: 'appearance', label: L.appearance },
  { value: 'chat', label: L.chat },
  { value: 'bots', label: L.bots },
  { value: 'terminal', label: L.terminal },
  { value: 'agents', label: L.agents },
  { value: 'data', label: L.data },
  { value: 'updates', label: L.updates },
]

export function Settings() {
  const ref = useRef<HTMLDivElement>(null)
  const api = useApp((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const setOpen = useApp((s) => s.setSettingsOpen)
  // T22d: the section lives in the store (saved in `tauri-state.json`); one this build does not know
  // opens the first.
  const saved = useApp((s) => s.settingsSection)
  const tab: SettingsTab = TABS.some((t) => t.value === saved) ? (saved as SettingsTab) : 'appearance'
  const setTab = useApp((s) => s.setSettingsSection)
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
      <div role="tablist" aria-label="Settings sections" className="mb-4 flex flex-wrap gap-0.5 rounded-full bg-hover p-0.5">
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
        {tab === 'bots' && <BotsSection full={full} writable={writable} save={save} />}
        {tab === 'terminal' && <TerminalSettingsSection />}
        {tab === 'agents' && (
          <>
            <AgentsSection full={full} writable={writable} save={save} reload={reload} />
            <McpPolicySection writable={writable} />
          </>
        )}
        {tab === 'data' && <DataSection full={full} />}
        {tab === 'updates' && <UpdatesSection />}
      </div>
    </div>
  )
}
