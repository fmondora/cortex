// Tasti del terminale che non vanno a xterm così come sono. Funzione pura (testata).
//
// - ⇧Invio = ESC + CR: a capo senza inviare in Claude Code (come l'app Swift; stessa sequenza di
//   `SHIFT_ENTER` in `src-tauri/src/terminal/mod.rs`).
// - ⌘C con una selezione: copia (senza selezione passa a xterm, che non fa nulla).
// - ⌘F: ricerca. ⌘+ / ⌘− / ⌘0: dimensione del carattere.
// - ⌘↑ / ⌘↓ (T10b): al tuo comando o messaggio precedente o successivo.

export const SHIFT_ENTER = '\x1b\r'

export type KeyLike = { type: string; key: string; shiftKey: boolean; metaKey: boolean; ctrlKey: boolean; altKey: boolean }

export type KeyAction =
  | { kind: 'send'; data: string }
  | { kind: 'copy' }
  | { kind: 'search' }
  | { kind: 'zoom'; delta: -1 | 0 | 1 }
  | { kind: 'mark'; dir: -1 | 1 }

/** L'azione per un tasto, `null` se lo gestisce xterm. Solo `keydown`. */
export function keyAction(e: KeyLike, hasSelection: boolean): KeyAction | null {
  if (e.type !== 'keydown') return null
  if (e.key === 'Enter' && e.shiftKey && !e.metaKey && !e.ctrlKey && !e.altKey) return { kind: 'send', data: SHIFT_ENTER }
  if (!e.metaKey || e.ctrlKey || e.altKey) return null
  const k = e.key.toLowerCase()
  if (k === 'c' && !e.shiftKey && hasSelection) return { kind: 'copy' }
  if (k === 'f' && !e.shiftKey) return { kind: 'search' }
  if (k === '=' || k === '+') return { kind: 'zoom', delta: 1 }
  if (k === '-') return { kind: 'zoom', delta: -1 }
  if (k === '0') return { kind: 'zoom', delta: 0 }
  if (e.key === 'ArrowUp' && !e.shiftKey) return { kind: 'mark', dir: -1 }
  if (e.key === 'ArrowDown' && !e.shiftKey) return { kind: 'mark', dir: 1 }
  return null
}

/** Una keydown che xterm deve ignorare (anche keypress/keyup della stessa combinazione). */
export function swallowed(e: KeyLike, hasSelection: boolean): boolean {
  return keyAction({ ...e, type: 'keydown' }, hasSelection) !== null
}
