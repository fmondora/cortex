// T3: Attenzioni (raggruppamento, conteggi, badge), «In esecuzione ora», temi personalizzati, Impostazioni.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import App from '../App'
import { badgeCount, countText, disturbs, elapsed, groupAttentions, headline, kindsLine, starterLabel, summaryLine } from '../attention/model'
import type { BootInfo, DesignTokens, ThemeMeta } from '../ipc/types'
import { useAttention } from '../state/attention'
import { DEFAULT_SETTINGS, useApp } from '../state/store'
import { cssColor, customThemeCss, onColor } from '../themes/custom'
import { effectiveThemeId, resolveTheme, themeAttrs } from '../themes/theme'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { attention, fakeBackend, makeBoot, resetStore, runningItem, THREE } from './helpers'

beforeEach(resetStore)

const [ALFA, BETA] = THREE
const PROJECTS = [
  { id: ALFA.id, name: 'cortex' },
  { id: BETA.id, name: 'sito' },
]

describe('modello delle Attenzioni', () => {
  const items = [
    attention('A1', { projectId: ALFA.id, urgent: true, kind: 'sessionFailed', createdAt: '2026-12-05T09:00:00Z' }),
    attention('A2', { projectId: ALFA.id, createdAt: '2026-12-05T11:00:00Z' }),
    attention('A3', { projectId: ALFA.id.toLowerCase(), createdAt: '2026-12-05T10:00:00Z' }),
    attention('A4', { projectId: ALFA.id, kind: 'chatDenied', createdAt: '2026-12-05T08:00:00Z' }),
    attention('B1', { projectId: BETA.id, botId: 'revisore', kind: 'botProposal' }),
    attention('N1', { botId: 'revisore', kind: 'memoryPending', urgent: true }),
  ]

  it('raggruppa per progetto: urgenti prima, poi i più recenti; gruppi con urgenti in cima', () => {
    const g = groupAttentions(items, 'project', PROJECTS)
    expect(g.map((x) => x.label)).toEqual(['cortex', 'No project', 'sito'])
    expect(g[0].items.map((a) => a.id)).toEqual(['A1', 'A2', 'A3', 'A4'])
    expect(summaryLine(g[0])).toBe('cortex: 4, 1 urgent')
    expect(summaryLine(g[2])).toBe('sito: 1')
  })

  it('raggruppa per bot, con «Senza bot» per il resto', () => {
    const g = groupAttentions(items, 'bot', [], [{ id: 'revisore', name: 'Revisore' }])
    expect(g.map((x) => [x.label, x.items.length, x.urgent])).toEqual([
      ['No bot', 4, 1],
      ['Revisore', 2, 1],
    ])
  })

  it('i conteggi «N, M urgenti» e le righe dei tipi', () => {
    expect(countText(3, 0)).toBe('3')
    expect(countText(4, 1)).toBe('4, 1 urgent')
    expect(countText(5, 2)).toBe('5, 2 urgent')
    expect(kindsLine(items.slice(0, 4))).toBe('1 failed Session · 2 terminals waiting for you · 1 permission to decide')
    expect(headline([])).toMatch(/waiting for you/)
    expect(headline(items.slice(0, 2))).toBe('2 things are waiting for you, 1 urgent.')
  })

  it('il badge conta solo quelle che disturbano: aperte e non informative', () => {
    const list = [
      attention('X1'),
      attention('X2', { urgent: true }),
      attention('I1', { kind: 'info' }),
      attention('I2', { kind: 'info', urgent: true }),
      attention('R1', { resolvedAt: '2026-12-05T12:00:00Z' }),
    ]
    expect(list.filter(disturbs).map((a) => a.id)).toEqual(['X1', 'X2'])
    expect(badgeCount(list)).toBe(2)
    expect(badgeCount([])).toBe(0)
  })

  it('chi ha avviato e da quanto', () => {
    expect(starterLabel({ type: 'user' })).toBe('started by you')
    expect(starterLabel({ type: 'bot', id: 'revisore' }, { bots: [{ id: 'revisore', name: 'Revisore' }] })).toBe('by bot Revisore')
    expect(starterLabel({ type: 'schedule' })).toBe('by a schedule')
    const t0 = Date.parse('2026-12-05T10:00:00.000Z')
    expect(elapsed('2026-12-05T10:00:00.000Z', t0 + 12_000)).toBe('12 s')
    expect(elapsed('2026-12-05T10:00:00.000Z', t0 + 3 * 60_000)).toBe('3 min')
    expect(elapsed('2026-12-05T10:00:00.000Z', t0 + 65 * 60_000)).toBe('1 h 05 min')
  })
})

