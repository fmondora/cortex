// Sidebar › Chat: + New chat, the recent ones, Archived (collapsible), menu Rename / Archive / Duplicate.

import { useEffect, useRef, useState } from 'react'
import { ChevronDown, ChevronRight, MoreHorizontal, Plus, SquareTerminal } from 'lucide-react'
import type { ChatSummary } from '../ipc/types'
import { useApp } from '../state/store'
import { splitChats, useChats } from '../state/chats'
import { useWork } from '../state/work'
import { chatTitle, L, MODE_FULL_HINT, MODE_LABEL, P, T } from '../ui/labels'
import { agentLabel, defaultAgentOf, plainChoice, useChatAgents } from './agents'
import { AgentMenu, useAgentChoices } from './AgentPicker'

function Row({ projectId, chat, current, active, writable }: { projectId: string; chat: ChatSummary; current: boolean; active: boolean; writable: boolean }) {
  const [menu, setMenu] = useState(false)
  const [editing, setEditing] = useState(false)
  const shown = chatTitle(chat.title)
  const [title, setTitle] = useState(shown)
  const box = useRef<HTMLLIElement>(null)
  const s = useChats.getState()

  useEffect(() => {
    if (!menu) return
    const onDown = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && setMenu(false)
    window.addEventListener('mousedown', onDown)
    return () => window.removeEventListener('mousedown', onDown)
  }, [menu])

  const commit = () => {
    setEditing(false)
    const t = title.trim()
    if (t && t !== shown) void s.rename(projectId, chat.id, t)
    else setTitle(shown)
  }

  return (
    <li ref={box} className="group relative" data-testid="chat-row">
      {editing ? (
        <input
          autoFocus
          aria-label="Chat title"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commit()
            if (e.key === 'Escape') {
              setTitle(shown)
              setEditing(false)
            }
          }}
          className="w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 text-[13px] outline-none"
        />
      ) : (
        <button
          type="button"
          aria-current={current ? 'true' : undefined}
          onClick={() => (chat.liveTerminalId ? useWork.getState().selectTerminal(projectId, chat.liveTerminalId) : void s.openChat(projectId, chat.id))}
          title={chat.liveTerminalId ? L.openInTerminal : undefined}
          data-live-terminal={chat.liveTerminalId ? 'true' : undefined}
          className={`flex w-full items-center gap-2 rounded-lg py-1.5 pr-8 pl-2.5 text-left text-[13px] transition-colors duration-150 ${current ? 'bg-active text-fg' : 'text-fg/85 hover:bg-hover'}`}
        >
          {chat.liveTerminalId && <SquareTerminal className="size-3.5 shrink-0 text-muted" data-testid="chat-terminal-icon" aria-label={L.openInTerminal} />}
          {active && <span className="size-1.5 shrink-0 animate-pulse rounded-full bg-accent" data-testid="answering" aria-label="answering" />}
          <span className="truncate" title={shown}>
            {shown}
          </span>
          {chat.mode === 'full' && (
            <span className="shrink-0 rounded-full border border-line px-1.5 text-[10.5px] text-muted" data-testid="chat-mode-full" title={MODE_FULL_HINT}>
              {MODE_LABEL.full}
            </span>
          )}
        </button>
      )}
      {!editing && writable && (
        <button
          type="button"
          aria-label={`Actions for ${shown}`}
          aria-haspopup="menu"
          aria-expanded={menu}
          onClick={() => setMenu(!menu)}
          className="absolute top-1 right-1 grid size-6 place-items-center rounded-md text-muted opacity-0 group-hover:opacity-100 hover:bg-hover hover:text-fg focus:opacity-100 aria-expanded:opacity-100"
        >
          <MoreHorizontal className="size-3.5" aria-hidden />
        </button>
      )}
      {menu && (
        <div role="menu" className="absolute top-8 right-1 z-20 w-48 rounded-xl border border-line bg-panel p-1 text-[13px] shadow-lg">
          <button
            type="button"
            role="menuitem"
            className="w-full rounded-lg px-2.5 py-1 text-left hover:bg-hover"
            onClick={() => {
              setMenu(false)
              setEditing(true)
            }}
          >
            {L.rename}
          </button>
          <button
            type="button"
            role="menuitem"
            className="w-full rounded-lg px-2.5 py-1 text-left hover:bg-hover"
            onClick={() => {
              setMenu(false)
              void s.archive(projectId, chat.id, !chat.archived)
            }}
          >
            {chat.archived ? 'Back to recent chats' : 'Archive'}
          </button>
          <button
            type="button"
            role="menuitem"
            className="w-full rounded-lg px-2.5 py-1 text-left hover:bg-hover"
            onClick={() => {
              setMenu(false)
              void s.duplicate(projectId, chat.id)
            }}
          >
            Duplicate
          </button>
          {!projectId.startsWith('bot:') && !chat.archived && (
            <button
              type="button"
              role="menuitem"
              disabled={active}
              className="w-full rounded-lg px-2.5 py-1 text-left hover:bg-hover disabled:opacity-45"
              onClick={() => {
                setMenu(false)
                useWork.getState().continueInTerminal(projectId, chat.id, chat.workspace)
              }}
            >
              {L.continueInTerminal}
            </button>
          )}
        </div>
      )}
    </li>
  )
}

