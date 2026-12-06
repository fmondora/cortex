// T9 §3: uniformità dell'interfaccia. Il glossario (`ui/labels.ts`) ha nomi unici in sentence case e
// un ordine unico dei tab; nel DOM vero, per progetto, bot e pagine della barra 1, ogni voce di
// navigazione (barra 1, barra 2, tab, briciole, `h1`, `aria-label` di quelle regioni) viene dal
// glossario o è un dato (nome, titolo), e nessun livello ripete il padre (`ui/navCheck.ts`, lo stesso
// controllo che fa lo smoke T9 nella finestra di prova).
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
import { navLevels, ownText, repeatedLabels } from '../ui/navCheck'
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
  for (const e of main.querySelectorAll('[role=tablist][aria-label="Riquadro del progetto"], [role=tablist][aria-label="Riquadro del bot"]')) {
    add('riquadro · aria-label', e.getAttribute('aria-label'))
    for (const t of e.querySelectorAll('[role=tab]')) add('riquadro · tab', t.textContent)
  }
  for (const n of main.querySelectorAll('nav[aria-label]')) add('riquadro · aria-label', n.getAttribute('aria-label'))
  for (const c of main.querySelectorAll('[data-crumb]')) add('riquadro · briciola', ownText(c))
  for (const h of main.querySelectorAll('h1')) add('riquadro · h1', ownText(h))
  return out
}

