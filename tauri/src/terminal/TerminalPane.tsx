// La scheda Terminale del riquadro: i terminali del progetto (shell di login e agenti), uno a
// schermo, con Riapri, Chiudi, ricerca e dimensione del carattere. Il processo parte solo quando la
// vista conosce la sua griglia (spec bot §12.2); cambiare scheda non lo ferma mai.

import '@xterm/xterm/css/xterm.css'
import { useEffect, useRef, useState } from 'react'
import { MessageSquare, Plus, RotateCcw, Search, X } from 'lucide-react'
import type { ChatWorkspace, CortexError, Project, TerminalInfo, TerminalProgram } from '../ipc/types'
import { TERMINAL_PROGRAMS } from '../ipc/types'
import { useApp } from '../state/store'
import { pausedText, terminalLabel, useWork, type OpenConflict, type PendingOpen } from '../state/work'
import { useChats } from '../state/chats'
import { L } from '../ui/labels'
import { ConfirmButton } from '../shell/ConfirmButton'
import { RunningList } from '../attention/RunningList'
import { useAttention } from '../state/attention'
import { createEntry, dropEntry, entriesOf, getEntry, setEntry, type EntryHooks, type TermEntry } from './registry'
import type { RendererState } from './renderer'

export const PROGRAM_LABEL: Record<TerminalProgram, string> = {
  shell: 'Shell',
  claude: 'Claude Code',
  codex: 'Codex',
  grok: 'Grok',
  qwen: 'Qwen Code',
  gemini: 'Gemini',
}

/** Ricerca chiesta con ⌘F dentro un terminale: la riceve la vista montata. */
const searchListeners = new Map<string, () => void>()
/** Un'apertura per progetto alla volta (StrictMode monta due volte). */
const opening = new Set<string>()

const FONT_MIN = 8
const FONT_MAX = 36

function hooks(rendererChanged: (s: RendererState) => void): EntryHooks {
  const api = () => useWork.getState().api
  return {
    input: (id, data) => void api()?.writeTerminal(id, data).catch(() => undefined),
    resize: (id, cols, rows) => void api()?.resizeTerminal(id, cols, rows).catch(() => undefined),
    search: (id) => id && searchListeners.get(id)?.(),
    zoom: (delta) => {
      const w = useWork.getState()
      const s = w.terminalSettings
      const size = delta === 0 ? 13 : Math.min(FONT_MAX, Math.max(FONT_MIN, s.fontSize + delta))
      void w.saveTerminalSettings({ ...s, fontSize: size })
    },
    rendererChanged,
  }
}

/**
 * T11, «Riapri i terminali che erano vivi»: riapre in sottofondo i terminali che Rust ha scelto
 * (sotto il tetto, dal più recente), ognuno nella sua istanza xterm (che la vista poi monta e
 * adatta). Claude riprende con `--resume`, la shell ne apre una nuova. Uno che non parte (cartella
 * occupata, agente mancante) resta in pausa, con l'errore nell'elenco.
 */
export async function reopenInBackground(projectId: string, ids: string[]) {
  const api = useWork.getState().api
  if (!api) return
  const preference = useApp.getState().settings.terminalRenderer
  for (const id of ids) {
    let entry = getEntry(id)
    if (!entry) {
      entry = createEntry(projectId, useWork.getState().terminalSettings, preference, document.documentElement, hooks(() => undefined))
      setEntry(id, entry)
    }
    const e = entry
    e.target = null
    try {
      await api.reopenTerminal(projectId, id, e.term.cols, e.term.rows, false, (b) => e.write(b))
      e.target = id
    } catch (err) {
      useWork.setState({ errors: { ...useWork.getState().errors, [`terminals:${projectId}`]: (err as CortexError).message } })
    }
  }
  await useWork.getState().loadTerminals(projectId)
}

const statusDot = (t: TerminalInfo) =>
  t.status.kind === 'running' ? 'bg-[var(--run)]' : t.status.kind === 'waiting' ? 'bg-accent' : 'bg-line'

