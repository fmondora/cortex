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
    expect(g.map((x) => x.label)).toEqual(['cortex', 'Nessun progetto', 'sito'])
    expect(g[0].items.map((a) => a.id)).toEqual(['A1', 'A2', 'A3', 'A4'])
    expect(summaryLine(g[0])).toBe('cortex: 4, 1 urgente')
    expect(summaryLine(g[2])).toBe('sito: 1')
  })

  it('raggruppa per bot, con «Senza bot» per il resto', () => {
    const g = groupAttentions(items, 'bot', [], [{ id: 'revisore', name: 'Revisore' }])
    expect(g.map((x) => [x.label, x.items.length, x.urgent])).toEqual([
      ['Senza bot', 4, 1],
      ['Revisore', 2, 1],
    ])
  })

  it('i conteggi «N, M urgenti» e le righe dei tipi', () => {
    expect(countText(3, 0)).toBe('3')
    expect(countText(4, 1)).toBe('4, 1 urgente')
    expect(countText(5, 2)).toBe('5, 2 urgenti')
    expect(kindsLine(items.slice(0, 4))).toBe('1 Sessione fallita · 2 terminali che ti aspettano · 1 permesso da decidere')
    expect(headline([])).toMatch(/aspettano te/)
    expect(headline(items.slice(0, 2))).toBe('2 cose aspettano te, 1 urgente.')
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
    expect(starterLabel({ type: 'user' })).toBe('avviato da te')
    expect(starterLabel({ type: 'bot', id: 'revisore' }, { bots: [{ id: 'revisore', name: 'Revisore' }] })).toBe('dal bot Revisore')
    expect(starterLabel({ type: 'schedule' })).toBe('da un orario')
    const t0 = Date.parse('2026-12-05T10:00:00.000Z')
    expect(elapsed('2026-12-05T10:00:00.000Z', t0 + 12_000)).toBe('12 s')
    expect(elapsed('2026-12-05T10:00:00.000Z', t0 + 3 * 60_000)).toBe('3 min')
    expect(elapsed('2026-12-05T10:00:00.000Z', t0 + 65 * 60_000)).toBe('1 h 05 min')
  })
})

describe('pagina Attenzioni e barra', () => {
  const list = [
    attention('A1', { projectId: ALFA.id, urgent: true, kind: 'sessionFailed', source: { type: 'session', id: 'S1' }, title: 'La Sessione «pagina» è fallita' }),
    attention('A2', { projectId: ALFA.id, title: '«zsh» ti aspetta' }),
    attention('B1', { projectId: BETA.id, kind: 'chatDenied', source: { type: 'chat', id: 'C1' }, title: 'La chat «x» chiede un permesso' }),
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
    expect(screen.getByRole('button', { name: 'Attenzioni: 3, 1 urgente' })).toBeInTheDocument()
    await waitFor(() => expect(screen.getByTestId('running-badge')).toHaveTextContent('1'))
  })

  it('in testa «In esecuzione ora», poi i gruppi; «Non disturbano» in fondo', async () => {
    const be = await open()
    fireEvent.click(screen.getByRole('button', { name: /^Attenzioni/ }))
    const running = await screen.findByRole('region', { name: 'In esecuzione ora' })
    expect(within(running).getByText('Claude Code · Pagina')).toBeInTheDocument()
    expect(within(running).getByText('by bot Revisore')).toBeInTheDocument()
    const groups = screen.getAllByTestId('attention-group')
    expect(groups.map((g) => g.textContent)).toEqual([expect.stringContaining('alfa: 2, 1 urgente'), expect.stringContaining('beta: 1')])
    expect(screen.getAllByTestId('attention-card')).toHaveLength(4)
    expect(within(screen.getByRole('region', { name: 'Non disturbano' })).getByText('Tema importato')).toBeInTheDocument()

    // Le righe di riepilogo si chiudono e si riaprono.
    fireEvent.click(groups[0])
    expect(groups[0]).toHaveAttribute('aria-expanded', 'false')
    expect(screen.getAllByTestId('attention-card')).toHaveLength(2)

    // Per bot.
    fireEvent.click(screen.getByRole('radio', { name: 'Per bot' }))
    expect(screen.getAllByTestId('attention-group')[0]).toHaveTextContent('Senza bot: 3, 1 urgente')

    // «Ho visto» la toglie subito e la risolve in Rust.
    const card = screen.getAllByTestId('attention-card').find((c) => c.textContent?.includes('ti aspetta'))!
    fireEvent.click(within(card).getByRole('button', { name: 'Ho visto' }))
    expect(be.api.resolveAttention).toHaveBeenCalledWith('A2', 'ack')
    await waitFor(() => expect(screen.getByTestId('attention-badge')).toHaveTextContent('2'))
  })

  it('«Apri» porta alla sorgente; Ferma chiede a Rust di fermare', async () => {
    const be = await open()
    fireEvent.click(screen.getByRole('button', { name: /^Attenzioni/ }))
    const card = (await screen.findAllByTestId('attention-card')).find((c) => c.textContent?.includes('chiede un permesso'))!
    fireEvent.click(within(card).getByRole('button', { name: 'Apri' }))
    expect(useApp.getState().selection).toEqual({ kind: 'project', id: BETA.id })
    expect(be.api.loadChat).toHaveBeenCalledWith(BETA.id, 'C1')
    // Aprire non la risolve: la risolve la chat a schermo (set_focus).
    expect(be.api.resolveAttention).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: /^In corso: 1$/ }))
    fireEvent.click(await screen.findByRole('button', { name: 'Ferma Claude Code · Pagina' }))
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
    fireEvent.click(screen.getByTitle('Impostazioni'))
    const dialog = screen.getByRole('dialog', { name: 'Impostazioni' })
    expect(within(dialog).getByRole('radio', { name: 'Notte blu: Personalizzato' })).toHaveAttribute('aria-checked', 'true')
    fireEvent.click(within(dialog).getByRole('radio', { name: /^TeamSystem/ }))
    expect(document.documentElement.dataset.theme).toBeUndefined()
  })

  it("l'import di un tema non valido mostra l'errore di DesignTokens.validate; uno valido entra fra le schede", async () => {
    const be = fakeBackend()
    be.api.pickThemeFile.mockResolvedValue('/tmp/rotto.json')
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Impostazioni'))
    const dialog = screen.getByRole('dialog', { name: 'Impostazioni' })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Importa tema…' }))
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('Manca la chiave «id»')

    const notte: ThemeMeta = { id: 'notte-blu', name: 'Notte blu', custom: true, tokens: tokens() }
    be.api.importTheme.mockImplementation(async () => {
      be.customThemes.push(notte)
      return notte
    })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Importa tema…' }))
    expect(await within(dialog).findByText(/Tema «Notte blu» importato/)).toBeInTheDocument()
    expect(within(dialog).getByRole('radio', { name: 'Notte blu: Personalizzato' })).toBeInTheDocument()
  })
})

