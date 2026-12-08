// CORTEX_SMOKE=knowledge-writes (T21b, debug only): an agent writing into an area that is open on
// Knowledge, in the hidden test window, on the two areas prepared by `scripts/smoke-t21b.sh` in /tmp
// (vault5k, repo20k). For each area:
// - the burst: Rust's writer puts 150 notes into the area folder, one every 100 ms; each must reach the
//   notes list (the store the list renders) within 500 ms; the longest UI task, the full walks and the
//   `scan_files` bytes during the burst are measured;
// - typing in a note (autosave): no `scan_files`, no walk, no triage pass, no tree reload; one entry of
//   the tree changes and nothing else;
// - search finds the new notes.
// Rust (`smoke_writes_report`) checks the thresholds, the snapshot against a fresh walk and the
// `#triage` note recorded once.

import type { EditorView } from '@codemirror/view'
import type { IpcClient, ScanStats, WritesStats } from '../ipc/client'
import type { BootInfo, Project, TreeNode } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { heartbeat, yieldTask } from './smoke'
import { collectNotes, fileIndex } from './tree'

const COUNT = 150
const INTERVAL_MS = 100
const BURST = 'inbox/burst-'

const q = <T extends Element = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<T>(sel)
const round = (n: number) => Math.round(n * 10) / 10
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))
const turns = async (n: number) => {
  for (let i = 0; i < n; i++) await yieldTask()
}

/** Waits for `cond`, rechecking on every DOM or store change. */
function until(what: string, cond: () => boolean, ms = 20_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      off()
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true })
    const off = useFiles.subscribe(check)
    const iv = setInterval(check, 20)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

async function stats(api: IpcClient, id: string): Promise<{ s: ScanStats & WritesStats['areas'][string]; all: WritesStats }> {
  const all = await api.smokeWritesStats([id])
  return { s: all.areas[id], all }
}

const passes = (w: WritesStats) => w.triage.fullPasses + w.triage.pathPasses

/** Until the index has nothing left to do (its first build, or the changes it was told of). */
async function indexReady(api: IpcClient, ms = 90_000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    const s = await api.knowledgeIndexStatus()
    if (s.state === 'ready' && s.done >= s.total) return
    await sleep(200)
  }
  throw new Error('the search index did not finish')
}

async function openArea(p: Project) {
  useApp.getState().select({ kind: 'project', id: p.id })
  useWork.getState().setPane(p.id, 'files')
  const column = () => q(`[data-testid="knowledge-sources"][data-place="${CSS.escape(p.id)}"]`)
  await until(`${p.name}: the notes list`, () => !!column()?.querySelector('[data-testid="knowledge-note"]'))
}

async function burst(api: IpcClient, p: Project, out: Record<string, unknown>) {
  const seen = new Map<string, number>()
  let last: TreeNode[] | null = null
  const look = () => {
    const t = useFiles.getState().trees[p.id]
    if (!t || t.nodes === last) return
    last = t.nodes
    const now = Date.now()
    for (const n of collectNotes(t.nodes)) if (n.path.startsWith(BURST) && !seen.has(n.path)) seen.set(n.path, now)
  }
  const off = useFiles.subscribe(look)
  const before = await stats(api, p.id)
  const beat = heartbeat()
  await turns(10)
  beat.reset()
  await api.smokeWritesStart(p.id, COUNT, INTERVAL_MS)
  try {
    await until(`${p.name}: the ${COUNT} notes in the list`, () => seen.size >= COUNT, COUNT * INTERVAL_MS + 20_000)
  } catch {
    // Reported below with what was seen.
  }
  let after = await stats(api, p.id)
  for (let i = 0; i < 100 && !after.s.writerDone; i++) {
    await sleep(100)
    after = await stats(api, p.id)
  }
  await sleep(600)
  out.burstMaxTaskMs = round(beat.stop().max)
  off()
  after = await stats(api, p.id)
  const written = after.s.written ?? []
  const lat = written.map((w) => (seen.has(w.path) ? seen.get(w.path)! - w.at : Infinity)).sort((a, b) => a - b)
  out.count = written.length
  out.seen = written.filter((w) => seen.has(w.path)).length
  out.maxLatencyMs = lat.length ? round(lat[lat.length - 1]) : null
  out.medianLatencyMs = lat.length ? round(lat[lat.length >> 1]) : null
  out.burstWalks = after.s.walks - before.s.walks
  out.burstFolderWalks = after.s.folderWalks - before.s.folderWalks
  out.burstScanCalls = after.s.calls - before.s.calls
  out.burstScanBytes = after.s.scanBytes - before.s.scanBytes
  out.burstPatches = after.s.patches - before.s.patches
  out.burstFullPatches = after.s.fullPatches - before.s.fullPatches
  out.burstPatchBytes = after.s.patchBytes - before.s.patchBytes
  out.burstEvents = after.all.events - before.all.events
  out.burstTriagePathPasses = after.all.triage.pathPasses - before.all.triage.pathPasses
}