/** Nessuna voce fuori glossario e nessun livello che ripete il padre. */
function expectUniform(data: string[], label: string) {
  const outside = navStrings().filter((s) => !fromGlossary(s.text, data))
  expect(outside, `${label}: voci fuori glossario`).toEqual([])
  expect(repeatedLabels(document), `${label}: ripetizioni`).toEqual([])
}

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
      expect(v.charAt(0), v).toBe(v.charAt(0).toLocaleUpperCase('it'))
      for (const w of v.split(/[\s'·(),]+/).slice(1)) if (w && !proper.has(w)) expect(w, `«${v}»: «${w}» in maiuscolo`).toBe(w.toLocaleLowerCase('it'))
      expect(v).not.toMatch(/^[A-ZÀ-Ý\s]{4,}$/)
    }
    expect(values).not.toContain('Impostazioni bot')
    expect(values).not.toContain('In esecuzione')
    expect(values.some((v) => /conversazion/i.test(v))).toBe(false)
    expect(L.settings).toBe('Impostazioni')
    expect(L.running).toBe('In corso')
    expect(L.runningNow).toBe('In esecuzione ora')
    expect(GLOSSARY.has('Tutti i bot')).toBe(true)
  })

  it('un ordine unico dei tab: Chat · Terminale · File · Agenti', () => {
    expect(TAB_ORDER).toEqual(['chat', 'terminal', 'files', 'agents'])
    expect(PROJECT_PANE_TABS.map((t) => t.label)).toEqual(['Chat', 'Terminale', 'File', 'Agenti'])
    // Il bot salta Terminale; nel riquadro aggiunge Impostazioni in coda.
    expect(BOT_PANE_TABS.map((t) => t.label)).toEqual(['Chat', 'File', 'Agenti', 'Impostazioni'])
    // La barra 2 (progetto e bot) salta Terminale, che sta solo nel riquadro.
    expect(SIDEBAR_TABS.map((t) => t.label)).toEqual(['Chat', 'File', 'Agenti'])
    const order = (xs: Pane[]) => xs.filter((x) => TAB_ORDER.includes(x)).map((x) => TAB_ORDER.indexOf(x))
    for (const tabs of [PROJECT_PANE_TABS, BOT_PANE_TABS, SIDEBAR_TABS]) {
      const idx = order(tabs.map((t) => t.value))
      expect(idx).toEqual([...idx].sort((a, b) => a - b))
    }
  })

  it('le etichette composte hanno il loro modello; il titolo predefinito su disco si mostra «Nuova chat»', () => {
    expect(fromGlossary('Tutti i bot (49)')).toBe(true)
    expect(fromGlossary('Attenzioni: 3, 1 urgente')).toBe(true)
    expect(fromGlossary('In corso: niente')).toBe(true)
    expect(fromGlossary('Il sistema agentico di alfa')).toBe(true)
    expect(fromGlossary('Impostazioni bot')).toBe(false)
    expect(fromGlossary('In esecuzione')).toBe(false)
    expect(fromGlossary('Mappa del sistema')).toBe(false)
    expect(fromGlossary('alfa', ['alfa'])).toBe(true)
    expect(TEMPLATES.length).toBeGreaterThan(0)
    expect(chatTitle('Nuova conversazione')).toBe('Nuova chat')
    expect(chatTitle('')).toBe('Nuova chat')
    expect(chatTitle('Come funziona il parser?')).toBe('Come funziona il parser?')
  })

  it('il controllo trova Chat › Chat, File › File, Agenti › Agenti e la briciola uguale al titolo', () => {
    const page = (inner: string) => {
      document.body.innerHTML = `<aside aria-label="Navigazione"><button aria-current="page" data-label="alfa"></button></aside>
        <div data-testid="sidebar2" data-open="true"><h2>alfa</h2><div role="tablist"><button role="tab" aria-selected="true">Chat</button><button role="tab" aria-selected="false">File</button></div></div>
        <main>${inner}</main>`
      return repeatedLabels(document)
    }
    const tabs = (sel: string) => `<div role="tablist" aria-label="Riquadro del progetto">${['Chat', 'Terminale', 'File', 'Agenti'].map((t) => `<button role="tab" aria-selected="${t === sel}">${t}</button>`).join('')}</div>`
    expect(page(`${tabs('Chat')}<h1>Chat</h1>`)).toContain('«Chat» ripete il tab «Chat»')
    expect(page(`${tabs('File')}<nav aria-label="Percorso"><button data-crumb>alfa</button></nav><h1>File</h1>`)).toContain('tab e titolo identici: «File»')
    expect(page(`${tabs('Agenti')}<nav aria-label="Percorso"><span data-crumb>Agenti</span></nav><h1>Il sistema agentico di alfa</h1>`)).toContain('«Agenti» ripete il tab «Agenti»')
    expect(page(`${tabs('Agenti')}<nav aria-label="Percorso"><span data-crumb>Marketplace</span></nav><h1>Marketplace</h1>`)).toContain('«Marketplace» ripete «Marketplace»')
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
    expect(side().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'File', 'Agenti'])
    expect(side().getByRole('tab', { name: 'Chat' })).toHaveAttribute('aria-selected', 'true')
    const pane = () => within(screen.getByRole('tablist', { name: 'Riquadro del progetto' }))
    expect(pane().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'Terminale', 'File', 'Agenti'])

    // Chat senza chat aperta: il titolo è lo stato vuoto, non «Chat».
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Nessuna chat, ancora')
    expect(screen.queryByRole('heading', { level: 1, name: 'Chat' })).toBeNull()
    expectUniform(data, 'chat vuota')
    act(() => useApp.getState().select({ kind: 'project', id: P }))
    await flush()

    // Una chat col titolo predefinito su disco: «Nuova chat», in barra 2 e nel titolo.
    await act(() => useChats.getState().openChat(P, 'C1'))
    await flush()
    expect(screen.getByTestId('chat-title')).toHaveTextContent(/^Nuova chat$/)
    expect(side().queryByText('Nuova conversazione')).toBeNull()
    expect(navLevels(document)).toMatchObject({ section: ['Chat', 'Chat'], title: 'Nuova chat' })
    expectUniform(data, 'chat nuova')
    await act(() => useChats.getState().openChat(P, 'C2'))
    await flush()
    expectUniform(data, 'chat con titolo')

    // File: niente «File» come titolo né come briciola, le briciole partono dalla cartella.
    fireEvent.click(side().getByRole('tab', { name: 'File' }))
    act(() => useWork.getState().setPane(P, 'files'))
    await flush()
    expect(within(screen.getByRole('main')).queryByRole('heading', { level: 1, name: 'File' })).toBeNull()
    expect(navLevels(document).crumbs).toEqual(['alfa'])
    expectUniform(data, 'file')
    act(() => useFiles.getState().browse(P, 'note'))
    await flush()
    expect(navLevels(document).crumbs).toEqual(['alfa', 'note'])
    expectUniform(data, 'file › note')

    // Agenti: la Mappa senza briciole; sotto, solo «Mappa» per tornare, mai «Agenti».
    fireEvent.click(side().getByRole('tab', { name: 'Agenti' }))
    expect(side().getByTestId('open-agentic-map')).toHaveTextContent(/^Mappa/)
    act(() => useWork.getState().setPane(P, 'agents'))
    await screen.findByTestId('agentic-map')
    expect(navLevels(document)).toMatchObject({ section: ['Agenti', 'Agenti'], crumbs: [], title: 'Il sistema agentico di alfa' })
    expectUniform(data, 'mappa')
    act(() => useAgentic.getState().go(P, { type: 'agent', path: REV }))
    await screen.findByTestId('agent-detail')
    expect(navLevels(document).crumbs).toEqual(['Mappa'])
    expectUniform(data, 'agente')
    act(() => useAgentic.getState().go(P, { type: 'market' }))
    await screen.findByTestId('marketplace')
    expect(navLevels(document)).toMatchObject({ crumbs: ['Mappa'], title: 'Marketplace' })
    expectUniform(data, 'marketplace')

    // Nuova sessione: il tab è «Sessione», il titolo «Nuova sessione»; aperta, il titolo della Sessione.
    act(() => {
      useWork.setState({ currentSession: { ...useWork.getState().currentSession, [P]: null } })
      useWork.getState().setPane(P, 'session')
    })
    await flush()
    expect(pane().getByRole('tab', { name: 'Sessione' })).toHaveAttribute('aria-selected', 'true')
    expect(pane().queryByRole('tab', { name: 'Nuova sessione' })).toBeNull()
    expect(screen.getByRole('heading', { level: 1, name: 'Nuova sessione' })).toBeInTheDocument()
    expectUniform(data, 'nuova sessione')
    act(() => useWork.getState().openSession(P, 'S1'))
    await flush()
    expect(navLevels(document).title).toBe('Sessione S1')
    expectUniform(data, 'sessione')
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
    expect(side().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'File', 'Agenti'])
    const pane = () => within(screen.getByRole('tablist', { name: 'Riquadro del bot' }))
    expect(pane().getAllByRole('tab').map((t) => t.textContent)).toEqual(['Chat', 'File', 'Agenti', 'Impostazioni'])
    expect(screen.queryByText('Impostazioni bot')).toBeNull()
    expectUniform(data, 'bot · chat')
    for (const tab of ['File', 'Agenti'] as const) {
      fireEvent.click(side().getByRole('tab', { name: tab }))
      fireEvent.click(pane().getByRole('tab', { name: tab }))
      await flush()
      expectUniform(data, `bot · ${tab}`)
    }
    fireEvent.click(side().getByRole('button', { name: 'Impostazioni' }))
    await flush()
    expect(pane().getByRole('tab', { name: 'Impostazioni' })).toHaveAttribute('aria-selected', 'true')
    expect(navLevels(document).title).toBe('Formale')
    expectUniform(data, 'bot · impostazioni')
  })

  it('barra 1: Attenzioni, In corso, Tutti i bot (aria-label intero, «Tutti» visibile)', async () => {
    const be = fakeBackend(makeBoot(), [], [], [], [], {}, [makeBot(1), makeBot(2)])
    act(() => useApp.getState().init(makeBoot(), be.api))
    render(<Shell />)
    await flush()
    const data = ['alfa', 'beta', 'gamma mancante']
    const rail = within(screen.getByRole('complementary', { name: 'Navigazione' }))
    expect(rail.getByTestId('all-bots')).toHaveAccessibleName('Tutti i bot (2)')
    expect(rail.getByTestId('all-bots')).toHaveTextContent('Tutti (2)')
    expect(rail.getByRole('button', { name: 'In corso: niente' })).toBeInTheDocument()
    for (const kind of ['attention', 'running', 'bots'] as const) {
      act(() => useApp.getState().select({ kind }))
      await flush()
      expectUniform(data, kind)
    }
    expect(screen.getByRole('heading', { level: 1, name: 'Tutti i bot (2)' })).toBeInTheDocument()
  })
})
