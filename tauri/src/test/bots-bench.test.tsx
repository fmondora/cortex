// T5 bench, separate like the streaming and T4 ones: on the «All bots» page the search among 49 bots
// shows the result in under 500 ms (threshold unchanged; it used to be in the UI test bots.test.tsx,
// where it ran in parallel with the other files and under load measured the machine, not the page).
// The pure filter (< 50 ms) stays in bots.test.tsx.
// Like the streaming bench: an isolated spike repeats the measurement up to twice.
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { fakeBackend, fiftyBots, makeBoot, resetStore } from './helpers'

beforeEach(() => resetStore())

describe('bench bot (T5)', () => {
  it('«All bots»: the search among 49 bots shows in under 500 ms', { retry: 2 }, async () => {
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
