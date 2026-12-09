// T22c: area icons, with the fake in-memory backend (Rust's side: `src-tauri/tests/t22c_area_icons.rs`).
// The picker (each kind, search, keyboard), persistence through the IPC, removal, the fallback to the
// initials when the image file is gone, and one `AreaMark` in the five places (sidebar 1, the area
// header, quick open, Attention, Running): each place fails if it shows the initials with an icon set.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { AreaIconView, Attention, RunningItem } from '../ipc/types'
import { isAreaIconView } from '../ipc/types'
import { useAreaIcons } from '../state/areaIcons'
import { useApp } from '../state/store'
import { AREA_LUCIDE, isOneEmoji } from '../ui/areaIcons'
import { L, P as PHRASES, T } from '../ui/labels'
import { attention, conversation, emptyState, fakeBackend, makeBoot, resetStore, runningItem, THREE } from './helpers'

const A = THREE[0].id
const NAME = THREE[0].name
const IMG = 'data:image/png;base64,iVBORw0KGgo='

const ICONS: Record<AreaIconView['kind'], AreaIconView> = {
  emoji: { projectId: A, kind: 'emoji', value: '💧', dataUrl: null },
  lucide: { projectId: A, kind: 'lucide', value: 'rocket', dataUrl: null },
  image: { projectId: A, kind: 'image', value: `${A}.png`, dataUrl: IMG },
}

function start(opts: { icon?: AreaIconView; attentions?: Attention[]; running?: RunningItem[]; writable?: boolean } = {}) {
  const base = makeBoot()
  const boot = makeBoot({
    dataDir: { ...base.dataDir, writable: opts.writable ?? true },
    state: { ...emptyState(), location: { kind: 'project', id: A } as never, projects: { [A]: { pane: 'chat', sidebarTab: 'chat' } } },
  })
  const be = fakeBackend(boot, [conversation('C1', A)], [], opts.attentions ?? [], opts.running ?? [])
  if (opts.icon) be.icons.list.set(A, structuredClone(opts.icon))
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  return be
}

const railTile = () => screen.getAllByTestId('project-tile').find((t) => t.getAttribute('data-label') === NAME)!
const header = () => screen.getByRole('complementary', { name: L.projectBar }).querySelector('h2')!

/** The five places, each as the element that holds the area's mark. */
async function places(): Promise<Record<string, HTMLElement>> {
  const out: Record<string, HTMLElement> = {}
  out.rail = railTile()
  out.header = header()
  fireEvent.keyDown(window, { key: 'p', metaKey: true })
  out.quickOpen = within(await screen.findByRole('dialog', { name: `Quick open a file of ${NAME}` })).getByTestId('quick-open-area')
  const qo = out.quickOpen.cloneNode(true) as HTMLElement
  out.quickOpen = qo
  fireEvent.keyDown(window, { key: 'p', metaKey: true })
  act(() => useApp.getState().select({ kind: 'attention' }))
  out.attention = (await screen.findAllByTestId('attention-group'))[0].cloneNode(true) as HTMLElement
  act(() => useApp.getState().select({ kind: 'running' }))
  out.running = (await screen.findAllByTestId('running-row'))[0].cloneNode(true) as HTMLElement
  return out
}

const markIn = (el: HTMLElement) => el.querySelector<HTMLElement>('[data-testid="area-mark"]')

beforeEach(() => resetStore())

describe('T22c: AreaMark in the five places', () => {
  for (const kind of ['emoji', 'lucide', 'image'] as const) {
    it(`icon kind ${kind}: shown in sidebar 1, the header, quick open, Attention and Running, never the initials`, async () => {
      start({ icon: ICONS[kind], attentions: [attention('X1', { projectId: A })], running: [runningItem('terminal', 'T1', { projectId: A })] })
      await waitFor(() => expect(markIn(railTile())?.dataset.kind).toBe(kind))
      // The header renders after the icons load too.
      await waitFor(() => expect(markIn(header())?.dataset.kind).toBe(kind))
      const all = await places()
      expect(Object.keys(all)).toEqual(['rail', 'header', 'quickOpen', 'attention', 'running'])
      for (const [where, el] of Object.entries(all)) {
        const mark = markIn(el)
        expect(mark, where).not.toBeNull()
        expect(mark!.dataset.kind, where).toBe(kind)
        expect(mark!.dataset.areaId, where).toBe(A)
        expect(el.querySelector('[data-initials]'), `${where} shows the initials`).toBeNull()
        if (kind === 'emoji') expect(mark!.textContent, where).toBe('💧')
        if (kind === 'image') expect(mark!.querySelector('img')?.getAttribute('src'), where).toBe(IMG)
        if (kind === 'lucide') expect(mark!.querySelector('svg'), where).not.toBeNull()
      }
      // The missing-folder mark stays on top of an icon.
      const gone = screen.getAllByTestId('project-tile').find((t) => t.getAttribute('data-label') === THREE[2].name)!
      expect(within(gone).getByTestId('missing-mark')).toBeInTheDocument()
    })
  }

  it('without an icon: the initials in sidebar 1 as before, no mark elsewhere', async () => {
    start({ attentions: [attention('X1', { projectId: A })], running: [runningItem('terminal', 'T1', { projectId: A })] })
    await waitFor(() => expect(useAreaIcons.getState().loaded).toBe(true))
    const all = await places()
    expect(all.rail.querySelector('[data-initials]')?.textContent).toBe('Al')
    expect(markIn(all.rail)).toBeNull()
    for (const where of ['header', 'quickOpen', 'attention', 'running']) expect(markIn(all[where]), where).toBeNull()
  })

  it('an image whose file is gone falls back to the initials', async () => {
    start({ icon: { ...ICONS.image, dataUrl: null } })
    await waitFor(() => expect(useAreaIcons.getState().loaded).toBe(true))
    expect(railTile().querySelector('[data-initials]')?.textContent).toBe('Al')
    expect(railTile().querySelector('img')).toBeNull()
    expect(markIn(header())).toBeNull()
  })

  it('a lucide name outside the curated set shows the initials', async () => {
    start({ icon: { ...ICONS.lucide, value: 'not-in-the-set' } })
    await waitFor(() => expect(useAreaIcons.getState().loaded).toBe(true))
    expect(railTile().querySelector('[data-initials]')?.textContent).toBe('Al')
  })
})

