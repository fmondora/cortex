// T8: «Write to real data» in Settings › Data. It turns on only from the handover script (or from
// CORTEX_WRITE_REAL_DATA=1); from the app it can only be turned off, with confirmation.
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { BootInfo, RealDataStatus } from '../ipc/types'
import { isRealDataStatus } from '../ipc/types'
import { useApp } from '../state/store'
import { fakeBackend, makeBoot, resetStore } from './helpers'

const REAL = '/tmp/finto-home/Library/Application Support/Cortex'
const MARKER = { version: 1, enabled: true, enabledAt: '2026-12-06T10:15:00Z', backup: '/tmp/finto-home/backup/Cortex-20261206-101500', verifiedFiles: 12 }

function open(boot: BootInfo, status?: Partial<RealDataStatus>) {
  const b = fakeBackend(boot)
  if (status) b.realData.status = { ...b.realData.status, ...status }
  act(() => useApp.getState().init(boot, b.api))
  render(<Shell />)
  fireEvent.click(screen.getByTitle('Settings'))
  const dialog = screen.getByRole('dialog', { name: 'Settings' })
  fireEvent.click(within(dialog).getByRole('tab', { name: 'Data' }))
  return { ...b, dialog }
}

const real = (writable: boolean): BootInfo =>
  makeBoot({ dataDir: { path: REAL, isolated: false, writable, readonlyReason: writable ? null : { kind: 'realDataProtected' } } })

beforeEach(() => resetStore())

describe('Write to real data', () => {
  it('on the isolated folder it does not matter: off and still', async () => {
    const { dialog } = open(makeBoot())
    const sw = await within(dialog).findByRole('switch', { name: 'Write to real data' })
    expect(sw).not.toBeChecked()
    expect(sw).toBeDisabled()
    expect(dialog).toHaveTextContent('Isolated folder (CORTEX_DATA_DIR): writing is always on here')
    expect(within(dialog).queryByRole('button', { name: 'Turn off writing' })).toBeNull()
  })

  it('protected real data: off, and it shows the handover command (it does not turn on from here)', async () => {
    const { dialog, api } = open(real(false), { isolated: false })
    const sw = await within(dialog).findByRole('switch', { name: 'Write to real data' })
    expect(sw).not.toBeChecked()
    expect(sw).toBeDisabled()
    expect(dialog).toHaveTextContent('scripts/passaggio-dati.sh --esegui --abilita')
    expect(dialog).toHaveTextContent('full backup')
    fireEvent.click(sw)
    expect(api.disableRealDataWriting).not.toHaveBeenCalled()
    expect(screen.getByRole('status')).toHaveTextContent('Real data protected')
  })

  it('turned on by the handover: turns off with confirmation and goes back to read-only at once', async () => {
    const { dialog, api } = open(real(true), { isolated: false, source: 'passaggio', marker: MARKER, backupExists: true })
    const sw = await within(dialog).findByRole('switch', { name: 'Write to real data' })
    expect(sw).toBeChecked()
    expect(dialog).toHaveTextContent(MARKER.backup)
    expect(screen.queryByRole('status')).toBeNull()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Turn off writing' }))
    expect(api.disableRealDataWriting).not.toHaveBeenCalled()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Turn off' }))
    await screen.findByRole('status')
    expect(api.disableRealDataWriting).toHaveBeenCalledTimes(1)
    expect(sw).not.toBeChecked()
    expect(useApp.getState().boot?.dataDir).toMatchObject({ writable: false, readonlyReason: { kind: 'realDataProtected' } })
    expect(screen.getByRole('status')).toHaveTextContent('Real data protected')
    expect(dialog).toHaveTextContent('Last backup: ' + MARKER.backup)
  })

  it('turned on by CORTEX_WRITE_REAL_DATA=1: on, but it cannot be turned off from here', async () => {
    const { dialog } = open(real(true), { isolated: false, source: 'env' })
    const sw = await within(dialog).findByRole('switch', { name: 'Write to real data' })
    expect(sw).toBeChecked()
    expect(dialog).toHaveTextContent('CORTEX_WRITE_REAL_DATA=1')
    expect(within(dialog).queryByRole('button', { name: 'Turn off writing' })).toBeNull()
  })

  it('the marker being on is not enough if the folder is read-only (Swift app open)', async () => {
    const boot = makeBoot({ dataDir: { path: REAL, isolated: false, writable: false, readonlyReason: { kind: 'swiftAppRunning' } } })
    const { dialog } = open(boot, { isolated: false, source: 'passaggio', marker: MARKER, backupExists: true })
    const sw = await within(dialog).findByRole('switch', { name: 'Write to real data' })
    expect(sw).not.toBeChecked()
    expect(dialog).toHaveTextContent('Cortex (Swift) is open')
    // It does not say «Off» nor explain how to turn it on: it is on, only suspended.
    expect(dialog).toHaveTextContent('On since the switch-over of ' + MARKER.enabledAt + ', but Cortex Tauri is read-only right now')
    expect(dialog).toHaveTextContent('scripts/passaggio-dati.sh --esegui --disabilita')
    expect(dialog).not.toHaveTextContent('Off:')
    expect(within(dialog).queryByRole('button', { name: 'Turn off writing' })).toBeNull()
  })

  it('the type validator', () => {
    expect(isRealDataStatus({ isolated: false, source: 'passaggio', marker: MARKER, backupExists: true, enableCommand: 'x' })).toBe(true)
    expect(isRealDataStatus({ isolated: false, source: 'tutti', marker: null, backupExists: false, enableCommand: 'x' })).toBe(false)
    expect(isRealDataStatus({ isolated: false, source: null, marker: { ...MARKER, extra: 1 }, backupExists: false, enableCommand: 'x' })).toBe(false)
  })
})