describe('pagina Attenzioni e barra', () => {
  const list = [
    attention('A1', { projectId: ALFA.id, urgent: true, kind: 'sessionFailed', source: { type: 'session', id: 'S1' }, title: 'La Sessione «pagina» è fallita' }),
    attention('A2', { projectId: ALFA.id, title: '“zsh” is waiting for you' }),
    attention('B1', { projectId: BETA.id, kind: 'chatDenied', source: { type: 'chat', id: 'C1' }, title: 'The chat “x” asks for a permission' }),
    attention('I1', { kind: 'info', title: 'Tema importato' }),
  ]

  async function open(boot: BootInfo = makeBoot()) {
    const be = fakeBackend(boot, [], [], list, [runningItem('session', 'S9', { projectId: ALFA.id, title: 'Claude Code · Pagina', startedBy: { type: 'bot', id: 'revisore' }, startedByName: 'Revisore' })])
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    await waitFor(() => expect(useAttention.getState().attentions).toHaveLength(4))
    return be
  }

  it('il badge della barra conta solo quelle che disturbano; «In corso» il numero in esecuzione', async () => {
    await open()
    expect(screen.getByTestId('attention-badge')).toHaveTextContent('3')
    expect(screen.getByRole('button', { name: 'Attention: 3, 1 urgent' })).toBeInTheDocument()
    await waitFor(() => expect(screen.getByTestId('running-badge')).toHaveTextContent('1'))
  })

  it('in testa «In esecuzione ora», poi i gruppi; «Non disturbano» in fondo', async () => {
    const be = await open()
    fireEvent.click(screen.getByRole('button', { name: /^Attention/ }))
    const running = await screen.findByRole('region', { name: 'Running now' })
    expect(within(running).getByText('Claude Code · Pagina')).toBeInTheDocument()
    expect(within(running).getByText('by bot Revisore')).toBeInTheDocument()
    const groups = screen.getAllByTestId('attention-group')
    expect(groups.map((g) => g.textContent)).toEqual([expect.stringContaining('alfa: 2, 1 urgent'), expect.stringContaining('beta: 1')])
    expect(screen.getAllByTestId('attention-card')).toHaveLength(4)
    expect(within(screen.getByRole('region', { name: 'Not disturbing' })).getByText('Tema importato')).toBeInTheDocument()

    // Le righe di riepilogo si chiudono e si riaprono.
    fireEvent.click(groups[0])
    expect(groups[0]).toHaveAttribute('aria-expanded', 'false')
    expect(screen.getAllByTestId('attention-card')).toHaveLength(2)

    // Per bot.
    fireEvent.click(screen.getByRole('radio', { name: 'By bot' }))
    expect(screen.getAllByTestId('attention-group')[0]).toHaveTextContent('No bot: 3, 1 urgent')

    // «Ho visto» la toglie subito e la risolve in Rust.
    const card = screen.getAllByTestId('attention-card').find((c) => c.textContent?.includes('is waiting for you'))!
    fireEvent.click(within(card).getByRole('button', { name: 'Seen' }))
    expect(be.api.resolveAttention).toHaveBeenCalledWith('A2', 'ack')
    await waitFor(() => expect(screen.getByTestId('attention-badge')).toHaveTextContent('2'))
  })

  it('«Apri» porta alla sorgente; Ferma chiede a Rust di fermare', async () => {
    const be = await open()
    fireEvent.click(screen.getByRole('button', { name: /^Attention/ }))
    const card = (await screen.findAllByTestId('attention-card')).find((c) => c.textContent?.includes('asks for a permission'))!
    fireEvent.click(within(card).getByRole('button', { name: 'Open' }))
    expect(useApp.getState().selection).toEqual({ kind: 'project', id: BETA.id })
    expect(be.api.loadChat).toHaveBeenCalledWith(BETA.id, 'C1')
    // Aprire non la risolve: la risolve la chat a schermo (set_focus).
    expect(be.api.resolveAttention).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: /^Running: 1$/ }))
    fireEvent.click(await screen.findByRole('button', { name: 'Stop Claude Code · Pagina' }))
    expect(be.api.stopRunning).toHaveBeenCalledWith('session:S9')
  })

  it('riporta a Rust il fuoco: chat a schermo solo con la finestra in primo piano', async () => {
    const be = await open()
    await waitFor(() => expect(be.api.setFocus).toHaveBeenCalled())
    expect(be.api.setFocus).toHaveBeenLastCalledWith({ terminalId: null, chatId: null })
  })
})

