// Il riquadro della chat di progetto: intestazione minima, messaggi, «bloccato?», piè, compositore.

import { useEffect, useMemo, useState } from 'react'
import { FolderX, Plus, SquareTerminal } from 'lucide-react'
import type { ChatMode, ChatWorkspace, FolderCheck, LockOwner, Project, Suggestion } from '../ipc/types'
import { useApp } from '../state/store'
import { useChats } from '../state/chats'
import { useWork } from '../state/work'
import { useFiles } from '../state/files'
import { openBeside } from '../files/FilesPane'
import { fileIndex } from '../files/tree'
import { ChatFooter } from './ChatFooter'
import { Composer } from './Composer'
import { FileLinksContext, type FileLinks } from './Markdown'
import { MessageList } from './MessageList'
import { toItems, type MessageActions } from './Messages'
import { chatTitle, L } from '../ui/labels'

const NO_WARNINGS: string[] = []

const grantOf = (s: Suggestion) =>
  s.kind === 'rule' ? ({ kind: 'rule', rule: s.rule } as const) : s.kind === 'enableProjectServers' ? ({ kind: 'projectServers' } as const) : ({ kind: 'editMode' } as const)

function StalledBar({ seconds, onWait, onStop }: { seconds: number; onWait(): void; onStop(): void }) {
  return (
    <div className="mx-auto mb-2 flex w-full max-w-[var(--read)] items-center gap-3 px-6 text-[13px]" data-testid="stalled">
      <span className="flex-1 text-muted">Nessuna risposta da {seconds} s. Bloccato?</span>
      <button type="button" onClick={onWait} className="rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover">
        Attendi
      </button>
      <button type="button" onClick={onStop} className="rounded-full bg-fg px-3 py-1 text-[12.5px] text-bg hover:opacity-85">
        Stop
      </button>
    </div>
  )
}

/** T10a: la chat è aperta in un terminale vivo; il compositore resta spento finché non torna. */
export function OpenInTerminalBar({ onGo, onReturn }: { onGo(): void; onReturn(): void }) {
  return (
    <div className="mx-auto mb-2 flex w-full max-w-[var(--read)] items-center gap-3 px-6 text-[13px]" data-testid="open-in-terminal">
      <span className="flex flex-1 items-center gap-1.5 text-muted">
        <SquareTerminal className="size-3.5" aria-hidden />
        {L.openInTerminal}
      </span>
      <button type="button" onClick={onGo} className="rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover">
        {L.goToTerminal}
      </button>
      <button type="button" onClick={onReturn} className="rounded-full bg-fg px-3 py-1 text-[12.5px] text-bg hover:opacity-85">
        {L.returnToChat}
      </button>
    </div>
  )
}

/** T10a: chat in Modifica con la cartella occupata. Prima la nuova Sessione, poi la sola lettura;
 *  niente opzione per scrivere senza lock (la chat passa dal runner di Cortex). */
