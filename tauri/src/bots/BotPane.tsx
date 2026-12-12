// The bot pane: Chat · Files · Agents · Settings (the project order, without Terminal). The chat is the
// project chat on the bot folder; above it, the rule proposal born from «from now on …» (diff,
// Apply/Discard). Settings: form on bot.json and raw file, SOUL with History and Restore, MEMORY with
// pending entries (Approve/Discard) or self-written ones (Undo), and Pause/Duplicate/Archive/Delete.

import { useEffect, useState, type ReactNode } from 'react'
import type { BotConfig, BotView, CortexError, Disturb, MemoryMode, MemoryView, PermissionMode, SoulProposal, SoulVersion } from '../ipc/types'
import { PERMISSION_MODES } from '../ipc/types'
import { ChatPane } from '../chat/ChatPane'
import { KnowledgePane, FileView } from '../files/FilesPane'
import { SideSplit } from '../files/SideSplit'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { useFiles } from '../state/files'
import { useWork } from '../state/work'
import { RestoreNotice } from '../shell/RestoreNotice'
import { RunningList } from '../attention/RunningList'
import { ConfirmButton } from '../shell/ConfirmButton'
import { botPlace, MODE_HELP, MODE_LABEL, modelForPlatform, supportsMode } from './model'
import { ScheduleEditor } from './NewBotSheet'
import { AgenticPane } from '../agentic/AgenticPane'
import { McpCalls } from '../mcp/McpCalls'
import { McpScope } from '../mcp/McpScope'
import { BOT_PANE_TABS, L, P, REPLY_LANGUAGES } from '../ui/labels'


const input = 'w-full rounded-lg border border-line bg-bg px-2.5 py-1.5 text-[13.5px] outline-none focus:border-fg/40'
const pill = 'rounded-full border border-line px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40'
const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-8 border-t border-line pt-5">
      <h2 className="mb-3 text-[15px] font-semibold">{title}</h2>
      {children}
    </section>
  )
}

/** «From now on …» in chat → rule proposal for SOUL.md: small diff, Apply or Discard. */
function SoulProposalCard({ v }: { v: BotView }) {
  const api = useBots((s) => s.api)
  const [p, setP] = useState<SoulProposal | null>(null)
  const [error, setError] = useState<string | null>(null)
  const id = v.config.id
  useEffect(() => {
    if (!api || !v.soulProposal) {
      setP(null)
      return
    }
    let live = true
    api.soulProposal(id).then((x) => live && setP(x), () => undefined)
    return () => {
      live = false
    }
  }, [api, id, v.soulProposal])
  if (!p || !api) return null
  const act = (f: () => Promise<unknown>) =>
    f().then(
      () => {
        setP(null)
        void useBots.getState().refresh()
      },
      (e) => setError(msg(e)),
    )
  return (
    <div data-testid="soul-proposal" className="mx-auto mt-3 w-full max-w-[var(--read)] px-6">
      <div className="rounded-xl border border-line bg-panel px-4 py-3">
        <p className="text-[13.5px] font-medium">New rule for {v.config.name}: “{p.rule}”</p>
        <pre className="mt-2 overflow-x-auto rounded-lg bg-bubble px-3 py-2 font-mono text-[12px] leading-5">
          {p.diff.map((d, i) => (
            <div key={i} className={d.kind === 'add' ? 'text-[var(--add-fg)]' : d.kind === 'del' ? 'text-[var(--del-fg)] line-through' : 'text-muted'}>
              {d.kind === 'add' ? '+ ' : d.kind === 'del' ? '− ' : '  '}
              {d.text}
            </div>
          ))}
        </pre>
        <div className="mt-2 flex gap-1.5">
          <button type="button" className="rounded-full bg-accent px-3 py-1 text-[12.5px] text-on-accent" onClick={() => void act(() => api.applySoulProposal(id))}>
            Apply
          </button>
          <button type="button" className={pill} onClick={() => void act(() => api.discardSoulProposal(id))}>
            Discard
          </button>
        </div>
        {error && <p className="mt-1.5 text-[12px]">{error}</p>}
      </div>
    </div>
  )
}

