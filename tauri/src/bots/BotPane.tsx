// Il riquadro del bot: Chat · File · Agenti · Impostazioni (l'ordine del progetto, senza Terminale). La chat è quella dei progetti sulla cartella del
// bot; sopra, la proposta di regola nata da «d'ora in poi …» (diff, Applica/Scarta). Impostazioni:
// modulo su bot.json e file grezzo, SOUL con Cronologia e Ripristina, MEMORY con le voci in attesa
// (Approva/Scarta) o scritte da sole (Annulla), e le azioni Pausa/Duplica/Archivia/Elimina.

import { useEffect, useState, type ReactNode } from 'react'
import type { BotConfig, BotView, CortexError, Disturb, MemoryMode, MemoryView, PermissionMode, SoulProposal, SoulVersion } from '../ipc/types'
import { PERMISSION_MODES } from '../ipc/types'
import { ChatPane } from '../chat/ChatPane'
import { FilesPane, FileView } from '../files/FilesPane'
import { SideSplit } from '../files/SideSplit'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { useFiles } from '../state/files'
import { useWork } from '../state/work'
import { RestoreNotice } from '../shell/RestoreNotice'
import { ConfirmButton } from '../shell/ConfirmButton'
import { botPlace, MODE_HELP, MODE_LABEL, supportsMode } from './model'
import { ScheduleEditor } from './NewBotSheet'
import { AgenticPane } from '../agentic/AgenticPane'
import { BOT_PANE_TABS, L, P } from '../ui/labels'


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

/** «D'ora in poi …» in chat → proposta di regola per SOUL.md: diff piccolo, Applica o Scarta. */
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
        <p className="text-[13.5px] font-medium">Nuova regola per {v.config.name}: «{p.rule}»</p>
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
            Applica
          </button>
          <button type="button" className={pill} onClick={() => void act(() => api.discardSoulProposal(id))}>
            Scarta
          </button>
        </div>
        {error && <p className="mt-1.5 text-[12px]">{error}</p>}
      </div>
    </div>
  )
}

