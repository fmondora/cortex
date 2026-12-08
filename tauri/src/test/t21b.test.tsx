// T21b (I15 A): the tree and the notes list follow a patch from Rust's snapshot (`files_changes`),
// not a whole `scan_files` per event. Pure: `applyPatch` (create, modify, delete, folders, hidden
// folders, file ↔ folder) and the seeded notes list; the store: `syncTree`'s contract (patch, `full`,
// no revision, one request in flight per area).
import { act } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { applyPatch, collectNotes, collectOthers, naturalCmp, nodeAt, noteOrder, treeWork } from '../files/tree'
import type { FileEntry, FilesPatch, FileTree, TreeNode } from '../ipc/types'
import { docKey, useFiles } from '../state/files'
import { fakeBackend, fakeTree, resetStore } from './helpers'

const P = 'P1'

function treeOf(files: Record<string, string>, folders: string[] = []): FileTree {
  return fakeTree(P, new Map(Object.entries(files)), new Set(folders))
}

const note = (path: string, title: string, extra: Partial<FileEntry> = {}): FileEntry => ({
  path,
  name: path.slice(path.lastIndexOf('/') + 1),
  kind: 'note',
  size: 10,
  mtime: 1,
  title,
  ...extra,
})

const patch = (p: Partial<FilesPatch>): FilesPatch => ({
  projectId: P,
  revision: 2,
  full: false,
  entries: [],
  folders: [],
  removed: [],
  files: 0,
  notes: 0,
  truncated: false,
  notesTruncated: false,
  ...p,
})

/** Every path in the tree, folders with a trailing slash, in tree order. */
function shape(nodes: TreeNode[]): string[] {
  const out: string[] = []
  const walk = (ns: TreeNode[]) => {
    for (const n of ns) {
      out.push(n.dir ? `${n.path}/(${n.count})` : n.path)
      if (n.dir) walk(n.children ?? [])
    }
  }
  walk(nodes)
  return out
}

const BASE = {
  'a/one.md': '# One\n',
  'a/two.md': '# Two\n',
  'b/three.md': '# Three\n',
  'b/pic.png': 'png',
  'README.md': '# Readme\n',
}

beforeEach(() => resetStore())
afterEach(() => vi.restoreAllMocks())

