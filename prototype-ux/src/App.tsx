import type * as D from './data'
import { useStore } from './store'
import { Sidebar } from './components/Sidebar'
import { ChatView } from './components/ChatView'
import { AttentionView, BotView, JobView, NoteView, TerminalView } from './components/Views'

// Chiave della vista: cambiare scheda Chat/Terminale non rimonta la chat.
function viewKey(v: D.View) {
  switch (v.kind) {
    case 'attention':
      return 'attention'
    case 'chat':
      return `chat:${v.chatId}`
    case 'note':
      return `note:${v.noteId}`
    case 'job':
      return `job:${v.jobId}`
    case 'terminal':
      return `terminal:${v.project}`
    case 'bot':
      return `bot:${v.botId}`
  }
}

export function App() {
  const { view } = useStore()
  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="min-w-0 flex-1 bg-bg">
        <div key={viewKey(view)} className="view-enter h-full">
          {view.kind === 'attention' && <AttentionView />}
          {view.kind === 'chat' && <ChatView chatId={view.chatId} tab={view.tab} />}
          {view.kind === 'note' && <NoteView noteId={view.noteId} />}
          {view.kind === 'job' && <JobView jobId={view.jobId} />}
          {view.kind === 'terminal' && <TerminalView project={view.project} />}
          {view.kind === 'bot' && <BotView botId={view.botId} tab={view.tab} />}
        </div>
      </main>
    </div>
  )
}
