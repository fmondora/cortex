import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Check, ChevronDown } from 'lucide-react'
import * as D from '../data'
import { projectFiles } from '../files'
import { useStore } from '../store'
import { Conversation } from './Conversation'
import { TerminalMock } from './TerminalMock'
import { PageHeader, Segmented } from './ui'

export function ChatView({ chatId, tab, side }: { chatId: string; tab?: 'chat' | 'terminal'; side?: string }) {
  const s = useStore()
  const chat = s.chats.find((c) => c.id === chatId)
  const project = chat?.project ?? ''
  const { go, notes, recentFiles } = s

  // I file del progetto per «@»: prima i recenti.
  const mentions = useMemo(() => {
    const all = projectFiles(project, notes)
    const rec = (recentFiles[project] ?? []).map((p) => all.find((e) => e.path === p)).filter((e) => !!e)
    return [...rec, ...all.filter((e) => !rec.includes(e))]
  }, [project, notes, recentFiles])
  const openBeside = useCallback((path: string) => go({ kind: 'chat', chatId, tab, side: path }), [go, chatId, tab])

  if (!chat) return null
  const tabsOn = s.terminalMode === 'tab'
  const active = tabsOn ? (tab ?? 'chat') : 'chat'

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={
          <>
            {chat.project} <span className="px-1 opacity-60">/</span>{' '}
            <span key={chat.title} className="fade-in text-fg">
              {chat.title}
            </span>
          </>
        }
        center={
          <div
            inert={!tabsOn}
            className={`transition-[opacity,transform] duration-200 ${tabsOn ? 'opacity-100' : 'pointer-events-none -translate-y-1 opacity-0'}`}
          >
            <Segmented<'chat' | 'terminal'>
              label="Vista"
              size="sm"
              value={active}
              options={[
                { value: 'chat', label: 'Chat' },
                { value: 'terminal', label: 'Terminale' },
              ]}
              onChange={(t) => s.go({ kind: 'chat', chatId, tab: t, side })}
            />
          </div>
        }
      />
      <div className="relative min-h-0 flex-1">
        {/* Entrambe montate: cambiare scheda non interrompe lo streaming. */}
        <div className={`absolute inset-0 ${active === 'chat' ? '' : 'hidden'}`}>
          <Conversation
            key={chatId}
            convKey={chatId}
            replies={D.chatReplies}
            footer={<FolderMenu project={chat.project} />}
            onUserMessage={(text) => s.touchChat(chatId, text)}
            mentions={mentions}
            onOpenMention={openBeside}
          />
        </div>
        {active === 'terminal' && (
          <div className="view-enter absolute inset-0">
            <TerminalMock project={chat.project} />
          </div>
        )}
      </div>
    </div>
  )
}

const MODES = ['sola lettura', 'modifica', 'worktree: prova-lorem'] as const

function FolderMenu({ project }: { project: string }) {
  const [mode, setMode] = useState<(typeof MODES)[number]>('sola lettura')
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    document.addEventListener('mousedown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])

  return (
    <div ref={ref} className="relative flex justify-center">
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="flex items-center gap-1 rounded-lg px-2 py-0.5 text-[12.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
      >
        cartella: {project} · {mode}
        <ChevronDown className={`size-3 transition-transform duration-150 ${open ? 'rotate-180' : ''}`} aria-hidden />
      </button>
      <div
        role="menu"
        inert={!open}
        className={`absolute bottom-full mb-2 w-60 origin-bottom rounded-2xl border border-line bg-panel p-1.5 shadow-lg transition-[opacity,transform] duration-150 ${
          open ? 'scale-100 opacity-100' : 'pointer-events-none scale-95 opacity-0'
        }`}
      >
        {MODES.map((m) => (
          <button
            key={m}
            type="button"
            role="menuitemradio"
            aria-checked={m === mode}
            onClick={() => {
              setMode(m)
              setOpen(false)
            }}
            className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-[13.5px] hover:bg-hover"
          >
            {m}
            {m === mode && <Check className="size-3.5 text-accent" aria-hidden />}
          </button>
        ))}
      </div>
    </div>
  )
}