describe('applyPatch', () => {
  it('adds a note (with its new folders) in sorted place and keeps the other nodes', () => {
    const t = treeOf(BASE)
    const out = applyPatch(t.nodes, patch({ folders: ['a/deep'], entries: [note('a/deep/new.md', 'New'), note('a/a10.md', 'Ten'), note('a/a9.md', 'Nine')] }))
    expect(shape(out)).toEqual(['a/(5)', 'a/deep/(1)', 'a/deep/new.md', 'a/a9.md', 'a/a10.md', 'a/one.md', 'a/two.md', 'b/(2)', 'b/pic.png', 'b/three.md', 'README.md'])
    // Untouched branches are the same objects.
    expect(out.find((n) => n.name === 'b')).toBe(t.nodes.find((n) => n.name === 'b'))
    expect(nodeAt(out, 'a/one.md')).toBe(nodeAt(t.nodes, 'a/one.md'))
    expect(t.nodes).toEqual(treeOf(BASE).nodes)
  })

  it('modifies a note in place: its node is new, its siblings are not', () => {
    const t = treeOf(BASE)
    const out = applyPatch(t.nodes, patch({ entries: [note('a/one.md', 'One, edited', { tags: ['x'] })] }))
    expect(shape(out)).toEqual(shape(t.nodes))
    expect(nodeAt(out, 'a/one.md')).toMatchObject({ title: 'One, edited', tags: ['x'] })
    expect(nodeAt(out, 'a/two.md')).toBe(nodeAt(t.nodes, 'a/two.md'))
    expect(out[2]).toBe(t.nodes[2])
  })

  it('removes files and whole folders, recounting the folders on the way', () => {
    const t = treeOf(BASE)
    expect(shape(applyPatch(t.nodes, patch({ removed: ['a/two.md'] })))).toEqual(['a/(1)', 'a/one.md', 'b/(2)', 'b/pic.png', 'b/three.md', 'README.md'])
    expect(shape(applyPatch(t.nodes, patch({ removed: ['b'] })))).toEqual(['a/(2)', 'a/one.md', 'a/two.md', 'README.md'])
    // A folder move: removed + folders + entries in one patch.
    const moved = applyPatch(t.nodes, patch({ removed: ['b', 'b/three.md', 'b/pic.png'], folders: ['z'], entries: [note('z/three.md', 'Three'), { path: 'z/pic.png', name: 'pic.png', kind: 'image', size: 3, mtime: 1 }] }))
    expect(shape(moved)).toEqual(['a/(2)', 'a/one.md', 'a/two.md', 'z/(2)', 'z/pic.png', 'z/three.md', 'README.md'])
    // Removing what is not there changes nothing.
    expect(applyPatch(t.nodes, patch({ removed: ['nope/x.md'] }))).toBe(t.nodes)
  })

  it('keeps an empty folder that exists, prunes an emptied hidden one', () => {
    const t = treeOf(BASE)
    const added = applyPatch(t.nodes, patch({ entries: [note('.claude/agents/helper.md', 'Helper')] }))
    expect(shape(added)[0]).toBe('.claude/(1)')
    const gone = applyPatch(added, patch({ removed: ['.claude/agents/helper.md'] }))
    expect(shape(gone)).toEqual(shape(t.nodes))
    expect(shape(applyPatch(t.nodes, patch({ removed: ['a/one.md', 'a/two.md'] })))[0]).toBe('a/(0)')
  })

  it('replaces a file by a folder of the same name and back', () => {
    const t = treeOf({ 'x/item': 'plain', 'y.md': '# Y\n' })
    const asFolder = applyPatch(t.nodes, patch({ removed: ['x/item'], folders: ['x/item'], entries: [note('x/item/inside.md', 'Inside')] }))
    expect(shape(asFolder)).toEqual(['x/(1)', 'x/item/(1)', 'x/item/inside.md', 'y.md'])
    const back = applyPatch(asFolder, patch({ removed: ['x/item'], entries: [{ path: 'x/item', name: 'item', kind: 'file', size: 5, mtime: 2 }] }))
    expect(shape(back)).toEqual(['x/(1)', 'x/item', 'y.md'])
  })

  it('seeds the sorted notes list and the other files: no new walk, same result as a fresh sort', () => {
    const files: Record<string, string> = {}
    for (let i = 0; i < 300; i++) files[`f${i % 7}/note-${i}.md`] = `# Note ${i}\n`
    for (let i = 0; i < 20; i++) files[`att/file-${i}.pdf`] = 'pdf'
    const t = treeOf(files)
    collectNotes(t.nodes)
    collectOthers(t.nodes)
    const before = treeWork.collect
    let nodes = t.nodes
    for (let i = 0; i < 30; i++) {
      nodes = applyPatch(nodes, patch({ entries: [note(`inbox/burst-${i}.md`, `Burst ${i}`)], folders: i === 0 ? ['inbox'] : [] }))
      nodes = applyPatch(nodes, patch({ entries: [note(`f1/note-${i * 7 + 1}.md`, `Renamed ${i}`)] }))
    }
    nodes = applyPatch(nodes, patch({ removed: ['f2', 'att/file-3.pdf'] }))
    const seeded = collectNotes(nodes)
    const others = collectOthers(nodes)
    expect(treeWork.collect).toBe(before)
    const fresh: TreeNode[] = []
    const freshOthers: TreeNode[] = []
    const walk = (ns: TreeNode[]) => ns.forEach((n) => (n.dir ? walk(n.children ?? []) : n.kind === 'note' ? fresh.push(n) : freshOthers.push(n)))
    walk(nodes)
    fresh.sort(noteOrder)
    expect(seeded.map((n) => n.path)).toEqual(fresh.map((n) => n.path))
    expect(seeded.find((n) => n.path === 'f1/note-1.md')?.title).toBe('Renamed 0')
    expect(others.map((n) => n.path)).toEqual(freshOthers.map((n) => n.path))
  })

  it('orders siblings as Rust does (natural, case ignored)', () => {
    expect(['b10', 'B2', 'a', 'b1', 'b02x'].sort(naturalCmp)).toEqual(['a', 'b1', 'B2', 'b02x', 'b10'])
    expect(naturalCmp('note-0009', 'note-10')).toBeLessThan(0)
    expect(naturalCmp('Same', 'same')).not.toBe(0)
  })
})