function SearchBar({ entry, onClose }: { entry: TermEntry; onClose(): void }) {
  const [q, setQ] = useState('')
  // T10b: «solo i miei» cerca solo nelle righe con un segno (comandi e messaggi tuoi).
  const [mine, setMine] = useState(false)
  const [missing, setMissing] = useState(false)
  const find = (text: string, dir: -1 | 1, incremental = false) => {
    if (mine) setMissing(text !== '' && !entry.marks.find(text, dir, incremental))
    else {
      setMissing(false)
      if (dir > 0) entry.search.findNext(text, { incremental })
      else entry.search.findPrevious(text)
    }
  }
  return (
    <div className="flex items-center gap-2 border-b border-line px-3 py-1.5 text-[12.5px]" role="search">
      <Search className="size-3.5 text-muted" aria-hidden />
      <input
        autoFocus
        aria-label="Cerca nel terminale"
        aria-invalid={missing || undefined}
        value={q}
        onChange={(e) => {
          setQ(e.target.value)
          find(e.target.value, 1, true)
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') find(q, e.shiftKey ? -1 : 1)
          if (e.key === 'Escape') onClose()
        }}
        className="min-w-0 flex-1 bg-transparent outline-none"
        placeholder="Cerca (Invio: successivo, ⇧Invio: precedente)"
      />
      <label className="flex shrink-0 items-center gap-1 text-muted" title="Solo le righe con un segno: i comandi e i messaggi che hai scritto tu">
        <input
          type="checkbox"
          aria-label={L.onlyMine}
          checked={mine}
          onChange={(e) => {
            setMine(e.target.checked)
            entry.marks.resetFind()
            setMissing(false)
          }}
        />
        {L.onlyMine}
      </label>
      {missing && <span className="shrink-0 text-muted">Nessuna riga tua</span>}
      <button type="button" aria-label="Chiudi la ricerca" onClick={onClose} className="rounded p-0.5 hover:bg-hover">
        <X className="size-3.5" aria-hidden />
      </button>
    </div>
  )
}

