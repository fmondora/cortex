// Bench di T5, a parte come quelli dello streaming e di T4: nella pagina «Tutti i bot» la ricerca
// fra 49 bot mostra il risultato in meno di 500 ms (soglia invariata, prima stava nel test
// d'interfaccia di bots.test.tsx, dove girava in parallelo con gli altri file e sotto carico
// misurava la macchina, non la pagina). Il filtro puro (< 50 ms) resta in bots.test.tsx.
// Come il bench dello streaming: un picco isolato ripete la misura fino a due volte.
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { fakeBackend, fiftyBots, makeBoot, resetStore } from './helpers'

beforeEach(() => resetStore())

describe('bench bot (T5)', () => {
  it('«Tutti i bot»: la ricerca fra 49 bot si vede in meno di 500 ms', { retry: 2 }, async () => {
    const boot = makeBoot()
    const back = fakeBackend(boot, [], [], [], [], {}, fiftyBots())
    act(() => useApp.getState().init(boot, back.api))
    render(<Shell />)
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    fireEvent.click(screen.getByTestId('all-bots'))
    expect(screen.getAllByTestId('bot-row')).toHaveLength(49)
    const t0 = performance.now()
    fireEvent.change(screen.getByLabelText('Search bots'), { target: { value: 'rilegge' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(1))
    expect(performance.now() - t0).toBeLessThan(500)
  })
})
