// CORTEX_SMOKE=editor (T19b, debug only): one launch with a data folder in /tmp, prepared by
// `scripts/smoke-t19b.sh` (one area holding the fixture set: CRLF, no trailing newline, BOM, tabs,
// trailing spaces, unicode, front-matter, table, code fence, mixed endings, Windows-1252, tasks).
// Every fixture is opened in the Knowledge pane (Live) and saved without edits through the real save
// path: Rust reports «unchanged» and the hash stays (`roundTrip` = how many). One line of `crlf.md` is
// edited and saved; the first task of `tasks.md` is toggled with a click on its checkbox; the editor
// font is changed (Menlo, 17 px) and must show at once in the open editor, monospaced. The script then
// checks the bytes on disk itself.

import type { EditorView } from '@codemirror/view'
import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

/** The fixtures the script writes (`smoke-t19b.sh`). */
export const EDITOR_FIXTURES = ['crlf.md', 'no-newline.md', 'bom.md', 'tabs.md', 'trailing-spaces.md', 'unicode.md', 'front-matter.md', 'table.md', 'fence.md', 'mixed.md', 'cp1252.md', 'tasks.md']
const EDITED = 'crlf.md'
const EDITED_LINE = 2 // 0-based: «Line one»
const TASKS = 'tasks.md'

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const host = (path: string) => document.querySelector<HTMLElement>(`[data-testid="note-editor"][data-path="${CSS.escape(path)}"]`)

/** Waits for `cond`, rechecking on every DOM or store change (timers are slow with the window hidden). */
function until(what: string, cond: () => boolean, ms = 15_000): Promise<void> {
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
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const off = useFiles.subscribe(check)
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

/** Lines with their endings (the text Rust read keeps them). */
const linesWithEndings = (t: string) => t.match(/[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$/g) ?? []

/** Same width for narrow and wide letters in the editor's font. */
function monospaced(el: HTMLElement): boolean {
  const cs = getComputedStyle(el)
  const ctx = document.createElement('canvas').getContext('2d')
  if (!ctx) return false
  ctx.font = `${cs.fontSize} ${cs.fontFamily}`
  return Math.abs(ctx.measureText('iiiiiiiiii').width - ctx.measureText('MMMMMMMMMM').width) < 0.5
}

export async function runEditorSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const report: Record<string, unknown> = {}
  const seen: string[] = []
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    const f = () => useFiles.getState()
    f().setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')
    f().setMode('live')
    await import('./NoteEditor')
    await f().loadTree(pid)

    // 1. Open and save each fixture without edits: Rust writes nothing, the hash stays.
    let roundTrip = 0
    for (const path of EDITOR_FIXTURES) {
      f().openFile(pid, path)
      const key = docKey(pid, path)
      await until(path, () => !!editorOf(key) && !!host(path) && !!f().docs[key]?.hash)
      const before = f().docs[key]?.hash
      await f().save(key)
      const d = f().docs[key]
      if (d && d.hash === before && !d.dirty && !d.saveError && !d.conflict) roundTrip++
      else seen.push(`${path}: ${d?.saveError ?? (d?.conflict ? 'conflict' : 'hash changed')}`)
    }
    report.roundTrip = roundTrip

    // 2. One line of crlf.md edited (the end of «Line one»), saved.
    f().openFile(pid, EDITED)
    const ek = docKey(pid, EDITED)
    await until(EDITED, () => !!editorOf(ek) && !!host(EDITED))
    const original = (await api.readFile(pid, EDITED)).text ?? ''
    const ev = editorOf(ek)!.view as EditorView
    ev.dispatch({ changes: { from: ev.state.doc.line(EDITED_LINE + 1).to, insert: ' edited' }, userEvent: 'input.type' })
    await f().save(ek)
    const written = (await api.readFile(pid, EDITED)).text ?? ''
    const [a, b] = [linesWithEndings(original), linesWithEndings(written)]
    const differing = a.map((l, i) => (l === b[i] ? -1 : i)).filter((i) => i >= 0)
    report.changedBytesOnlyEdited = a.length === b.length && differing.length === 1 && differing[0] === EDITED_LINE && b[EDITED_LINE] === a[EDITED_LINE].replace(/(\r\n|\r|\n)$/, ' edited$1')
    if (!report.changedBytesOnlyEdited) seen.push(`edited: ${JSON.stringify(written)}`)

    // 3. The first task toggled with a click on its checkbox (the cursor elsewhere), saved.
    f().openFile(pid, TASKS)
    const tk = docKey(pid, TASKS)
    await until(TASKS, () => !!editorOf(tk) && !!host(TASKS))
    const tv = editorOf(tk)!.view as EditorView
    tv.dispatch({ selection: { anchor: 0 } })
    await until('the task checkboxes', () => (host(TASKS)?.querySelectorAll('[data-testid="task-box"]').length ?? 0) === 2)
    const box = host(TASKS)!.querySelector<HTMLInputElement>('[data-testid="task-box"]')!
    const tasksBefore = (await api.readFile(pid, TASKS)).text ?? ''
    box.click()
    await until('the toggle in the text', () => tv.state.doc.toString().includes('- [x] open'))
    await f().save(tk)
    const tasksAfter = (await api.readFile(pid, TASKS)).text ?? ''
    report.taskToggled = tasksAfter === tasksBefore.replace('- [ ] open', '- [x] open') && tasksAfter !== tasksBefore
    if (!report.taskToggled) seen.push(`tasks: ${JSON.stringify(tasksAfter)}`)

    // 4. The font: monospaced by default, Menlo 17 px at once in the open editor.
    const scroller = () => host(TASKS)!.querySelector<HTMLElement>('.cm-scroller')!
    const mono = monospaced(scroller())
    const sizeBefore = getComputedStyle(scroller()).fontSize
    useApp.getState().updateSettings({ editorFont: 'Menlo', editorFontSize: 17 })
    await until('the new font', () => getComputedStyle(scroller()).fontFamily.includes('Menlo') && getComputedStyle(scroller()).fontSize === '17px')
    report.fontApplied = mono && sizeBefore === '14px' && monospaced(scroller())
    if (!report.fontApplied) seen.push(`font: mono ${mono}, before ${sizeBefore}, now ${getComputedStyle(scroller()).fontFamily} ${getComputedStyle(scroller()).fontSize}`)

    await f().flushAll()
    await sleep(100)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  if (seen.length) report.seen = seen
  await api.smokeEditorReport(report).catch(() => undefined)
}
