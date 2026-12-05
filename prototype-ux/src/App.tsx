import { useEffect } from 'react'
import { AgentsView, RunningView } from './components/Agentic'
import type * as D from './data'
import { useStore } from './store'
import { Sidebar } from './components/Sidebar'
import { Rail, Side2 } from './components/TwoColumns'
import { ChatView } from './components/ChatView'
import { FilesBrowser, FileView, QuickOpen } from './components/Files'
import { AttentionView, JobView, TerminalView } from './components/Views'
import { AllBotsView } from './components/BotSpace'
import { NewBotSheet } from './components/Bots'

// Chiave della vista: cambiare scheda Chat/Terminale o aprire uno split non rimonta la chat.
function viewKey(v: D.View) {
  switch (v.kind) {
    case 'attention':
      return 'attention'
    case 'chat':
      return `chat:${v.chatId}`
    case 'files':
      return `files:${v.project}`
    case 'file':
      return `file:${v.project}:${v.path}`
    case 'job':
      return `job:${v.jobId}`
    case 'terminal':
      return `terminal:${v.project}`
    case 'bots':
      return 'bots'
    case 'agents':
      return `agents:${v.project}:${JSON.stringify(v.page ?? {})}`
    case 'running':
      return 'running'
  }
}

export function App() {
  const { view, chats, layout, toggleSide2, newBotOpen } = useStore()
  const chatProject = view.kind === 'chat' ? chats.find((c) => c.id === view.chatId)?.project : undefined

  // ⌘B (o Ctrl+B) apre e chiude la seconda barra, anche mentre si scrive.
  useEffect(() => {
    if (layout !== 'two') return
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'b') {
        e.preventDefault()
        toggleSide2()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [layout, toggleSide2])

  return (
    <div className="flex h-full">
      {layout === 'one' ? (
        <Sidebar />
      ) : (
        <>
          <Rail />
          <Side2 />
        </>
      )}
      <main className="min-w-0 flex-1 bg-bg">
        <div key={viewKey(view)} className="view-enter h-full">
          {view.kind === 'attention' && <AttentionView />}
          {view.kind === 'chat' && (
            // Stessa struttura con o senza split: la chat resta montata e lo streaming non si interrompe.
            <div className="flex h-full">
              <div className="min-w-0 flex-1">
                <ChatView chatId={view.chatId} tab={view.tab} side={view.side} />
              </div>
              {view.side && chatProject && (
                <section
                  key={view.side}
                  aria-label="File accanto alla chat"
                  className="split-enter w-[min(50%,780px)] shrink-0 border-l border-line"
                >
                  <FileView project={chatProject} path={view.side} embedded />
                </section>
              )}
            </div>
          )}
          {view.kind === 'files' && <FilesBrowser project={view.project} dir={view.dir} />}
          {view.kind === 'file' && <FileView project={view.project} path={view.path} />}
          {view.kind === 'job' && <JobView jobId={view.jobId} />}
          {view.kind === 'terminal' && <TerminalView project={view.project} />}
          {view.kind === 'bots' && <AllBotsView />}
          {view.kind === 'agents' && <AgentsView project={view.project} page={view.page} />}
          {view.kind === 'running' && <RunningView />}
        </div>
      </main>
      <QuickOpen />
      {newBotOpen && <NewBotSheet />}
    </div>
  )
}