describe('T22c: the picker', () => {
  const openFromMenu = () => {
    fireEvent.contextMenu(railTile().parentElement!)
    fireEvent.click(screen.getByTestId('change-icon'))
    return screen.getByRole('dialog', { name: T.iconOf(NAME) })
  }

  it('an emoji from the area menu, through the IPC, persisted and read back', async () => {
    const be = start()
    await waitFor(() => expect(be.api.areaIcons).toHaveBeenCalled())
    const dlg = openFromMenu()
    expect(within(dlg).getByRole('tab', { name: L.iconEmoji })).toHaveAttribute('aria-selected', 'true')
    fireEvent.click(within(dlg).getByRole('button', { name: /^🚀 / }))
    await waitFor(() => expect(be.api.setAreaIcon).toHaveBeenCalledWith(A, 'emoji', '🚀'))
    await waitFor(() => expect(screen.queryByRole('dialog', { name: T.iconOf(NAME) })).toBeNull())
    expect(markIn(railTile())?.textContent).toBe('🚀')
    // A relaunch: the store starts empty and reads it back from Rust.
    act(() => useAreaIcons.setState({ icons: {}, loaded: false }))
    expect(markIn(railTile())).toBeNull()
    await act(() => useAreaIcons.getState().load())
    expect(markIn(railTile())?.dataset.kind).toBe('emoji')
    expect(be.icons.list.get(A)?.value).toBe('🚀')
  })

  it('a typed emoji: one grapheme only', async () => {
    const be = start()
    const dlg = openFromMenu()
    const field = within(dlg).getByRole('textbox', { name: PHRASES.typeEmoji })
    const use = within(dlg).getByRole('button', { name: L.useEmoji })
    fireEvent.change(field, { target: { value: 'ab' } })
    expect(use).toBeDisabled()
    expect(within(dlg).getByText(PHRASES.oneEmoji)).toBeInTheDocument()
    fireEvent.change(field, { target: { value: '🦄' } })
    fireEvent.click(use)
    await waitFor(() => expect(be.api.setAreaIcon).toHaveBeenCalledWith(A, 'emoji', '🦄'))
    expect(isOneEmoji('🇮🇹')).toBe(true)
    expect(isOneEmoji('👩‍💻')).toBe(true)
    expect(isOneEmoji('💧💧')).toBe(false)
    expect(isOneEmoji('a')).toBe(false)
  })

  it('Icons from the area settings row: search and keyboard', async () => {
    const be = start()
    await waitFor(() => expect(useAreaIcons.getState().loaded).toBe(true))
    const row = screen.getByTestId('area-icon-row')
    row.focus()
    fireEvent.click(row)
    const dlg = screen.getByRole('dialog', { name: T.iconOf(NAME) })
    expect(document.activeElement).toBe(within(dlg).getByRole('textbox', { name: L.searchIcons }))
    // ← → move between the tabs.
    fireEvent.keyDown(within(dlg).getByRole('tab', { name: L.iconEmoji }), { key: 'ArrowRight' })
    const icons = within(dlg).getByRole('tab', { name: L.iconIcons })
    expect(icons).toHaveAttribute('aria-selected', 'true')
    expect(document.activeElement).toBe(icons)
    // Tab moves on to the search.
    const search = within(dlg).getByRole('textbox', { name: L.searchIcons })
    search.focus()
    expect(dlg.querySelectorAll('button[data-icon]').length).toBe(AREA_LUCIDE.length)
    fireEvent.change(search, { target: { value: 'pet' } })
    expect([...dlg.querySelectorAll<HTMLElement>('button[data-icon]')].map((b) => b.dataset.icon)).toEqual(['dog', 'cat'])
    // ↓ from the search to the grid, → to the next choice, Enter (a button's click) picks.
    fireEvent.keyDown(search, { key: 'ArrowDown' })
    expect((document.activeElement as HTMLElement).dataset.icon).toBe('dog')
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' })
    expect((document.activeElement as HTMLElement).dataset.icon).toBe('cat')
    fireEvent.click(document.activeElement!)
    await waitFor(() => expect(be.api.setAreaIcon).toHaveBeenCalledWith(A, 'lucide', 'cat'))
    await waitFor(() => expect(markIn(railTile())?.dataset.kind).toBe('lucide'))
    // Focus returns where the picker was opened from.
    await waitFor(() => expect(document.activeElement).toBe(screen.getByTestId('area-icon-row')))
  })

  it('no match says so; Esc closes', () => {
    start()
    const dlg = openFromMenu()
    fireEvent.click(within(dlg).getByRole('tab', { name: L.iconIcons }))
    fireEvent.change(within(dlg).getByRole('textbox', { name: L.searchIcons }), { target: { value: 'zzzz' } })
    expect(within(dlg).getByText(T.noIconMatch('zzzz'))).toBeInTheDocument()
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByRole('dialog', { name: T.iconOf(NAME) })).toBeNull()
  })

  it('an image: the dialog path goes to Rust; a refusal stays in the picker with the reason', async () => {
    const be = start()
    be.icons.pick = '/tmp/cortex-test/logo.svg'
    let dlg = openFromMenu()
    fireEvent.click(within(dlg).getByRole('tab', { name: L.iconImage }))
    expect(within(dlg).getByText(PHRASES.iconImageHint)).toBeInTheDocument()
    fireEvent.click(within(dlg).getByTestId('choose-icon-image'))
    expect(await within(dlg).findByRole('alert')).toHaveTextContent('Only PNG and JPEG images can be used as an icon.')
    expect(markIn(railTile())).toBeNull()
    fireEvent.keyDown(window, { key: 'Escape' })
    be.icons.pick = '/tmp/cortex-test/pic.png'
    dlg = openFromMenu()
    expect(within(dlg).queryByRole('alert')).toBeNull()
    fireEvent.click(within(dlg).getByRole('tab', { name: L.iconImage }))
    fireEvent.click(within(dlg).getByTestId('choose-icon-image'))
    await waitFor(() => expect(be.api.setAreaIconImage).toHaveBeenCalledWith(A, '/tmp/cortex-test/pic.png'))
    await waitFor(() => expect(markIn(railTile())?.querySelector('img')?.getAttribute('src')).toBe(IMG))
  })

  it('«Remove icon» from the menu and from the picker goes back to the initials', async () => {
    const be = start({ icon: ICONS.emoji })
    await waitFor(() => expect(markIn(railTile())?.dataset.kind).toBe('emoji'))
    fireEvent.contextMenu(railTile().parentElement!)
    fireEvent.click(screen.getByTestId('remove-icon'))
    await waitFor(() => expect(be.api.removeAreaIcon).toHaveBeenCalledWith(A))
    await waitFor(() => expect(railTile().querySelector('[data-initials]')?.textContent).toBe('Al'))
    // No icon: the menu has no «Remove icon».
    fireEvent.contextMenu(railTile().parentElement!)
    expect(screen.queryByTestId('remove-icon')).toBeNull()
    fireEvent.click(screen.getByTestId('change-icon'))
    let dlg = screen.getByRole('dialog', { name: T.iconOf(NAME) })
    expect(within(dlg).queryByTestId('picker-remove-icon')).toBeNull()
    fireEvent.click(within(dlg).getByRole('button', { name: /^💧 / }))
    await waitFor(() => expect(markIn(railTile())?.dataset.kind).toBe('emoji'))
    fireEvent.contextMenu(railTile().parentElement!)
    fireEvent.click(screen.getByTestId('change-icon'))
    dlg = screen.getByRole('dialog', { name: T.iconOf(NAME) })
    fireEvent.click(within(dlg).getByTestId('picker-remove-icon'))
    await waitFor(() => expect(be.api.removeAreaIcon).toHaveBeenCalledTimes(2))
    await waitFor(() => expect(railTile().querySelector('[data-initials]')).not.toBeNull())
    expect(be.icons.list.size).toBe(0)
  })

  it('read-only data folder: icons shown, not editable', async () => {
    start({ icon: ICONS.lucide, writable: false })
    await waitFor(() => expect(markIn(railTile())?.dataset.kind).toBe('lucide'))
    fireEvent.contextMenu(railTile().parentElement!)
    expect(screen.queryByTestId('change-icon')).toBeNull()
    expect(screen.getByTestId('area-icon-row')).toBeDisabled()
  })
})

describe('T22c: IPC sample', () => {
  it('AreaIconView', () => {
    const list = JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', 'area-icons.json'), 'utf8')) as unknown[]
    expect(list.length).toBe(3)
    for (const v of list) expect(isAreaIconView(v)).toBe(true)
    const v = list[0] as AreaIconView
    expect(isAreaIconView({ ...v, extra: 1 })).toBe(false)
    expect(isAreaIconView({ ...v, kind: 'svg' })).toBe(false)
    const { dataUrl: _d, ...without } = v
    expect(isAreaIconView(without)).toBe(false)
  })
})
