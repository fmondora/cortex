// T18d: Knowledge › Ask, a tab of the area's Knowledge pane. A chat over what the area knows: the agent
// has only `cortex_search` and `cortex_read` on this area (Rust: `ask.rs`), and answers with numbered
// citations that open the cited item at the cited lines (`cite.ts`). Ask chats are area chats with
// `kind: "ask"`: they stay out of the Chat list and are reopened here, from «Earlier questions».
// T19a: the last answer can go into its own tab as a read-only snapshot (to keep it beside a note).
// T21d (I15 B4): an Ask chat is titled from its first question (header, «Earlier questions», the
// Knowledge history), older ones on display; the field invites a question about the area.

import { useEffect, useMemo, useState } from 'react'
import { PanelTop, Plus, Sparkles } from 'lucide-react'
import { Composer, type ComposerAttach } from '../chat/Composer'
import { MessageList } from '../chat/MessageList'
import { toItems, type MessageActions } from '../chat/Messages'
import type { Project } from '../ipc/types'
import { askTitle, useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { askAnswerOf, snapshotItem, useSnapshots } from '../state/snapshots'
import { useApp } from '../state/store'
import { chatTitle, L, P } from '../ui/labels'

const pill = 'flex items-center gap-1.5 rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40'
const NONE: never[] = []
/** T22f: Ask has no `Read` (its agent only searches the area's knowledge): 📎 shows off, with why. */
const ASK_ATTACH: ComposerAttach = { pending: NONE, disabledReason: P.attachAsk, error: null, onPick: () => undefined, onPasteFiles: async () => true, onPasteImage: () => undefined, onPasteRefused: () => undefined, onRemove: () => undefined }

export function AskView({ project }: { project: Project }) {
  const pid = project.id
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useChats((s) => s.api)
  const asks = useChats((s) => s.asks[pid] ?? NONE)
  const chatId = useChats((s) => s.askCurrent[pid] ?? null)
  const conv = useChats((s) => (chatId ? s.convs[chatId] : undefined))
  const turn = useChats((s) => (chatId ? s.turns[chatId] : undefined))
  const error = useChats((s) => (chatId ? s.errors[chatId] : null) ?? s.errors[`ask:${pid}`] ?? null)
  const [draft, setDraft] = useState('')
  const [sentAt, setSentAt] = useState(0)

  useEffect(() => {
    if (api && !useChats.getState().indexes[pid]?.loaded) void useChats.getState().loadIndex(pid)
  }, [api, pid])

  const actions = useMemo<MessageActions>(
    () => ({
      retry: () => chatId && void useChats.getState().retry(pid, chatId),
      restart: () => chatId && void useChats.getState().restartWithSummary(pid, chatId),
      allow: () => undefined,
      dismiss: (noticeId) => chatId && void useChats.getState().dismiss(pid, chatId, noticeId),
      suggestions: () => Promise.resolve([]),
      mainFolder: true,
    }),
    [pid, chatId],
  )
  const items = useMemo(() => (conv ? toItems(conv.messages) : []), [conv])
  const last = conv?.messages[conv.messages.length - 1]
  const version = `${conv?.messages.length ?? 0}:${last?.id ?? ''}:${last?.text.length ?? 0}:${last?.status ?? ''}`
  const running = !!turn
  const answer = !running && chatId && conv ? askAnswerOf(chatId) : null
  const [snapError, setSnapError] = useState<string | null>(null)
  const openAnswer = async () => {
    if (!chatId || !answer) return
    const sn = useSnapshots.getState()
    if (!sn.api && api) sn.setApi(api)
    try {
      const snap = await useSnapshots.getState().takeAsk(pid, chatId, answer.question, answer.answer)
      setSnapError(null)
      useFiles.getState().openItem(pid, snapshotItem(snap), { newTab: true })
    } catch (e) {
      setSnapError((e as { message?: string })?.message ?? String(e))
    }
  }

  let disabledReason: string | undefined
  if (!writable) disabledReason = 'Read-only: you can read the answers, not ask.'
  else if (project.missing) disabledReason = P.areaFolderGone

  const send = async (text: string) => {
    const s = useChats.getState()
    const id = chatId ?? (await s.newAsk(pid))
    if (!id) return
    setSentAt(Date.now())
    setDraft('')
    void useChats.getState().send(pid, id, text)
  }

  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="ask-view" data-chat={chatId ?? ''}>
      <header className="flex min-h-[46px] items-center gap-2 border-b border-line px-4 py-1.5">
        <span className="shrink-0 text-[12.5px] text-muted">{L.ask}</span>
        <span className="min-w-0 flex-1 truncate text-[13.5px]" data-verbatim>
          {conv ? chatTitle(askTitle(conv.title, conv.messages)) : project.name}
        </span>
        {asks.length > 0 && (
          <select
            aria-label={L.earlierQuestions}
            className="max-w-[220px] truncate rounded-full border border-line bg-panel px-2 py-1 text-[12.5px]"
            value={chatId ?? ''}
            onChange={(e) => void useChats.getState().openAsk(pid, e.target.value || null)}
          >
            <option value="">{L.earlierQuestions}</option>
            {asks.map((a) => (
              <option key={a.id} value={a.id}>
                {chatTitle(a.id === chatId && conv ? askTitle(conv.title, conv.messages) : a.title)}
              </option>
            ))}
          </select>
        )}
        {answer && (
          <button type="button" className={pill} disabled={!writable} onClick={() => void openAnswer()} data-testid="ask-open-in-tab">
            <PanelTop className="size-3.5" aria-hidden /> {L.openInTab}
          </button>
        )}
        <button type="button" className={pill} disabled={!chatId} onClick={() => void useChats.getState().openAsk(pid, null)}>
          <Plus className="size-3.5" aria-hidden /> {L.newQuestion}
        </button>
      </header>
      {!chatId || !conv ? (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-10">
            <p className="flex items-center gap-2 text-[17px] font-semibold tracking-tight">
              <Sparkles className="size-4 text-accent" aria-hidden /> {L.askTheArea}
            </p>
            <p className="mt-2 text-[14px] leading-6 text-muted">{P.askIntro}</p>
            <p className="mt-1 text-[12.5px] text-muted">{P.askTools}</p>
          </div>
        </div>
      ) : (
        <MessageList key={chatId} items={items} version={version} busy={running} actions={actions} sentAt={sentAt} />
      )}
      {(error || snapError) && (
        <p role="alert" className="mx-auto mb-1.5 w-full max-w-[var(--read)] px-6 text-[12.5px] text-fg">
          {error ?? snapError}
        </p>
      )}
      <Composer value={draft} onChange={setDraft} onSend={(t) => void send(t)} onStop={() => chatId && useChats.getState().stop(chatId)} running={running} disabled={!!disabledReason} disabledReason={disabledReason} placeholder={P.askPlaceholder} attach={ASK_ATTACH} />
    </div>
  )
}