describe('syncTree', () => {
  function start(files: Record<string, string> = BASE) {
    const be = fakeBackend(undefined, [], [], [], [], files)
    act(() => useFiles.getState().setApi(be.api))
    act(() => useFiles.setState({ trees: { [P]: { ...treeOf(files), revision: 1 } } }))
    be.api.scanFiles.mockClear()
    return be
  }

  it('applies a patch without scan_files and keeps the totals and the revision', async () => {
    const be = start()
    be.api.filesChanges.mockResolvedValueOnce(patch({ revision: 4, entries: [note('a/new.md', 'New')], files: 6, notes: 5 }))
    await act(() => useFiles.getState().syncTree(P))
    const t = useFiles.getState().trees[P]
    expect(be.api.filesChanges).toHaveBeenCalledWith(P, 1)
    expect(be.api.scanFiles).not.toHaveBeenCalled()
    expect(t.revision).toBe(4)
    expect([t.files, t.notes]).toEqual([6, 5])
    expect(nodeAt(t.nodes, 'a/new.md')?.title).toBe('New')
  })

  it('a files-changed event syncs the tree through a patch', async () => {
    const be = start()
    be.api.filesChanges.mockResolvedValueOnce(patch({ revision: 2, removed: ['a/two.md'], files: 4, notes: 3 }))
    await act(async () => {
      useFiles.getState().onFilesChanged({ projectId: P, paths: ['a/two.md'], moved: [], rescan: false })
      await Promise.resolve()
    })
    await vi.waitFor(() => expect(useFiles.getState().trees[P].revision).toBe(2))
    expect(nodeAt(useFiles.getState().trees[P].nodes, 'a/two.md')).toBeUndefined()
    expect(be.api.scanFiles).not.toHaveBeenCalled()
  })

  it('reloads the tree when the patch says full, or the tree has no revision', async () => {
    const be = start()
    be.api.filesChanges.mockResolvedValueOnce(patch({ full: true }))
    await act(() => useFiles.getState().syncTree(P))
    expect(be.api.scanFiles).toHaveBeenCalledTimes(1)
    // fakeTree has no revision: the next sync is a reload, no patch asked.
    be.api.filesChanges.mockClear()
    await act(() => useFiles.getState().syncTree(P))
    expect(be.api.filesChanges).not.toHaveBeenCalled()
    expect(be.api.scanFiles).toHaveBeenCalledTimes(2)
  })

  it('one request in flight per area; requests meanwhile become one more round', async () => {
    const be = start()
    let release: (p: FilesPatch) => void = () => {}
    be.api.filesChanges.mockImplementationOnce(() => new Promise<FilesPatch>((r) => (release = r)))
    be.api.filesChanges.mockResolvedValueOnce(patch({ revision: 3, entries: [note('a/later.md', 'Later')], files: 6, notes: 5 }))
    let first: Promise<void> = Promise.resolve()
    act(() => {
      first = useFiles.getState().syncTree(P)
      for (let i = 0; i < 10; i++) void useFiles.getState().syncTree(P)
    })
    expect(be.api.filesChanges).toHaveBeenCalledTimes(1)
    await act(async () => {
      release(patch({ revision: 2, entries: [note('a/early.md', 'Early')], files: 6, notes: 5 }))
      await first
    })
    expect(be.api.filesChanges).toHaveBeenCalledTimes(2)
    expect(be.api.filesChanges).toHaveBeenLastCalledWith(P, 2)
    const t = useFiles.getState().trees[P]
    expect(t.revision).toBe(3)
    expect(nodeAt(t.nodes, 'a/early.md') && nodeAt(t.nodes, 'a/later.md')).toBeTruthy()
    expect(be.api.scanFiles).not.toHaveBeenCalled()
  })

  it('our own save asks for the patch itself (Rust drops the watcher echo); an unchanged save does not', async () => {
    const be = start()
    act(() => useFiles.getState().openFile(P, 'a/one.md'))
    const k = docKey(P, 'a/one.md')
    await vi.waitFor(() => expect(useFiles.getState().docs[k]?.content).toBeTruthy())
    be.api.filesChanges.mockClear()
    be.api.filesChanges.mockResolvedValueOnce(patch({ revision: 2, entries: [note('a/one.md', 'One, typed', { mtime: 2 })], files: 5, notes: 4 }))
    await act(() => useFiles.getState().save(k, '# One, typed\n'))
    await vi.waitFor(() => expect(useFiles.getState().trees[P].revision).toBe(2))
    expect(be.api.filesChanges).toHaveBeenCalledWith(P, 1)
    expect(nodeAt(useFiles.getState().trees[P].nodes, 'a/one.md')?.title).toBe('One, typed')
    expect(be.api.scanFiles).not.toHaveBeenCalled()
    be.api.filesChanges.mockClear()
    await act(() => useFiles.getState().save(k, '# One, typed\n'))
    expect(be.api.filesChanges).not.toHaveBeenCalled()
  })

  it('an unchanged revision leaves the tree object alone (autosave of an unchanged entry)', async () => {
    const be = start()
    const before = useFiles.getState().trees[P]
    be.api.filesChanges.mockResolvedValueOnce(patch({ revision: 1, files: 5, notes: 4 }))
    await act(() => useFiles.getState().syncTree(P))
    expect(useFiles.getState().trees[P]).toBe(before)
  })
})
