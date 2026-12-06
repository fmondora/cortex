// T5: bot come cartella, lato interfaccia. Barra 1 (solo fissati, al lavoro o che cercano te),
// «Tutti i bot» (cerca e filtra 50 bot in meno di 50 ms), foglio «Nuovo bot» (nessun progetto
// spuntato, piattaforme non verificate disattivate), spunte sincronizzate con la barra del
// progetto e la riga della coda, Attenzioni silenziose fuori dal badge.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { badgeCount } from '../attention/model'
import { EMPTY_FILTER, filterBots, inRail, isStale, railBots } from '../bots/model'
import type { Attention, BootInfo, BotView } from '../ipc/types'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { fakeBackend, makeBoot, makeBot, resetStore, THREE } from './helpers'

const GROUPS = ['Qualità', 'Documentazione', 'Ricerca']

function fifty(): BotView[] {
  return Array.from({ length: 50 }, (_, i) =>
    makeBot(
      i,
      { group: GROUPS[i % 3], pinned: i % 10 === 0, enabledProjects: i % 4 === 0 ? [THREE[0].id] : [], archived: i === 49, role: i === 7 ? 'Rilegge i diff con calma' : 'Fa cose utili.' },
      { activity: i === 3 ? 'running' : i === 5 ? 'queued' : i === 9 ? 'seeking' : 'idle', pendingMemory: i === 11 ? 2 : 0, lastActiveAt: i === 13 ? '2026-10-01T09:00:00Z' : '2026-12-05T09:00:00Z' },
    ),
  )
}

async function start(bots: BotView[] = [], boot: BootInfo = makeBoot(), attentions: Attention[] = []) {
  const back = fakeBackend(boot, [], [], attentions, [], {}, bots)
  act(() => useApp.getState().init(boot, back.api))
  render(<Shell />)
  await waitFor(() => expect(useBots.getState().load).not.toBeNull())
  return back
}

beforeEach(() => resetStore())

describe('bot: funzioni pure', () => {
  it('50 bot: filtri e ricerca in meno di 50 ms', () => {
    const bots = fifty()
    const now = Date.parse('2026-12-07T10:00:00Z')
    const t0 = performance.now()
    const all = filterBots(bots, EMPTY_FILTER, now)
    const quality = filterBots(bots, { ...EMPTY_FILTER, group: 'Qualità' }, now)
    const onAlfa = filterBots(bots, { ...EMPTY_FILTER, project: THREE[0].id.toLowerCase() }, now)
    const found = filterBots(bots, { ...EMPTY_FILTER, query: 'rilegge DIFF' }, now)
    const active = filterBots(bots, { ...EMPTY_FILTER, state: 'active' }, now)
    const archived = filterBots(bots, { ...EMPTY_FILTER, state: 'archived' }, now)
    const stale = filterBots(bots, { ...EMPTY_FILTER, state: 'stale' }, now)
    for (let i = 0; i < 100; i++) filterBots(bots, { ...EMPTY_FILTER, query: `bot ${i % 50}` }, now)
    const ms = performance.now() - t0
    expect(ms).toBeLessThan(50)
    expect(all).toHaveLength(49)
    expect(all[0].config.pinned).toBe(true)
    expect(quality.every((b) => b.config.group === 'Qualità')).toBe(true)
    expect(onAlfa).toHaveLength(13)
    expect(found.map((b) => b.config.name)).toEqual(['Bot 07'])
    expect(active.map((b) => b.config.name)).toEqual(['Bot 03', 'Bot 05', 'Bot 09'])
    expect(archived.map((b) => b.config.name)).toEqual(['Bot 49'])
    expect(stale.map((b) => b.config.name)).toEqual(['Bot 13'])
  })

  it('in barra 1 solo fissati, al lavoro o che cercano te', () => {
    const bots = fifty()
    const shown = railBots(bots).map((b) => b.config.name)
    // Fissati 0,10,20,30,40 (non 49: archiviato); al lavoro 3, in coda 5, cerca te 9, memoria 11.
    expect(shown).toEqual(['Bot 00', 'Bot 10', 'Bot 20', 'Bot 30', 'Bot 40', 'Bot 03', 'Bot 05', 'Bot 09', 'Bot 11'])
    expect(inRail(makeBot(1, { pinned: true, archived: true }))).toBe(false)
  })

  it('inattivo da 3 settimane: solo se non fissato e fermo', () => {
    const now = Date.parse('2026-12-07T10:00:00Z')
    expect(isStale(makeBot(1, {}, { lastActiveAt: '2026-11-15T10:00:00Z' }), now)).toBe(true)
    expect(isStale(makeBot(1, {}, { lastActiveAt: '2026-11-17T10:00:00Z' }), now)).toBe(false)
    expect(isStale(makeBot(1, { pinned: true }, { lastActiveAt: '2026-01-01T10:00:00Z' }), now)).toBe(false)
  })

  it('le Attenzioni silenziose non contano nel badge', () => {
    const base: Attention = { id: 'A', kind: 'memoryPending', title: 't', detail: '', urgent: false, createdAt: '2026-12-05T10:00:00Z', source: { type: 'memory', id: 'B' }, actions: ['approve', 'reject', 'open'] }
    expect(badgeCount([base, { ...base, id: 'B', quiet: true }, { ...base, id: 'C', kind: 'botFailed', urgent: true }])).toBe(2)
  })
})

