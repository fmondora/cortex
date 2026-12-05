// Stato della scheda File (T4): alberi per progetto, cartelle aperte, recenti, il file nel riquadro
// e quello accanto alla chat, le note aperte. Il testo vivo di una nota sta **nell'editor**
// (CodeMirror): qui ci sono solo la base letta dal disco, l'impronta e lo stato (modificata,
// conflitto, sparita). Niente copie del testo a ogni tasto: si legge dall'editor quando si salva.
//
// Le decisioni come `NoteDocument.swift`: autosalvataggio ~1 s dopo l'ultimo tasto; il testo
// identico a quello su disco non si scrive (lo decide Rust); una modifica esterna si ricarica in
// silenzio se non ci sono modifiche locali, altrimenti è un conflitto che decide l'utente
// (Ricarica / Mantieni la mia / Salva come copia); un file sparito resta nell'editor e si ricrea
// solo su richiesta.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, FileContent, FilesChanged, FileTree, TextFormat } from '../ipc/types'
import { baseName, dirName } from '../files/tree'

export type NoteMode = 'live' | 'source' | 'read'

export const AUTOSAVE_MS = 1000
const RECENTS = 10

export type DocState = {
  /** Identità stabile della nota: resta se la nota cambia percorso (rinomina, `mv` esterno). */
  uid: number
  projectId: string
  path: string
  content: FileContent | null
  loading: boolean
  error: string | null
  /** Cresce quando il testo dell'editor va sostituito con quello del disco. */
  revision: number
  /** Impronta dell'ultimo contenuto letto o scritto: la base dei conflitti. */
  hash: string | null
  format: TextFormat
  /** Testo dell'ultima lettura o scrittura, con `\n`: per sapere se ci sono modifiche locali. */
  base: string
  /** Modifiche non ancora su disco (stato per l'utente). */
  dirty: boolean
  saving: boolean
  conflict: boolean
  missing: boolean
  saveError: string | null
  /** Testo non salvato di un editor che si è chiuso (conflitto o errore): lo riprende il prossimo. */
  draft: string | null
}

/** Cosa fare dopo un evento del disco (porta di `NoteDocument.reaction`). */
export type DiskObservation = 'missing' | 'unchanged' | 'changed'
export type DiskReaction = 'none' | 'reload' | 'conflict' | 'markMissing' | 'restored'

export function diskReaction(obs: DiskObservation, unsaved: boolean, markedMissing: boolean): DiskReaction {
  if (obs === 'missing') return markedMissing ? 'none' : 'markMissing'
  if (obs === 'unchanged') return markedMissing ? 'restored' : 'none'
  return unsaved ? 'conflict' : 'reload'
}

/* ---------- L'editor che possiede il testo vivo (uno per nota) ---------- */

export type EditorHandle = {
  getText(): string
  /** Sostituisce il testo (ricarica dal disco) senza segnare la nota come modificata. */
  replace(text: string): void
  /** Cresce a ogni modifica dell'utente: dice se il testo è cambiato durante un salvataggio. */
  seq(): number
  view?: unknown
}

const editors = new Map<string, EditorHandle>()
export const docKey = (projectId: string, path: string) => `${projectId}:${path}`
export const editorOf = (key: string) => editors.get(key)

/** Aggancia l'editor; restituisce la funzione per sganciarlo (solo se è ancora lui). */
export function registerEditor(key: string, h: EditorHandle): () => void {
  editors.set(key, h)
  return () => {
    if (editors.get(key) === h) editors.delete(key)
  }
}

const normalize = (t: string) => (t.includes('\r') ? t.replace(/\r\n?/g, '\n') : t)
const msgOf = (e: unknown) => (e as CortexError)?.message ?? String(e)
const DEFAULT_FORMAT: TextFormat = { encoding: 'utf8', bom: false, newline: 'lf' }

