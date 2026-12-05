// Gli stessi esempi JSON letti da `cargo test` (src-tauri/tests/ipc_samples.rs).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { toCortexError } from '../ipc/client'
import { isAppSettingsPatch, isBootInfo, isCortexError, isDataDirInfo, isProjectsLoad, isSmokeReport } from '../ipc/types'

const sample = (name: string): Record<string, unknown> => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8'))

describe('esempi IPC condivisi con Rust', () => {
  it('BootInfo', () => {
    const b = sample('boot-info.json')
    expect(isBootInfo(b)).toBe(true)
    // Un campo in meno o in più non passa.
    const { smoke: _drop, ...without } = b
    expect(isBootInfo(without)).toBe(false)
    expect(isBootInfo({ ...b, extra: 1 })).toBe(false)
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
  it('SmokeReport', () => {
    expect(isSmokeReport(sample('smoke-report.json'))).toBe(true)
  })
})
