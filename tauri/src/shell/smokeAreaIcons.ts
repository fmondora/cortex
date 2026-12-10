// CORTEX_SMOKE=area-icons (T22c, debug only): two launches with the same data folder in /tmp, prepared by
// `scripts/smoke-t22c.sh` (three areas `water`, `rocket`, `photo`, one open Attention per area, a png
// and a fake one in /tmp, a fake `claude` that only sleeps).
// Phase 1 (no icons yet): an emoji for `water` from sidebar 1's menu, a lucide icon for `rocket` from
// sidebar 2's Icon row (Icons tab, search), the png for `photo` (through the store: the system dialog
// cannot be driven) after the fake one is refused. Rust checks `tauri-areas.json` and the 128 px image.
// Phase 2 (relaunch): a «claude» terminal per area (the fake, so «Running» lists them), then each icon
// in the five places (sidebar 1, the area header, quick open, Attention, Running), never the initials;
// then `water`'s icon removed from the menu, its tile back to the initials.

import type { IpcClient } from '../ipc/client'
import type { BootInfo, Project } from '../ipc/types'
import { useAreaIcons } from '../state/areaIcons'
import { useAttention } from '../state/attention'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L } from '../ui/labels'
import { modKeyInit } from '../ui/platform'

const KINDS: Record<string, 'emoji' | 'lucide' | 'image'> = { water: 'emoji', rocket: 'lucide', photo: 'image' }

/** Waits for `cond`, rechecking on every DOM or store change (timers are slow with the window hidden). */
function until(what: string, cond: () => boolean, ms = 15_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      offs.forEach((f) => f())
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const offs = [useAreaIcons.subscribe(check), useAttention.subscribe(check), useApp.subscribe(check)]
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const tile = (p: Project) => [...document.querySelectorAll<HTMLElement>('[data-testid="project-tile"]')].find((t) => t.dataset.label === p.name) ?? null
const markOf = (el: Element | null | undefined) => el?.querySelector<HTMLElement>('[data-testid="area-mark"]') ?? null
const header = () => document.querySelector(`aside[aria-label="${L.projectBar}"] h2`)
const contextMenu = (el: Element) => el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40, button: 2 }))
const click = (el: Element | null, what: string) => {
  if (!(el instanceof HTMLElement)) throw new Error(`no ${what}`)
  el.click()
}
const picker = () => document.querySelector('[data-testid="icon-picker"]')
const setInput = (el: HTMLInputElement, value: string) => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(el, value)
  el.dispatchEvent(new Event('input', { bubbles: true }))
}

async function phaseOne(api: IpcClient, areas: Record<string, Project>, report: Record<string, unknown>) {
  const store = useAreaIcons.getState()
  let ui = 0
  // 1. Emoji: sidebar 1's menu.
  contextMenu(tile(areas.water)!.parentElement!)
  await until('the area menu', () => !!document.querySelector('[data-testid="change-icon"]'))
  click(document.querySelector('[data-testid="change-icon"]'), 'Change icon…')
  await until('the picker', () => !!picker())
  click(picker()!.querySelector('button[data-emoji="💧"]'), 'the 💧 choice')
  await until('water’s emoji', () => markOf(tile(areas.water))?.dataset.kind === 'emoji' && !picker())
  ui++
  // 2. Lucide: sidebar 2's Icon row, the Icons tab, a search.
  useApp.getState().select({ kind: 'project', id: areas.rocket.id })
  await until('rocket’s Icon row', () => header()?.textContent?.includes('rocket') === true && !!document.querySelector('[data-testid="area-icon-row"]'))
  click(document.querySelector('[data-testid="area-icon-row"]'), 'the Icon row')
  await until('the picker', () => !!picker())
  click(picker()!.querySelector('#icon-tab-icons'), 'the Icons tab')
  await until('the icons grid', () => !!picker()!.querySelector('button[data-icon]'))
  setInput(picker()!.querySelector<HTMLInputElement>(`input[aria-label="${L.searchIcons}"]`)!, 'rocket')
  await until('the search', () => picker()!.querySelectorAll('button[data-icon]').length === 1)
  click(picker()!.querySelector('button[data-icon="rocket"]'), 'the rocket choice')
  await until('rocket’s icon', () => markOf(tile(areas.rocket))?.dataset.kind === 'lucide' && !picker())
  ui++
  report.setThroughUi = ui
  // 3. Image: the fake one refused with its reason, then the png.
  const [good, bad] = await api.smokeIconsImage()
  if (!good || !bad) throw new Error('no fixture images')
  report.refused = !(await store.setImage(areas.photo.id, bad)) && /PNG and JPEG/.test(useAreaIcons.getState().error ?? '')
  if (!(await store.setImage(areas.photo.id, good))) throw new Error(`the png was refused: ${useAreaIcons.getState().error}`)
  await until('photo’s image', () => markOf(tile(areas.photo))?.dataset.kind === 'image')
}

