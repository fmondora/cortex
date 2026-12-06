// Terminal rendering: WebGL if it holds up, otherwise DOM. The fallback is automatic at the first error
// (addon not loading or context lost: xterm #5847 in WKWebView) and holds for the rest of the session,
// for all terminals; Settings › Terminal can force DOM. No transparency.

import type { TerminalRenderer } from '../ipc/types'

/** The minimum of a WebGL addon needed here (xterm's real addon satisfies it). */
export type WebglLike = {
  onContextLoss(listener: () => void): { dispose(): void }
  dispose(): void
}

/** The minimum of an xterm terminal needed here. */
export type TermLike = { loadAddon(addon: never): void }

export type RendererState = { kind: TerminalRenderer; reason: string | null }

let broken: string | null = null

/** The reason of the session's first WebGL error (`null` if WebGL holds up). */
export const webglBrokenReason = () => broken

/** Solo per i test. */
export function resetWebglState() {
  broken = null
}

/**
 * Attaches the renderer: WebGL (created by `createWebgl`) if preferred and never failed, otherwise DOM
 * (xterm's base one: just do not load the addon). `onFallback` fires if WebGL fails later.
 */
export function attachRenderer(
  term: TermLike,
  preference: TerminalRenderer,
  createWebgl: () => WebglLike,
  onFallback: (state: RendererState) => void = () => undefined,
): { state: RendererState; detach(): void } {
  if (preference === 'dom') return { state: { kind: 'dom', reason: null }, detach: () => undefined }
  if (broken) return { state: { kind: 'dom', reason: broken }, detach: () => undefined }
  let addon: WebglLike | null = null
  try {
    addon = createWebgl()
    term.loadAddon(addon as never)
  } catch (e) {
    broken = `WebGL not available (${e instanceof Error ? e.message : String(e)}): DOM drawing.`
    try {
      addon?.dispose()
    } catch {
      /* already broken */
    }
    return { state: { kind: 'dom', reason: broken }, detach: () => undefined }
  }
  const live = addon
  const sub = live.onContextLoss(() => {
    broken = 'WebGL context lost: DOM drawing for the rest of this launch.'
    sub.dispose()
    try {
      live.dispose()
    } catch {
      /* already broken */
    }
    onFallback({ kind: 'dom', reason: broken })
  })
  return {
    state: { kind: 'webgl', reason: null },
    detach() {
      sub.dispose()
      try {
        live.dispose()
      } catch {
        /* already closed */
      }
    },
  }
}
