// T25a smoke (CORTEX_SMOKE=updates, debug only): the updater against a loopback server with a throwaway
// key. T35: the variant (Rust answers it at `start`) drives the page.
// - "" : the first check runs by itself after the paint; 3 s with no click must download nothing; two
//   Download clicks: the server first serves a tampered artifact (refused), then the intact one (verified,
//   kept on disk outside the data folder); then Later.
// - "wrong-key" / "version-mismatch": both Downloads refused, nothing kept.
// - "cancel": the server serves slowly; Cancel mid-download brings «Update available» back with nothing
//   kept; Download again, then Restart now (a debug build gives it to the recorder).
// - "launch*": an update kept by an earlier run is handled before the window opens; the page only reports.
// Rust checks what was recorded and kept, compares the data folder and exits.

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

const describe = (v: UpdateView) => (v.state.kind === 'failed' || v.state.kind === 'refused' ? `${v.state.kind}: ${v.state.message}` : v.state.kind)

export async function runUpdatesSmoke(api: IpcClient, variant: string) {
  let found: string | null = null
  let tamperedRefused = false
  let secondRefused = false
  let cancelled = false
  let lastState: string | undefined
  let error: string | null = null
  const u = useUpdates.getState()
  try {
    if (variant.startsWith('launch')) {
      // Rust handled the kept update before the window opened; the check (no server) may fail quietly.
      await new Promise((r) => setTimeout(r, 500))
    } else {
      const v = await until('the update', (x) => x?.state.kind === 'available' || x?.state.kind === 'failed', api)
      if (v.state.kind !== 'available') throw new Error(describe(v))
      found = v.update?.version ?? null
      if (variant === 'cancel') {
        // Download without waiting, Cancel once bytes arrive: «Update available» again.
        const pending = u.download(api)
        await until('the download', (x) => x?.state.kind === 'downloading' && x.state.received > 0, api)
        await u.cancel(api)
        await pending
        const c = await api.updaterStatus()
        cancelled = c.state.kind === 'available'
        if (!cancelled) throw new Error(`after Cancel: ${describe(c)}`)
        await u.download(api)
        const d = await api.updaterStatus()
        if (d.state.kind !== 'ready') throw new Error(`after the second Download: ${describe(d)}`)
        await u.restartNow(api)
        lastState = (await api.updaterStatus()).state.kind
      } else {
        // No click for 3 s: nothing may download.
        await new Promise((r) => setTimeout(r, 3_000))
        await api.smokeUpdatesReport({ phase: 'waited', found, tamperedRefused: false, secondRefused: false, error: null })
        // First Download: the server serves the tampered artifact.
        await u.download(api)
        tamperedRefused = (await api.updaterStatus()).state.kind === 'refused'
        // Second Download: the intact one verifies and is kept. In the review-fix variants (wrong key,
        // signed-version mismatch) its signature is refused as well: Rust checks which.
        await u.download(api)
        const b = await api.updaterStatus()
        secondRefused = b.state.kind === 'refused'
        if (b.state.kind !== 'ready' && !secondRefused) throw new Error(`after the intact artifact: ${describe(b)}`)
        if (b.state.kind === 'ready') await u.later(api)
        lastState = (await api.updaterStatus()).state.kind
      }
    }
  } catch (e) {
    error = String((e as Error)?.message ?? e)
  }
  await api.smokeUpdatesReport({ phase: 'end', found, tamperedRefused, secondRefused, cancelled, lastState, error }).catch(() => undefined)
}
