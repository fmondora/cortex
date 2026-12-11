// T25a smoke (CORTEX_SMOKE=updates, debug only): the updater against a loopback server with a throwaway
// key. The first check runs by itself after the paint; 3 s with no click must download nothing; then
// two Install clicks (as the button does): the server first serves a tampered artifact (refused), then
// the intact one (verified, recorded, never installed). Rust compares the data folder and exits.

import type { IpcClient } from '../ipc/client'
import type { UpdateView } from '../ipc/types'
import { useUpdates } from '../state/updates'

async function until(what: string, pred: (v: UpdateView | null) => boolean, api: IpcClient, ms = 15_000): Promise<UpdateView> {
  const end = Date.now() + ms
  for (;;) {
    const v = await api.updaterStatus()
    if (pred(v)) return v
    if (Date.now() > end) throw new Error(`${what}: not within ${ms} ms (state ${v.state.kind})`)
    await new Promise((r) => setTimeout(r, 50))
  }
}

export async function runUpdatesSmoke(api: IpcClient) {
  let found: string | null = null
  let tamperedRefused = false
  let secondRefused = false
  let error: string | null = null
  try {
    const v = await until('the update', (x) => x?.state.kind === 'available' || x?.state.kind === 'failed', api)
    if (v.state.kind !== 'available') throw new Error(v.state.kind === 'failed' ? v.state.message : 'no update')
    found = v.update?.version ?? null
    // No click for 3 s: nothing may download.
    await new Promise((r) => setTimeout(r, 3_000))
    await api.smokeUpdatesReport({ phase: 'waited', found, tamperedRefused: false, secondRefused: false, error: null })
    // First Install: the server serves the tampered artifact.
    await useUpdates.getState().install(api)
    const a = await api.updaterStatus()
    tamperedRefused = a.state.kind === 'refused'
    // Second Install: the intact one verifies and reaches the recorder. In the review-fix variants
    // (wrong key, signed-version mismatch) its signature is refused as well: Rust checks which.
    await useUpdates.getState().install(api)
    const b = await api.updaterStatus()
    secondRefused = b.state.kind === 'refused'
    if (b.state.kind !== 'restartToFinish' && !secondRefused) throw new Error(`after the intact artifact: ${b.state.kind === 'failed' ? b.state.message : b.state.kind}`)
  } catch (e) {
    error = String((e as Error)?.message ?? e)
  }
  await api.smokeUpdatesReport({ phase: 'end', found, tamperedRefused, secondRefused, error }).catch(() => undefined)
}
