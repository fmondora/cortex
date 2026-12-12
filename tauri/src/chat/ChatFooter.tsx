// The quiet footer: «folder: <project or Session> · <mode> ▾», with the lock owner.
// The menu changes mode and workspace; Edit on the main folder asks for confirmation, Full (T33) once
// per area.

import { useEffect, useRef, useState } from 'react'
import { ChevronDown, Lock, SquareTerminal } from 'lucide-react'
import type { ChatMode, ChatWorkspace, Conversation, LockOwner } from '../ipc/types'
import { chatModeLabel, L, MODE_LABEL, P } from '../ui/labels'
import { EDIT_CLAUDE_ONLY } from './agents'

export { MODE_LABEL }
const MODE_HINT: Record<ChatMode, string> = {
  readOnly: 'Reads and searches, does not write.',
  plan: 'Proposes a plan, does not write.',
  edit: 'Can edit the files in the folder.',
  full: 'Same tools as a terminal claude: Bash, your MCP servers. Your Claude Code settings decide.',
}

/** T33: the order of the mode menu (Full last: never a default, chosen here only). */
const MODES: ChatMode[] = ['readOnly', 'plan', 'edit', 'full']

/** Lock owner kinds are codes shared with Rust (`chat`, `terminale`, `sessione`): only the rendering is English. */
export function lockKindLabel(kind: string): string {
  return kind === 'terminale' ? 'terminal' : kind === 'sessione' ? 'session' : kind
}

export function folderLabel(conv: Conversation, projectName: string): string {
  return conv.workspace.sessionID ? `Session “${conv.workspace.title ?? 'untitled'}”` : projectName
}

/** T10a: the chat's last turn went through the terminal (captured by the hooks). */
export function lastTurnInTerminal(conv: Conversation): boolean {
  for (let i = conv.messages.length - 1; i >= 0; i--) {
    const m = conv.messages[i]
    if (m.role === 'user' || m.role === 'assistant') return m.via === 'terminal'
  }
  return false
}