describe('Impostazioni a sezioni', () => {
  async function openTab(name: string) {
    const be = fakeBackend()
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Impostazioni'))
    const dialog = screen.getByRole('dialog', { name: 'Impostazioni' })
    expect(within(dialog).getAllByRole('tab').map((t) => t.textContent)).toEqual(['Aspetto', 'Chat', 'Terminale', 'Agenti', 'Dati'])
    fireEvent.click(within(dialog).getByRole('tab', { name }))
    return { be, dialog }
  }

  it('Chat: modo, inattività (30–3600) e archiviazione automatica', async () => {
    const { be, dialog } = await openTab('Chat')
    const mode = await within(dialog).findByRole('combobox', { name: 'Modo delle chat nuove' })
    fireEvent.change(mode, { target: { value: 'plan' } })
    expect(be.api.setAppSettings).toHaveBeenLastCalledWith({ chat: { defaultMode: 'plan', inactivityTimeout: 120, autoArchiveDays: 4 } })

    const timeout = within(dialog).getByRole('spinbutton', { name: 'Avviso di inattività' })
    fireEvent.change(timeout, { target: { value: '10' } })
    fireEvent.blur(timeout)
    expect(await within(dialog).findByRole('alert')).toHaveTextContent("L'avviso di inattività va da 30 secondi a un'ora.")

    fireEvent.change(timeout, { target: { value: '300' } })
    const days = within(dialog).getByRole('spinbutton', { name: 'Archivia le chat dopo' })
    fireEvent.change(days, { target: { value: '0' } })
    await act(async () => fireEvent.blur(days))
    await waitFor(() => expect(useApp.getState().settings.chatAutoArchiveDays).toBe(0))
  })

  it('Terminale: WebGL e carattere', async () => {
    const { dialog } = await openTab('Terminale')
    expect(within(dialog).getByRole('switch', { name: 'Disegno con WebGL' })).toBeChecked()
    expect(within(dialog).getByRole('textbox', { name: 'Carattere del terminale' })).toBeInTheDocument()
  })

  it('Agenti: registro con rilevamento, variabili solo per nome, Salva', async () => {
    const { be, dialog } = await openTab('Agenti')
    const cards = await within(dialog).findAllByTestId('agent-card')
    expect(cards).toHaveLength(2)
    expect(cards[0]).toHaveTextContent('non trovato · non trovato nel PATH')
    expect(cards[1]).toHaveTextContent("Variabili d'ambiente: OPENAI_API_KEY")
    fireEvent.change(within(cards[1]).getByRole('textbox', { name: 'Eseguibile di Agente finto' }), { target: { value: '/tmp/altro' } })
    fireEvent.click(within(cards[1]).getByRole('button', { name: 'Salva' }))
    expect(be.api.setAppSettings).toHaveBeenLastCalledWith({ agent: { kind: 'custom', name: 'Agente finto', executable: '/tmp/altro', arguments: ['{prompt}'], continueArguments: [] } })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Rileva di nuovo' }))
    await waitFor(() => expect(be.api.detectAgents).toHaveBeenCalled())
  })

  it('Dati: cartella e stato', async () => {
    const { dialog } = await openTab('Dati')
    expect(within(dialog).getByText('/tmp/cortex-test')).toBeInTheDocument()
    expect(within(dialog).getByText(/Isolata \(CORTEX_DATA_DIR\) · scrivibile/)).toBeInTheDocument()
  })
})