type FilesState = {
  api: IpcClient | null
  trees: Record<string, FileTree>
  treeErrors: Record<string, string | null>
  expanded: Record<string, Set<string>>
  recents: Record<string, string[]>
  /** Il file aperto nel riquadro, per progetto. */
  open: Record<string, string | null>
  /** Il file aperto accanto alla chat, per progetto. */
  side: Record<string, string | null>
  /** Larghezza del riquadro affiancato (frazione della larghezza). */
  sideWidth: number
  docs: Record<string, DocState>
  mode: NoteMode
  quickOpen: boolean
  /** Cartella da mostrare nel browser dei file (dalle briciole). */
  browseDir: Record<string, string | null>
  /** Errore dell'ultima azione (nuova nota, rinomina). */
  actionError: string | null

  setApi(api: IpcClient): void
  loadTree(projectId: string): Promise<void>
  setExpanded(projectId: string, f: (cur: Set<string>) => Set<string>): void
  /** Apre un file nel riquadro (o accanto alla chat). */
  openFile(projectId: string, path: string, beside?: boolean): void
  closeSide(projectId: string): void
  setSideWidth(w: number): void
  browse(projectId: string, dir: string | null): void
  loadDoc(projectId: string, path: string): Promise<void>
  edited(key: string): void
  save(key: string, text?: string): Promise<void>
  /** L'editor si chiude: salva subito, e se non si può il testo resta come bozza. */
  detach(key: string, text: string, changed: boolean): void
  reload(key: string): Promise<void>
  keepMine(key: string): Promise<void>
  recreate(key: string): Promise<void>
  saveAsCopy(key: string): Promise<void>
  onFilesChanged(e: FilesChanged): void
  setMode(mode: NoteMode): void
  setQuickOpen(open: boolean): void
  createNote(projectId: string, templateId: string, title: string, body: string, dir?: string): Promise<string | null>
  rename(projectId: string, path: string, newName: string): Promise<string | null>
  /**
   * In uscita: aspetta i salvataggi in volo, salva le note modificate e, per quelle che non si
   * possono salvare (conflitto, file sparito, errore), scrive una copia di recupero «Nome (copia).md»
   * accanto alla nota o nella radice del progetto, come `NoteDocument.close` di Swift.
   */
  flushAll(): Promise<void>
}