describe('bot: interfaccia', () => {
  it('barra 1 con 50 bot mostra solo quelli giusti e «Tutti (49)»', async () => {
    await start(fifty())
    await waitFor(() => expect(screen.getAllByTestId('bot-tile')).toHaveLength(9))
    expect(screen.getByTestId('all-bots')).toHaveTextContent('Tutti (49)')
    // Il pallino: al lavoro, in coda, cerca te, memoria in attesa; nessuno per i fissati fermi.
    expect(screen.getAllByTestId('bot-dot')).toHaveLength(4)
  })

  it('«Tutti i bot»: cerca, filtra per gruppo, fissa e propone di archiviare', async () => {
    const back = await start(fifty())
    fireEvent.click(screen.getByTestId('all-bots'))
    expect(screen.getByRole('heading', { name: 'Tutti i bot (49)' })).toBeInTheDocument()
    expect(screen.getAllByTestId('bot-row')).toHaveLength(49)
    const t0 = performance.now()
    fireEvent.change(screen.getByLabelText('Cerca bot'), { target: { value: 'rilegge' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(1))
    expect(performance.now() - t0).toBeLessThan(500)
    fireEvent.change(screen.getByLabelText('Cerca bot'), { target: { value: '' } })
    fireEvent.change(screen.getByLabelText('Gruppo'), { target: { value: 'Ricerca' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(16))
    fireEvent.change(screen.getByLabelText('Gruppo'), { target: { value: '' } })
    fireEvent.change(screen.getByLabelText('Stato'), { target: { value: 'stale' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(1))
    expect(screen.getByTestId('stale-hint')).toHaveTextContent('inattivo da 3 settimane: archiviare?')
    fireEvent.click(within(screen.getByTestId('stale-hint')).getByRole('button', { name: 'Archivia' }))
    await waitFor(() => expect(back.api.setBotFlags).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000013', { archived: true }))
    fireEvent.change(screen.getByLabelText('Stato'), { target: { value: 'all' } })
    fireEvent.click(screen.getByRole('button', { name: 'Fissa Bot 01 in barra' }))
    await waitFor(() => expect(back.api.setBotFlags).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001', { pinned: true }))
    await waitFor(() => expect(screen.getAllByTestId('bot-tile')).toHaveLength(10))
  })

  it('«Nuovo bot»: dal template, nessun progetto spuntato, Codex «da verificare», poi si apre il bot', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'Nuovo bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'Nuovo bot' })
    fireEvent.click(await within(dialog).findByTestId('bot-template'))
    expect(within(dialog).getByLabelText('Nome')).toHaveValue('Tester')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Avanti' }))
    const codex = within(dialog).getByText('Codex').closest('label')!
    expect(within(codex).getByRole('radio')).toBeDisabled()
    expect(codex).toHaveTextContent('da verificare')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Avanti' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Avanti' }))
    // Progetti: nessuno spuntato.
    const boxes = within(dialog).getAllByRole('checkbox')
    expect(boxes).toHaveLength(3)
    boxes.forEach((b) => expect(b).not.toBeChecked())
    fireEvent.click(within(dialog).getByRole('button', { name: 'Avanti' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Avanti' }))
    expect(within(dialog).getByLabelText('SOUL')).toHaveValue('# Tester\n\nSono pignolo.\n')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Crea il bot' }))
    await waitFor(() => expect(back.api.createBot).toHaveBeenCalledTimes(1))
    expect(back.api.createBot.mock.calls[0][0].enabledProjects).toEqual([])
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(useApp.getState().selection.kind).toBe('bot')
    expect(await screen.findByRole('complementary', { name: 'Barra del bot' })).toHaveTextContent('Tester')
  })

  it('«Descrivilo a parole» prepara una bozza', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'Nuovo bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'Nuovo bot' })
    fireEvent.change(within(dialog).getByLabelText('Descrivilo a parole'), { target: { value: 'rilegge i diff' } })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Prepara la bozza' }))
    await waitFor(() => expect(within(dialog).getByLabelText('Nome')).toHaveValue('Aiutante'))
    expect(back.api.botDraftFromWords).toHaveBeenCalledWith('rilegge i diff')
  })

  it('spunte del bot e della barra del progetto sono le stesse; riga della coda con – M +', async () => {
    const back = await start([makeBot(1, { name: 'Revisore', pinned: true })])
    // Barra del progetto (alfa è selezionato all'avvio).
    const section = await screen.findByRole('region', { name: 'Bot del progetto' })
    const box = within(section).getByRole('checkbox', { name: 'Revisore su questo progetto' })
    expect(box).not.toBeChecked()
    fireEvent.click(box)
    await waitFor(() => expect(back.api.setBotEnabled).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001', THREE[0].id, true))
    await waitFor(() => expect(within(section).getByRole('checkbox', { name: 'Revisore su questo progetto' })).toBeChecked())
    await waitFor(() => expect(within(section).getByTestId('bot-queue')).toHaveTextContent(/Bot contemporanei: 0 di\s+2\s+· in coda: 0/))
    fireEvent.click(within(section).getByRole('button', { name: 'Uno in più' }))
    await waitFor(() => expect(within(section).getByTestId('bot-queue')).toHaveTextContent('di 3'))
    expect(back.api.setProjectMaxBots).toHaveBeenCalledWith(THREE[0].id, 3)
    // Dal bot: la stessa spunta.
    fireEvent.click(screen.getByTestId('bot-tile'))
    const side = await screen.findByRole('complementary', { name: 'Barra del bot' })
    expect(within(side).getByRole('checkbox', { name: 'Abilita su alfa' })).toBeChecked()
    fireEvent.click(within(side).getByRole('checkbox', { name: 'Abilita su alfa' }))
    await waitFor(() => expect(back.api.setBotEnabled).toHaveBeenLastCalledWith('B0000000-0000-4000-8000-000000000001', THREE[0].id, false))
  })

  it('il bot si apre come un progetto: chat della sua cartella, proposta di regola con Applica', async () => {
    const back = await start([makeBot(1, { name: 'Anima', pinned: true }, { soulProposal: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    const card = await screen.findByTestId('soul-proposal')
    expect(card).toHaveTextContent('Nuova regola per Anima: «Scrivi più corto.»')
    expect(card).toHaveTextContent('+ - Scrivi più corto.')
    expect(back.api.listChats).toHaveBeenCalledWith('bot:B0000000-0000-4000-8000-000000000001')
    fireEvent.click(within(card).getByRole('button', { name: 'Applica' }))
    await waitFor(() => expect(back.api.applySoulProposal).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001'))
    await waitFor(() => expect(screen.queryByTestId('soul-proposal')).toBeNull())
  })

  it('Impostazioni del bot: modulo su bot.json, Cronologia SOUL con Ripristina, Elimina nel Cestino', async () => {
    const back = await start([makeBot(1, { name: 'Formale', pinned: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    // Nella barra del bot la voce si chiama «Impostazioni», non «Impostazioni bot»: il contesto basta.
    expect(screen.queryByRole('button', { name: 'Impostazioni bot' })).toBeNull()
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Impostazioni' }))
    expect(within(screen.getByRole('tablist', { name: 'Riquadro del bot' })).getByRole('tab', { name: 'Impostazioni' })).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { level: 1, name: 'Formale' })).toBeInTheDocument()
    const form = await screen.findByRole('form', { name: 'Impostazioni del bot' })
    fireEvent.change(within(form).getByLabelText('Modalità di permesso'), { target: { value: 'acceptEdits' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Salva' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].permissionMode).toBe('acceptEdits')
    const hist = await screen.findByTestId('soul-history')
    fireEvent.click(within(hist).getByRole('button', { name: 'Ripristina' }))
    fireEvent.click(within(hist).getByRole('button', { name: 'Ripristina' }))
    await waitFor(() => expect(back.api.restoreSoul).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001', 1))
    fireEvent.click(screen.getByRole('button', { name: 'Elimina' }))
    fireEvent.click(screen.getByRole('button', { name: 'Sposta nel Cestino' }))
    await waitFor(() => expect(back.api.deleteBot).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001'))
    await waitFor(() => expect(useApp.getState().selection.kind).toBe('bots'))
  })

  it('Attenzione di un bot: raggruppata col suo nome, «Apri» porta al bot', async () => {
    const bot = makeBot(1, { name: 'Tester' })
    const a: Attention = { id: 'A1', kind: 'botFailed', botId: bot.config.id, title: 'Tester: giro non riuscito', detail: 'boh', urgent: true, createdAt: '2026-12-05T10:00:00Z', source: { type: 'bot', id: `${bot.config.id}:giro` }, actions: ['open', 'ack'] }
    const quiet: Attention = { ...a, id: 'A2', kind: 'memoryPending', quiet: true, urgent: false, title: 'Tester vuole ricordare', source: { type: 'memory', id: bot.config.id }, actions: ['approve', 'reject', 'open'] }
    await start([bot], makeBoot(), [a, quiet])
    await waitFor(() => expect(screen.getByTestId('attention-badge')).toHaveTextContent('1'))
    fireEvent.click(screen.getByRole('button', { name: /^Attenzioni/ }))
    expect(await screen.findByRole('region', { name: 'Non disturbano' })).toHaveTextContent('Tester vuole ricordare')
    fireEvent.click(screen.getByRole('radio', { name: 'Per bot' }))
    expect(screen.getByText(/^Tester: 1, 1 urgente/)).toBeInTheDocument()
    fireEvent.click(screen.getAllByRole('button', { name: 'Apri' })[0])
    await waitFor(() => expect(useApp.getState().selection).toEqual({ kind: 'bot', id: bot.config.id }))
  })
})