export function FolderBusyRow({ owner, check, onNewSession, onReadOnly }: { owner: LockOwner; check: FolderCheck | null; onNewSession(): void; onReadOnly(): void }) {
  const noGit = check?.repository === false
  const dirty = check?.dirtyFiles ?? 0
  return (
    <div className="mx-auto mb-2 w-full max-w-[var(--read)] px-6 text-[12.5px]" data-testid="chat-folder-busy">
      <div className="rounded-xl border border-line bg-bubble px-3 py-2">
        <p>
          La cartella è occupata dalla {owner.kind} «{owner.title}»: in Modifica Claude non può scriverci.
        </p>
        {!noGit && dirty > 0 && (
          <p className="mt-1 text-muted" data-testid="dirty-files">
            {dirty === 1 ? '1 file modificato non è nella nuova Sessione' : `${dirty} file modificati non sono nella nuova Sessione`} (la Sessione nasce dall'ultimo commit).
          </p>
        )}
        {noGit && <p className="mt-1 text-muted">Il progetto non è un repository git: niente Sessione, perché una Sessione è un worktree git.</p>}
        <div className="mt-2 flex flex-wrap gap-2">
          {!noGit && (
            <button type="button" autoFocus onClick={onNewSession} className="rounded-full bg-accent px-3 py-0.5 text-on-accent">
              {L.useNewSession}
            </button>
          )}
          <button type="button" autoFocus={noGit} onClick={onReadOnly} className="rounded-full border border-line px-3 py-0.5 hover:bg-hover">
            {L.readOnlyTurn}
          </button>
        </div>
      </div>
    </div>
  )
}

export function ChatPane({ project }: { project: Project }) {
  const pid = project.id
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useChats((s) => s.api)
  const chatId = useChats((s) => s.current[pid])
  const conv = useChats((s) => (chatId ? s.convs[chatId] : undefined))
  const turn = useChats((s) => (chatId ? s.turns[chatId] : undefined))
  const error = useChats((s) => (chatId ? s.errors[chatId] : null))
  const projectError = useChats((s) => s.errors[`project:${pid}`])
  const warnings = useChats((s) => s.indexes[pid]?.warnings ?? NO_WARNINGS)
  const draft = useChats((s) => (chatId ? (s.drafts[chatId] ?? '') : ''))
  const lockVersion = useChats((s) => s.lockVersion)
  const store = useChats.getState()
  const [workspaces, setWorkspaces] = useState<ChatWorkspace[]>([{}])
  const [sentAt, setSentAt] = useState(0)
  const [heldBy, setHeldBy] = useState<LockOwner | null>(null)
  const [check, setCheck] = useState<FolderCheck | null>(null)
  /** «Questo turno in sola lettura» scelto per questo proprietario della cartella. */
  const [readOnlyFor, setReadOnlyFor] = useState<string | null>(null)
  const liveTerminal = useChats((s) => (chatId ? (s.indexes[pid]?.chats.find((c) => c.id === chatId)?.liveTerminalId ?? null) : null))

  useEffect(() => {
    if (api) void useChats.getState().openLatest(pid)
  }, [pid, api])

  // Chi tiene la cartella (solo per chat in Modifica): lo sa Rust, con i percorsi canonici.
  const workPath = conv?.workspace.path ?? project.rootPath
  const editing = conv?.mode === 'edit'
  useEffect(() => {
    if (!api || !editing || !chatId) {
      setHeldBy(null)
      return
    }
    let live = true
    api.lockStatus(workPath).then(
      (o) => live && setHeldBy(o && o.id !== chatId ? o : null),
      () => live && setHeldBy(null),
    )
    return () => {
      live = false
    }
  }, [api, editing, workPath, chatId, lockVersion])

  // Cartella occupata: c'è un repository? Quanti file modificati restano fuori dalla Sessione?
  useEffect(() => {
    const ws = chatId ? useChats.getState().convs[chatId]?.workspace : undefined
    if (!api || !heldBy || !ws) {
      setCheck(null)
      return
    }
    let live = true
    api.folderCheck(pid, ws).then(
      (c) => live && setCheck(c),
      () => live && setCheck(null),
    )
    return () => {
      live = false
    }
  }, [api, heldBy, pid, chatId, workPath])

  const mainFolder = !conv?.workspace.sessionID
  const actions = useMemo<MessageActions>(
    () => ({
      retry: () => chatId && void useChats.getState().retry(pid, chatId),
      restart: () => chatId && void useChats.getState().restartWithSummary(pid, chatId),
      allow: (noticeId, s, scope) => chatId && void useChats.getState().allow(pid, chatId, noticeId, grantOf(s), scope, s.kind === 'switchToEdit'),
      dismiss: (noticeId) => chatId && void useChats.getState().dismiss(pid, chatId, noticeId),
      suggestions: (noticeId) => (api && chatId ? api.noticeSuggestions(pid, chatId, noticeId) : Promise.resolve([])),
      mainFolder,
    }),
    [api, pid, chatId, mainFolder],
  )

  // I file del progetto: per «@» nel compositore e per aprire accanto i percorsi citati.
  const tree = useFiles((s) => s.trees[pid])
  useEffect(() => {
    if (api && !useFiles.getState().trees[pid]) void useFiles.getState().loadTree(pid)
  }, [api, pid])
  const links = useMemo<FileLinks>(() => {
    const idx = tree ? fileIndex(tree.nodes) : new Map()
    return { has: (p) => idx.has(p), open: (p) => openBeside(pid, p) }
  }, [tree, pid])

  const items = useMemo(() => (conv ? toItems(conv.messages, conv.terminalSpans) : []), [conv])
  const lastMsg = conv?.messages[conv.messages.length - 1]
  const spans = conv?.terminalSpans ?? []
  const version = `${conv?.messages.length ?? 0}:${lastMsg?.id ?? ''}:${lastMsg?.text.length ?? 0}:${lastMsg?.status ?? ''}:${spans.length}:${spans[spans.length - 1]?.endedAt ?? ''}`

  const running = !!turn
  const lockedBy = turn?.lockedBy ?? heldBy
  let disabledReason: string | undefined
  if (!writable) disabledReason = 'Sola lettura: puoi leggere la chat, non inviare.'
  else if (project.missing) disabledReason = 'La cartella del progetto non c’è più: invio non disponibile.'
  else if (conv?.workspaceLost) disabledReason = 'Invio bloccato: la Sessione di questa chat non c’è più.'
  else if (liveTerminal) disabledReason = 'Aperta nel terminale: scrivi lì, o torna alla chat.'

  const newChat = () => void store.newChat(pid)
  const continueInTerminal = () => chatId && conv && useWork.getState().continueInTerminal(pid, chatId, conv.workspace)
  const goToTerminal = () => liveTerminal && useWork.getState().selectTerminal(pid, liveTerminal)
  const returnToChat = () => chatId && void useWork.getState().returnToChat(pid, chatId)
  const useNewSession = async () => {
    if (!api || !chatId) return
    try {
      const summary = await api.chatToNewSession(pid, chatId)
      await store.loadIndex(pid)
      await store.openChat(pid, summary.id)
    } catch (e) {
      useChats.setState({ errors: { ...useChats.getState().errors, [chatId]: (e as { message?: string })?.message ?? String(e) } })
    }
  }
  const showBusyRow = !!heldBy && editing && !running && !liveTerminal && readOnlyFor !== heldBy.id

  return (
    <div className="flex h-full min-h-0 flex-col">
      <header className="mx-auto flex w-full max-w-[var(--read)] items-baseline gap-3 px-6 pt-5 pb-2">
        {/* Il tab è già «Chat»: qui il titolo della chat, mai di nuovo «Chat». Senza chat il titolo è lo stato vuoto. */}
        {chatId ? (
          <h1 className="min-w-0 flex-1 truncate text-[17px] font-semibold tracking-tight" data-testid="chat-title">
            {conv ? chatTitle(conv.title) : ''}
          </h1>
        ) : (
          <span className="flex-1" />
        )}
        <span className="truncate text-[12.5px] text-muted" data-testid="project-title">
          {project.name}
        </span>
      </header>
      {(project.missing || warnings.length > 0 || projectError) && (
        <div className="mx-auto w-full max-w-[var(--read)] space-y-1.5 px-6">
          {project.missing && (
            <p className="flex items-start gap-2 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5">
              <FolderX className="mt-0.5 size-3.5 shrink-0 text-muted" aria-hidden />
              Cartella mancante: Cortex non trova più {project.rootPath}. Le chat si leggono, ma non si invia.
            </p>
          )}
          {[...warnings, ...(projectError ? [projectError] : [])].map((w) => (
            <p key={w} className="rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5">
              {w}
            </p>
          ))}
        </div>
      )}
      {!chatId ? (
        <div className="mx-auto flex w-full max-w-[var(--read)] flex-1 flex-col justify-center px-10">
          <h1 className="text-[22px] font-semibold tracking-tight">{L.noChat}</h1>
          <p className="mt-2 text-[14.5px] leading-6 text-muted">{pid.startsWith('bot:') ? 'Parla con il bot: risponde con il suo carattere (SOUL) e la sua memoria.' : 'Una chat parla con Claude nella cartella del progetto. Parte in modalità Lettura: legge e cerca, non scrive.'}</p>
          <div>
            <button type="button" disabled={!writable} onClick={newChat} className="mt-4 inline-flex items-center gap-1.5 rounded-full bg-accent px-4 py-1.5 text-[13.5px] text-on-accent hover:opacity-90 disabled:opacity-40">
              <Plus className="size-4" aria-hidden />
              {L.newChat}
            </button>
          </div>
        </div>
      ) : !conv ? (
        <div className="flex-1 px-6 pt-6 text-[13px] text-muted">{error ?? ''}</div>
      ) : (
        <>
          <FileLinksContext.Provider value={links}>
            <MessageList key={chatId} items={items} version={version} busy={running} actions={actions} sentAt={sentAt} />
          </FileLinksContext.Provider>
          {turn?.stalled != null && <StalledBar seconds={turn.stalled} onWait={() => store.continueWaiting(chatId)} onStop={() => store.stop(chatId)} />}
          {liveTerminal && <OpenInTerminalBar onGo={goToTerminal} onReturn={returnToChat} />}
          {showBusyRow && heldBy && <FolderBusyRow owner={heldBy} check={check} onNewSession={() => void useNewSession()} onReadOnly={() => setReadOnlyFor(heldBy.id)} />}
          {error && (
            <p role="alert" className="mx-auto mb-1.5 w-full max-w-[var(--read)] px-6 text-[12.5px] text-fg">
              {error}
            </p>
          )}
          {pid.startsWith('bot:') ? (
            <p className="mx-auto mb-1 w-full max-w-[var(--read)] px-6 text-[12px] text-muted" data-testid="bot-chat-footer">
              Il bot legge nella sua cartella e nei progetti abilitati; agisce solo con gli strumenti di Cortex, secondo i suoi permessi. «D'ora in poi …» propone una regola.
            </p>
          ) : (
          <ChatFooter
            conv={conv}
            projectName={project.name}
            lockedBy={lockedBy}
            disabled={running || !writable || !!liveTerminal}
            workspaces={workspaces}
            onOpenMenu={() => api?.listWorkspaces(pid).then(setWorkspaces, () => setWorkspaces([{}]))}
            onMode={async (mode: ChatMode, confirm: boolean) => {
              const err = await store.setMode(pid, chatId, mode, confirm)
              return err?.kind === 'conflict'
            }}
            onWorkspace={(ws) => void store.setWorkspace(pid, chatId, ws)}
            onContinueInTerminal={writable && !project.missing ? continueInTerminal : undefined}
          />
          )}
          <Composer
            value={draft}
            onChange={(t) => store.setDraft(chatId, t)}
            onSend={(t) => {
              setSentAt(Date.now())
              void store.send(pid, chatId, t)
            }}
            onStop={() => store.stop(chatId)}
            running={running}
            disabled={!!disabledReason}
            disabledReason={disabledReason}
            projectId={pid}
          />
        </>
      )}
    </div>
  )
}