/** The form on bot.json. Saves everything at once; Rust validates (cron, names) and lowers the mode if needed. */
function ConfigForm({ v }: { v: BotView }) {
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const caps = useBots((s) => s.caps)
  const notice = useBots((s) => s.notice)
  const error = useBots((s) => s.error)
  const { update, loadCatalog } = useBots.getState()
  const [c, setC] = useState<BotConfig>(v.config)
  // Realigns with the disk only if the content really changes and the form has no edits of yours:
  // any `bots-changed` (a run starting) does not wipe what you are typing.
  const saved = JSON.stringify(v.config)
  const [base, setBase] = useState(saved)
  useEffect(() => {
    if (saved === base) return
    setC((cur) => (JSON.stringify(cur) === base ? (JSON.parse(saved) as BotConfig) : cur))
    setBase(saved)
  }, [saved, base])
  useEffect(() => void loadCatalog(), [loadCatalog])
  const dirty = JSON.stringify(c) !== saved
  const cap = caps.find((x) => x.provider === c.agent.provider)
  const p = (patch: Partial<BotConfig>) => setC({ ...c, ...patch })
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        void update(c.id, c)
      }}
      className="space-y-3 text-[13px]"
      aria-label="Bot settings"
    >
      <div className="grid grid-cols-2 gap-3">
        <label className="block">
          Name
          <input aria-label="Bot name" value={c.name} onChange={(e) => p({ name: e.target.value })} className={`${input} mt-1`} />
        </label>
        <label className="block">
          Group
          <input aria-label="Bot group" value={c.group} onChange={(e) => p({ group: e.target.value })} className={`${input} mt-1`} />
        </label>
      </div>
      <label className="block">
        Role
        <input aria-label="Bot role" value={c.role} onChange={(e) => p({ role: e.target.value })} className={`${input} mt-1`} />
      </label>
      <div className="grid grid-cols-2 gap-3">
        <label className="block">
          Platform
          <select aria-label="Platform" value={c.agent.provider} onChange={(e) => {
              const provider = e.target.value as BotConfig['agent']['provider']
              p({ agent: { provider, model: modelForPlatform(caps, c.agent.model, provider) } })
            }} className={`${input} mt-1`}>
            {caps.map((x) => (
              <option key={x.provider} value={x.provider} disabled={!x.runs && x.provider !== c.agent.provider}>
                {x.label}
                {x.runs ? '' : ' (to be verified)'}
              </option>
            ))}
          </select>
        </label>
        <label className="block">
          Model
          <input aria-label="Bot model" value={c.agent.model ?? ''} placeholder="default" onChange={(e) => p({ agent: { ...c.agent, model: e.target.value.trim() || null } })} className={`${input} mt-1`} />
        </label>
      </div>
      <label className="block">
        Permissions
        <select aria-label="Permission mode" value={c.permissionMode} onChange={(e) => p({ permissionMode: e.target.value as PermissionMode })} className={`${input} mt-1`}>
          {PERMISSION_MODES.map((m) => (
            <option key={m} value={m} disabled={!supportsMode(cap, m)} title={supportsMode(cap, m) ? undefined : (cap?.note ?? 'Not supported by this platform')}>
              {MODE_LABEL[m]}
              {supportsMode(cap, m) ? '' : ' (not supported)'}
            </option>
          ))}
        </select>
        <span className="mt-1 block text-[12px] text-muted">{MODE_HELP[c.permissionMode]}</span>
        <span data-testid="sessions-wait" className="mt-0.5 block text-[12px] text-muted">
          {P.sessionsWaitForApproval}
        </span>
      </label>
      <div className="grid grid-cols-3 gap-3">
        <label className="block">
          Memory
          <select aria-label="Memory" value={c.memoryMode} onChange={(e) => p({ memoryMode: e.target.value as MemoryMode })} className={`${input} mt-1`}>
            <option value="propose">Proposes, I approve</option>
            <option value="auto">Writes on its own</option>
          </select>
        </label>
        <label className="block">
          Disturb
          <select aria-label="Disturb" value={c.disturb} onChange={(e) => p({ disturb: e.target.value as Disturb })} className={`${input} mt-1`}>
            <option value="all">Always</option>
            <option value="urgent">Only if urgent</option>
            <option value="digest">Digest</option>
          </select>
        </label>
        <label className="block">
          Runs per day
          <input aria-label="Runs per day" type="number" min={1} max={500} value={c.dailyBudget.runs} onChange={(e) => p({ dailyBudget: { runs: Math.max(1, Number(e.target.value) || 1) } })} className={`${input} mt-1`} />
        </label>
      </div>
      <label className="block">
        No output limit (minutes)
        <input
          aria-label="No output limit"
          type="number"
          min={0}
          max={1440}
          placeholder="Default (Settings › Bots)"
          value={c.noOutputMinutes ?? ''}
          onChange={(e) => {
            // Empty = the key is absent from bot.json: the default of Settings › Bots applies.
            const { noOutputMinutes: _, ...rest } = c
            const v = e.target.value.trim()
            setC(v === '' ? rest : { ...rest, noOutputMinutes: Math.max(0, Math.min(1440, Math.round(Number(v) || 0))) })
          }}
          className={`${input} mt-1`}
        />
        <span className="mt-1 block text-[12px] text-muted">A turn that writes nothing and calls no Cortex tool for this long is stopped. 0: never; empty: the default.</span>
      </label>
      <label className="block">
        {L.replyLanguage}
        <select
          aria-label={L.replyLanguage}
          value={c.replyLanguage ?? ''}
          onChange={(e) => {
            // Same as the last message = the key is absent from bot.json, as before T20c.
            const { replyLanguage: _, ...rest } = c
            setC(e.target.value ? { ...rest, replyLanguage: e.target.value } : rest)
          }}
          className={`${input} mt-1`}
        >
          <option value="">{L.replyLanguageAuto}</option>
          {REPLY_LANGUAGES.map((l) => (
            <option key={l.code} value={l.code}>
              {l.label}
            </option>
          ))}
        </select>
        <span className="mt-1 block text-[12px] text-muted">{P.replyLanguageHint}</span>
      </label>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={c.triggers.chat} onChange={(e) => p({ triggers: { ...c.triggers, chat: e.target.checked } })} /> Answers in chat
      </label>
      <label className="block">
        <span className="flex items-center gap-2">
          <input
            type="checkbox"
            role="switch"
            aria-label={L.receivesTriage}
            checked={c.triageInput ?? false}
            onChange={(e) => {
              // Off = the key is absent from bot.json, as before T20b.
              const { triageInput: _, ...rest } = c
              setC(e.target.checked ? { ...rest, triageInput: true } : rest)
            }}
          />
          {L.receivesTriage}
        </span>
        <span className="mt-0.5 block text-[12px] text-muted">{P.receivesTriageHint}</span>
      </label>
      <div>
        <p className="mb-1.5">Schedules</p>
        <ScheduleEditor schedules={c.triggers.schedules} onChange={(schedules) => p({ triggers: { ...c.triggers, schedules } })} />
      </div>
      <label className="block">
        Can hand off tasks to (comma-separated names, * = all)
        <input
          aria-label="Task handoffs"
          value={c.allowedHandoffTo.join(', ')}
          onChange={(e) =>
            p({
              allowedHandoffTo: e.target.value
                .split(',')
                .map((x) => x.trim())
                .filter(Boolean),
            })
          }
          className={`${input} mt-1`}
        />
      </label>
      <div className="flex items-center gap-2">
        <button type="submit" disabled={!writable || !dirty} className="rounded-full bg-accent px-4 py-1 text-[13px] text-on-accent disabled:opacity-40">
          {L.save}
        </button>
        {dirty && (
          <button type="button" onClick={() => setC(JSON.parse(saved) as BotConfig)} className="text-[12.5px] text-muted hover:text-fg">
            Discard changes
          </button>
        )}
      </div>
      {(notice || error) && (
        <p role="status" className="text-[12.5px]">
          {error ?? notice}
        </p>
      )}
    </form>
  )
}