const tokens = (): DesignTokens => {
  const boot = JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', 'boot-info.json'), 'utf8')) as BootInfo
  return boot.themes.find((t) => t.custom)!.tokens!
}

describe('temi personalizzati', () => {
  it('i colori: esadecimali, opacità, colori di sistema fissi; i semantici restano di Cortex', () => {
    expect(cssColor({ light: '#3065ab', dark: '#63bbe8', opacity: null }, 'dark')).toBe('#63bbe8')
    expect(cssColor({ light: '#3065ab', dark: null, opacity: null }, 'dark')).toBe('#3065ab')
    expect(cssColor({ light: '#000000', dark: null, opacity: 0.5 }, 'light')).toBe('rgb(0 0 0 / 0.5)')
    expect(cssColor({ light: 'system:red', dark: null, opacity: null }, 'dark')).toBe('#ff453a')
    expect(cssColor({ light: 'system:secondary', dark: null, opacity: null }, 'light')).toBeNull()
    expect(onColor('#ffffff')).toBe('#16151f')
    expect(onColor('#3065ab')).toBe('#ffffff')
  })

  it('il CSS è limitato al tema e alla variante', () => {
    const css = customThemeCss(tokens())
    expect(css).toContain('[data-look][data-theme="notte-blu"][data-mode="light"] {')
    expect(css).toContain('--accent: #3065ab;')
    expect(css).toContain('--bg: #141a26;')
    expect(css).toMatch(/--ui-font: Roboto, "Helvetica Neue"/)
    expect(css).toContain('--radius-md: 8px;')
  })

  it('un nome di carattere non può uscire dal blocco CSS', () => {
    const t = tokens()
    t.typography.family = 'Evil"\n} body { background: url(http://x) } x {'
    const css = customThemeCss(t)
    expect(css).not.toMatch(/url\(|body \{|\n\}\s*body/)
    expect(css.match(/\{/g)).toHaveLength(3)
    expect(css.match(/\}/g)).toHaveLength(3)
  })

  it('un tema personalizzato si sceglie solo se ha token validi', () => {
    expect(effectiveThemeId(null, 'notte-blu')).toBe('system')
    expect(effectiveThemeId(null, 'notte-blu', ['notte-blu'])).toBe('notte-blu')
    const r = resolveTheme('notte-blu', 'dark', false)
    expect(r).toEqual({ id: 'notte-blu', look: 'cortex', mode: 'dark', custom: true })
    expect(themeAttrs(r)).toEqual({ 'data-look': 'cortex', 'data-mode': 'dark', 'data-theme': 'notte-blu' })
    expect(themeAttrs(resolveTheme('system', 'light', false))).toEqual({ 'data-look': 'cortex', 'data-mode': 'light' })
  })

  it("si applica all'app e si sceglie dalle Impostazioni", async () => {
    const notte: ThemeMeta = { id: 'notte-blu', name: 'Notte blu', custom: true, tokens: tokens() }
    const boot = makeBoot({ themes: [...makeBoot().themes, notte], settings: { ...DEFAULT_SETTINGS, themeId: 'notte-blu', variant: 'dark' } })
    render(<App api={fakeBackend(boot).api} />)
    await screen.findAllByTestId('project-tile')
    expect(document.documentElement.dataset.theme).toBe('notte-blu')
    expect(document.documentElement.dataset.look).toBe('cortex')
    expect(screen.getByTestId('custom-themes').textContent).toContain('--accent: #63bbe8;')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    expect(within(dialog).getByRole('radio', { name: 'Notte blu: Custom' })).toHaveAttribute('aria-checked', 'true')
    fireEvent.click(within(dialog).getByRole('radio', { name: /^TeamSystem/ }))
    expect(document.documentElement.dataset.theme).toBeUndefined()
  })

  it("l'import di un tema non valido mostra l'errore di DesignTokens.validate; uno valido entra fra le schede", async () => {
    const be = fakeBackend()
    be.api.pickThemeFile.mockResolvedValue('/tmp/rotto.json')
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Import theme…' }))
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('The key “id” is missing.')

    const notte: ThemeMeta = { id: 'notte-blu', name: 'Notte blu', custom: true, tokens: tokens() }
    be.api.importTheme.mockImplementation(async () => {
      be.customThemes.push(notte)
      return notte
    })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Import theme…' }))
    expect(await within(dialog).findByText(/Theme “Notte blu” imported/)).toBeInTheDocument()
    expect(within(dialog).getByRole('radio', { name: 'Notte blu: Custom' })).toBeInTheDocument()
  })
})

describe('Impostazioni a sezioni', () => {
  async function openTab(name: string) {
    const be = fakeBackend()
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    expect(within(dialog).getAllByRole('tab').map((t) => t.textContent)).toEqual(['Appearance', 'Chat', 'Terminal', 'Agents', 'Data'])
    fireEvent.click(within(dialog).getByRole('tab', { name }))
    return { be, dialog }
  }

  it('Chat: modo, inattività (30–3600) e archiviazione automatica', async () => {
    const { be, dialog } = await openTab('Chat')
    const mode = await within(dialog).findByRole('combobox', { name: 'Mode of new chats' })
    fireEvent.change(mode, { target: { value: 'plan' } })
    expect(be.api.setAppSettings).toHaveBeenLastCalledWith({ chat: { defaultMode: 'plan', inactivityTimeout: 120, autoArchiveDays: 4 } })

    const timeout = within(dialog).getByRole('spinbutton', { name: 'Inactivity warning' })
    fireEvent.change(timeout, { target: { value: '10' } })
    fireEvent.blur(timeout)
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('The inactivity notice goes from 30 seconds to one hour.')

    fireEvent.change(timeout, { target: { value: '300' } })
    const days = within(dialog).getByRole('spinbutton', { name: 'Archive chats after' })
    fireEvent.change(days, { target: { value: '0' } })
    await act(async () => fireEvent.blur(days))
    await waitFor(() => expect(useApp.getState().settings.chatAutoArchiveDays).toBe(0))
  })

  it('Terminale: WebGL e carattere', async () => {
    const { dialog } = await openTab('Terminal')
    expect(within(dialog).getByRole('switch', { name: 'Draw with WebGL' })).toBeChecked()
    expect(within(dialog).getByRole('textbox', { name: 'Terminal font' })).toBeInTheDocument()
  })

  it('Agenti: registro con rilevamento, variabili solo per nome, Salva', async () => {
    const { be, dialog } = await openTab('Agents')
    const cards = await within(dialog).findAllByTestId('agent-card')
    expect(cards).toHaveLength(2)
    expect(cards[0]).toHaveTextContent('not found · not found in PATH')
    expect(cards[1]).toHaveTextContent('Environment variables: OPENAI_API_KEY')
    fireEvent.change(within(cards[1]).getByRole('textbox', { name: 'Executable of Agente finto' }), { target: { value: '/tmp/altro' } })
    fireEvent.click(within(cards[1]).getByRole('button', { name: 'Save' }))
    expect(be.api.setAppSettings).toHaveBeenLastCalledWith({ agent: { kind: 'custom', name: 'Agente finto', executable: '/tmp/altro', arguments: ['{prompt}'], continueArguments: [] } })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Detect again' }))
    await waitFor(() => expect(be.api.detectAgents).toHaveBeenCalled())
  })

  it('Dati: cartella e stato', async () => {
    const { dialog } = await openTab('Data')
    expect(within(dialog).getByText('/tmp/cortex-test')).toBeInTheDocument()
    expect(within(dialog).getByText(/Isolated \(CORTEX_DATA_DIR\) · writable/)).toBeInTheDocument()
  })
})
