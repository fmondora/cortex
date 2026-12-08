// T18b: «Add MCP» / «Edit MCP». Name, a command (stdio) or a URL (HTTP), arguments one per line,
// variables (and headers for HTTP) where each value can be a secret: a secret goes to the Keychain,
// never to the registry file, and a stored one is never shown again (only «Replace»). The areas
// where the server appears are checkboxes.
// T21d (I15 B3, B9): «Test connection» runs the saved entry's probe on the form's values before
// saving (secrets go to Rust in memory only and are never shown back); its result stays visible and
// Save works whatever it says. An area whose folder is missing is disabled and unchecked, with
// «Folder not found» (an edited entry keeps such an area until its folder is back).

import { useState } from 'react'
import { Plug, Plus, X } from 'lucide-react'
import type { CortexError, EnvInput, McpEntry, McpEntryInput, McpProbe } from '../ipc/types'
import { useApp } from '../state/store'
import { useMcp } from '../state/mcp'
import { L, P } from '../ui/labels'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
const input = 'rounded-lg border border-line bg-bg px-2 py-1 text-[13px] disabled:opacity-50'
const pill = 'rounded-full border border-line px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40'

/** A row being edited: `stored` = a secret already in the store (value not known here). */
type Row = { key: string; value: string; secret: boolean; stored: boolean; replace: boolean }

const rowsOf = (e: McpEntry | undefined, which: 'env' | 'headers'): Row[] =>
  (e?.[which] ?? []).map((r) => ({ key: r.key, value: r.kind === 'plain' ? (r.value ?? '') : '', secret: r.kind !== 'plain', stored: r.kind !== 'plain', replace: false }))

const toInput = (rows: Row[]): EnvInput[] =>
  rows
    .filter((r) => r.key.trim() !== '')
    .map((r) => ({ key: r.key.trim(), secret: r.secret, value: r.secret && r.stored && !r.replace ? null : r.value }))

function Rows({ label, rows, setRows, keyLabel, disabled }: { label: string; rows: Row[]; setRows(r: Row[]): void; keyLabel: string; disabled: boolean }) {
  const set = (i: number, p: Partial<Row>) => setRows(rows.map((r, j) => (j === i ? { ...r, ...p } : r)))
  return (
    <fieldset className="mt-3" aria-label={label}>
      <legend className="text-[12.5px] font-medium">{label}</legend>
      {rows.map((r, i) => (
        <div key={i} className="mt-1.5 flex items-center gap-1.5" data-testid="env-row">
          <input aria-label={`${keyLabel} ${i + 1}`} value={r.key} disabled={disabled} onChange={(e) => set(i, { key: e.target.value })} className={`w-36 font-mono ${input}`} placeholder={keyLabel} />
          {r.secret && r.stored && !r.replace ? (
            <span className="flex flex-1 items-center gap-2 text-[12.5px] text-muted" data-testid="stored-secret" title={P.secretStoredDetail}>
              {P.secretStored}
              <button type="button" className={pill} disabled={disabled} onClick={() => set(i, { replace: true, value: '' })}>
                {L.replace}
              </button>
            </span>
          ) : (
            <input
              aria-label={`Value ${i + 1}`}
              type={r.secret ? 'password' : 'text'}
              autoComplete="off"
              value={r.value}
              disabled={disabled}
              onChange={(e) => set(i, { value: e.target.value })}
              className={`min-w-0 flex-1 font-mono ${input}`}
            />
          )}
          <label className="flex items-center gap-1 text-[12px] text-muted">
            <input type="checkbox" aria-label={`Secret ${i + 1}`} checked={r.secret} disabled={disabled} onChange={(e) => set(i, { secret: e.target.checked, replace: r.stored && !e.target.checked ? true : r.replace })} />
            {L.secret}
          </label>
          <button type="button" aria-label={`Remove ${i + 1}`} disabled={disabled} onClick={() => setRows(rows.filter((_, j) => j !== i))} className="rounded p-0.5 text-muted hover:text-fg">
            <X className="size-3.5" aria-hidden />
          </button>
        </div>
      ))}
      <button type="button" disabled={disabled} onClick={() => setRows([...rows, { key: '', value: '', secret: false, stored: false, replace: false }])} className="mt-1.5 flex items-center gap-1 text-[12.5px] text-muted hover:text-fg">
        <Plus className="size-3" aria-hidden /> {L.addRow}
      </button>
    </fieldset>
  )
}