export function ChatFooter({
  conv,
  projectName,
  lockedBy,
  disabled,
  workspaces,
  onOpenMenu,
  onMode,
  onWorkspace,
  onContinueInTerminal,
}: {
  conv: Conversation
  projectName: string
  /** Who holds the folder, if not this chat. */
  lockedBy: LockOwner | null
  disabled: boolean
  workspaces: ChatWorkspace[]
  onOpenMenu(): void
  /** `conflict` if confirmation is needed: then the menu asks for it. */
  onMode(mode: ChatMode, confirm: boolean): Promise<boolean>
  onWorkspace(ws: ChatWorkspace): void
  /** T10a: «Continue in terminal»; absent where not possible (bots). */
  onContinueInTerminal?(): void
}) {
  const [open, setOpen] = useState(false)
  const [confirming, setConfirming] = useState<ChatMode | null>(null)
  const box = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [open])

  const pick = async (mode: ChatMode) => {
    const needsConfirm = await onMode(mode, false)
    if (needsConfirm) setConfirming(mode)
    else setOpen(false)
  }

  const sameWs = (a: ChatWorkspace, b: ChatWorkspace) => (a.sessionID ?? '') === (b.sessionID ?? '')

  return (
    <div ref={box} className="relative mx-auto w-full max-w-[var(--read)] px-6 pb-1 text-[12px] text-muted" data-testid="chat-footer">
      {conv.workspaceLost && (
        <p className="mb-1.5 rounded-lg border border-line bg-bubble px-3 py-1.5 text-[12.5px] text-fg">
          This chat's Session was merged or discarded: sending is blocked.{' '}
          <button type="button" className="underline underline-offset-2" onClick={() => onWorkspace({})}>
            Switch to the main folder
          </button>
        </p>
      )}
      <button
        type="button"
        disabled={disabled}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => {
          if (!open) onOpenMenu()
          setOpen(!open)
          setConfirming(null)
        }}
        className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-hover hover:text-fg disabled:opacity-60"
      >
        <span>
          folder: <span className="text-fg">{folderLabel(conv, projectName)}</span> ·{' '}
          <span className={conv.mode === 'full' ? 'font-medium text-fg' : ''} data-testid="chat-mode">
            {chatModeLabel(conv)}
          </span>
        </span>
        <ChevronDown className="size-3" aria-hidden />
      </button>
      {lastTurnInTerminal(conv) && (
        <span className="ml-1" data-testid="last-turn-terminal" title="The terminal permissions were Claude's interactive ones, not Cortex's rules.">
          · last turn: terminal
        </span>
      )}
      {onContinueInTerminal && (
        <button
          type="button"
          disabled={disabled || conv.workspaceLost}
          onClick={onContinueInTerminal}
          className="ml-1 inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-hover hover:text-fg disabled:opacity-60"
          data-testid="continue-in-terminal"
        >
          <SquareTerminal className="size-3" aria-hidden />
          {L.continueInTerminal}
        </button>
      )}
      {lockedBy && (
        <span className="ml-1 inline-flex items-center gap-1" data-testid="lock-owner">
          <Lock className="size-3" aria-hidden />
          read-only: the folder is busy with the {lockKindLabel(lockedBy.kind)} “{lockedBy.title}”
        </span>
      )}
      {open && (
        <div role="menu" className="absolute bottom-7 left-6 z-20 w-[300px] rounded-xl border border-line bg-panel p-1.5 text-[13px] text-fg shadow-lg">
          <p className="px-2 pt-1 pb-0.5 text-[12.5px] font-semibold text-muted">Mode</p>
          {MODES.map((m) => (
            // T31c: another agent reads only (Edit and the rest are Claude Code's).
            <button
              key={m}
              type="button"
              role="menuitemradio"
              aria-checked={conv.mode === m}
              disabled={!!conv.agent && m !== 'readOnly'}
              title={conv.agent && m !== 'readOnly' ? EDIT_CLAUDE_ONLY : undefined}
              onClick={() => void pick(m)}
              className="flex w-full flex-col items-start rounded-lg px-2 py-1 text-left hover:bg-hover disabled:opacity-55 disabled:hover:bg-transparent"
            >
              <span className={conv.mode === m ? 'font-medium' : ''}>{MODE_LABEL[m]}</span>
              <span className="text-[11.5px] text-muted">{conv.agent && m !== 'readOnly' ? EDIT_CLAUDE_ONLY : MODE_HINT[m]}</span>
            </button>
          ))}
          {confirming && (
            <div role="alertdialog" className="m-1 rounded-lg border border-line bg-bubble px-2.5 py-2 text-[12.5px]" data-testid="mode-confirm">
              {confirming === 'full' ? P.fullMainFolderWarning : P.editMainFolderWarning}
              <div className="mt-1.5 flex gap-2">
                <button
                  type="button"
                  className="rounded-full bg-accent px-2.5 py-0.5 text-on-accent"
                  onClick={() => {
                    void onMode(confirming, true).then(() => setOpen(false))
                  }}
                >
                  Confirm
                </button>
                <button type="button" className="rounded-full px-2.5 py-0.5 text-muted hover:text-fg" onClick={() => setConfirming(null)}>
                  {L.cancel}
                </button>
              </div>
            </div>
          )}
          <p className="px-2 pt-2 pb-0.5 text-[12.5px] font-semibold text-muted">Folder</p>
          {workspaces.map((ws) => (
            <button
              key={ws.sessionID ?? 'main'}
              type="button"
              role="menuitemradio"
              aria-checked={sameWs(ws, conv.workspace)}
              onClick={() => {
                onWorkspace(ws)
                setOpen(false)
              }}
              className="flex w-full rounded-lg px-2 py-1 text-left hover:bg-hover"
            >
              <span className={sameWs(ws, conv.workspace) ? 'font-medium' : ''}>{ws.sessionID ? `Session “${ws.title ?? ''}”` : `${projectName} (main)`}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
