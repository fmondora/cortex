// T8: «Scrivi sui dati reali» in Impostazioni › Dati. Si accende solo dallo script del passaggio
// (o da CORTEX_WRITE_REAL_DATA=1); dall'app si può soltanto spegnere, con conferma.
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
  fireEvent.click(screen.getByTitle('Impostazioni'))
  const dialog = screen.getByRole('dialog', { name: 'Impostazioni' })
  fireEvent.click(within(dialog).getByRole('tab', { name: 'Dati' }))
  return { ...b, dialog }
}

const real = (writable: boolean): BootInfo =>
  makeBoot({ dataDir: { path: REAL, isolated: false, writable, readonlyReason: writable ? null : { kind: 'realDataProtected' } } })

beforeEach(() => resetStore())

describe('Scrivi sui dati reali', () => {
  it('sulla cartella isolata non conta: spento e fermo', async () => {
    const { dialog } = open(makeBoot())
    const sw = await within(dialog).findByRole('switch', { name: 'Scrivi sui dati reali' })
    expect(sw).not.toBeChecked()
    expect(sw).toBeDisabled()
    expect(dialog).toHaveTextContent('Cartella isolata (CORTEX_DATA_DIR): qui si scrive sempre')
    expect(within(dialog).queryByRole('button', { name: 'Spegni la scrittura' })).toBeNull()
  })

  it('dati reali protetti: spento, e dice il comando del passaggio (non si accende da qui)', async () => {
    const { dialog, api } = open(real(false), { isolated: false })
    const sw = await within(dialog).findByRole('switch', { name: 'Scrivi sui dati reali' })
    expect(sw).not.toBeChecked()
    expect(sw).toBeDisabled()
    expect(dialog).toHaveTextContent('scripts/passaggio-dati.sh --esegui --abilita')
    expect(dialog).toHaveTextContent('backup completo')
    fireEvent.click(sw)
    expect(api.disableRealDataWriting).not.toHaveBeenCalled()
    expect(screen.getByRole('status')).toHaveTextContent('Dati reali protetti')
  })

  it('acceso dal passaggio: si spegne con conferma e torna subito in sola lettura', async () => {
    const { dialog, api } = open(real(true), { isolated: false, source: 'passaggio', marker: MARKER, backupExists: true })
    const sw = await within(dialog).findByRole('switch', { name: 'Scrivi sui dati reali' })
    expect(sw).toBeChecked()
    expect(dialog).toHaveTextContent(MARKER.backup)
    expect(screen.queryByRole('status')).toBeNull()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Spegni la scrittura' }))
    expect(api.disableRealDataWriting).not.toHaveBeenCalled()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Spegni' }))
    await screen.findByRole('status')
    expect(api.disableRealDataWriting).toHaveBeenCalledTimes(1)
    expect(sw).not.toBeChecked()
    expect(useApp.getState().boot?.dataDir).toMatchObject({ writable: false, readonlyReason: { kind: 'realDataProtected' } })
    expect(screen.getByRole('status')).toHaveTextContent('Dati reali protetti')
    expect(dialog).toHaveTextContent('Ultimo backup: ' + MARKER.backup)
  })

  it('acceso da CORTEX_WRITE_REAL_DATA=1: acceso ma non si spegne da qui', async () => {
    const { dialog } = open(real(true), { isolated: false, source: 'env' })
    const sw = await within(dialog).findByRole('switch', { name: 'Scrivi sui dati reali' })
    expect(sw).toBeChecked()
    expect(dialog).toHaveTextContent('CORTEX_WRITE_REAL_DATA=1')
    expect(within(dialog).queryByRole('button', { name: 'Spegni la scrittura' })).toBeNull()
  })

  it('il marcatore acceso non basta se la cartella è in sola lettura (app Swift aperta)', async () => {
    const boot = makeBoot({ dataDir: { path: REAL, isolated: false, writable: false, readonlyReason: { kind: 'swiftAppRunning' } } })
    const { dialog } = open(boot, { isolated: false, source: 'passaggio', marker: MARKER, backupExists: true })
    const sw = await within(dialog).findByRole('switch', { name: 'Scrivi sui dati reali' })
    expect(sw).not.toBeChecked()
    expect(dialog).toHaveTextContent('Cortex (Swift) è aperto')
    // Non dice «Spenta» né spiega come accenderla: è accesa, solo sospesa.
    expect(dialog).toHaveTextContent('Accesa dal passaggio del ' + MARKER.enabledAt + ', ma adesso Cortex Tauri è in sola lettura')
    expect(dialog).toHaveTextContent('scripts/passaggio-dati.sh --esegui --disabilita')
    expect(dialog).not.toHaveTextContent('Spenta:')
    expect(within(dialog).queryByRole('button', { name: 'Spegni la scrittura' })).toBeNull()
  })

  it('il validatore del tipo', () => {
    expect(isRealDataStatus({ isolated: false, source: 'passaggio', marker: MARKER, backupExists: true, enableCommand: 'x' })).toBe(true)
    expect(isRealDataStatus({ isolated: false, source: 'tutti', marker: null, backupExists: false, enableCommand: 'x' })).toBe(false)
    expect(isRealDataStatus({ isolated: false, source: null, marker: { ...MARKER, extra: 1 }, backupExists: false, enableCommand: 'x' })).toBe(false)
  })
})