export function AddMcpSheet({ projectId, entry, onClose }: { projectId: string; entry?: McpEntry; onClose(saved?: McpEntry): void }) {
  const areas = useApp((s) => s.boot?.projects.projects ?? [])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useApp((s) => s.api)
  const missing = new Set(areas.filter((a) => a.missing).map((a) => a.id))
  const [name, setName] = useState(entry?.name ?? '')
  const [transport, setTransport] = useState<'stdio' | 'http'>(entry && entry.transport !== 'stdio' ? 'http' : 'stdio')
  const [command, setCommand] = useState(entry?.command ?? '')
  const [args, setArgs] = useState((entry?.args ?? []).join('\n'))
  const [url, setUrl] = useState(entry?.url ?? '')
  const [env, setEnv] = useState<Row[]>(rowsOf(entry, 'env'))
  const [headers, setHeaders] = useState<Row[]>(rowsOf(entry, 'headers'))
  // A missing area is never picked here; an edited entry's own missing areas are kept as they are.
  const [chosen, setChosen] = useState<string[]>(() => (entry?.areas ?? (missing.has(projectId) ? [] : [projectId])).filter((a) => !missing.has(a)))
  const kept = (entry?.areas ?? []).filter((a) => missing.has(a))
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [probe, setProbe] = useState<McpProbe | 'running' | { error: string } | null>(null)
  const disabled = !writable || saving
  const ok = name.trim() !== '' && (transport === 'stdio' ? command.trim() !== '' : url.trim() !== '')
  const launchOk = transport === 'stdio' ? command.trim() !== '' : url.trim() !== ''

  const formData = (): McpEntryInput => {
    return {
      id: entry?.id ?? null,
      name: name.trim(),
      transport,
      command: transport === 'stdio' ? command.trim() : '',
      args: transport === 'stdio' ? args.split('\n').map((a) => a.trim()).filter((a) => a !== '') : [],
      url: transport === 'http' ? url.trim() : '',
      env: toInput(env),
      headers: transport === 'http' ? toInput(headers) : [],
      areas: [...chosen.filter((a) => !missing.has(a)), ...kept],
    }
  }

  const test = async () => {
    if (!api || probe === 'running') return
    setProbe('running')
    try {
      setProbe(await api.mcpTestDraft(projectId, formData()))
    } catch (e) {
      setProbe({ error: msg(e) })
    }
  }

  const save = async () => {
    const data = formData()
    setSaving(true)
    try {
      const saved = await useMcp.getState().save(data, entry?.areas ?? [])
      setError(null)
      onClose(saved)
    } catch (e) {
      setError(msg(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/20 pt-16" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <form
        role="dialog"
        aria-label={entry ? L.editMcp : L.addMcp}
        data-testid="add-mcp-sheet"
        className="max-h-[calc(100vh-6rem)] w-[560px] overflow-y-auto rounded-2xl border border-line bg-panel p-5 text-[13px] shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
        onKeyDown={(e) => e.key === 'Escape' && onClose()}
        onSubmit={(e) => {
          e.preventDefault()
          if (ok && !disabled) void save()
        }}
      >
        <h2 className="mb-3 text-[15px] font-semibold">{entry ? L.editMcp : L.addMcp}</h2>
        <label className="block text-[12.5px] font-medium">
          {L.name}
          <input aria-label={L.name} value={name} disabled={disabled} onChange={(e) => setName(e.target.value)} className={`mt-1 block w-full ${input}`} placeholder="docs" />
        </label>
        <div role="radiogroup" aria-label={L.transport} className="mt-3 inline-flex rounded-full bg-hover p-0.5">
          {(['stdio', 'http'] as const).map((t) => (
            <button key={t} type="button" role="radio" aria-checked={transport === t} disabled={disabled} onClick={() => setTransport(t)} className={`rounded-full px-3 py-0.5 text-[12px] ${transport === t ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}>
              {t === 'stdio' ? L.command : 'URL'}
            </button>
          ))}
        </div>
        {transport === 'stdio' ? (
          <>
            <label className="mt-3 block text-[12.5px] font-medium">
              {L.command}
              <input aria-label={L.command} value={command} disabled={disabled} onChange={(e) => setCommand(e.target.value)} className={`mt-1 block w-full font-mono ${input}`} placeholder="/usr/local/bin/docs-mcp" />
            </label>
            <label className="mt-3 block text-[12.5px] font-medium">
              {L.arguments}
              <textarea aria-label={L.arguments} rows={3} value={args} disabled={disabled} onChange={(e) => setArgs(e.target.value)} className={`mt-1 block w-full font-mono ${input}`} placeholder={P.oneArgumentPerLine} />
            </label>
          </>
        ) : (
          <label className="mt-3 block text-[12.5px] font-medium">
            URL
            <input aria-label="URL" value={url} disabled={disabled} onChange={(e) => setUrl(e.target.value)} className={`mt-1 block w-full font-mono ${input}`} placeholder="https://…" />
          </label>
        )}
        <Rows label={L.variables} rows={env} setRows={setEnv} keyLabel="Variable" disabled={disabled} />
        {transport === 'http' && <Rows label={L.headers} rows={headers} setRows={setHeaders} keyLabel="Header" disabled={disabled} />}
        <p className="mt-2 text-[11.5px] leading-4 text-muted" title={P.secretsGoToStoreDetail}>
          {P.secretsGoToStore}
        </p>
        <fieldset className="mt-3" aria-label={L.areasOfMcp}>
          <legend className="text-[12.5px] font-medium">{L.areasOfMcp}</legend>
          {areas.map((a) => (
            <label key={a.id} className={`mt-1 flex items-center gap-2 ${a.missing ? 'text-muted' : ''}`} data-testid="mcp-area" data-missing={a.missing ? 'true' : undefined}>
              <input
                type="checkbox"
                aria-label={a.name}
                aria-describedby={a.missing ? `missing-${a.id}` : undefined}
                checked={!a.missing && chosen.includes(a.id)}
                disabled={disabled || a.missing}
                onChange={(e) => setChosen(e.target.checked ? [...chosen, a.id] : chosen.filter((c) => c !== a.id))}
              />
              <span data-verbatim>{a.name}</span>
              {a.missing && (
                <span id={`missing-${a.id}`} className="text-[12px]" data-testid="folder-not-found">
                  · {P.folderNotFound}
                </span>
              )}
            </label>
          ))}
        </fieldset>
        <div className="mt-3 flex flex-wrap items-center gap-2" data-testid="mcp-draft-test">
          <button type="button" className={`flex items-center gap-1.5 ${pill}`} disabled={!launchOk || !writable || saving || probe === 'running' || !api} title={P.testBeforeSave} onClick={() => void test()}>
            <Plug className="size-3.5" aria-hidden /> {probe === 'running' ? P.testingConnection : L.testConnection}
          </button>
          {probe && probe !== 'running' && (
            <p role="status" data-testid="mcp-draft-result" data-ok={'error' in probe ? 'false' : String(probe.ok)} className={`min-w-0 flex-1 text-[12.5px] ${'error' in probe || !probe.ok ? 'text-[var(--del-fg)]' : ''}`}>
              {'error' in probe ? probe.error : probe.message}
              {!('error' in probe) && probe.tools.length > 0 && <span className="text-muted"> · {probe.tools.join(', ')}</span>}
            </p>
          )}
        </div>
        {error && (
          <p role="alert" className="mt-3 rounded-xl border border-line bg-bubble px-3 py-2 text-[12.5px] whitespace-pre-wrap">
            {error}
          </p>
        )}
        <div className="mt-4 flex justify-end gap-2">
          <button type="button" className={pill} onClick={() => onClose()}>
            {L.cancel}
          </button>
          <button type="submit" disabled={!ok || disabled} className="rounded-full bg-accent px-4 py-1 text-[12.5px] text-on-accent hover:opacity-90 disabled:opacity-40">
            {saving ? 'Saving…' : L.save}
          </button>
        </div>
      </form>
    </div>
  )
}