/** bot.json as it is on disk: for those who prefer the file. */
function RawFile({ v }: { v: BotView }) {
  const api = useBots((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [text, setText] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const id = v.config.id
  const version = JSON.stringify(v.config)
  useEffect(() => {
    if (!api) return
    api.botRaw(id).then(setText, (e) => setError(msg(e)))
  }, [api, id, version])
  if (text === null) return error ? <p className="text-[12.5px]">{error}</p> : null
  return (
    <div>
      <textarea aria-label="bot.json" value={text} onChange={(e) => setText(e.target.value)} rows={12} spellCheck={false} className={`${input} font-mono text-[12px] leading-5`} />
      <div className="mt-1.5 flex items-center gap-2">
        <button
          type="button"
          disabled={!writable || !api}
          className={pill}
          onClick={() =>
            api!.writeBotRaw(id, text).then(
              () => {
                setError(null)
                void useBots.getState().refresh()
              },
              (e) => setError(msg(e)),
            )
          }
        >
          Save the file
        </button>
        {error && <span className="text-[12.5px]">{error}</span>}
      </div>
    </div>
  )
}

/** SOUL: written in the Files tab (SOUL.md); here the History, with preview and Restore. */
function SoulHistory({ v }: { v: BotView }) {
  const api = useBots((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [list, setList] = useState<SoulVersion[]>([])
  const [shown, setShown] = useState<{ n: number; text: string } | null>(null)
  const [tick, setTick] = useState(0)
  const id = v.config.id
  const place = botPlace(v)
  useEffect(() => {
    if (!api) return
    api.soulHistory(id).then(setList, () => setList([]))
  }, [api, id, tick, v.lastActiveAt])
  return (
    <div className="text-[13px]">
      <div className="mb-2 flex gap-1.5">
        <button
          type="button"
          className={pill}
          onClick={() => {
            useFiles.getState().openFile(place.id, 'SOUL.md')
            useWork.getState().setPane(place.id, 'files')
          }}
        >
          Edit SOUL.md
        </button>
      </div>
      {list.length === 0 ? (
        <p className="text-muted">No earlier versions yet.</p>
      ) : (
        <ul className="divide-y divide-line rounded-lg border border-line" data-testid="soul-history">
          {list.map((s) => (
            <li key={s.n} className="flex items-center gap-2 px-3 py-1.5">
              <span className="flex-1">
                Version {s.n} · <span className="text-muted">{new Date(s.savedAt).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}</span>
              </span>
              <button type="button" className="text-[12.5px] text-muted hover:text-fg" onClick={() => api?.soulVersion(id, s.n).then((text) => setShown({ n: s.n, text }), () => undefined)}>
                View
              </button>
              <ConfirmButton
                label="Restore"
                question="The current version goes into the history."
                confirmLabel="Restore"
                disabled={!writable}
                className="text-[12.5px] text-muted hover:text-fg"
                onConfirm={() => void api?.restoreSoul(id, s.n).then(() => setTick((t) => t + 1), () => undefined)}
              />
            </li>
          ))}
        </ul>
      )}
      {shown && (
        <pre className="mt-2 max-h-64 overflow-auto rounded-lg bg-bubble px-3 py-2 font-mono text-[12px] leading-5 whitespace-pre-wrap" data-testid="soul-version">
          {shown.text}
        </pre>
      )}
    </div>
  )
}

/** MEMORY: mode, pending entries (Approve/Discard), self-written entries (Undo). */
function MemorySection({ v }: { v: BotView }) {
  const api = useBots((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const update = useBots((s) => s.update)
  const [m, setM] = useState<MemoryView | null>(null)
  const [error, setError] = useState<string | null>(null)
  const id = v.config.id
  const place = botPlace(v)
  useEffect(() => {
    if (!api) return
    api.botMemory(id).then(setM, (e) => setError(msg(e)))
  }, [api, id, v.pendingMemory, v.lastActiveAt])
  const act = (f: () => Promise<MemoryView>) =>
    f().then(
      (x) => {
        setM(x)
        setError(null)
        void useBots.getState().refresh()
      },
      (e) => setError(msg(e)),
    )
  const auto = v.config.memoryMode === 'auto'
  return (
    <div className="text-[13px]">
      <label className="flex items-center gap-2">
        <input type="checkbox" role="switch" aria-label="Memory that writes on its own" disabled={!writable} checked={auto} onChange={(e) => void update(id, { ...v.config, memoryMode: e.target.checked ? 'auto' : 'propose' })} />
        {auto ? 'Writes on its own (you can undo every entry)' : 'Proposes, I approve'}
      </label>
      {m?.tooBig && <p className="mt-2 text-[12.5px]">MEMORY.md is over 20 KB: better compact it (open it in the Files tab).</p>}
      {m && m.pending.length > 0 && (
        <div className="mt-3" data-testid="memory-pending">
          <div className="mb-1 flex items-center gap-2">
            <p className="flex-1 font-medium">Pending · {m.pending.length}</p>
            <button type="button" disabled={!writable || !api} className={pill} onClick={() => void act(() => api!.approveMemory(id))}>
              Approve all
            </button>
          </div>
          <ul className="space-y-1">
            {m.pending.map((e) => (
              <li key={e.id} className="flex items-center gap-2 rounded-lg border border-line px-3 py-1.5">
                <span className="min-w-0 flex-1">{e.text}</span>
                <button type="button" disabled={!writable} className="text-[12.5px] hover:underline" onClick={() => void act(() => api!.approveMemory(id, e.id))}>
                  {L.approve}
                </button>
                <button type="button" disabled={!writable} className="text-[12.5px] text-muted hover:text-fg" onClick={() => void act(() => api!.rejectMemory(id, e.id))}>
                  Discard
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {m && m.recent.length > 0 && (
        <div className="mt-3" data-testid="memory-recent">
          <p className="mb-1 font-medium">Written on its own, recently</p>
          <ul className="space-y-1">
            {m.recent.map((e) => (
              <li key={e.id} className="flex items-center gap-2 rounded-lg border border-line px-3 py-1.5">
                <span className="min-w-0 flex-1">{e.text}</span>
                <button type="button" disabled={!writable} className="text-[12.5px] text-muted hover:text-fg" onClick={() => void act(() => api!.undoMemory(id, e.id))}>
                  Undo
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <button
        type="button"
        className={`${pill} mt-3`}
        onClick={() => {
          useFiles.getState().openFile(place.id, 'MEMORY.md')
          useWork.getState().setPane(place.id, 'files')
        }}
      >
        Open MEMORY.md
      </button>
      {error && <p className="mt-1.5 text-[12.5px]">{error}</p>}
    </div>
  )
}

function Actions({ v }: { v: BotView }) {
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const select = useApp((s) => s.select)
  const { setFlags, duplicate, remove, runNow } = useBots.getState()
  const [where, setWhere] = useState<string | null>(null)
  const c = v.config
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      <button type="button" className={pill} disabled={!writable || c.paused || c.archived} onClick={() => void runNow(c.id)}>
        Run now
      </button>
      <button type="button" className={pill} disabled={!writable} onClick={() => void setFlags(c.id, { paused: !c.paused })}>
        {c.paused ? 'Resume' : 'Pause'}
      </button>
      <button
        type="button"
        className={pill}
        disabled={!writable}
        onClick={() =>
          void duplicate(c.id).then((d) => {
            if (d) select({ kind: 'bot', id: d.config.id })
          })
        }
      >
        Duplicate
      </button>
      <button type="button" className={pill} disabled={!writable} onClick={() => void setFlags(c.id, { archived: !c.archived })}>
        {c.archived ? 'Restore' : 'Archive'}
      </button>
      <ConfirmButton
        label={L.delete}
        question={`The folder of ${c.name} goes to the Trash.`}
        confirmLabel="Move to Trash"
        danger
        disabled={!writable}
        className={pill}
        onConfirm={() =>
          void remove(c.id).then((p) => {
            if (p) {
              setWhere(p)
              select({ kind: 'bots' })
            }
          })
        }
      />
      {where && <span className="text-[12px] text-muted">In the Trash: {where}</span>}
    </div>
  )
}

function BotSettings({ v }: { v: BotView }) {
  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-10 py-8">
      <h1 className="text-[22px] font-semibold tracking-tight">{v.config.name}</h1>
      <p className="mt-1 mb-5 font-mono text-[12px] break-all text-muted">{v.path}</p>
      <Actions v={v} />
      <Section title="bot.json">
        <ConfigForm v={v} />
      </Section>
      <Section title="SOUL · History">
        <SoulHistory v={v} />
      </Section>
      <Section title="MEMORY">
        <MemorySection v={v} />
      </Section>
      <Section title={L.mcpScopeTitle}>
        <McpScope agentKey={`bot:${v.config.id.toUpperCase()}`} />
        <div className="mt-4">
          <McpCalls filter={{ agentKind: 'bot', agentId: v.config.id.toUpperCase() }} showAgent={false} />
        </div>
      </Section>
      <Section title="Raw file">
        <RawFile v={v} />
      </Section>
    </div>
  )
}

export function BotPane({ v }: { v: BotView }) {
  const place = botPlace(v)
  const pid = place.id
  const raw = useWork((s) => s.pane[pid] ?? 'chat')
  const pane = raw === 'files' || raw === 'settings' || raw === 'agents' ? raw : 'chat'
  const side = useFiles((s) => s.side[pid] ?? null)
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex justify-center pt-2.5">
        <div role="tablist" aria-label={L.botPane} className="flex rounded-full bg-hover p-0.5">
          {BOT_PANE_TABS.map((t) => (
            <button
              key={t.value}
              type="button"
              role="tab"
              aria-selected={pane === t.value}
              onClick={() => useWork.getState().setPane(pid, t.value)}
              className={`rounded-full px-3 py-0.5 text-[12.5px] transition-colors duration-150 ${pane === t.value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
            >
              {t.label}
            </button>
          ))}
        </div>
      </div>
      <RestoreNotice place={pid} />
      {/* I25: the bot's background runs (schedule, task, «Run now»), with how long and Stop, on every
          pane: a run works for minutes and its chat stays usable meanwhile. Its chat turns are not here. */}
      {pane !== 'agents' && (
        // The Agents pane lists the bot's runs already.
        <div data-testid="bot-runs" className="mx-auto w-full max-w-[var(--read)] px-6 pt-2 empty:hidden">
          <RunningList compact filter={(r) => r.kind === 'bot' && r.sourceId.toUpperCase() === v.config.id.toUpperCase()} />
        </div>
      )}
      <div className={`min-h-0 flex-1 ${pane === 'settings' ? 'overflow-y-auto' : ''}`}>
        {pane === 'settings' ? (
          <BotSettings v={v} />
        ) : pane === 'files' ? (
          <KnowledgePane project={place} bot />
        ) : pane === 'agents' ? (
          <AgenticPane project={place} />
        ) : (
          <div className="flex h-full min-h-0 flex-col">
            <SoulProposalCard v={v} />
            <div className="min-h-0 flex-1">
              <SideSplit left={<ChatPane project={place} />} right={side ? <FileView key={side} project={place} path={side} embedded /> : null} />
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
