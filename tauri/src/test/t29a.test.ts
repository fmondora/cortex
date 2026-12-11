// T29a (I30): a Claude terminal follows its live session. The record's optional
// `claudeSessionHistory` (diagnosis only) and the `resumeFailed` stop reason, shared with Rust
// (`ipc-samples/terminal-session-history.json`), and the tab's label for it from `labels.ts`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import type { TerminalInfo } from '../ipc/types'
import { isTerminalRecord, isTerminalsLoad } from '../ipc/types'
import { pausedLabel, terminalLabel } from '../state/work'
import { L } from '../ui/labels'

const sample = (name: string): Record<string, any> => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8'))

describe('T29a: the terminal record follows its Claude session', () => {
  it('reads the history and the new stop reason; old records unchanged', () => {
    const load = sample('terminal-session-history.json')
    expect(isTerminalsLoad(load)).toBe(true)
    const rec = load.terminals[0].terminal
    expect(rec.claudeSessionHistory).toEqual(['aaaaaaaa-0000-4000-8000-00000000000a'])
    // Without the key: as before.
    const { claudeSessionHistory: _h, ...old } = rec
    expect(isTerminalRecord(old)).toBe(true)
    // A wrong value is refused.
    expect(isTerminalRecord({ ...rec, claudeSessionHistory: 'x' })).toBe(false)
    expect(isTerminalRecord({ ...rec, claudeSessionHistory: [1] })).toBe(false)
    // The older samples still read.
    expect(isTerminalsLoad(sample('terminals-load.json'))).toBe(true)
  })

  it('the tab says why when neither conversation could be resumed', () => {
    const info = sample('terminal-session-history.json').terminals[0] as TerminalInfo
    expect(pausedLabel(info)).toBe(L.resumeFailed)
    expect(terminalLabel(info)).toBe('Ended · the session could not be resumed')
    // Live again (Reopen worked): no reason any more.
    expect(pausedLabel({ ...info, status: { kind: 'running' } })).toBeNull()
  })
})
