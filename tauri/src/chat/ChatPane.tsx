// The project chat pane: minimal header, messages, «stuck?», footer, composer.

import { useEffect, useMemo, useRef, useState } from 'react'
import { FolderX, Paperclip, Plus, SquareTerminal } from 'lucide-react'
import type { ChatMode, ChatWorkspace, FolderCheck, LockOwner, Project, Suggestion } from '../ipc/types'
import { useApp } from '../state/store'
import { useChats } from '../state/chats'
import { useWork } from '../state/work'
import { useFiles } from '../state/files'
import { openBeside } from '../files/FilesPane'
import { fileIndex } from '../files/tree'
import { ChatFooter, lockKindLabel } from './ChatFooter'
import { Composer, type ComposerAttach } from './Composer'
import { attachDisabledReason, type AttachPlace } from './attachments'
import { AttachmentPlaceContext } from './AttachmentList'
import { useBots } from '../state/bots'
import type { Attachment } from '../ipc/types'
import { FileLinksContext, type FileLinks } from './Markdown'
import { MessageList } from './MessageList'
import { toItems, type MessageActions } from './Messages'
import { chatModeLabel, chatTitle, L, P } from '../ui/labels'
import { agentLabel } from './agents'
import { AgentMenu, useAgentChoices } from './AgentPicker'
import { useCortex } from '../state/cortex'
import { CORTEX_PLACE } from './cortexRoute'

const NO_WARNINGS: string[] = []
const NO_FILES: Attachment[] = []

const grantOf = (s: Suggestion) =>
  s.kind === 'rule' ? ({ kind: 'rule', rule: s.rule } as const) : s.kind === 'enableProjectServers' ? ({ kind: 'projectServers' } as const) : ({ kind: 'editMode' } as const)

function StalledBar({ seconds, onWait, onStop }: { seconds: number; onWait(): void; onStop(): void }) {
  return (
    <div className="mx-auto mb-2 flex w-full max-w-[var(--read)] items-center gap-3 px-6 text-[13px]" data-testid="stalled">
      <span className="flex-1 text-muted">No answer for {seconds} s. Stuck?</span>
      <button type="button" onClick={onWait} className="rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover">
        Wait
      </button>
      <button type="button" onClick={onStop} className="rounded-full bg-fg px-3 py-1 text-[12.5px] text-bg hover:opacity-85">
        Stop
      </button>
    </div>
  )
}

/** T10a: the chat is open in a live terminal; the composer stays off until it comes back. */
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

/** T10a: chat in Edit with a busy folder. First the new Session, then read-only; no option to
 *  write without the lock (the chat goes through Cortex's runner). */