async function phaseTwo(api: IpcClient, areas: Record<string, Project>, report: Record<string, unknown>) {
  const list = Object.values(areas)
  // Something running in each area: a «claude» terminal on the fake (it only sleeps).
  for (const p of list) await api.openTerminal(p.id, 'claude', {}, 80, 24, false, () => undefined)
  await useAttention.getState().loadRunning()
  await until('three running terminals', () => list.every((p) => useAttention.getState().running.some((r) => r.projectId?.toUpperCase() === p.id.toUpperCase())))
  await useAttention.getState().load()
  await until('the icons', () => list.every((p) => !!useAreaIcons.getState().icons[p.id.toUpperCase()]))

  const found: Record<string, Record<string, string>> = {}
  let initialsWithIcon = 0
  const note = (place: string, p: Project, el: Element | null | undefined) => {
    const m = markOf(el)
    ;(found[place] ??= {})[p.name] = m?.dataset.kind ?? 'none'
    if (el?.querySelector('[data-initials]')) initialsWithIcon++
    if (KINDS[p.name] === 'image' && !m?.querySelector('img')?.getAttribute('src')?.startsWith('data:image/png;base64,')) (found[place] ??= {})[p.name] = 'image without its picture'
  }
  for (const p of list) {
    // Sidebar 1, then the area header.
    note('rail', p, tile(p))
    useApp.getState().select({ kind: 'project', id: p.id })
    useWork.getState().setPane(p.id, 'chat')
    await until(`${p.name}’s header`, () => header()?.textContent?.includes(p.name) === true && !!markOf(header()))
    note('header', p, header())
    // Quick open (⌘P).
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'p', ...modKeyInit(), bubbles: true }))
    await until(`${p.name}’s quick open`, () => !!document.querySelector(`[role="dialog"][aria-label="Quick open a file of ${p.name}"] [data-testid="quick-open-area"]`))
    note('quickOpen', p, document.querySelector('[data-testid="quick-open-area"]'))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'p', ...modKeyInit(), bubbles: true }))
    await until('quick open closed', () => !document.querySelector('[data-testid="quick-open-area"]'))
  }
  // Attention: one group per area.
  useApp.getState().select({ kind: 'attention' })
  const group = (p: Project) => [...document.querySelectorAll('[data-testid="attention-group"]')].find((g) => markOf(g)?.dataset.areaId?.toUpperCase() === p.id.toUpperCase())
  await until('the Attention groups', () => list.every((p) => !!group(p)))
  for (const p of list) note('attention', p, group(p))
  // Running: one row per area.
  useApp.getState().select({ kind: 'running' })
  const row = (p: Project) => [...document.querySelectorAll('[data-testid="running-row"]')].find((r) => markOf(r)?.dataset.areaId?.toUpperCase() === p.id.toUpperCase())
  await until('the Running rows', () => list.every((p) => !!row(p)))
  for (const p of list) note('running', p, row(p))

  const places = Object.keys(found)
  let marks = 0
  for (const place of places) for (const p of list) if (found[place][p.name] === KINDS[p.name]) marks++
  report.places = places.length
  report.marks = marks
  report.initialsWithIcon = initialsWithIcon
  if (marks !== 15) report.found = found

  // One removed: water's emoji, from the menu.
  contextMenu(tile(areas.water)!.parentElement!)
  await until('Remove icon', () => !!document.querySelector('[data-testid="remove-icon"]'))
  click(document.querySelector('[data-testid="remove-icon"]'), 'Remove icon')
  await until('water’s initials', () => !markOf(tile(areas.water)) && !!tile(areas.water)?.querySelector('[data-initials]') && !useAreaIcons.getState().icons[areas.water.id.toUpperCase()])
  report.removed = true
}

export async function runAreaIconsSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  try {
    const areas = Object.fromEntries(boot.projects.projects.map((p) => [p.name, p])) as Record<string, Project>
    if (!areas.water || !areas.rocket || !areas.photo) throw new Error('the three areas are not there')
    useAreaIcons.getState().setApi(api)
    const first = await api.areaIcons()
    const phase = first.length === 0 ? 1 : 2
    report.phase = phase
    await useAreaIcons.getState().load()
    await until('sidebar 1', () => !!tile(areas.water) && !!tile(areas.rocket) && !!tile(areas.photo))
    if (phase === 1) await phaseOne(api, areas, report)
    else await phaseTwo(api, areas, report)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeIconsReport(report)
}
