// Gli stessi esempi JSON letti da `cargo test` (src-tauri/tests/ipc_samples.rs).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { toCortexError } from '../ipc/client'
import { isAppSettingsPatch, isBootInfo, isChatEvent, isChatIndex, isConversation, isCortexError, isDataDirInfo, isProjectsLoad, isSmokeReport } from '../ipc/types'

const sample = (name: string): Record<string, any> => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8'))

describe('esempi IPC condivisi con Rust', () => {
  it('BootInfo', () => {
    const b = sample('boot-info.json')
    expect(isBootInfo(b)).toBe(true)
    // Un campo in meno o in più non passa.
    const { smoke: _drop, ...without } = b
    expect(isBootInfo(without)).toBe(false)
    expect(isBootInfo({ ...b, extra: 1 })).toBe(false)
    const { smokeMode: _mode, ...noMode } = b
    expect(isBootInfo(noMode)).toBe(false)
  })
  it('DataDirInfo', () => {
    expect(isDataDirInfo(sample('data-dir-other-instance.json'))).toBe(true)
    expect(isDataDirInfo(sample('data-dir-protected.json'))).toBe(true)
    expect(isDataDirInfo({ ...sample('data-dir-protected.json'), readonlyReason: { kind: 'boh' } })).toBe(false)
  })
  it('ProjectsLoad', () => {
    expect(isProjectsLoad(sample('projects-warning.json'))).toBe(true)
  })
  it('AppSettingsPatch', () => {
    expect(isAppSettingsPatch(sample('settings-patch.json'))).toBe(true)
    expect(isAppSettingsPatch({ variant: 'viola' })).toBe(false)
  })
  it('CortexError', () => {
    const e = sample('error-readonly.json')
    expect(isCortexError(e)).toBe(true)
    expect(toCortexError(e)).toEqual(e)
    expect(toCortexError(new Error('x'))).toEqual({ kind: 'io', message: 'x' })
  })
  it('ChatEvent: ogni evento del turno', () => {
    const events = sample('chat-events.json') as unknown as unknown[]
    expect(events.length).toBeGreaterThan(5)
    for (const e of events) expect(isChatEvent(e), JSON.stringify(e)).toBe(true)
    const types = new Set(events.map((e) => (e as { type: string }).type))
    for (const t of ['turnStarted', 'textDelta', 'toolStarted', 'toolFinished', 'permissionDenied', 'failed', 'stalled', 'finished']) expect(types).toContain(t)
    expect(isChatEvent({ type: 'textDelta', messageId: 'x', text: 'a' })).toBe(false)
    expect(isChatEvent({ type: 'boh' })).toBe(false)
  })
  it('ChatIndex e Conversation', () => {
    expect(isChatIndex(sample('chat-index.json'))).toBe(true)
    const c = sample('conversation.json')
    expect(isConversation(c)).toBe(true)
    expect(isConversation({ ...c, extra: 1 })).toBe(false)
    expect(isConversation({ ...c, mode: 'scrivi' })).toBe(false)
  })
  it('errore conflict', () => {
    const e = sample('error-conflict.json')
    expect(isCortexError(e)).toBe(true)
    expect(toCortexError(e)).toEqual(e)
  })
  it('SmokeReport', () => {
    expect(isSmokeReport(sample('smoke-report.json'))).toBe(true)
  })
})