export function ChatList({ projectId }: { projectId: string }) {
  const index = useChats((s) => s.indexes[projectId])
  const current = useChats((s) => s.current[projectId])
  const turns = useChats((s) => s.turns)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const archiveDays = useApp((s) => s.settings.chatAutoArchiveDays)
  const [showArchived, setShowArchived] = useState(false)

  const api = useChats((s) => s.api)
  useEffect(() => {
    if (api && !useChats.getState().indexes[projectId]?.loaded) void useChats.getState().loadIndex(projectId)
  }, [projectId, api])

  const { recent, archived } = splitChats(index?.chats ?? [], Date.now(), (id) => !!turns[id], archiveDays)

  // T31c: the plain click uses the area's default agent (when usable), the chevron picks one.
  const [picking, setPicking] = useState(false)
  const defaultAgent = useChatAgents((s) => defaultAgentOf(s.defaults, projectId))
  const choices = useAgentChoices(picking || !!defaultAgent)
  const plain = plainChoice(defaultAgent, choices)

  return (
    <div className="-mx-2">
      <div className="relative mb-2 flex items-center">
        <button
          type="button"
          disabled={!writable}
          title={writable ? (plain.agent === 'claude' ? L.newChat : `${L.newChat} · ${agentLabel(plain.agent)}`) : L.readOnly}
          data-nav
          data-testid="new-chat"
          onClick={() => void useChats.getState().newChat(projectId, plain.agent)}
          className="flex min-w-0 flex-1 items-center gap-2 rounded-lg px-2.5 py-1.5 text-[13px] font-medium text-fg hover:bg-hover disabled:opacity-45"
        >
          <Plus className="size-3.5" aria-hidden />
          {L.newChat}
          {plain.agent !== 'claude' && <span className="truncate text-[12px] font-normal text-muted">· {agentLabel(plain.agent)}</span>}
        </button>
        <button
          type="button"
          disabled={!writable}
          aria-label="New chat with…"
          aria-haspopup="menu"
          aria-expanded={picking}
          data-testid="new-chat-agent"
          onClick={() => setPicking(!picking)}
          className="rounded-lg p-1.5 text-muted hover:bg-hover hover:text-fg disabled:opacity-45"
        >
          <ChevronDown className="size-3.5" aria-hidden />
        </button>
        {picking && (
          <AgentMenu
            label="New chat with"
            choices={choices}
            onPick={(id) => void useChats.getState().newChat(projectId, id)}
            onClose={() => setPicking(false)}
            className="absolute top-full right-0 z-30 mt-1 w-64 rounded-xl border border-line bg-panel p-1.5 text-[13px] text-fg shadow-lg"
          />
        )}
      </div>
      {plain.note && (
        <p className="mb-2 px-2.5 text-[12px] leading-5 text-muted" data-testid="default-agent-note">
          {plain.note}
        </p>
      )}
      {index?.loaded && recent.length === 0 && archived.length === 0 && <p className="px-2.5 text-[13px] leading-5 text-muted">{P.noChatsInArea}</p>}
      <ul aria-label={L.recentChats} className="space-y-0.5">
        {recent.map((c) => (
          <Row key={c.id} projectId={projectId} chat={c} current={c.id === current} active={!!turns[c.id]} writable={writable} />
        ))}
      </ul>
      {archived.length > 0 && (
        <div className="mt-3">
          <button type="button" data-nav aria-expanded={showArchived} onClick={() => setShowArchived(!showArchived)} className="flex items-center gap-1 px-2.5 py-1 text-[12.5px] font-semibold text-muted hover:text-fg">
            <ChevronRight className={`size-3 transition-transform duration-150 ${showArchived ? 'rotate-90' : ''}`} aria-hidden />
            {T.archivedCount(archived.length)}
          </button>
          {showArchived && (
            <ul aria-label={L.archivedChats} className="mt-0.5 space-y-0.5">
              {archived.map((c) => (
                <Row key={c.id} projectId={projectId} chat={c} current={c.id === current} active={false} writable={writable} />
              ))}
            </ul>
          )}
        </div>
      )}
    </div>
  )
}
