// T18a: a read-only knowledge item in a tab: a bot memory, a chat transcript, a Session summary (read
// by Rust, `knowledge.rs`), or an MCP server (from the agentic map). No editor, no save path: the
// only actions are «Open the chat / Session / bot» and, for an MCP server, «Test connection» after a
// confirmation. A badge says it is read-only.

import { useEffect } from 'react'
import { Lock, Plug, RefreshCw } from 'lucide-react'
import { FinishedText } from '../chat/Markdown'
import type { McpServer, Project } from '../ipc/types'
import { ConfirmButton } from '../shell/ConfirmButton'
import { detailKey, useAgentic } from '../state/agentic'
import { useChats } from '../state/chats'
import { docId, useKnowledge } from '../state/knowledge'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P, T } from '../ui/labels'
import type { TabItem } from './tabs'

const pill = 'flex items-center gap-1.5 rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40'
const KIND_LABEL: Record<TabItem['kind'], string> = { memory: 'Bot memory', chat: L.chat, session: L.session, mcp: 'MCP server' }

function ReadOnlyBadge() {
  return (
    <span data-testid="read-only-badge" title={P.readOnlyItem} className="flex shrink-0 items-center gap-1 rounded-full bg-hover px-2.5 py-0.5 text-[12px] text-muted">
      <Lock className="size-3" aria-hidden /> {L.readOnly}
    </span>
  )
}

function Header({ item, actions }: { item: TabItem; actions?: React.ReactNode }) {
  return (
    <header className="flex min-h-[46px] items-center gap-2 border-b border-line px-4 py-1.5">
      <span className="shrink-0 text-[12.5px] text-muted">{KIND_LABEL[item.kind]}</span>
      <span className="min-w-0 flex-1 truncate text-[13.5px]" title={item.title}>
        {item.title}
      </span>
      <ReadOnlyBadge />
      {actions}
    </header>
  )
}

/** Opens the live thing behind an item. */
function openLink(project: Project, kind: 'chat' | 'session' | 'bot', id: string) {
  if (kind === 'bot') {
    useApp.getState().select({ kind: 'bot', id })
    return
  }
  if (kind === 'session') {
    useWork.getState().openSession(project.id, id)
    return
  }
  void useChats.getState().openChat(project.id, id)
  useWork.getState().setPane(project.id, 'chat')
}

function DocView({ project, item }: { project: Project; item: TabItem }) {
  const k = docId(project.id, item.ref)
  const doc = useKnowledge((s) => s.docs[k])
  const error = useKnowledge((s) => s.docErrors[k] ?? null)
  const api = useApp((s) => s.api)
  useEffect(() => {
    if (api) useKnowledge.getState().setApi(api)
    void useKnowledge.getState().loadDoc(project.id, item.ref)
  }, [api, project.id, item.ref])
  const link = doc?.link
  const linkLabel = link?.kind === 'chat' ? L.openTheChat : link?.kind === 'session' ? L.openTheSession : L.openTheBot
  const actions = (
    <>
      <button type="button" className={pill} title={L.refresh} aria-label={L.refresh} onClick={() => void useKnowledge.getState().loadDoc(project.id, item.ref, true)}>
        <RefreshCw className="size-3.5" aria-hidden />
      </button>
      {link && (
        <button type="button" className={pill} onClick={() => openLink(project, link.kind, link.id)}>
          {linkLabel}
        </button>
      )}
    </>
  )
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="item-view" data-kind={item.kind} data-ref={item.ref}>
      <Header item={item} actions={actions} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-6 pb-24">
          {error && !doc ? (
            <p role="alert" className="text-[14px] text-muted">
              {error}
            </p>
          ) : !doc ? (
            <div className="h-full" aria-busy="true" />
          ) : (
            <>
              <p className="mb-4 text-[12.5px] text-muted">{P.readOnlyItem}</p>
              {/* The item's own text: user data, shown as it is. */}
              <div data-verbatim data-testid="item-text" className="text-[14.5px] leading-7">
                <FinishedText text={doc.text} />
              </div>
              {doc.truncated && <p className="mt-4 text-[12.5px] text-muted">Cut at 2 MB.</p>}
            </>
          )}
        </div>
      </div>
    </div>
  )
}

function McpView({ project, item }: { project: Project; item: TabItem }) {
  const place = project.id
  const serverId = item.ref.slice('mcp:'.length)
  const map = useAgentic((s) => s.maps[place])
  const m: McpServer | undefined = map?.mcp.find((x) => x.id === serverId)
  const probe = useAgentic((s) => s.probes[detailKey(place, serverId)])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useApp((s) => s.api)
  useEffect(() => {
    // Children's effects run before the column's: the store gets the client here too.
    if (!api) return
    useAgentic.getState().setApi(api)
    if (!useAgentic.getState().maps[place]) void useAgentic.getState().load(place)
  }, [api, place])
  const result = probe && probe !== 'running' && !('error' in probe) ? probe : null
  const state = probe === 'running' ? 'testing…' : result ? (result.ok ? 'connected' : 'error') : P.notProbed
  const mono = 'font-mono text-[12.5px] break-all'
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="item-view" data-kind="mcp" data-ref={item.ref}>
      <Header item={item} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[var(--read)] space-y-3 px-8 pt-6 pb-24 text-[14px]">
          {!m ? (
            <p className="text-muted">{map ? 'This MCP server is no longer in the area’s files.' : L.loading}</p>
          ) : (
            <>
              <p className="text-[12.5px] text-muted">{P.mcpLiveSource}</p>
              <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1.5">
                <dt className="text-muted">Transport</dt>
                <dd>{m.transport}</dd>
                <dt className="text-muted">{m.transport === 'stdio' ? 'Command' : 'URL'}</dt>
                <dd className={mono} data-verbatim>
                  {m.command}
                </dd>
                <dt className="text-muted">Source</dt>
                <dd className={mono} data-verbatim>
                  {m.plugin ? `plugin ${m.plugin}` : m.path}
                </dd>
                {m.envKeys.length > 0 && (
                  <>
                    <dt className="text-muted">Variables</dt>
                    <dd>{m.envKeys.join(', ')} (values not shown)</dd>
                  </>
                )}
                <dt className="text-muted">Status</dt>
                <dd data-testid="mcp-status">{state}</dd>
              </dl>
              {result && (
                <p className={`text-[13px] ${result.ok ? '' : 'text-[var(--del-fg)]'}`} data-testid="mcp-result">
                  {result.message}
                  {result.tools.length > 0 && <span className="text-muted"> · {result.tools.join(', ')}</span>}
                </p>
              )}
              {probe && probe !== 'running' && 'error' in probe && <p className="text-[13px] text-[var(--del-fg)]">{probe.error}</p>}
              {m.transport === 'stdio' ? (
                <ConfirmButton
                  label={
                    <>
                      <Plug className="size-3.5" aria-hidden /> {L.testConnection}
                    </>
                  }
                  question={T.tryInAreaFolder(m.command.split(' ')[0])}
                  confirmLabel="Start and test"
                  disabled={probe === 'running' || !writable}
                  onConfirm={() => void useAgentic.getState().probe(place, serverId)}
                  className={pill}
                />
              ) : (
                <p className="text-[12.5px] text-muted">Remote server: no test (Cortex does not use the network).</p>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  )
}

export function ItemView({ project, item }: { project: Project; item: TabItem }) {
  return item.kind === 'mcp' ? <McpView project={project} item={item} /> : <DocView project={project} item={item} />
}
