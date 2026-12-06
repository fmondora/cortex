// T9 §3: a uniform interface. The glossary (`ui/labels.ts`) has unique names in sentence case and one
// tab order; in the real DOM, for project, bot and rail pages, every navigation item (rail, sidebar,
// tabs, breadcrumbs, `h1`, `aria-label` of those regions) comes from the glossary or is data (name,
// title), and no level repeats its parent (`ui/navCheck.ts`, the same check the T9 smoke does in the
// test window). T13a: and nothing on screen is Italian except the data (`ui/italian.ts`).
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { AgentDetail, AgenticMap, MarketplacesView } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useWork, type Pane } from '../state/work'
import { BOT_PANE_TABS, chatTitle, fromGlossary, GLOSSARY, L, PROJECT_PANE_TABS, SIDEBAR_TABS, TAB_ORDER, TEMPLATES } from '../ui/labels'
import { italianStrings, looksItalian } from '../ui/italian'
import { navLevels, ownText, repeatedLabels } from '../ui/navCheck'
import { fixtureData } from './fixtureData'
import { conversation, fakeBackend, makeBoot, makeBot, msg, resetStore, sessionView, THREE } from './helpers'

const P = THREE[0].id
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T
const REV = '.claude/agents/revisore.md'

/** Le voci di navigazione visibili, con dove stanno. */
function navStrings(): { where: string; text: string }[] {
  const out: { where: string; text: string }[] = []
  const add = (where: string, text: string | null | undefined) => {
    const t = (text ?? '').replace(/\s+/g, ' ').trim()
    if (t) out.push({ where, text: t })
  }
  const rail = document.querySelector(`aside[aria-label="${L.navigation}"]`)
  expect(rail, 'barra 1').not.toBeNull()
  add('barra 1', rail!.getAttribute('aria-label'))
  for (const s of rail!.querySelectorAll('[role=separator]')) add('barra 1 · sezione', s.getAttribute('aria-label'))
  for (const b of rail!.querySelectorAll('button')) {
    if (b.matches('[data-testid=project-tile], [data-testid=bot-tile], [aria-keyshortcuts]')) continue // dati, o il ⌘B
    add('barra 1 · voce', b.getAttribute('data-label'))
    add('barra 1 · aria-label', b.getAttribute('aria-label'))
    if (b.matches('[data-settings-toggle]')) add('barra 1 · voce', b.textContent)
  }
  const side = document.querySelector('[data-testid="sidebar2"][data-open="true"]')
  if (side) {
    for (const e of side.querySelectorAll('aside[aria-label], ul[aria-label], section[aria-label], [role=tablist][aria-label], [role=tree][aria-label]')) add('barra 2 · aria-label', e.getAttribute('aria-label'))
    for (const e of side.querySelectorAll('h2, h3, [role=tab], [data-nav]')) add(`barra 2 · ${e.tagName.toLowerCase()}`, ownText(e))
  }
  const main = document.querySelector('main')!
  for (const e of main.querySelectorAll(`[role=tablist][aria-label="${L.projectPane}"], [role=tablist][aria-label="${L.botPane}"]`)) {
    add('riquadro · aria-label', e.getAttribute('aria-label'))
    for (const t of e.querySelectorAll('[role=tab]')) add('riquadro · tab', t.textContent)
  }
  for (const n of main.querySelectorAll('nav[aria-label]')) add('riquadro · aria-label', n.getAttribute('aria-label'))
  for (const c of main.querySelectorAll('[data-crumb]')) add('riquadro · briciola', ownText(c))
  for (const h of main.querySelectorAll('h1')) add('riquadro · h1', ownText(h))
  return out
}

/** No item outside the glossary, no level repeating its parent, no Italian outside the data. */
function expectUniform(data: string[], label: string) {
  const outside = navStrings().filter((s) => !fromGlossary(s.text, data) || (looksItalian(s.text) && !data.includes(s.text)))
  expect(outside, `${label}: items outside the glossary`).toEqual([])
  expect(repeatedLabels(document), `${label}: repetitions`).toEqual([])
  expect(italianStrings(document.body, [...data, ...FIXTURE_TEXT]), `${label}: Italian on screen`).toEqual([])
}

/** The Italian data the tests show (agent descriptions, file names…): see `fixtureData.ts`. */
const FIXTURE_TEXT = fixtureData()

const flush = () => act(async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0))
})

beforeEach(() => resetStore())

