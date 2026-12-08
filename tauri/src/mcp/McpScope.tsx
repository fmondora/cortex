// T18b (I13): which MCP servers an agent gets. «Own» = those that came with it (a plugin's, approved at
// install: they can only be switched off); «Granted» = the area's registry servers, each with a switch
// and a «read-only» box (only tools with `readOnlyHint` pass). A switch changes this agent only.
// T21d (I15 B9): a server whose areas (among the agent's) all have a missing folder cannot be switched
// on, with «Folder not found»; one already on can still be switched off.

import { useEffect } from 'react'
import type { McpScopeRow } from '../ipc/types'
import { useApp } from '../state/store'
import { useMcp } from '../state/mcp'
import { L, P } from '../ui/labels'

const sub = (r: McpScopeRow) => `${r.entry.source} · ${r.entry.transport}`

export function McpScope({ agentKey }: { agentKey: string }) {
  const api = useApp((s) => s.api)
  const view = useMcp((s) => s.scopes[agentKey])
  const projects = useApp((s) => s.boot?.projects.projects)
  const error = useMcp((s) => s.scopeErrors[agentKey] ?? null)
  useEffect(() => {
    if (!api) return
    useMcp.getState().setApi(api)
    void useMcp.getState().loadScope(agentKey)
  }, [api, agentKey])
  if (!view) return error ? <p role="alert" className="text-[12.5px] text-muted">{error}</p> : <p className="text-[12.5px] text-muted">{L.loading}</p>
  const disabled = !view.writable
  const gone = new Set((projects ?? []).filter((p) => p.missing).map((p) => p.id.toUpperCase()))
  const mine = view.areas.map((a) => a.toUpperCase())
  // An added server counts in the agent's areas it is attached to; a repo server lives in one area.
  const areasOf = (r: McpScopeRow) => (r.entry.areas.length ? r.entry.areas.map((a) => a.toUpperCase()).filter((a) => mine.includes(a)) : mine)
  const folderGone = (r: McpScopeRow) => {
    const a = areasOf(r)
    return a.length > 0 && a.every((x) => gone.has(x))
  }
  return (
    <div data-testid="mcp-scope" data-agent={agentKey} className="space-y-2 text-[13px]">
      {view.applies && <p className="text-[12px] leading-5 text-muted">{view.applies}</p>}
      {!view.recorded && <p className="text-[12px] leading-5 text-muted">{P.scopeNotRecorded}</p>}
      {view.allAreaMcps && <p className="text-[12px] leading-5 text-muted">{P.scopeAllArea}</p>}
      {error && (
        <p role="alert" className="text-[12.5px] text-[var(--del-fg)]">
          {error}
        </p>
      )}
      {view.own.length > 0 && (
        <div role="list" aria-label={L.ownMcpServers}>
          <p className="text-[12px] font-medium text-muted">{L.ownMcpServers}</p>
          {view.own.map((r) => (
            <label key={r.entry.id} role="listitem" className="flex items-center gap-2 py-0.5" data-testid="mcp-own-row">
              <input type="checkbox" role="switch" aria-label={`Use ${r.entry.name}`} checked={r.enabled} disabled={disabled} onChange={(e) => void useMcp.getState().setOwn(agentKey, r.entry.id, e.target.checked)} />
              <span data-verbatim className="min-w-0 flex-1 truncate">
                {r.entry.name}
              </span>
              <span className="shrink-0 text-[11.5px] text-muted">{P.approvedAtInstall}</span>
            </label>
          ))}
        </div>
      )}
      <div role="list" aria-label={L.areaMcpServers}>
        <p className="text-[12px] font-medium text-muted">{L.areaMcpServers}</p>
        {view.granted.length === 0 && <p className="text-[12.5px] text-muted">{P.noAreaMcps}</p>}
        {view.granted.map((r) => (
          <div key={r.entry.id} role="listitem" className="flex items-center gap-2 py-0.5" data-testid="mcp-grant-row" data-entry={r.entry.id} data-missing={folderGone(r) ? 'true' : undefined}>
            <input type="checkbox" role="switch" aria-label={`Grant ${r.entry.name}`} checked={r.enabled} disabled={disabled || (folderGone(r) && !r.enabled)} onChange={(e) => void useMcp.getState().setGrant(agentKey, r.entry.id, e.target.checked, r.readOnly)} />
            <span data-verbatim className="min-w-0 flex-1 truncate">
              {r.entry.name}
            </span>
            {folderGone(r) ? (
              <span className="shrink-0 text-[11.5px] text-muted" data-testid="folder-not-found">
                {P.folderNotFound}
              </span>
            ) : (
              <span className="shrink-0 text-[11.5px] text-muted">{sub(r)}</span>
            )}
            <label className="flex shrink-0 items-center gap-1 text-[12px] text-muted" title={P.readOnlyGrantHint}>
              <input type="checkbox" aria-label={`Read-only ${r.entry.name}`} checked={r.readOnly} disabled={disabled || !r.enabled} onChange={(e) => void useMcp.getState().setGrant(agentKey, r.entry.id, r.enabled, e.target.checked)} />
              {L.readOnly}
            </label>
          </div>
        ))}
      </div>
    </div>
  )
}