export function FolderBusyRow({ owner, check, onNewSession, onReadOnly }: { owner: LockOwner; check: FolderCheck | null; onNewSession(): void; onReadOnly(): void }) {
  const noGit = check?.repository === false
  const dirty = check?.dirtyFiles ?? 0
  return (
    <div className="mx-auto mb-2 w-full max-w-[var(--read)] px-6 text-[12.5px]" data-testid="chat-folder-busy">
      <div className="rounded-xl border border-line bg-bubble px-3 py-2">
        <p>
          The folder is busy with the {lockKindLabel(owner.kind)} “{owner.title}”: in Edit, Claude cannot write there.
        </p>
        {!noGit && dirty > 0 && (
          <p className="mt-1 text-muted" data-testid="dirty-files">
            {dirty === 1 ? '1 modified file is not in the new Session' : `${dirty} modified files are not in the new Session`} (the Session starts from the last commit).
          </p>
        )}
        {noGit && <p className="mt-1 text-muted">{P.notGitRepoNoSession}</p>}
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

/** T31c: who answers in this chat; «Continue with another agent» opens a new chat seeded with the summary. */
function AgentHeader({ pid, chatId, agent, writable }: { pid: string; chatId: string; agent?: string; writable: boolean }) {
  const [open, setOpen] = useState(false)
  const choices = useAgentChoices(open).filter((c) => c.id !== (agent ?? 'claude'))
  return (
    <span className="relative flex items-baseline gap-1.5 text-[12.5px] text-muted">
      <span data-testid="chat-agent">{agentLabel(agent)}</span>
      <button type="button" disabled={!writable} aria-haspopup="menu" aria-expanded={open} data-testid="continue-with-agent" onClick={() => setOpen(!open)} className="rounded-md px-1 underline-offset-2 hover:text-fg hover:underline disabled:opacity-50">
        Continue with another agent
      </button>
      {open && (
        <AgentMenu
          label="Continue with"
          choices={choices}
          onPick={(id) => void useChats.getState().continueWithAgent(pid, chatId, id)}
          onClose={() => setOpen(false)}
          className="absolute top-full right-0 z-30 mt-1 w-64 rounded-xl border border-line bg-panel p-1.5 text-[13px] text-fg shadow-lg"
        />
      )}
    </span>
  )
}

export function ChatPane({ project }: { project: Project }) {
  const pid = project.id
  /** T23b: the Cortex chat (sidebar 1): no folder, no mode, no files to mention. */
  const home = pid === CORTEX_PLACE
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
  /** «Read-only for this turn» chosen for this folder owner. */
  const [readOnlyFor, setReadOnlyFor] = useState<string | null>(null)
  const liveTerminal = useChats((s) => (chatId ? (s.indexes[pid]?.chats.find((c) => c.id === chatId)?.liveTerminalId ?? null) : null))
  // T22f: attachments (pending chips, the last problem) and whether this place's turns can read them.
  const pending = useChats((s) => (chatId ? (s.pending[chatId] ?? NO_FILES) : NO_FILES))
  const attachError = useChats((s) => (chatId ? (s.attachErrors[chatId] ?? null) : null))
  const botProvider = useBots((s) => (pid.startsWith('bot:') ? (s.load?.bots.find((b) => `bot:${b.config.id}`.toUpperCase() === pid.toUpperCase())?.config.agent.provider ?? 'unknown') : null))
  // T32a: a bot or area chat on another engine takes files once the probe verified its file read (`fileRead`).
  const caps = useBots((s) => s.caps)
  const areaAgent = conv?.agent ?? null
  const place: AttachPlace = home ? { kind: 'cortex' } : botProvider ? { kind: 'bot', provider: botProvider } : { kind: 'area', agent: areaAgent }
  const attachOff = attachDisabledReason(place, writable, caps)
  const needsCaps = (botProvider !== null && botProvider !== 'claude') || (!!areaAgent && areaAgent !== 'claude')
  useEffect(() => {
    if (needsCaps) void useBots.getState().loadCatalog()
  }, [needsCaps])
  const paneRef = useRef<HTMLDivElement>(null)
  const [dropping, setDropping] = useState(false)

  useEffect(() => {
    if (api) void useChats.getState().openLatest(pid)
  }, [pid, api])

  // Who holds the folder (only for chats in Edit): Rust knows, with canonical paths.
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

  // Busy folder: is there a repository? How many modified files stay out of the Session?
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

  // The project files: for «@» in the composer and to open mentioned paths beside the chat.
  const tree = useFiles((s) => s.trees[pid])
  useEffect(() => {
    if (api && !home && !useFiles.getState().trees[pid]) void useFiles.getState().loadTree(pid)
  }, [api, pid, home])
  const links = useMemo<FileLinks>(() => {
    const idx = tree ? fileIndex(tree.nodes) : new Map()
    return { has: (p) => idx.has(p), open: (p) => openBeside(pid, p) }
  }, [tree, pid])

  const items = useMemo(() => (conv ? toItems(conv.messages, conv.terminalSpans) : []), [conv])
  // T23b: the state of Cortex's actions in this chat (Undo, Create · Cancel) comes from its action log.
  const cortexActions = useMemo(() => items.filter((it) => it.kind === 'cortex').length, [items])
  useEffect(() => {
    if (chatId && cortexActions > 0) void useCortex.getState().load(chatId)
  }, [chatId, cortexActions])
  const lastMsg = conv?.messages[conv.messages.length - 1]
  const spans = conv?.terminalSpans ?? []
  const version = `${conv?.messages.length ?? 0}:${lastMsg?.id ?? ''}:${lastMsg?.text.length ?? 0}:${lastMsg?.status ?? ''}:${spans.length}:${spans[spans.length - 1]?.endedAt ?? ''}`

  const running = !!turn
  const lockedBy = turn?.lockedBy ?? heldBy
  let disabledReason: string | undefined
  if (!writable) disabledReason = 'Read-only: you can read the chat, not send.'
  else if (project.missing) disabledReason = P.areaFolderGone
  else if (conv?.workspaceLost) disabledReason = 'Sending blocked: this chat’s Session is gone.'
  else if (liveTerminal) disabledReason = 'Open in the terminal: write there, or go back to the chat.'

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

  // T22f: files dropped on this pane (Tauri's window drop event gives their paths).
  // Registered once per chat (not on every streamed event): the handler reads the latest state here.
  const canDrop = !!api && !!chatId && !!conv && !attachOff && !disabledReason
  const dropState = useRef({ canDrop, attachOff, pid })
  dropState.current = { canDrop, attachOff, pid }
  const hasConv = !!conv
  useEffect(() => {
    if (!api || !chatId || !hasConv) return
    let off: (() => void) | null = null
    let live = true
    const inside = (x: number, y: number) => {
      const r = paneRef.current?.getBoundingClientRect()
      return !!r && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
    }
    void api
      .onFileDrop((e) => {
        if (e.type === 'leave') return setDropping(false)
        const here = inside(e.x, e.y)
        if (e.type === 'over') return setDropping(here)
        setDropping(false)
        if (!here) return
        const now = dropState.current
        if (!now.canDrop) {
          if (now.attachOff) useChats.getState().setAttachError(chatId, now.attachOff)
          return
        }
        void useChats.getState().attachPaths(now.pid, chatId, e.paths)
      })
      .then((f) => (live ? (off = f) : f()))
      .catch(() => undefined)
    return () => {
      live = false
      off?.()
    }
  }, [api, chatId, hasConv])

  const attach: ComposerAttach | undefined = chatId
    ? {
        pending,
        disabledReason: attachOff,
        error: attachError,
        onPick: () => {
          if (!api) return
          void api.pickAttachments().then((paths) => useChats.getState().attachPaths(pid, chatId, paths))
        },
        onPasteFiles: (names) => useChats.getState().attachClipboard(pid, chatId, names),
        onPasteImage: (blob) => void useChats.getState().attachPasted(pid, chatId, blob),
        onPasteRefused: (m) => useChats.getState().setAttachError(chatId, m),
        onRemove: (path) => useChats.getState().removePending(pid, chatId, path),
      }
    : undefined

  return (
    <div ref={paneRef} className="relative flex h-full min-h-0 flex-col" data-testid="chat-pane">
      {dropping && canDrop && (
        <div className="pointer-events-none absolute inset-3 z-20 grid place-items-center rounded-2xl border-2 border-dashed border-accent bg-bg/80 text-[14px]" data-testid="drop-overlay">
          <span className="flex items-center gap-2">
            <Paperclip className="size-4" aria-hidden />
            {P.dropToAttach}
          </span>
        </div>
      )}
      <header className="mx-auto flex w-full max-w-[var(--read)] items-baseline gap-3 px-6 pt-5 pb-2">
        {/* The tab is already «Chat»: here the chat title, never «Chat» again. Without a chat the title is the empty state. */}
        {chatId ? (
          <h1 className="min-w-0 flex-1 truncate text-[17px] font-semibold tracking-tight" data-testid="chat-title">
            {conv ? chatTitle(conv.title) : ''}
          </h1>
        ) : (
          <span className="flex-1" />
        )}
        {/* T31c: an area chat's agent, and «Continue with another agent». */}
        {chatId && conv && !home && !botProvider && conv.kind !== 'ask' && <AgentHeader pid={pid} chatId={chatId} agent={conv.agent} writable={writable && !project.missing} />}
        <span className="truncate text-[12.5px] text-muted" data-testid="project-title">
          {project.name}
        </span>
      </header>
      {(project.missing || warnings.length > 0 || projectError) && (
        <div className="mx-auto w-full max-w-[var(--read)] space-y-1.5 px-6">
          {project.missing && (
            <p className="flex items-start gap-2 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5">
              <FolderX className="mt-0.5 size-3.5 shrink-0 text-muted" aria-hidden />
              Missing folder: Cortex can no longer find {project.rootPath}. Chats can be read, but not sent.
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
          <p className="mt-2 text-[14.5px] leading-6 text-muted">{home ? P.cortexIntro : pid.startsWith('bot:') ? 'Talk to the bot: it answers with its character (SOUL) and its memory.' : P.chatIntro}</p>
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
            <AttachmentPlaceContext.Provider value={pid}>
              <MessageList key={chatId} items={items} version={version} busy={running} actions={actions} sentAt={sentAt} />
            </AttachmentPlaceContext.Provider>
          </FileLinksContext.Provider>
          {turn?.stalled != null && <StalledBar seconds={turn.stalled} onWait={() => store.continueWaiting(chatId)} onStop={() => store.stop(chatId)} />}
          {liveTerminal && <OpenInTerminalBar onGo={goToTerminal} onReturn={returnToChat} />}
          {showBusyRow && heldBy && <FolderBusyRow owner={heldBy} check={check} onNewSession={() => void useNewSession()} onReadOnly={() => setReadOnlyFor(heldBy.id)} />}
          {error && (
            <p role="alert" className="mx-auto mb-1.5 w-full max-w-[var(--read)] px-6 text-[12.5px] text-fg">
              {error}
            </p>
          )}
          {home ? (
            <p className="mx-auto mb-1 w-full max-w-[var(--read)] px-6 text-[12px] text-muted" data-testid="cortex-chat-footer">
              {P.cortexFooter}
            </p>
          ) : pid.startsWith('bot:') ? (
            <p className="mx-auto mb-1 w-full max-w-[var(--read)] px-6 text-[12px] text-muted" data-testid="bot-chat-footer">
              {conv.mode === 'full' && (
                <span className="font-medium text-fg" data-testid="chat-mode">
                  {chatModeLabel(conv)} ·{' '}
                </span>
              )}
              {P.botChatFooter}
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
            onContinueInTerminal={writable && !project.missing && !conv.agent ? continueInTerminal : undefined}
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
            projectId={home ? undefined : pid}
            placeholder={home ? P.cortexPlaceholder : undefined}
            cortex={!home}
            attach={attach}
          />
        </>
      )}
    </div>
  )
}