describe('glossario', () => {
  it('nomi unici, sentence case, niente sinonimi vietati', () => {
    const values = Object.values(L)
    expect(new Set(values).size).toBe(values.length)
    const proper = new Set(['AI', 'MCP', 'SOUL', 'MEMORY', 'TeamSystem', 'Cortex', 'Finder'])
    for (const v of values) {
      expect(v.charAt(0), v).toBe(v.charAt(0).toLocaleUpperCase('en'))
      for (const w of v.split(/[\s'·(),]+/).slice(1)) if (w && !proper.has(w)) expect(w, `«${v}»: «${w}» in maiuscolo`).toBe(w.toLocaleLowerCase('en'))
      expect(v).not.toMatch(/^[A-ZÀ-Ý\s]{4,}$/)
    }
    expect(values).not.toContain('Bot settings')
    expect(values.some((v) => typeof v === 'string' && /conversation/i.test(v))).toBe(false)
    for (const v of values) if (typeof v === 'string') expect(looksItalian(v), v).toBeNull()
    expect(L.settings).toBe('Settings')
    expect(L.running).toBe('Running')
    expect(L.runningNow).toBe('Running now')
    expect(GLOSSARY.has('All bots')).toBe(true)
  })

  it('un ordine unico dei tab: Chat · Terminale · File · Agenti', () => {
    expect(TAB_ORDER).toEqual(['chat', 'terminal', 'files', 'agents'])
    expect(PROJECT_PANE_TABS.map((t) => t.label)).toEqual(['Chat', 'Terminal', 'Files', 'Agents'])
    // Il bot salta Terminale; nel riquadro aggiunge Impostazioni in coda.
    expect(BOT_PANE_TABS.map((t) => t.label)).toEqual(['Chat', 'Files', 'Agents', 'Settings'])
    // La barra 2 (progetto e bot) salta Terminale, che sta solo nel riquadro.
    expect(SIDEBAR_TABS.map((t) => t.label)).toEqual(['Chat', 'Files', 'Agents'])
    const order = (xs: Pane[]) => xs.filter((x) => TAB_ORDER.includes(x)).map((x) => TAB_ORDER.indexOf(x))
    for (const tabs of [PROJECT_PANE_TABS, BOT_PANE_TABS, SIDEBAR_TABS]) {
      const idx = order(tabs.map((t) => t.value))
      expect(idx).toEqual([...idx].sort((a, b) => a - b))
    }
  })

  it('le etichette composte hanno il loro modello; il titolo predefinito su disco si mostra «Nuova chat»', () => {
    expect(fromGlossary('All bots (49)')).toBe(true)
    expect(fromGlossary('Attention: 3, 1 urgent')).toBe(true)
    expect(fromGlossary('Running: nothing')).toBe(true)
    expect(fromGlossary('The agentic system of alfa')).toBe(true)
    expect(fromGlossary('Bot settings')).toBe(false)
    expect(fromGlossary('Tutti i bot (49)')).toBe(false)
    expect(fromGlossary('System map')).toBe(false)
    expect(fromGlossary('alfa', ['alfa'])).toBe(true)
    expect(TEMPLATES.length).toBeGreaterThan(0)
    expect(chatTitle('Nuova conversazione')).toBe('New chat')
    expect(chatTitle('')).toBe('New chat')
    expect(chatTitle('Come funziona il parser?')).toBe('Come funziona il parser?')
  })

  it('il controllo trova Chat › Chat, File › File, Agenti › Agenti e la briciola uguale al titolo', () => {
    const page = (inner: string) => {
      document.body.innerHTML = `<aside aria-label="Navigation"><button aria-current="page" data-label="alfa"></button></aside>
        <div data-testid="sidebar2" data-open="true"><h2>alfa</h2><div role="tablist"><button role="tab" aria-selected="true">Chat</button><button role="tab" aria-selected="false">Files</button></div></div>
        <main>${inner}</main>`
      return repeatedLabels(document)
    }
    const tabs = (sel: string) => `<div role="tablist" aria-label="Project pane">${['Chat', 'Terminal', 'Files', 'Agents'].map((t) => `<button role="tab" aria-selected="${t === sel}">${t}</button>`).join('')}</div>`
    expect(page(`${tabs('Chat')}<h1>Chat</h1>`)).toContain('«Chat» repeats the tab «Chat»')
    expect(page(`${tabs('Files')}<nav aria-label="Path"><button data-crumb>alfa</button></nav><h1>Files</h1>`)).toContain('tab and title are the same: «Files»')
    expect(page(`${tabs('Agents')}<nav aria-label="Path"><span data-crumb>Agents</span></nav><h1>The agentic system of alfa</h1>`)).toContain('«Agents» repeats the tab «Agents»')
    expect(page(`${tabs('Agents')}<nav aria-label="Path"><span data-crumb>Marketplace</span></nav><h1>Marketplace</h1>`)).toContain('«Marketplace» repeats «Marketplace»')
    expect(page(`${tabs('Chat')}<h1>Come funziona il parser?</h1>`)).toEqual([])
    expect(navLevels(document)).toMatchObject({ thing: ['alfa', 'alfa'], section: ['Chat', 'Chat'], title: 'Come funziona il parser?' })
    document.body.innerHTML = ''
  })
})

describe('interfaccia: nessuna voce fuori glossario, nessun livello che ripete il padre', () => {
  it('progetto: barra 2 e riquadro, Chat · File · Agenti · Sessione', async () => {
    const chats = [conversation('C1', P, [], { title: 'Nuova conversazione' }), conversation('C2', P, [msg('U', 'user', 'Come funziona il parser?')])]
    const sessions = [sessionView('S1', P, { title: 'Sessione S1' })]
    const be = fakeBackend(makeBoot(), chats, sessions, [], [], { 'note/a.md': '# A\n', 'README.md': 'x' })
    be.agentic.maps.set(P, { ...sample<AgenticMap>('agentic-map.json'), placeId: P })
    be.agentic.details.set(`${P}|${REV}`, sample<AgentDetail>('agent-detail.json'))
    be.agentic.markets.set(P, sample<MarketplacesView>('marketplaces.json'))
    act(() => useApp.getState().init(makeBoot(), be.api))
    act(() => useAgentic.getState().setApi(be.api))
    // Prima beta, che non ha chat: lo stato vuoto.
    act(() => useApp.getState().select({ kind: 'project', id: THREE[1].id }))
    render(<Shell />)
    await flush()
    const map = sample<AgenticMap>('agentic-map.json')
    const data = ['alfa', 'beta', 'gamma mancante', 'note', 'Sessione S1', 'Come funziona il parser?', ...map.agents.map((a) => a.name), ...map.pipelines.map((p) => p.name)]

    // Barra 2: stesso ordine del riquadro, senza Terminale; si apre su Chat.
    const side = () => within(screen.getByTestId('sidebar2'))
    expect(side().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'Files', 'Agents'])
    expect(side().getByRole('tab', { name: 'Chat' })).toHaveAttribute('aria-selected', 'true')
    const pane = () => within(screen.getByRole('tablist', { name: 'Project pane' }))
    expect(pane().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'Terminal', 'Files', 'Agents'])

    // Chat senza chat aperta: il titolo è lo stato vuoto, non «Chat».
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('No chats yet')
    expect(screen.queryByRole('heading', { level: 1, name: 'Chat' })).toBeNull()
    expectUniform(data, 'chat vuota')
    act(() => useApp.getState().select({ kind: 'project', id: P }))
    await flush()

    // Una chat col titolo predefinito su disco: «Nuova chat», in barra 2 e nel titolo.
    await act(() => useChats.getState().openChat(P, 'C1'))
    await flush()
    expect(screen.getByTestId('chat-title')).toHaveTextContent(/^New chat$/)
    expect(side().queryByText('Nuova conversazione')).toBeNull()
    expect(navLevels(document)).toMatchObject({ section: ['Chat', 'Chat'], title: 'New chat' })
    expectUniform(data, 'chat nuova')
    await act(() => useChats.getState().openChat(P, 'C2'))
    await flush()
    expectUniform(data, 'chat con titolo')

    // File: niente «File» come titolo né come briciola, le briciole partono dalla cartella.
    fireEvent.click(side().getByRole('tab', { name: 'Files' }))
    act(() => useWork.getState().setPane(P, 'files'))
    await flush()
    expect(within(screen.getByRole('main')).queryByRole('heading', { level: 1, name: 'Files' })).toBeNull()
    expect(navLevels(document).crumbs).toEqual(['alfa'])
    expectUniform(data, 'file')
    act(() => useFiles.getState().browse(P, 'note'))
    await flush()
    expect(navLevels(document).crumbs).toEqual(['alfa', 'note'])
    expectUniform(data, 'file › note')

    // Agenti: la Mappa senza briciole; sotto, solo «Mappa» per tornare, mai «Agenti».
    fireEvent.click(side().getByRole('tab', { name: 'Agents' }))
    expect(side().getByTestId('open-agentic-map')).toHaveTextContent(/^Map/)
    act(() => useWork.getState().setPane(P, 'agents'))
    await screen.findByTestId('agentic-map')
    expect(navLevels(document)).toMatchObject({ section: ['Agents', 'Agents'], crumbs: [], title: 'The agentic system of alfa' })
    expectUniform(data, 'mappa')
    act(() => useAgentic.getState().go(P, { type: 'agent', path: REV }))
    await screen.findByTestId('agent-detail')
    expect(navLevels(document).crumbs).toEqual(['Map'])
    expectUniform(data, 'agent')
    act(() => useAgentic.getState().go(P, { type: 'market' }))
    await screen.findByTestId('marketplace')
    expect(navLevels(document)).toMatchObject({ crumbs: ['Map'], title: 'Marketplace' })
    expectUniform(data, 'marketplace')

    // Nuova sessione: il tab è «Sessione», il titolo «Nuova sessione»; aperta, il titolo della Sessione.
    act(() => {
      useWork.setState({ currentSession: { ...useWork.getState().currentSession, [P]: null } })
      useWork.getState().setPane(P, 'session')
    })
    await flush()
    expect(pane().getByRole('tab', { name: 'Session' })).toHaveAttribute('aria-selected', 'true')
    expect(pane().queryByRole('tab', { name: 'New session' })).toBeNull()
    expect(screen.getByRole('heading', { level: 1, name: 'New session' })).toBeInTheDocument()
    expectUniform(data, 'nuova sessione')
    act(() => useWork.getState().openSession(P, 'S1'))
    await flush()
    expect(navLevels(document).title).toBe('Sessione S1')
    expectUniform(data, 'Session')
  })

  it('bot: stessi tab della barra 2, Impostazioni in coda nel riquadro, nessun «Impostazioni bot»', async () => {
    const bot = makeBot(1, { name: 'Formale', pinned: true })
    const be = fakeBackend(makeBoot(), [], [], [], [], {}, [bot])
    act(() => useApp.getState().init(makeBoot(), be.api))
    act(() => useAgentic.getState().setApi(be.api))
    render(<Shell />)
    await flush()
    expect(useBots.getState().load).not.toBeNull()
    fireEvent.click(screen.getByTestId('bot-tile'))
    await flush()
    const data = ['alfa', 'beta', 'gamma mancante', 'Formale']
    const side = () => within(screen.getByTestId('sidebar2'))
    expect(side().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'Files', 'Agents'])
    const pane = () => within(screen.getByRole('tablist', { name: 'Bot pane' }))
    expect(pane().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'Files', 'Agents', 'Settings'])
    expect(screen.queryByText('Bot settings')).toBeNull()
    expectUniform(data, 'bot · chat')
    for (const tab of ['Files', 'Agents'] as const) {
      fireEvent.click(side().getByRole('tab', { name: tab }))
      fireEvent.click(pane().getByRole('tab', { name: tab }))
      await flush()
      expectUniform(data, `bot · ${tab}`)
    }
    fireEvent.click(side().getByRole('button', { name: 'Settings' }))
    await flush()
    expect(pane().getByRole('tab', { name: 'Settings' })).toHaveAttribute('aria-selected', 'true')
    expect(navLevels(document).title).toBe('Formale')
    expectUniform(data, 'bot · impostazioni')
  })

  it('barra 1: Attenzioni, In corso, Tutti i bot (aria-label intero, «Tutti» visibile)', async () => {
    const be = fakeBackend(makeBoot(), [], [], [], [], {}, [makeBot(1), makeBot(2)])
    act(() => useApp.getState().init(makeBoot(), be.api))
    render(<Shell />)
    await flush()
    const data = ['alfa', 'beta', 'gamma mancante']
    const rail = within(screen.getByRole('complementary', { name: 'Navigation' }))
    expect(rail.getByTestId('all-bots')).toHaveAccessibleName('All bots (2)')
    expect(rail.getByTestId('all-bots')).toHaveTextContent('All (2)')
    expect(rail.getByRole('button', { name: 'Running: nothing' })).toBeInTheDocument()
    for (const kind of ['attention', 'running', 'bots'] as const) {
      act(() => useApp.getState().select({ kind }))
      await flush()
      expectUniform(data, kind)
    }
    expect(screen.getByRole('heading', { level: 1, name: 'All bots (2)' })).toBeInTheDocument()
  })
})
