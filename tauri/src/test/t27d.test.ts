// T27d: the platform helpers (modifier, its text, paths) on both systems, with the platform set by hand
// as the boot info would set it; the shortcuts and labels that go through them; the boot info with and
// without `platform`.
import { afterEach, describe, expect, it } from 'vitest'
import { tabShortcut, paneShortcut } from '../files/tabs'
import { ancestors, baseName, dirName } from '../files/tree'
import { isBootInfo } from '../ipc/types'
import { keyAction } from '../terminal/keys'
import { P, T, TEMPLATES } from '../ui/labels'
import {
  anyModKey,
  hasSep,
  joinPath,
  lastSepIndex,
  modKey,
  modKeyInit,
  otherModKey,
  pathBase,
  pathDir,
  platform,
  setPlatform,
  shortcutText,
  splitPath,
} from '../ui/platform'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const key = (k: string, mods: Partial<{ metaKey: boolean; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) => ({
  key: k,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
})

afterEach(() => setPlatform(undefined))

describe('T27d · the platform', () => {
  it('is macOS unless the boot info names another one', () => {
    expect(platform()).toBe('macos')
    setPlatform('windows')
    expect(platform()).toBe('windows')
    setPlatform('linux')
    expect(platform()).toBe('linux')
    setPlatform('beos')
    expect(platform()).toBe('macos')
    setPlatform(null)
    expect(platform()).toBe('macos')
  })

  it('macOS: ⌘ is the modifier, ⌃ the other one, the text keeps its glyphs', () => {
    expect(modKey({ metaKey: true, ctrlKey: false })).toBe(true)
    expect(modKey({ metaKey: false, ctrlKey: true })).toBe(false)
    expect(otherModKey({ metaKey: false, ctrlKey: true })).toBe(true)
    expect(anyModKey({ metaKey: false, ctrlKey: true })).toBe(true)
    expect(modKeyInit()).toEqual({ metaKey: true })
    for (const s of ['⌘P', '⇧⌘F', '⌥⌘\\', '⌃⇧Tab previous', 'no shortcut']) expect(shortcutText(s)).toBe(s)
  })

  it('Windows: Ctrl is the modifier, the Windows key the other one, the text reads Ctrl+', () => {
    setPlatform('windows')
    expect(modKey({ metaKey: false, ctrlKey: true })).toBe(true)
    expect(modKey({ metaKey: true, ctrlKey: false })).toBe(false)
    expect(otherModKey({ metaKey: true, ctrlKey: false })).toBe(true)
    expect(anyModKey({ metaKey: true, ctrlKey: false })).toBe(true)
    expect(modKeyInit()).toEqual({ ctrlKey: true })
    expect(shortcutText('⌘P')).toBe('Ctrl+P')
    expect(shortcutText('⇧⌘F')).toBe('Ctrl+Shift+F')
    expect(shortcutText('⌥⌘\\ split down')).toBe('Ctrl+Alt+\\ split down')
    expect(shortcutText('⌘⌥← ⌘⌥→')).toBe('Ctrl+Alt+← Ctrl+Alt+→')
    expect(shortcutText('⌃⇧Tab previous')).toBe('Ctrl+Shift+Tab previous')
    expect(shortcutText('⌘1–⌘8 go to tab')).toBe('Ctrl+1–Ctrl+8 go to tab')
    expect(shortcutText('no shortcut')).toBe('no shortcut')
  })

  it('macOS paths split on / only (a name may hold a backslash)', () => {
    expect(splitPath('a/b\\c.md')).toEqual(['a', 'b\\c.md'])
    expect(splitPath('/x/y')).toEqual('/x/y'.split('/'))
    expect(lastSepIndex('a/b\\c')).toBe(1)
    expect(pathBase('a/b\\c.md')).toBe('b\\c.md')
    expect(pathDir('a/b/c.md')).toBe('a/b')
    expect(pathDir('c.md')).toBe('')
    expect(hasSep('a\\b')).toBe(false)
    expect(joinPath('a', '', 'b.md')).toBe('a/b.md')
    expect(baseName('notes/x.md')).toBe('x.md')
    expect(dirName('notes/x.md')).toBe('notes')
    expect(ancestors('a/b/c.md')).toEqual(['a', 'a/b'])
  })

  it('Windows paths split on \\ and /', () => {
    setPlatform('windows')
    expect(splitPath('C:\\Users\\me/notes\\x.md')).toEqual(['C:', 'Users', 'me', 'notes', 'x.md'])
    expect(pathBase('C:\\Users\\me\\x.md')).toBe('x.md')
    expect(pathDir('C:\\Users\\me\\x.md')).toBe('C:\\Users\\me')
    expect(pathDir('a/b\\c.md')).toBe('a/b')
    expect(hasSep('a\\b')).toBe(true)
    expect(baseName('notes\\x.md')).toBe('x.md')
    expect(dirName('notes\\x.md')).toBe('notes')
    expect(ancestors('a\\b\\c.md')).toEqual(['a', 'a/b'])
    expect(joinPath('a', 'b.md')).toBe('a/b.md')
  })
})

describe('T27d · shortcuts and labels through the helpers', () => {
  it('tab, pane and terminal shortcuts take ⌘ on macOS and Ctrl on Windows', () => {
    expect(tabShortcut(key('t', { metaKey: true }))).toEqual({ kind: 'new' })
    expect(tabShortcut(key('t', { ctrlKey: true }))).toBeNull()
    expect(paneShortcut({ ...key('\\', { metaKey: true }), code: 'Backslash' })).toEqual({ kind: 'split', dir: 'row' })
    expect(keyAction({ ...key('f', { metaKey: true }), type: 'keydown' }, false)).toEqual({ kind: 'search' })
    setPlatform('windows')
    expect(tabShortcut(key('t', { ctrlKey: true }))).toEqual({ kind: 'new' })
    expect(tabShortcut(key('t', { metaKey: true }))).toBeNull()
    expect(tabShortcut(key('Tab', { ctrlKey: true }))).toEqual({ kind: 'cycle', dir: 1 })
    expect(paneShortcut({ ...key('\\', { ctrlKey: true, altKey: true }), code: 'Backslash' })).toEqual({ kind: 'split', dir: 'column' })
    expect(keyAction({ ...key('f', { ctrlKey: true }), type: 'keydown' }, false)).toEqual({ kind: 'search' })
    expect(keyAction({ ...key('c', { ctrlKey: true }), type: 'keydown' }, false)).toBeNull()
    expect(keyAction({ ...key('c', { ctrlKey: true }), type: 'keydown' }, true)).toEqual({ kind: 'copy' })
  })

  it('label texts keep ⌘ on macOS and read Ctrl+ on Windows', () => {
    expect(P.newTabPrompt).toBe('Pick a note on the left, or press ⌘P to find one.')
    expect(T.moreItems(3)).toBe('3 more: use ⌘P to find them')
    setPlatform('windows')
    expect(P.newTabPrompt).toBe('Pick a note on the left, or press Ctrl+P to find one.')
    expect(P.tabShortcuts).toContain('Ctrl+T new tab')
    expect(P.tabShortcuts).not.toContain('⌘')
    expect(T.moreItems(3)).toBe('3 more: use Ctrl+P to find them')
    expect(TEMPLATES.some((r) => r.test(T.moreItems(3)))).toBe(true)
  })

  it('the secret store is named after the system', () => {
    expect(P.secretStoredDetail).toBe('Kept in the macOS Keychain: Cortex never shows it again. Replace sets a new value.')
    setPlatform('windows')
    expect(P.secretStoredDetail).toContain('Windows Credential Manager')
    expect(P.mcpAddedDetail).not.toContain('macOS')
  })

  it('the boot info takes `platform` when present, as on Windows', () => {
    const boot = JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', 'boot-info.json'), 'utf8'))
    expect(isBootInfo(boot)).toBe(true)
    expect(isBootInfo({ ...boot, platform: 'windows' })).toBe(true)
    expect(isBootInfo({ ...boot, platform: 7 })).toBe(false)
    expect(isBootInfo({ ...boot, other: 1 })).toBe(false)
  })
})
