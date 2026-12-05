// Disegno del terminale: WebGL se regge, altrimenti DOM. Il ripiego è automatico al primo errore
// (addon che non si carica o contesto perso: xterm #5847 in WKWebView) e vale per il resto della
// sessione, per tutti i terminali; Impostazioni › Terminale può forzare il DOM. Niente trasparenza.

import type { TerminalRenderer } from '../ipc/types'

/** Il minimo di un addon WebGL che serve qui (l'addon vero di xterm lo soddisfa). */
export type WebglLike = {
  onContextLoss(listener: () => void): { dispose(): void }
  dispose(): void
}

/** Il minimo di un terminale xterm che serve qui. */
export type TermLike = { loadAddon(addon: never): void }

export type RendererState = { kind: TerminalRenderer; reason: string | null }

let broken: string | null = null

/** Il motivo del primo errore WebGL della sessione (`null` se WebGL regge). */
export const webglBrokenReason = () => broken

/** Solo per i test. */
export function resetWebglState() {
  broken = null
}

/**
 * Collega il renderer: WebGL (creato da `createWebgl`) se preferito e mai fallito, altrimenti DOM
 * (quello di base di xterm: basta non caricare l'addon). `onFallback` arriva se WebGL cade dopo.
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
    broken = `WebGL non disponibile (${e instanceof Error ? e.message : String(e)}): disegno DOM.`
    try {
      addon?.dispose()
    } catch {
      /* già rotto */
    }
    return { state: { kind: 'dom', reason: broken }, detach: () => undefined }
  }
  const live = addon
  const sub = live.onContextLoss(() => {
    broken = 'Contesto WebGL perso: disegno DOM per il resto della sessione.'
    sub.dispose()
    try {
      live.dispose()
    } catch {
      /* già rotto */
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
        /* già chiuso */
      }
    },
  }
}