/** Un terminale a schermo: apre (pending) o ricollega (info) l'istanza xterm e il suo processo. */
function TerminalView({ project, info, pending }: { project: Project; info?: TerminalInfo; pending?: PendingOpen }) {
  const pid = project.id
  const box = useRef<HTMLDivElement>(null)
  const [entry, setEntryState] = useState<TermEntry | null>(null)
  const [, setRenderer] = useState<RendererState | null>(null)
  const [searching, setSearching] = useState(false)
  const [reopenConflict, setReopenConflict] = useState<string | null>(null)
  const [reopening, setReopening] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const settings = useWork((s) => s.terminalSettings)
  const preference = useApp((s) => s.settings.terminalRenderer)
  const themeKey = useApp((s) => `${s.settings.themeId}:${s.settings.variant}:${s.prefersDark}`)
  const id = info?.terminal.id ?? null
  const fresh = useRef<TermEntry | null>(null)

  // Istanza: quella viva della sessione, o una nuova (una sola anche se l'effetto gira due volte).
  useEffect(() => {
    const el = box.current
    if (!el) return
    let e = id ? getEntry(id) : (fresh.current ?? undefined)
    if (!e) {
      e = createEntry(pid, useWork.getState().terminalSettings, preference, el, hooks(setRenderer))
      if (id) setEntry(id, e)
      else fresh.current = e
    }
    e.mount(el)
    // T10b: Claude ha il ripiego dei segni sulle righe «❯ » (anche «Continua nel terminale»).
    e.marks.setProgram(info?.terminal.program ?? (pending?.chatId ? 'claude' : (pending?.program ?? null)))
    setEntryState(e)
    setRenderer(e.renderer)
    if (!pending) e.term.focus()
    // Ok: l'istanza resta nel registro (o è appena stata data a un terminale aperto).
  }, [id, pid, pending, preference, info?.terminal.program])

  // Apertura di un terminale nuovo con la griglia vera.
  useEffect(() => {
    const api = useWork.getState().api
    if (!pending || !entry || !api || opening.has(pid)) return
    opening.add(pid)
    const { cols, rows } = entry.term
    const sink = (b: Uint8Array) => entry.write(b)
    const start = pending.chatId ? api.continueInTerminal(pid, pending.chatId, cols, rows, pending.force, sink) : api.openTerminal(pid, pending.program, pending.workspace, cols, rows, pending.force, sink)
    start.then(
      (t) => {
        opening.delete(pid)
        // Già aperta in un terminale vivo (Continua nel terminale due volte): si usa la sua vista.
        if (getEntry(t.terminal.id)) entry.dispose()
        else {
          entry.target = t.terminal.id
          setEntry(t.terminal.id, entry)
        }
        useWork.getState().pendingDone(pid, t)
        if (pending.chatId) void useChats.getState().loadIndex(pid)
      },
      (err: CortexError) => {
        opening.delete(pid)
        entry.dispose()
        useWork.getState().pendingDone(pid, null, err)
      },
    )
  }, [pending, entry, pid])

  // Adatta la griglia quando il riquadro cambia misura (il resize va a Rust da xterm).
  useEffect(() => {
    const el = box.current
    if (!el || !entry) return
    const ro = new ResizeObserver(() => {
      try {
        entry.fit.fit()
      } catch {
        /* senza misura */
      }
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [entry])

  // Carattere e colori: dalle impostazioni e dal tema del riquadro (T10b: palette ANSI dal tema o
  // classica, contrasto minimo, segni accesi o spenti).
  useEffect(() => {
    const el = box.current
    if (!entry || !el) return
    entry.term.options.fontSize = settings.fontSize
    entry.term.options.scrollback = settings.scrollback
    entry.term.options.macOptionIsMeta = settings.optionAsMeta
    entry.applyTheme(el, settings.colors ?? 'theme')
    entry.marks.shellMarks = settings.shellMarks ?? true
    try {
      entry.fit.fit()
    } catch {
      /* senza misura */
    }
  }, [entry, settings, themeKey])

  useEffect(() => {
    if (!id) return
    searchListeners.set(id, () => setSearching(true))
    return () => {
      searchListeners.delete(id)
    }
  }, [id])

  const live = info?.status.kind === 'running' || info?.status.kind === 'waiting'
  const attached = !!entry && entry.target === id && id !== null
  const reopen = (force: boolean) => {
    const api = useWork.getState().api
    if (!api || !entry || !id || reopening) return
    setError(null)
    setReopenConflict(null)
    setReopening(true)
    entry.target = null
    api
      .reopenTerminal(pid, id, entry.term.cols, entry.term.rows, force, (b) => entry.write(b))
      .then(
        () => {
          entry.target = id
          void useWork.getState().loadTerminals(pid)
          entry.term.focus()
        },
        // Solo il lock occupato chiede conferma; il resto (agente mancante, cartella sparita) è un errore.
        (e: CortexError) => (e.kind === 'conflict' && !force ? setReopenConflict(e.message) : setError(e.message)),
      )
      .finally(() => setReopening(false))
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {info && (
        <div className="flex items-center gap-3 border-b border-line px-4 py-1.5 text-[12.5px]" data-testid="terminal-bar">
          <span className="min-w-0 flex-1 truncate text-muted">
            <span className="text-fg">{info.terminal.title}</span> · {terminalLabel(info)}
            {info.terminal.workspace.title ? ` · ${info.terminal.workspace.title}` : ''}
          </span>
          {entry && (
            <span className="text-[11px] text-muted" title={entry.renderer.reason ?? undefined} data-testid="renderer">
              {entry.renderer.kind === 'webgl' ? 'WebGL' : 'DOM'}
            </span>
          )}
          {live && info.terminal.chatID && (
            <button type="button" onClick={() => void useWork.getState().returnToChat(pid, info.terminal.chatID!)} className="inline-flex items-center gap-1 rounded-full border border-line px-2.5 py-0.5 hover:bg-hover" data-testid="return-to-chat">
              <MessageSquare className="size-3" aria-hidden />
              {L.returnToChat}
            </button>
          )}
          <button type="button" aria-label="Cerca" onClick={() => setSearching(true)} className="rounded p-1 hover:bg-hover">
            <Search className="size-3.5" aria-hidden />
          </button>
          {(!live || !attached) && (
            <button type="button" disabled={reopening} onClick={() => reopen(false)} className="inline-flex items-center gap-1 rounded-full border border-line px-2.5 py-0.5 hover:bg-hover disabled:opacity-40">
              <RotateCcw className="size-3" aria-hidden />
              Riapri
            </button>
          )}
          <ConfirmButton
            label={<X className="size-3.5" aria-hidden />}
            question="Il programma è ancora in esecuzione: chiuderlo?"
            confirmLabel="Chiudi"
            needsConfirm={live}
            onConfirm={() => void useWork.getState().closeTerminal(pid, info.terminal.id)}
            className="rounded p-1 hover:bg-hover"
          />
        </div>
      )}
      {reopenConflict && (
        <div className="flex items-center gap-2 border-b border-line px-4 py-1.5 text-[12.5px]" role="alert">
          <span className="flex-1">{reopenConflict}</span>
          <button type="button" onClick={() => reopen(true)} className="rounded-full bg-fg px-3 py-0.5 text-bg">
            Avvia comunque
          </button>
          <button type="button" onClick={() => setReopenConflict(null)} className="rounded-full border border-line px-3 py-0.5">
            Annulla
          </button>
        </div>
      )}
      {error && (
        <p role="alert" className="border-b border-line px-4 py-1.5 text-[12.5px]">
          {error}
        </p>
      )}
      {info && live && !attached && (
        <p className="border-b border-line px-4 py-1.5 text-[12.5px] text-muted">La vista è stata ricaricata: Riapri per ricollegarti (il processo riparte).</p>
      )}
      {searching && entry && <SearchBar entry={entry} onClose={() => (setSearching(false), entry.term.focus())} />}
      {/* Contorno dal tema: spazi (`--spacing`) e raggi (`--radius-lg`); a sinistra lo spazio per le barrette dei segni. */}
      <div ref={box} className="mx-2 mb-2 min-h-0 flex-1 overflow-hidden rounded-[var(--radius-lg)] bg-[var(--term-bg)] py-2 pr-1 pl-3" data-testid="terminal-host" />
    </div>
  )
}

function NewTerminalMenu({ project }: { project: Project }) {
  const [open, setOpen] = useState(false)
  const [workspaces, setWorkspaces] = useState<ChatWorkspace[]>([{}])
  const [ws, setWs] = useState(0)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useWork((s) => s.api)
  useEffect(() => {
    if (open) api?.listWorkspaces(project.id).then(setWorkspaces, () => setWorkspaces([{}]))
  }, [open, api, project.id])
  return (
    <div className="relative">
      <button
        type="button"
        disabled={!writable || project.missing}
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg disabled:opacity-40"
      >
        <Plus className="size-3.5" aria-hidden />
        Nuovo terminale
      </button>
      {open && (
        <div role="menu" className="absolute top-full right-0 z-30 mt-1 w-[240px] rounded-xl border border-line bg-panel p-1.5 shadow-lg">
          {workspaces.length > 1 && (
            <select aria-label="Cartella del terminale" value={ws} onChange={(e) => setWs(Number(e.target.value))} className="mb-1 w-full rounded-lg border border-line bg-bg px-2 py-1 text-[12.5px]">
              {workspaces.map((w, i) => (
                <option key={w.sessionID ?? 'main'} value={i}>
                  {w.sessionID ? `Sessione: ${w.title ?? w.path}` : 'Cartella del progetto'}
                </option>
              ))}
            </select>
          )}
          {TERMINAL_PROGRAMS.map((p) => (
            <button
              key={p}
              type="button"
              role="menuitem"
              onClick={() => {
                setOpen(false)
                useWork.getState().newTerminal(project.id, p, workspaces[ws] ?? {})
              }}
              className="block w-full rounded-lg px-2.5 py-1.5 text-left text-[13px] hover:bg-hover"
            >
              {PROGRAM_LABEL[p]}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

/** T10a: la cartella è occupata. Prima una nuova Sessione (Invio), poi «Parti comunque», poi Annulla. */
export function FolderBusy({ projectId, conflict }: { projectId: string; conflict: OpenConflict }) {
  const check = conflict.check
  const noGit = check?.repository === false
  const dirty = check?.dirtyFiles ?? 0
  return (
    <div role="alert" className="mx-3 mb-1.5 rounded-xl border border-line bg-bubble px-3 py-2 text-[12.5px]" data-testid="folder-busy">
      <p>{conflict.message}</p>
      {!noGit && dirty > 0 && (
        <p className="mt-1 text-muted" data-testid="dirty-files">
          {dirty === 1 ? '1 file modificato non è nella nuova Sessione' : `${dirty} file modificati non sono nella nuova Sessione`} (la Sessione nasce dall'ultimo commit).
        </p>
      )}
      {noGit && <p className="mt-1 text-muted">Il progetto non è un repository git: niente Sessione, perché una Sessione è un worktree git.</p>}
      <div className="mt-2 flex flex-wrap items-center gap-2">
        {!noGit && (
          <button type="button" autoFocus onClick={() => void useWork.getState().openInNewSession(projectId)} className="rounded-full bg-accent px-3 py-0.5 text-on-accent">
            {L.openInNewSession}
          </button>
        )}
        <button
          type="button"
          autoFocus={noGit}
          onClick={() => (conflict.chatId ? useWork.getState().continueInTerminal(projectId, conflict.chatId, conflict.workspace, true) : useWork.getState().newTerminal(projectId, conflict.program, conflict.workspace, true))}
          className="rounded-full border border-line px-3 py-0.5 hover:bg-hover"
        >
          {L.startAnyway}
        </button>
        <button type="button" onClick={() => useWork.getState().dismissConflict(projectId)} className="rounded-full px-3 py-0.5 text-muted hover:text-fg">
          Annulla
        </button>
      </div>
      <p className="mt-1 text-[11.5px] text-muted">Due agenti potranno modificare gli stessi file.</p>
    </div>
  )
}

/** T10a: tetto degli agenti vivi raggiunto e tutti al lavoro. Non si chiude niente da soli: qui
 *  l'elenco degli agenti vivi, ciascuno con Ferma. */
export function AgentLimitBox({ projectId, message }: { projectId: string; message: string }) {
  useEffect(() => {
    void useAttention.getState().loadRunning()
  }, [])
  return (
    <div role="alert" className="mx-3 mb-1.5 rounded-xl border border-line bg-bubble px-3 py-2 text-[12.5px]" data-testid="agent-limit">
      <p className="flex items-start gap-2">
        <span className="flex-1">{message}</span>
        <button type="button" aria-label="Chiudi l'avviso" onClick={() => useWork.setState({ errors: { ...useWork.getState().errors, [`agentLimit:${projectId}`]: null } })} className="rounded p-0.5 hover:bg-hover">
          <X className="size-3.5" aria-hidden />
        </button>
      </p>
      <div className="mt-2">
        <RunningList filter={(r) => r.kind === 'terminal'} emptyText="Nessun agente vivo adesso: riprova." />
      </div>
    </div>
  )
}

const NO_TERMINALS: TerminalInfo[] = []

export function TerminalPane({ project }: { project: Project }) {
  const pid = project.id
  const api = useWork((s) => s.api)
  const terminals = useWork((s) => s.terminals[pid] ?? NO_TERMINALS)
  const current = useWork((s) => s.currentTerminal[pid] ?? null)
  const pending = useWork((s) => s.pending[pid] ?? null)
  const conflict = useWork((s) => s.conflict[pid] ?? null)
  const error = useWork((s) => s.errors[`terminals:${pid}`] ?? null)
  const warning = useWork((s) => s.terminalWarnings[pid] ?? null)
  const paused = useWork((s) => s.paused[pid] ?? null)
  const limit = useWork((s) => s.errors[`agentLimit:${pid}`] ?? null)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)

  useEffect(() => {
    if (api) void useWork.getState().loadTerminals(pid)
  }, [api, pid])

  // Terminali chiusi: via anche l'istanza xterm.
  useEffect(() => {
    const ids = new Set(terminals.map((t) => t.terminal.id))
    for (const id of entriesOf(pid)) if (!ids.has(id)) dropEntry(id)
  }, [terminals, pid])

  const info = terminals.find((t) => t.terminal.id === current)

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-1 overflow-x-auto px-3 pt-1 pb-1.5" role="tablist" aria-label="Terminali">
        {terminals.map((t) => (
          <button
            key={t.terminal.id}
            type="button"
            role="tab"
            aria-selected={!pending && t.terminal.id === current}
            onClick={() => useWork.getState().selectTerminal(pid, t.terminal.id)}
            className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-1 text-[12.5px] ${!pending && t.terminal.id === current ? 'bg-hover text-fg' : 'text-muted hover:text-fg'}`}
          >
            <span className={`size-1.5 rounded-full ${statusDot(t)}`} aria-hidden />
            {t.terminal.title}
          </button>
        ))}
        <span className="flex-1" />
        <NewTerminalMenu project={project} />
      </div>
      {(warning || error) && (
        <p role="alert" className="mx-3 mb-1.5 rounded-xl border border-line bg-bubble px-3 py-1.5 text-[12.5px]">
          {warning ?? error}
        </p>
      )}
      {paused && (
        <div role="status" className="mx-3 mb-1.5 flex items-center gap-2 rounded-xl border border-line bg-bubble px-3 py-1.5 text-[12.5px]" data-testid="paused-notice">
          <span className="flex-1">{pausedText(paused)}</span>
          <button
            type="button"
            onClick={() => {
              useWork.getState().selectTerminal(pid, paused.terminalId)
              useWork.getState().dismissPaused(pid)
            }}
            className="rounded-full border border-line px-3 py-0.5 hover:bg-hover"
          >
            Riapri
          </button>
          <button type="button" aria-label="Chiudi l'avviso" onClick={() => useWork.getState().dismissPaused(pid)} className="rounded p-0.5 hover:bg-hover">
            <X className="size-3.5" aria-hidden />
          </button>
        </div>
      )}
      {limit && <AgentLimitBox projectId={pid} message={limit} />}
      {conflict && <FolderBusy projectId={pid} conflict={conflict} />}
      {pending ? (
        <TerminalView key="pending" project={project} pending={pending} />
      ) : info ? (
        <TerminalView key={info.terminal.id} project={project} info={info} />
      ) : (
        <div className="mx-auto flex w-full max-w-[var(--read)] flex-1 flex-col justify-center px-10">
          <h2 className="text-[22px] font-semibold tracking-tight">Nessun terminale aperto</h2>
          <p className="mt-2 text-[14.5px] leading-6 text-muted">La shell di login nella cartella del progetto, o un agente interattivo. ⇧Invio va a capo senza inviare.</p>
          <div className="mt-4 flex flex-wrap gap-2">
            {(['shell', 'claude'] as TerminalProgram[]).map((p) => (
              <button
                key={p}
                type="button"
                disabled={!writable || project.missing}
                onClick={() => useWork.getState().newTerminal(pid, p)}
                className="rounded-full bg-accent px-4 py-1.5 text-[13.5px] text-on-accent hover:opacity-90 disabled:opacity-40"
              >
                {PROGRAM_LABEL[p]}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
