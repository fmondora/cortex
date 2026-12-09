// T18a: a read-only knowledge item in a tab: a bot memory, a chat transcript, a Session summary (read
// by Rust, `knowledge.rs`), or an MCP server (from the agentic map). No editor, no save path: the
// only actions are «Open the chat / Session / bot» and, for an MCP server, «Test connection» after a
// confirmation. A badge says it is read-only. T18b: an MCP server comes from the registry; one added in
// Cortex can be edited, attached to areas and removed (its secrets stay masked), and shows its calls.
// T19a: a snapshot (an MCP test result, an Ask answer) shows what was seen, when and from where;
// Refresh re-runs the test (after the same confirmation) or asks the question again (a new turn).

import { useEffect, useRef, useState } from 'react'
import { Lock, PanelTop, Pencil, Plug, RefreshCw } from 'lucide-react'
import { FinishedText } from '../chat/Markdown'
import type { CortexError, EnvRowView, McpEntry, Project } from '../ipc/types'
import { AddMcpSheet } from '../mcp/AddMcpSheet'
import { McpCalls } from '../mcp/McpCalls'
import { derivedServer, mcpRef, useMcpState } from '../mcp/entry'
import { ConfirmButton } from '../shell/ConfirmButton'
import { useAgentic } from '../state/agentic'
import { useChats } from '../state/chats'
import { docId, useKnowledge } from '../state/knowledge'
import { useMcp } from '../state/mcp'
import { snapshotIdOf, snapshotItem, useSnapshots } from '../state/snapshots'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P, T } from '../ui/labels'
import { AskView } from './AskView'
import { dataUrl, pathOfRef } from '../chat/attachments'
import { linesOf, renderedLine, selectInElement, useJump } from './jump'
import type { TabItem } from './tabs'

const pill = 'flex items-center gap-1.5 rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40'
const KIND_LABEL: Record<TabItem['kind'], string> = { memory: 'Bot memory', chat: L.chat, session: L.session, mcp: 'MCP server', ask: L.ask, mcpResult: L.mcpResult, askAnswer: L.askAnswer, attachment: L.attachment }

function ReadOnlyBadge() {
  return (
    <span data-testid="read-only-badge" title={P.readOnlyItem} className="flex shrink-0 items-center gap-1 rounded-full bg-hover px-2.5 py-0.5 text-[12px] text-muted">
      <Lock className="size-3" aria-hidden /> {L.readOnly}
    </span>
  )
}