async function autosave(api: IpcClient, p: Project, out: Record<string, unknown>) {
  const f = () => useFiles.getState()
  const tree0 = f().trees[p.id]!
  const path = collectNotes(tree0.nodes).find((n) => !n.path.startsWith('inbox/'))!.path
  const key = docKey(p.id, path)
  f().openFile(p.id, path)
  await until(`${p.name}: the editor`, () => !!editorOf(key) && !!f().docs[key]?.hash)
  await sleep(800)
  const before = await stats(api, p.id)
  const tree1 = f().trees[p.id]!
  const notes1 = collectNotes(tree1.nodes)
  const mtime1 = fileIndex(tree1.nodes).get(path)?.mtime
  const hash1 = f().docs[key]!.hash
  const view = editorOf(key)!.view as EditorView
  for (const ch of ' typed by hand') {
    view.dispatch({ changes: { from: view.state.doc.length, insert: ch }, userEvent: 'input.type' })
    await sleep(40)
  }
  await until(`${p.name}: the autosave`, () => {
    const d = f().docs[key]
    return !!d && !d.dirty && !d.saving && d.hash !== hash1
  }, 10_000)
  out.autosaveSaved = f().docs[key]!.hash !== hash1
  // The watcher's event (50 ms), the coalescing window (250 ms), the patch and triage's worker.
  await until(`${p.name}: the tree entry`, () => fileIndex(f().trees[p.id]!.nodes).get(path)?.mtime !== mtime1, 5_000).catch(() => undefined)
  await sleep(1000)
  const after = await stats(api, p.id)
  const tree2 = f().trees[p.id]!
  const notes2 = collectNotes(tree2.nodes)
  const same = new Set(notes1)
  out.autosaveScanCalls = after.s.calls - before.s.calls
  out.autosaveWalks = after.s.walks - before.s.walks
  out.autosaveTreeLoads = after.s.fullPatches - before.s.fullPatches
  out.autosaveTriagePasses = passes(after.all) - passes(before.all)
  out.autosavePatches = after.s.patches - before.s.patches
  out.autosaveChangedNotes = notes2.filter((n) => !same.has(n)).length
  out.autosaveEntryUpdated =
    (tree2.revision ?? 0) > (tree1.revision ?? 0) &&
    fileIndex(tree2.nodes).get(path)?.mtime !== mtime1 &&
    notes2.length === notes1.length &&
    out.autosaveChangedNotes === 1
}

async function search(api: IpcClient, p: Project, out: Record<string, unknown>) {
  let hits = 0
  const end = Date.now() + 20_000
  while (Date.now() < end) {
    await indexReady(api, 20_000)
    const r = await api.searchKnowledge({ query: 'zephyrburst', areas: [p.id], groups: ['notes'], limit: 200 })
    hits = r.hits.filter((h) => h.ref.startsWith(`file:${BURST}`)).length
    if (hits >= COUNT) break
    await sleep(300)
  }
  out.searchHits = hits
}

async function measureArea(api: IpcClient, p: Project): Promise<Record<string, unknown>> {
  const out: Record<string, unknown> = { id: p.id, name: p.name }
  await openArea(p)
  const tree = useFiles.getState().trees[p.id]
  if (!tree) throw new Error(`${p.name}: no tree`)
  out.notesBefore = collectNotes(tree.nodes).length
  out.filesBefore = tree.files
  out.expectedNotes = (out.notesBefore as number) + COUNT
  await burst(api, p, out)
  await autosave(api, p, out)
  await search(api, p, out)
  const t = useFiles.getState().trees[p.id]!
  out.notesListed = collectNotes(t.nodes).length
  out.files = t.files
  out.truncated = t.truncated
  out.notesTruncated = t.notesTruncated
  return out
}

export async function runKnowledgeWritesSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  try {
    const areas = boot.projects.projects.filter((p) => !p.missing)
    if (areas.length !== 2) throw new Error(`${areas.length} areas`)
    useFiles.getState().setApi(api)
    // The index's first build (started at launch in this mode) is not part of the burst.
    await indexReady(api)
    const measured: Record<string, unknown>[] = []
    for (const p of areas) measured.push(await measureArea(api, p))
    report.areas = measured
    useApp.getState().select({ kind: 'attention' })
    await turns(5)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeWritesReport(report).catch(() => undefined)
}
