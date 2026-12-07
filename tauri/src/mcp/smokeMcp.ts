// CORTEX_SMOKE=mcp-registry (T18b, debug only): the data folder in /tmp prepared by
// `scripts/smoke-t18b.sh` (an area, bots «Alpha» and «Beta» enabled on it, a fake MCP server script
// in /tmp, the file secret backend, the fake Claude in `mcp_ext`). Adds an MCP server with a secret
// to the area, checks Knowledge lists it and its view shows the secret only masked, tests the
// connection, grants it to Alpha only, runs both bots once and lets Rust check the rest from disk
// (`smoke_mcp_report`): the turns' `--allowedTools`, the secret nowhere in files or command lines, the
// call log.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

/** The fake MCP server the script writes. */
const SERVER = '/tmp/cortex-tauri-t18b-mcp.py'

const q = (sel: string, root: ParentNode = document) => root.querySelector<HTMLElement>(sel)

/** Waits for `cond`, rechecking on every DOM change (timers are slow with the window hidden). */
function until(what: string, cond: () => boolean, ms = 20_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const iv = setInterval(check, 20)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

async function runAndWait(api: IpcClient, id: string) {
  const before = (await api.botLogs(id)).length
  await api.runBotNow(id, 'Look up the docs once.')
  const deadline = Date.now() + 20_000
  while (Date.now() < deadline) {
    const b = await api.getBot(id)
    const logs = await api.botLogs(id)
    if (logs.length > before && b.activity !== 'running' && b.activity !== 'queued') return
    await sleep(200)
  }
  throw new Error(`bot ${id} did not finish`)
}

export async function runMcpSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  try {
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) throw new Error('no area')
    const pid = project.id
    const bots = (await api.listBots()).bots
    const alpha = bots.find((b) => b.config.name === 'Alpha')
    const beta = bots.find((b) => b.config.name === 'Beta')
    if (!alpha || !beta) throw new Error('bots Alpha and Beta missing')
    report.botA = alpha.config.id
    report.botB = beta.config.id
    useFiles.getState().setApi(api)
    useMcp.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')
    const group = () => q('[data-testid="knowledge-sources"] [data-testid="source-group"][data-group="mcp"]')
    await until('the MCP group', () => /^\d+$/.test(group()?.querySelector('[data-testid="group-count"]')?.textContent ?? ''))

    // A secret made here: Rust reads it back from the secret store to look for leaks.
    const secret = `local-${crypto.randomUUID()}`
    const entry = await useMcp.getState().save(
      { id: null, name: 'fake-docs', transport: 'stdio', command: '/usr/bin/python3', args: ['-I', SERVER], url: '', env: [{ key: 'API_KEY', value: secret, secret: true }], headers: [], areas: [pid] },
      [pid],
    )
    report.entryId = entry.id
    const ref = `mcp:${entry.id}`
    await until('the entry in Knowledge', () => !!group()?.querySelector(`[data-testid="knowledge-item"][data-ref="${ref}"]`))
    group()!.querySelector<HTMLElement>(`[data-testid="knowledge-item"][data-ref="${ref}"]`)!.click()
    await until('the entry view', () => q('[data-testid="item-view"]')?.dataset.ref === ref && !!q('[data-testid="secret-masked"]'))
    report.masked = !!q('[data-testid="secret-masked"]') && !document.body.innerHTML.includes(secret)

    await useMcp.getState().test(pid, entry.id)
    const t = useMcp.getState().tests[entry.id]
    if (!t || t === 'running' || 'error' in t || !t.ok) throw new Error(`test failed: ${JSON.stringify(t)}`)

    await useMcp.getState().setGrant(`bot:${alpha.config.id.toUpperCase()}`, entry.id, true, false)
    const err = useMcp.getState().scopeErrors[`bot:${alpha.config.id.toUpperCase()}`]
    if (err) throw new Error(err)
    await runAndWait(api, alpha.config.id)
    await runAndWait(api, beta.config.id)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeMcpReport(report).catch(() => undefined)
}