export const useFiles = create<FilesState>()((set, get) => {
  // Timer, salvataggi in volo e richieste in sospeso vanno per identità (`uid`), non per percorso:
  // una nota che cambia percorso mentre si salva continua sul percorso nuovo.
  const timers = new Map<number, ReturnType<typeof setTimeout>>()
  const treeSeq: Record<string, number> = {}
  let nextUid = 1
  /** Un salvataggio alla volta per nota; se ne arriva un altro intanto, si rifà dopo. */
  const again = new Set<number>()
  const inflight = new Map<number, Promise<void>>()
  /** Un evento del disco arrivato durante un salvataggio: si ricontrolla dopo. */
  const recheck = new Set<number>()
  const keyOf = (uid: number): string | null => {
    for (const [k, d] of Object.entries(get().docs)) if (d.uid === uid) return k
    return null
  }

  const patch = (key: string, p: Partial<DocState>) => {
    const d = get().docs[key]
    if (d) set({ docs: { ...get().docs, [key]: { ...d, ...p } } })
  }
  const cancelTimer = (key: string) => {
    const uid = get().docs[key]?.uid
    if (uid === undefined) return
    const t = timers.get(uid)
    if (t) clearTimeout(t)
    timers.delete(uid)
  }
  const schedule = (key: string) => {
    const uid = get().docs[key]?.uid
    if (uid === undefined) return
    cancelTimer(key)
    timers.set(
      uid,
      setTimeout(() => {
        timers.delete(uid)
        const k = keyOf(uid)
        if (k) void get().save(k)
      }, AUTOSAVE_MS),
    )
  }
  const currentText = (key: string): string | null => {
    const d = get().docs[key]
    return editors.get(key)?.getText() ?? d?.draft ?? null
  }
  const unsaved = (key: string) => {
    const d = get().docs[key]
    if (!d) return false
    if (!d.dirty && d.draft === null) return false
    const t = currentText(key)
    return t !== null && normalize(t) !== d.base
  }
  /** Il contenuto del disco entra nella nota *e* nell'editor (chi chiama ha già deciso che si può). */
  const apply = (key: string, c: FileContent) => {
    cancelTimer(key)
    const base = normalize(c.text ?? '')
    patch(key, {
      content: c,
      hash: c.hash,
      format: { encoding: c.encoding, bom: c.bom, newline: c.newline },
      base,
      dirty: false,
      conflict: false,
      missing: false,
      saveError: null,
      draft: null,
      error: null,
      revision: (get().docs[key]?.revision ?? 0) + 1,
    })
    editors.get(key)?.replace(c.text ?? '')
  }
  const addRecent = (projectId: string, path: string) => {
    const cur = get().recents[projectId] ?? []
    set({ recents: { ...get().recents, [projectId]: [path, ...cur.filter((p) => p !== path)].slice(0, RECENTS) } })
  }
  /** La nota `from` ora sta in `to`: stesso testo, stesso editor, nuovo percorso. */
  const relocate = (projectId: string, from: string, to: string) => {
    const k1 = docKey(projectId, from)
    const k2 = docKey(projectId, to)
    const docs = { ...get().docs }
    if (docs[k1]) {
      docs[k2] = { ...docs[k1], path: to, content: docs[k1].content ? { ...docs[k1].content!, path: to } : null }
      delete docs[k1]
    }
    const ed = editors.get(k1)
    if (ed) {
      editors.delete(k1)
      editors.set(k2, ed)
    }
    const swap = (p: string | null | undefined) => (p === from ? to : (p ?? null))
    set({
      docs,
      open: { ...get().open, [projectId]: swap(get().open[projectId]) },
      side: { ...get().side, [projectId]: swap(get().side[projectId]) },
      recents: { ...get().recents, [projectId]: (get().recents[projectId] ?? []).map((p) => (p === from ? to : p)) },
    })
  }

  return {
    api: null,
    trees: {},
    treeErrors: {},
    expanded: {},
    recents: {},
    open: {},
    side: {},
    sideWidth: 0.45,
    docs: {},
    mode: 'live',
    quickOpen: false,
    browseDir: {},
    actionError: null,

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async loadTree(projectId) {
      const api = get().api
      if (!api) return
      const seq = (treeSeq[projectId] = (treeSeq[projectId] ?? 0) + 1)
      try {
        const t = await api.scanFiles(projectId)
        if (treeSeq[projectId] !== seq) return
        set({ trees: { ...get().trees, [projectId]: t }, treeErrors: { ...get().treeErrors, [projectId]: null } })
      } catch (e) {
        if (treeSeq[projectId] === seq) set({ treeErrors: { ...get().treeErrors, [projectId]: msgOf(e) } })
      }
    },

    setExpanded(projectId, f) {
      set({ expanded: { ...get().expanded, [projectId]: f(get().expanded[projectId] ?? new Set()) } })
    },

    openFile(projectId, path, beside = false) {
      // Il file che si lascia si salva subito (cambio nota = flush, come Swift).
      const prev = beside ? get().side[projectId] : get().open[projectId]
      if (prev && prev !== path) {
        const k = docKey(projectId, prev)
        if (get().docs[k]?.dirty) void get().save(k)
      }
      addRecent(projectId, path)
      if (beside) set({ side: { ...get().side, [projectId]: path } })
      else set({ open: { ...get().open, [projectId]: path } })
      const k = docKey(projectId, path)
      if (!get().docs[k]) void get().loadDoc(projectId, path)
    },

    closeSide(projectId) {
      const p = get().side[projectId]
      if (p) {
        const k = docKey(projectId, p)
        if (get().docs[k]?.dirty) void get().save(k)
      }
      set({ side: { ...get().side, [projectId]: null } })
    },

    setSideWidth(w) {
      set({ sideWidth: Math.min(0.7, Math.max(0.25, w)) })
    },

    browse(projectId, dir) {
      // Dalle briciole: si torna all'albero (il file che si lascia si salva subito).
      const prev = get().open[projectId]
      if (prev) {
        const k = docKey(projectId, prev)
        if (get().docs[k]?.dirty) void get().save(k)
      }
      set({ browseDir: { ...get().browseDir, [projectId]: dir }, open: { ...get().open, [projectId]: null } })
    },

    async loadDoc(projectId, path) {
      const api = get().api
      const key = docKey(projectId, path)
      if (!api) return
      const existing = get().docs[key]
      set({
        docs: {
          ...get().docs,
          [key]: existing
            ? { ...existing, loading: true }
            : { uid: nextUid++, projectId, path, content: null, loading: true, error: null, revision: 0, hash: null, format: DEFAULT_FORMAT, base: '', dirty: false, saving: false, conflict: false, missing: false, saveError: null, draft: null },
        },
      })
      try {
        const c = await api.readFile(projectId, path)
        if (!get().docs[key]) return
        patch(key, { loading: false })
        apply(key, c)
      } catch (e) {
        patch(key, { loading: false, error: msgOf(e) })
      }
    },

    edited(key) {
      const d = get().docs[key]
      if (!d) return
      if (!d.dirty) patch(key, { dirty: true, saveError: null })
      if (!d.conflict) schedule(key)
    },

    async save(key, explicit) {
      const api = get().api
      const d = get().docs[key]
      if (!api || !d || !d.content?.note) return
      const uid = d.uid
      cancelTimer(key)
      if (d.conflict || d.missing) return
      if (d.saving) {
        again.add(uid)
        return inflight.get(uid)
      }
      const text = explicit ?? currentText(key)
      if (text === null) return
      const seq = editors.get(key)?.seq() ?? 0
      patch(key, { saving: true })
      const run = (async () => {
        try {
          const out = await api.writeNote(d.projectId, d.path, text, d.hash, d.format)
          // La nota può aver cambiato percorso intanto: si continua dove sta adesso.
          const k = keyOf(uid)
          const now = k ? get().docs[k] : undefined
          if (!k || !now) return
          const moved = k !== key
          if (moved && out.status !== 'saved' && out.status !== 'unchanged') {
            // Spostata prima della scrittura: il testo non è sul disco, si riprova al percorso nuovo.
            patch(k, { saving: false, dirty: true })
            schedule(k)
            return
          }
          if (out.status === 'conflict') {
            patch(k, { saving: false, conflict: true })
            return
          }
          if (out.status === 'missing') {
            patch(k, { saving: false, missing: true })
            return
          }
          const stillSame = (editors.get(k)?.seq() ?? seq) === seq
          patch(k, {
            saving: false,
            hash: out.hash,
            format: { ...now.format, encoding: out.encoding, bom: out.bom },
            base: normalize(text),
            dirty: !stillSame,
            saveError: null,
            draft: explicit !== undefined && !editors.get(k) ? null : now.draft,
          })
          if (!stillSame) schedule(k)
        } catch (e) {
          const k = keyOf(uid)
          if (k) patch(k, { saving: false, saveError: msgOf(e) })
        } finally {
          inflight.delete(uid)
          const k = keyOf(uid)
          if (k && get().docs[k]?.saving) patch(k, { saving: false })
          if (k && recheck.delete(uid)) void checkDisk(k)
          if (again.delete(uid) && k) await get().save(k)
        }
      })()
      inflight.set(uid, run)
      return run
    },

    detach(key, text, changed) {
      const d = get().docs[key]
      if (!d) return
      if ((!changed && !d.dirty) || normalize(text) === d.base) {
        if (d.draft !== null) patch(key, { draft: null })
        return
      }
      // Il testo resta come bozza finché il salvataggio non riesce.
      patch(key, { draft: text })
      if (!d.conflict && !d.missing) void get().save(key, text)
    },

    async reload(key) {
      const api = get().api
      const d = get().docs[key]
      if (!api || !d) return
      try {
        apply(key, await api.readFile(d.projectId, d.path))
      } catch (e) {
        patch(key, { conflict: false, saveError: msgOf(e) })
      }
    },

    async keepMine(key) {
      const api = get().api
      const d = get().docs[key]
      const text = currentText(key)
      if (!api || !d || text === null) return
      try {
        const out = await api.writeNote(d.projectId, d.path, text, null, d.format)
        const now = get().docs[key]
        patch(key, {
          hash: out.hash,
          format: { ...(now ?? d).format, encoding: out.encoding, bom: out.bom },
          base: normalize(text),
          dirty: false,
          conflict: false,
          missing: false,
          saveError: null,
          draft: null,
        })
      } catch (e) {
        patch(key, { saveError: msgOf(e) })
      }
    },

    async recreate(key) {
      await get().keepMine(key)
    },

    async saveAsCopy(key) {
      const api = get().api
      const d = get().docs[key]
      const text = currentText(key)
      if (!api || !d || text === null) return
      try {
        const stem = baseName(d.path).replace(/\.(md|markdown)$/i, '')
        const copy = await api.createNote(d.projectId, dirName(d.path), '', `${stem} (copia)`, text)
        const c = await api.readFile(d.projectId, copy)
        relocate(d.projectId, d.path, copy)
        const k2 = docKey(d.projectId, copy)
        patch(k2, { content: c, hash: c.hash, format: { encoding: c.encoding, bom: c.bom, newline: c.newline }, base: normalize(c.text ?? ''), dirty: false, conflict: false, missing: false, draft: null })
        void get().loadTree(d.projectId)
      } catch (e) {
        patch(key, { saveError: msgOf(e) })
      }
    },

    onFilesChanged(e) {
      const pid = e.projectId
      for (const m of e.moved) relocate(pid, m.from, m.to)
      // Prima le note aperte (una domanda leggera a Rust), poi l'albero (una scansione).
      const touched = (p: string) => e.rescan || e.paths.some((x) => x === p || p.startsWith(`${x}/`))
      for (const [key, d] of Object.entries(get().docs)) {
        if (d.projectId !== pid || !d.content || !touched(d.path)) continue
        void checkDisk(key)
      }
      if (get().trees[pid]) void get().loadTree(pid)
    },

    setMode(mode) {
      set({ mode })
    },

    setQuickOpen(open) {
      set({ quickOpen: open })
    },

    async createNote(projectId, templateId, title, body, dir = '') {
      const api = get().api
      if (!api) return null
      try {
        const path = await api.createNote(projectId, dir, templateId, title, body)
        set({ actionError: null })
        void get().loadTree(projectId)
        get().openFile(projectId, path)
        return path
      } catch (e) {
        set({ actionError: msgOf(e) })
        return null
      }
    },

    async rename(projectId, path, newName) {
      const api = get().api
      if (!api) return null
      // Prima si chiude il conto col percorso vecchio: salvataggio in volo e modifiche in attesa.
      const inside = (p: string) => p === path || p.startsWith(`${path}/`)
      for (const [k, d] of Object.entries(get().docs)) {
        if (d.projectId !== projectId || !inside(d.path)) continue
        await inflight.get(d.uid)
        if (get().docs[k]?.dirty) await get().save(k)
      }
      try {
        const to = await api.renamePath(projectId, path, newName)
        // La cartella rinominata porta con sé le note aperte dentro.
        for (const d of Object.values(get().docs)) {
          if (d.projectId === projectId && inside(d.path)) relocate(projectId, d.path, to + d.path.slice(path.length))
        }
        set({ actionError: null })
        void get().loadTree(projectId)
        return to
      } catch (e) {
        set({ actionError: msgOf(e) })
        return null
      }
    },

    async flushAll() {
      const api = get().api
      if (!api) return
      await Promise.allSettled([...inflight.values()])
      const pending = () => Object.entries(get().docs).filter(([k, d]) => d.content?.note && (d.dirty || d.draft !== null || d.conflict || d.missing) && (() => {
        const t = currentText(k)
        return t !== null && normalize(t) !== d.base
      })())
      for (const [k, d] of pending()) {
        if (!d.conflict && !d.missing) await get().save(k, currentText(k) ?? undefined)
      }
      for (const [k, d] of pending()) {
        const text = currentText(k)
        if (text === null) continue
        const stem = baseName(d.path).replace(/\.(md|markdown)$/i, '')
        for (const dir of [...new Set([dirName(d.path), ''])]) {
          try {
            await api.createNote(d.projectId, dir, '', `${stem} (copia)`, text)
            break
          } catch {
            // Cartella sparita o non scrivibile: si prova nella radice del progetto.
          }
        }
      }
    },
  }

  /** Il file potrebbe essere cambiato su disco (evento dell'osservatore). */
  async function checkDisk(key: string) {
    const api = get().api
    const d = get().docs[key]
    if (!api || !d) return
    // Durante un salvataggio l'impronta di riferimento sta per cambiare: si ricontrolla dopo.
    if (d.saving) {
      recheck.add(d.uid)
      return
    }
    let obs: DiskObservation
    try {
      const st = await api.fileStatus(d.projectId, d.path)
      obs = !st.exists ? 'missing' : st.hash === get().docs[key]?.hash ? 'unchanged' : 'changed'
    } catch {
      return
    }
    const now = get().docs[key]
    if (!now) return
    if (now.saving) {
      recheck.add(now.uid)
      return
    }
    if (now.conflict) {
      // Conflitto aperto: editor e file restano come sono finché l'utente non sceglie. Se il file
      // torna com'era, il conflitto non c'è più.
      if (obs === 'missing') patch(key, { missing: true })
      else if (obs === 'changed') patch(key, { missing: false })
      else {
        patch(key, { missing: false, conflict: false })
        if (unsaved(key)) schedule(key)
      }
      return
    }
    switch (diskReaction(obs, unsaved(key), now.missing)) {
      case 'markMissing':
        patch(key, { missing: true })
        break
      case 'restored':
        patch(key, { missing: false })
        if (unsaved(key)) schedule(key)
        break
      case 'reload':
        try {
          const c = await api.readFile(now.projectId, now.path)
          // Il testo vivo si controlla adesso, nell'istante in cui si sostituirebbe.
          if (unsaved(key)) {
            cancelTimer(key)
            patch(key, { conflict: true })
          } else apply(key, c)
        } catch (e) {
          patch(key, { saveError: msgOf(e) })
        }
        break
      case 'conflict':
        cancelTimer(key)
        patch(key, { conflict: true, missing: false })
        break
      case 'none':
        break
    }
  }
})
