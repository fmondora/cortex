// T18b (I13): which MCP servers an agent gets. «Own» = those that came with it (a plugin's, approved at
// install: they can only be switched off); «Granted» = the area's registry servers, each with a switch
// and a «read-only» box (only tools with `readOnlyHint` pass). A switch changes this agent only.

import { useEffect } from 'react'
import type { McpScopeRow } from '../ipc/types'
import { useApp } from '../state/store'
import { useMcp } from '../state/mcp'
import { L, P } from '../ui/labels'

const sub = (r: McpScopeRow) => `${r.entry.source} · ${r.entry.transport}`

export function McpScope({ agentKey }: { agentKey: string }) {
  const api = useApp((s) => s.api)
  const view = useMcp((s) => s.scopes[agentKey])
  const error = useMcp((s) => s.scopeErrors[agentKey] ?? null)
  useEffect(() => {
    if (!api) return
    useMcp.getState().setApi(api)
    void useMcp.getState().loadScope(agentKey)
  }, [api, agentKey])
  if (!view) return error ? <p role="alert" className="text-[12.5px] text-muted">{error}</p> : <p className="text-[12.5px] text-muted">{L.loading}</p>
  const disabled = !view.writable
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
          <div key={r.entry.id} role="listitem" className="flex items-center gap-2 py-0.5" data-testid="mcp-grant-row" data-entry={r.entry.id}>
            <input type="checkbox" role="switch" aria-label={`Grant ${r.entry.name}`} checked={r.enabled} disabled={disabled} onChange={(e) => void useMcp.getState().setGrant(agentKey, r.entry.id, e.target.checked, r.readOnly)} />
            <span data-verbatim className="min-w-0 flex-1 truncate">
              {r.entry.name}
            </span>
            <span className="shrink-0 text-[11.5px] text-muted">{sub(r)}</span>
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