/** Il modulo su bot.json. Salva tutto insieme; Rust valida (cron, nomi) e abbassa la modalità se serve. */
function ConfigForm({ v }: { v: BotView }) {
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const caps = useBots((s) => s.caps)
  const notice = useBots((s) => s.notice)
  const error = useBots((s) => s.error)
  const { update, loadCatalog } = useBots.getState()
  const [c, setC] = useState<BotConfig>(v.config)
  // Si riallinea al disco solo se il contenuto cambia davvero e il modulo non ha modifiche tue:
  // un `bots-changed` qualsiasi (un giro che parte) non cancella ciò che stai scrivendo.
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
      aria-label="Impostazioni del bot"
    >
      <div className="grid grid-cols-2 gap-3">
        <label className="block">
          Nome
          <input aria-label="Nome del bot" value={c.name} onChange={(e) => p({ name: e.target.value })} className={`${input} mt-1`} />
        </label>
        <label className="block">
          Gruppo
          <input aria-label="Gruppo del bot" value={c.group} onChange={(e) => p({ group: e.target.value })} className={`${input} mt-1`} />
        </label>
      </div>
      <label className="block">
        Ruolo
        <input aria-label="Ruolo del bot" value={c.role} onChange={(e) => p({ role: e.target.value })} className={`${input} mt-1`} />
      </label>
      <div className="grid grid-cols-2 gap-3">
        <label className="block">
          Piattaforma
          <select aria-label="Piattaforma" value={c.agent.provider} onChange={(e) => p({ agent: { ...c.agent, provider: e.target.value as BotConfig['agent']['provider'] } })} className={`${input} mt-1`}>
            {caps.map((x) => (
              <option key={x.provider} value={x.provider} disabled={!x.runs && x.provider !== c.agent.provider}>
                {x.label}
                {x.runs ? '' : ' (da verificare)'}
              </option>
            ))}
          </select>
        </label>
        <label className="block">
          Modello
          <input aria-label="Modello del bot" value={c.agent.model ?? ''} placeholder="predefinito" onChange={(e) => p({ agent: { ...c.agent, model: e.target.value.trim() || null } })} className={`${input} mt-1`} />
        </label>
      </div>
      <label className="block">
        Permessi
        <select aria-label="Modalità di permesso" value={c.permissionMode} onChange={(e) => p({ permissionMode: e.target.value as PermissionMode })} className={`${input} mt-1`}>
          {PERMISSION_MODES.map((m) => (
            <option key={m} value={m} disabled={!supportsMode(cap, m)} title={supportsMode(cap, m) ? undefined : (cap?.note ?? 'Non supportata da questa piattaforma')}>
              {MODE_LABEL[m]}
              {supportsMode(cap, m) ? '' : ' (non supportata)'}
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
          Memoria
          <select aria-label="Memoria" value={c.memoryMode} onChange={(e) => p({ memoryMode: e.target.value as MemoryMode })} className={`${input} mt-1`}>
            <option value="propose">Propone, approvo io</option>
            <option value="auto">Scrive da sola</option>
          </select>
        </label>
        <label className="block">
          Disturba
          <select aria-label="Disturba" value={c.disturb} onChange={(e) => p({ disturb: e.target.value as Disturb })} className={`${input} mt-1`}>
            <option value="all">Sempre</option>
            <option value="urgent">Solo se urgente</option>
            <option value="digest">Riepilogo</option>
          </select>
        </label>
        <label className="block">
          Giri al giorno
          <input aria-label="Giri al giorno" type="number" min={1} max={500} value={c.dailyBudget.runs} onChange={(e) => p({ dailyBudget: { runs: Math.max(1, Number(e.target.value) || 1) } })} className={`${input} mt-1`} />
        </label>
      </div>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={c.triggers.chat} onChange={(e) => p({ triggers: { ...c.triggers, chat: e.target.checked } })} /> Risponde in chat
      </label>
      <div>
        <p className="mb-1.5">Orari</p>
        <ScheduleEditor schedules={c.triggers.schedules} onChange={(schedules) => p({ triggers: { ...c.triggers, schedules } })} />
      </div>
      <label className="block">
        Può passare compiti a (nomi separati da virgola, * = tutti)
        <input
          aria-label="Passaggi di compito"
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
          Salva
        </button>
        {dirty && (
          <button type="button" onClick={() => setC(JSON.parse(saved) as BotConfig)} className="text-[12.5px] text-muted hover:text-fg">
            Annulla le modifiche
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

/** bot.json così com'è su disco: per chi preferisce il file. */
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
          Salva il file
        </button>
        {error && <span className="text-[12.5px]">{error}</span>}
      </div>
    </div>
  )
}

/** SOUL: si scrive nella scheda File (SOUL.md); qui la Cronologia, con anteprima e Ripristina. */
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
          Modifica SOUL.md
        </button>
      </div>
      {list.length === 0 ? (
        <p className="text-muted">Ancora nessuna versione precedente.</p>
      ) : (
        <ul className="divide-y divide-line rounded-lg border border-line" data-testid="soul-history">
          {list.map((s) => (
            <li key={s.n} className="flex items-center gap-2 px-3 py-1.5">
              <span className="flex-1">
                Versione {s.n} · <span className="text-muted">{new Date(s.savedAt).toLocaleString('it-IT', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}</span>
              </span>
              <button type="button" className="text-[12.5px] text-muted hover:text-fg" onClick={() => api?.soulVersion(id, s.n).then((text) => setShown({ n: s.n, text }), () => undefined)}>
                Vedi
              </button>
              <ConfirmButton
                label="Ripristina"
                question="La versione attuale va in cronologia."
                confirmLabel="Ripristina"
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

/** MEMORY: modalità, voci in attesa (Approva/Scarta), voci scritte da sole (Annulla). */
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
        <input type="checkbox" role="switch" aria-label="Memoria che scrive da sola" disabled={!writable} checked={auto} onChange={(e) => void update(id, { ...v.config, memoryMode: e.target.checked ? 'auto' : 'propose' })} />
        {auto ? 'Scrive da sola (puoi annullare ogni voce)' : 'Propone, approvo io'}
      </label>
      {m?.tooBig && <p className="mt-2 text-[12.5px]">MEMORY.md supera i 20 KB: conviene compattarla (aprila nella scheda File).</p>}
      {m && m.pending.length > 0 && (
        <div className="mt-3" data-testid="memory-pending">
          <div className="mb-1 flex items-center gap-2">
            <p className="flex-1 font-medium">In attesa · {m.pending.length}</p>
            <button type="button" disabled={!writable || !api} className={pill} onClick={() => void act(() => api!.approveMemory(id))}>
              Approva tutte
            </button>
          </div>
          <ul className="space-y-1">
            {m.pending.map((e) => (
              <li key={e.id} className="flex items-center gap-2 rounded-lg border border-line px-3 py-1.5">
                <span className="min-w-0 flex-1">{e.text}</span>
                <button type="button" disabled={!writable} className="text-[12.5px] hover:underline" onClick={() => void act(() => api!.approveMemory(id, e.id))}>
                  Approva
                </button>
                <button type="button" disabled={!writable} className="text-[12.5px] text-muted hover:text-fg" onClick={() => void act(() => api!.rejectMemory(id, e.id))}>
                  Scarta
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {m && m.recent.length > 0 && (
        <div className="mt-3" data-testid="memory-recent">
          <p className="mb-1 font-medium">Scritte da sola, di recente</p>
          <ul className="space-y-1">
            {m.recent.map((e) => (
              <li key={e.id} className="flex items-center gap-2 rounded-lg border border-line px-3 py-1.5">
                <span className="min-w-0 flex-1">{e.text}</span>
                <button type="button" disabled={!writable} className="text-[12.5px] text-muted hover:text-fg" onClick={() => void act(() => api!.undoMemory(id, e.id))}>
                  Annulla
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
        Apri MEMORY.md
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
        Esegui ora
      </button>
      <button type="button" className={pill} disabled={!writable} onClick={() => void setFlags(c.id, { paused: !c.paused })}>
        {c.paused ? 'Riprendi' : 'Pausa'}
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
        Duplica
      </button>
      <button type="button" className={pill} disabled={!writable} onClick={() => void setFlags(c.id, { archived: !c.archived })}>
        {c.archived ? 'Ripristina' : 'Archivia'}
      </button>
      <ConfirmButton
        label="Elimina"
        question={`La cartella di ${c.name} va nel Cestino.`}
        confirmLabel="Sposta nel Cestino"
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
      {where && <span className="text-[12px] text-muted">Nel Cestino: {where}</span>}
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
      <Section title="SOUL · Cronologia">
        <SoulHistory v={v} />
      </Section>
      <Section title="MEMORY">
        <MemorySection v={v} />
      </Section>
      <Section title="File grezzo">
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
      <div className={`min-h-0 flex-1 ${pane === 'settings' ? 'overflow-y-auto' : ''}`}>
        {pane === 'settings' ? (
          <BotSettings v={v} />
        ) : pane === 'files' ? (
          <FilesPane project={place} />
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
