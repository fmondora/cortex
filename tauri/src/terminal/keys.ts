// Terminal keys that do not go to xterm as they are. Pure function (tested).
//
// - ⇧Enter = ESC + CR: newline without sending in Claude Code (like the Swift app; same sequence as
//   `SHIFT_ENTER` in `src-tauri/src/terminal/mod.rs`).
// - ⌘C with a selection: copy (without a selection it goes to xterm, which does nothing).
// - ⌘F: search. ⌘+ / ⌘− / ⌘0: font size.
// - ⌘↑ / ⌘↓ (T10b): to your previous or next command or message.

import { anyModKey, modKey, otherModKey } from '../ui/platform'

export const SHIFT_ENTER = '\x1b\r'

export type KeyLike = { type: string; key: string; shiftKey: boolean; metaKey: boolean; ctrlKey: boolean; altKey: boolean }

export type KeyAction =
  | { kind: 'send'; data: string }
  | { kind: 'copy' }
  | { kind: 'search' }
  | { kind: 'zoom'; delta: -1 | 0 | 1 }
  | { kind: 'mark'; dir: -1 | 1 }

/** The action for a key, `null` if xterm handles it. `keydown` only. */
export function keyAction(e: KeyLike, hasSelection: boolean): KeyAction | null {
  if (e.type !== 'keydown') return null
  if (e.key === 'Enter' && e.shiftKey && !anyModKey(e) && !e.altKey) return { kind: 'send', data: SHIFT_ENTER }
  if (!modKey(e) || otherModKey(e) || e.altKey) return null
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

/** A keydown xterm must ignore (also keypress/keyup of the same combination). */
export function swallowed(e: KeyLike, hasSelection: boolean): boolean {
  return keyAction({ ...e, type: 'keydown' }, hasSelection) !== null
}