function Header({ item, actions, readOnly = true, meta }: { item: TabItem; actions?: React.ReactNode; readOnly?: boolean; meta?: React.ReactNode }) {
  return (
    <header className="flex min-h-[46px] items-center gap-2 border-b border-line px-4 py-1.5">
      <span className="shrink-0 text-[12.5px] text-muted">{KIND_LABEL[item.kind]}</span>
      <span className="min-w-0 flex-1 truncate text-[13.5px]" title={item.title}>
        {item.title}
      </span>
      {meta}
      {readOnly && <ReadOnlyBadge />}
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
  // T18c: opened from a search result: the first match selected and in view.
  const textRef = useRef<HTMLDivElement>(null)
  const target = useJump((s) => s.targets[k])
  // T18d: opened from a citation: the cited lines, as written, above the rendered text.
  const [cited, setCited] = useState<{ from: number; to: number; lines: string[] } | null>(null)
  useEffect(() => {
    if (!target || !doc || !textRef.current) return
    if (target.term && selectInElement(textRef.current, target.term)) textRef.current.dataset.jumped = 'true'
    else if (target.line) {
      const from = target.line
      const to = Math.max(from, target.toLine ?? from)
      const lines = linesOf(doc.text, from, to)
      setCited(lines.length ? { from, to, lines } : null)
      const first = lines.map(renderedLine).find((l) => l.trim().length >= 3)
      if (first && selectInElement(textRef.current, first)) textRef.current.dataset.jumped = 'true'
    }
    useJump.getState().done(k, target.seq)
  }, [k, target, doc])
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
              {cited && (
                <figure data-testid="cited-lines" className="mb-5 rounded-lg border border-[color-mix(in_oklab,var(--accent)_40%,transparent)] bg-[color-mix(in_oklab,var(--accent)_7%,transparent)] px-3 py-2">
                  <figcaption className="mb-1 text-[12px] text-muted">{T.citedLines(cited.from, cited.to)}</figcaption>
                  <pre data-verbatim className="overflow-x-auto font-mono text-[12.5px] leading-5 whitespace-pre-wrap">
                    {cited.lines.join('\n')}
                  </pre>
                </figure>
              )}
              {/* The item's own text: user data, shown as it is. */}
              <div ref={textRef} data-verbatim data-testid="item-text" className="text-[14.5px] leading-7">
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

function EnvRows({ rows }: { rows: EnvRowView[] }) {
  return (
    <ul className="space-y-0.5">
      {rows.map((r) => (
        <li key={r.key} className="font-mono text-[12.5px] break-all" data-testid="mcp-env-row" data-kind={r.kind}>
          <span data-verbatim>{r.key}</span>
          {r.kind === 'plain' ? (
            <span data-verbatim> = {r.value}</span>
          ) : (
            <span className="font-sans text-muted" data-testid={r.kind === 'secret' ? 'secret-masked' : undefined}>
              {' '}
              = •••••• {r.kind === 'secret' ? '(secret)' : '(value not shown)'}
            </span>
          )}
        </li>
      ))}
    </ul>
  )
}

function McpView({ project, item }: { project: Project; item: TabItem }) {
  const place = project.id
  const registry = useMcp((s) => s.registries[place])
  const m: McpEntry | undefined = registry?.entries.find((e) => mcpRef(e) === item.ref)
  const { pr, result, state } = useMcpState(place, m)
  const areas = useApp((s) => s.boot?.projects.projects ?? [])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useApp((s) => s.api)
  const [editing, setEditing] = useState(false)
  const [actionError, setActionError] = useState<string | null>(null)
  useEffect(() => {
    // Children's effects run before the column's: the stores get the client here too.
    if (!api) return
    useAgentic.getState().setApi(api)
    useMcp.getState().setApi(api)
    useSnapshots.getState().setApi(api)
    if (!useMcp.getState().registries[place]) void useMcp.getState().load(place)
  }, [api, place])
  const mono = 'font-mono text-[12.5px] break-all'
  const added = m?.source === 'added'
  const launch = m ? (m.transport === 'stdio' ? [m.command, ...m.args].join(' ') : m.url) : ''
  const test = () => {
    if (!m) return
    if (!added && m.transport === 'stdio') void useAgentic.getState().probe(place, derivedServer(m))
    else void useMcp.getState().test(place, m.id)
  }
  const act = (f: () => Promise<void>) => void f().then(() => setActionError(null), (e: unknown) => setActionError((e as CortexError)?.message ?? String(e)))
  const actions = added && m && (
    <>
      <button type="button" className={pill} disabled={!writable} onClick={() => setEditing(true)}>
        <Pencil className="size-3.5" aria-hidden /> {L.editMcp}
      </button>
      <ConfirmButton label={L.remove} question={P.removeMcpQuestion} confirmLabel={L.remove} danger disabled={!writable} onConfirm={() => act(() => useMcp.getState().remove(m))} className={pill} />
    </>
  )
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="item-view" data-kind="mcp" data-ref={item.ref}>
      <Header item={item} actions={actions || undefined} readOnly={!added} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[var(--read)] space-y-3 px-8 pt-6 pb-24 text-[14px]">
          {!m ? (
            <p className="text-muted">{registry ? 'This MCP server is no longer in the area.' : L.loading}</p>
          ) : (
            <>
              <p className="text-[12.5px] text-muted" title={added ? P.mcpAddedDetail : undefined} data-testid="mcp-source-note">
                {added ? P.mcpAddedSource : P.mcpLiveSource}
              </p>
              <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1.5">
                <dt className="text-muted">{L.transport}</dt>
                <dd>{m.transport}</dd>
                <dt className="text-muted">{m.transport === 'stdio' ? L.command : 'URL'}</dt>
                <dd className={mono} data-verbatim>
                  {launch}
                </dd>
                <dt className="text-muted">Source</dt>
                <dd className={mono} data-verbatim>
                  {added ? 'added in Cortex' : m.plugin ? `plugin ${m.plugin}` : m.path}
                </dd>
                {m.env.length > 0 && (
                  <>
                    <dt className="text-muted">{L.variables}</dt>
                    <dd>
                      <EnvRows rows={m.env} />
                    </dd>
                  </>
                )}
                {m.headers.length > 0 && (
                  <>
                    <dt className="text-muted">{L.headers}</dt>
                    <dd>
                      <EnvRows rows={m.headers} />
                    </dd>
                  </>
                )}
                {added && (
                  <>
                    <dt className="text-muted">{L.areasOfMcp}</dt>
                    <dd className="space-y-0.5">
                      {areas.map((a) => (
                        <label key={a.id} className={`flex items-center gap-2 text-[13px] ${a.missing ? 'text-muted' : ''}`} data-missing={a.missing ? 'true' : undefined}>
                          {/* T21d (I15 B9): a missing area cannot be picked; one already attached can be taken off. */}
                          <input type="checkbox" aria-label={`Show in ${a.name}`} checked={m.areas.includes(a.id)} disabled={!writable || (a.missing && !m.areas.includes(a.id))} onChange={(e) => act(() => useMcp.getState().attach(m, a.id, e.target.checked))} />
                          <span data-verbatim>{a.name}</span>
                          {a.missing && <span className="text-[12px]" data-testid="folder-not-found">· {P.folderNotFound}</span>}
                        </label>
                      ))}
                    </dd>
                  </>
                )}
                <dt className="text-muted">Status</dt>
                <dd data-testid="mcp-status">{state}</dd>
                {m.tools && m.tools.length > 0 && (
                  <>
                    <dt className="text-muted">Tools</dt>
                    <dd className={mono} data-verbatim data-testid="mcp-tools">
                      {m.tools.map((t) => (m.readOnlyTools?.includes(t) ? `${t} (read-only)` : t)).join(', ')}
                    </dd>
                  </>
                )}
              </dl>
              {result && (
                <p className={`flex flex-wrap items-center gap-2 text-[13px] ${result.ok ? '' : 'text-[var(--del-fg)]'}`} data-testid="mcp-result">
                  <span>
                    {result.message}
                    {result.tools.length > 0 && <span className="text-muted"> · {result.tools.join(', ')}</span>}
                  </span>
                  {/* T19a: the result as a read-only snapshot in its own tab (to put beside a note). */}
                  <button
                    type="button"
                    className={pill}
                    disabled={!writable}
                    onClick={() =>
                      act(async () => {
                        const snap = await useSnapshots.getState().takeMcp(place, { id: m.id, name: m.name }, result)
                        useFiles.getState().openItem(place, snapshotItem(snap), { newTab: true })
                      })
                    }
                  >
                    <PanelTop className="size-3.5" aria-hidden /> {L.openInTab}
                  </button>
                </p>
              )}
              {pr && pr !== 'running' && 'error' in pr && <p className="text-[13px] text-[var(--del-fg)]">{pr.error}</p>}
              {actionError && (
                <p role="alert" className="text-[13px] text-[var(--del-fg)]">
                  {actionError}
                </p>
              )}
              <ConfirmButton
                label={
                  <>
                    <Plug className="size-3.5" aria-hidden /> {L.testConnection}
                  </>
                }
                question={m.transport === 'stdio' ? T.tryInAreaFolder(m.command.split(' ')[0]) : T.connectToTest(m.url)}
                confirmLabel={m.transport === 'stdio' ? 'Start and test' : 'Connect and test'}
                disabled={pr === 'running' || !writable}
                onConfirm={test}
                className={pill}
              />
              <McpCalls filter={{ entryId: m.id }} />
            </>
          )}
        </div>
      </div>
      {editing && m && <AddMcpSheet projectId={place} entry={m} onClose={() => setEditing(false)} />}
    </div>
  )
}

/** «Dec 7, 10:04» in the local time. */
const fmtWhen = (iso: string) => {
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
}

/** T19a: a read-only snapshot, its time and source in the header, and Refresh. */
function SnapshotView({ project, item }: { project: Project; item: TabItem }) {
  const pid = project.id
  const id = snapshotIdOf(item.ref) ?? ''
  const snap = useSnapshots((s) => s.items[id])
  const error = useSnapshots((s) => s.errors[id] ?? null)
  const busy = useSnapshots((s) => !!s.busy[id])
  const api = useApp((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const entry = useMcp((s) => (snap?.mcp ? s.registries[pid]?.entries.find((e) => e.id === snap.mcp!.entryId) : undefined))
  useEffect(() => {
    if (!api) return
    useSnapshots.getState().setApi(api)
    useMcp.getState().setApi(api)
    void useSnapshots.getState().load(pid, id)
  }, [api, pid, id])
  useEffect(() => {
    if (api && snap?.kind === 'mcpResult' && !useMcp.getState().registries[pid]) void useMcp.getState().load(pid)
  }, [api, pid, snap?.kind])
  const refresh = () => void useSnapshots.getState().refresh(pid, id)
  const canRefresh = !!snap && writable && !busy && !project.missing
  const refreshLabel = (
    <>
      <RefreshCw className={`size-3.5 ${busy ? 'animate-spin' : ''}`} aria-hidden /> {L.refresh}
    </>
  )
  const actions = !snap ? null : snap.kind === 'mcpResult' ? (
    // The same confirmation as «Test connection»: it starts the server (or connects to it) again.
    <ConfirmButton
      label={refreshLabel}
      question={entry ? (entry.transport === 'stdio' ? T.tryInAreaFolder(entry.command.split(' ')[0]) : T.connectToTest(entry.url)) : T.tryInAreaFolder(snap.source)}
      confirmLabel={entry?.transport === 'stdio' || !entry ? 'Start and test' : 'Connect and test'}
      disabled={!canRefresh}
      onConfirm={refresh}
      className={pill}
    />
  ) : (
    <button type="button" className={pill} disabled={!canRefresh} title={P.askRefreshHint} onClick={refresh}>
      {refreshLabel}
    </button>
  )
  const meta = snap && (
    <span className="shrink-0 truncate text-[12px] text-muted" data-testid="snapshot-meta" data-taken={snap.takenAt} data-source={snap.source}>
      {T.takenFrom(fmtWhen(snap.takenAt), snap.source)}
    </span>
  )
  const m = snap?.mcp
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="item-view" data-kind={item.kind} data-ref={item.ref}>
      <Header item={snap ? { ...item, title: snap.title } : item} actions={actions} meta={meta} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[var(--read)] space-y-3 px-8 pt-6 pb-24 text-[14px]">
          {error && (
            <p role="alert" className="text-[13px] text-[var(--del-fg)]">
              {snap ? error : P.snapshotGone}
            </p>
          )}
          {!snap ? (
            !error && <div className="h-full" aria-busy="true" />
          ) : (
            <>
              <p className="text-[12.5px] text-muted">{snap.kind === 'askAnswer' ? `${P.snapshotReadOnly} ${P.askRefreshHint}` : P.snapshotReadOnly}</p>
              {m && (
                <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1.5" data-testid="snapshot-mcp">
                  <dt className="text-muted">Status</dt>
                  <dd data-testid="snapshot-status">{m.ok ? 'connected' : 'error'}</dd>
                  <dt className="text-muted">Message</dt>
                  <dd data-verbatim>{m.message}</dd>
                  {m.serverName && (
                    <>
                      <dt className="text-muted">Server</dt>
                      <dd data-verbatim>{m.serverName}</dd>
                    </>
                  )}
                  <dt className="text-muted">Tools</dt>
                  <dd className="font-mono text-[12.5px] break-all" data-verbatim data-testid="snapshot-tools">
                    {m.tools.map((t) => (m.readOnlyTools.includes(t) ? `${t} (read-only)` : t)).join(', ') || '—'}
                  </dd>
                </dl>
              )}
              {snap.ask && (
                <>
                  <blockquote className="border-l-2 border-line pl-3 text-[14px] text-muted" data-verbatim data-testid="snapshot-question">
                    {snap.ask.question}
                  </blockquote>
                  <div data-verbatim data-testid="snapshot-answer" className="text-[14.5px] leading-7">
                    <FinishedText text={snap.ask.answer} />
                  </div>
                </>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  )
}

/** T22f: a chat attachment, read-only: Markdown rendered, other text as it is, an image drawn. Bytes from
 *  the local copy (`read_attachment`); a copy that is gone says so. */
function AttachmentView({ item }: { item: TabItem }) {
  const api = useApp((s) => s.api)
  const path = pathOfRef(item.ref) ?? ''
  const [state, setState] = useState<{ text?: string; url?: string; error?: string } | null>(null)
  useEffect(() => {
    if (!api || !path) return
    let live = true
    api.readAttachment(path).then(
      (bytes) => {
        if (!live) return
        const mime = attachmentMime(item.title)
        if (mime.startsWith('image/')) setState({ url: dataUrl(bytes, mime) })
        else setState({ text: new TextDecoder().decode(bytes) })
      },
      () => live && setState({ error: P.fileGone }),
    )
    return () => {
      live = false
    }
  }, [api, path, item.title])
  const md = /\.(md|markdown)$/i.test(item.title)
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="item-view" data-kind="attachment" data-ref={item.ref}>
      <Header item={item} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-6 pb-24">
          {state?.error ? (
            <p role="alert" className="text-[14px] text-muted" data-testid="attachment-gone">
              {state.error}
            </p>
          ) : state?.url ? (
            <img src={state.url} alt={item.title} className="max-w-full rounded-xl" />
          ) : state?.text !== undefined ? (
            md ? (
              <div className="text-[14.5px] leading-7" data-testid="attachment-text">
                <FinishedText text={state.text} />
              </div>
            ) : (
              <pre className="font-mono text-[12.5px] whitespace-pre-wrap" data-testid="attachment-text">
                {state.text}
              </pre>
            )
          ) : (
            <div className="h-full" aria-busy="true" />
          )}
        </div>
      </div>
    </div>
  )
}

const attachmentMime = (name: string) => (/\.png$/i.test(name) ? 'image/png' : /\.jpe?g$/i.test(name) ? 'image/jpeg' : /\.gif$/i.test(name) ? 'image/gif' : /\.webp$/i.test(name) ? 'image/webp' : 'text/plain')

export function ItemView({ project, item }: { project: Project; item: TabItem }) {
  if (item.kind === 'attachment') return <AttachmentView item={item} />
  if (item.kind === 'mcpResult' || item.kind === 'askAnswer') return <SnapshotView project={project} item={item} />
  if (item.kind === 'ask') return <AskView project={project} />
  return item.kind === 'mcp' ? <McpView project={project} item={item} /> : <DocView project={project} item={item} />
}
