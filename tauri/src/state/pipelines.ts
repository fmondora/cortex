// Agentic cooperation pipelines (T7): list per project, the open pipeline with its runs, the run views
// (from the Channel of whoever started it, or reread at every `pipelines-changed`), the notary's
// checks and the state of «Read with AI» (reading, proposal, edited draft, Accept).
// The engine lives in Rust: here only the copy for the UI.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, GateDecision, NotaryCheck, Pipeline, PipelineIssue, PipelineProposal, PipelineSummary, PipelineView, PipelineViewPrefs, RunView } from '../ipc/types'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
export const pipelineKey = (projectId: string, pipelineId: string) => `${projectId}|${pipelineId}`
const same = (a: string, b: string) => a.toUpperCase() === b.toUpperCase()

export type ReadState = {
  status: 'reading' | 'asking' | 'done' | 'error'
  files: string[]
  total: number
  proposal: PipelineProposal | null
  /** The proposal as it is now (edited by hand before Accept). */
  draft: Pipeline | null
  /** The draft's problems (validated by Rust after every edit). */
  issues: PipelineIssue[]
  error: string | null
  saving: boolean
  /** Id of the pipeline saved with Accept. */
  accepted: string | null
}

export type PipelinesState = {
  api: IpcClient | null
  lists: Record<string, PipelineSummary[]>
  listErrors: Record<string, string | null>
  views: Record<string, PipelineView>
  viewErrors: Record<string, string | null>
  runs: Record<string, RunView>
  checks: Record<string, NotaryCheck>
  busy: Record<string, boolean>
  notices: Record<string, string | null>
  reads: Record<string, ReadState>
  /** T22e: each board's zoom and «Agents · States» view, by `pipelineKey` (remembered in tauri-state.json). */
  boards: Record<string, PipelineViewPrefs>

  setApi(api: IpcClient): void
  /** T22e: changes a board's zoom or view. */
  setBoard(key: string, patch: PipelineViewPrefs): void
  loadList(projectId: string): Promise<PipelineSummary[]>
  load(projectId: string, pipelineId: string): Promise<PipelineView | null>
  loadRun(projectId: string, pipelineId: string, runId: string): Promise<RunView | null>
  start(projectId: string, pipelineId: string): Promise<RunView | null>
  stop(runId: string): Promise<void>
  decide(projectId: string, pipelineId: string, runId: string, gateId: string, decision: GateDecision, note?: string): Promise<boolean>
  answer(projectId: string, pipelineId: string, questionId: string, answer: string | null): Promise<boolean>
  verify(projectId: string, pipelineId: string, runId: string): Promise<NotaryCheck | null>
  /** A run's pipeline (for «Open» from Attention and «Running»). */
  pipelineOfRun(projectId: string, runId: string): Promise<string | null>
  read(projectId: string): Promise<void>
  setDraft(projectId: string, draft: Pipeline | null): Promise<void>
  discard(projectId: string): void
  /** Saves the draft (validated by Rust); returns the saved id. */
  accept(projectId: string): Promise<string | null>
  onChanged(projectId: string, pipelineId: string, runId: string): void
}

export const usePipelines = create<PipelinesState>()((set, get) => {
  const patch = (k: keyof PipelinesState, key: string, v: unknown) => set({ [k]: { ...(get()[k] as Record<string, unknown>), [key]: v } } as Partial<PipelinesState>)
  const patchRead = (pid: string, p: Partial<ReadState>) => {
    const cur = get().reads[pid]
    if (cur) patch('reads', pid, { ...cur, ...p })
  }
  const setRun = (v: RunView) => {
    patch('runs', v.record.id, v)
    // The new view brings its own check: the one asked by hand before no longer applies.
    if (get().checks[v.record.id]) {
      const checks = { ...get().checks }
      delete checks[v.record.id]
      set({ checks })
    }
  }

  return {
    api: null,
    lists: {},
    listErrors: {},
    boards: {},
    setBoard(key, patch) {
      const cur = get().boards[key] ?? {}
      const next = { ...cur, ...patch }
      if (cur.zoom === next.zoom && cur.mode === next.mode) return
      set({ boards: { ...get().boards, [key]: next } })
    },
    views: {},
    viewErrors: {},
    runs: {},
    checks: {},
    busy: {},
    notices: {},
    reads: {},

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async loadList(projectId) {
      const api = get().api
      if (!api) return []
      try {
        const l = await api.listPipelines(projectId)
        patch('lists', projectId, l)
        patch('listErrors', projectId, null)
        return l
      } catch (e) {
        patch('listErrors', projectId, msg(e))
        return []
      }
    },

    async load(projectId, pipelineId) {
      const api = get().api
      if (!api) return null
      const key = pipelineKey(projectId, pipelineId)
      try {
        const v = await api.loadPipeline(projectId, pipelineId)
        patch('views', key, v)
        patch('viewErrors', key, null)
        if (v.current) setRun(v.current)
        return v
      } catch (e) {
        patch('viewErrors', key, msg(e))
        return null
      }
    },

    async loadRun(projectId, pipelineId, runId) {
      const api = get().api
      if (!api) return null
      try {
        const v = await api.loadRun(projectId, pipelineId, runId)
        setRun(v)
        return v
      } catch (e) {
        patch('notices', pipelineKey(projectId, pipelineId), msg(e))
        return null
      }
    },

    async start(projectId, pipelineId) {
      const api = get().api
      if (!api) return null
      const key = pipelineKey(projectId, pipelineId)
      patch('busy', key, true)
      patch('notices', key, null)
      try {
        // Start what was seen: if pipeline.json changed, Rust refuses and it is reread.
        const v = await api.startRun(projectId, pipelineId, get().views[key]?.hash ?? null, setRun)
        setRun(v)
        void get().load(projectId, pipelineId)
        return v
      } catch (e) {
        patch('notices', key, msg(e))
        void get().load(projectId, pipelineId)
        return null
      } finally {
        patch('busy', key, false)
      }
    },

    async stop(runId) {
      const api = get().api
      if (!api) return
      try {
        setRun(await api.stopRun(runId))
      } catch (e) {
        const v = get().runs[runId]
        if (v) patch('notices', pipelineKey(v.record.projectId, v.record.pipelineId), msg(e))
      }
    },

    async decide(projectId, pipelineId, runId, gateId, decision, note) {
      const api = get().api
      if (!api) return false
      const b = `${runId}:${gateId}`
      patch('busy', b, true)
      try {
        setRun(await api.gateDecision(runId, gateId, decision, note ?? null))
        void get().load(projectId, pipelineId)
        return true
      } catch (e) {
        patch('notices', pipelineKey(projectId, pipelineId), msg(e))
        return false
      } finally {
        patch('busy', b, false)
      }
    },

    async answer(projectId, pipelineId, questionId, answer) {
      const api = get().api
      if (!api) return false
      const key = pipelineKey(projectId, pipelineId)
      try {
        const questions = await api.answerQuestion(projectId, pipelineId, questionId, answer)
        const v = get().views[key]
        if (v) patch('views', key, { ...v, questions })
        return true
      } catch (e) {
        patch('notices', key, msg(e))
        return false
      }
    },

    async verify(projectId, pipelineId, runId) {
      const api = get().api
      if (!api) return null
      try {
        const c = await api.verifyNotary(projectId, pipelineId, runId)
        patch('checks', runId, c)
        return c
      } catch (e) {
        patch('notices', pipelineKey(projectId, pipelineId), msg(e))
        return null
      }
    },

    async pipelineOfRun(projectId, runId) {
      const known = Object.values(get().runs).find((v) => v.record.id === runId)
      if (known) return known.record.pipelineId
      const list = await get().loadList(projectId)
      const hit = list.find((p) => p.lastRun?.id === runId)
      if (hit) return hit.id
      for (const p of list) {
        const v = get().views[pipelineKey(projectId, p.id)] ?? (await get().load(projectId, p.id))
        if (v?.runs.some((r) => r.id === runId)) return p.id
      }
      return null
    },

    async read(projectId) {
      const api = get().api
      if (!api) return
      patch('reads', projectId, { status: 'reading', files: [], total: 0, proposal: null, draft: null, issues: [], error: null, saving: false, accepted: null } satisfies ReadState)
      try {
        const proposal = await api.inferPipeline(projectId, (p) => {
          const cur = get().reads[projectId]
          if (!cur) return
          if (p.stage === 'reading') patchRead(projectId, { files: [...cur.files, p.path], total: p.total })
          else if (p.stage === 'asking') patchRead(projectId, { status: 'asking' })
        })
        patchRead(projectId, { status: 'done', proposal, draft: proposal.pipeline, issues: proposal.issues, files: proposal.read, total: proposal.read.length })
      } catch (e) {
        patchRead(projectId, { status: 'error', error: msg(e) })
      }
    },

    async setDraft(projectId, draft) {
      const api = get().api
      patchRead(projectId, { draft })
      if (!api || !draft) return
      try {
        const issues = await api.validatePipeline(projectId, draft, get().reads[projectId]?.proposal?.questions ?? null)
        // Only if the draft is still the validated one.
        if (get().reads[projectId]?.draft === draft) patchRead(projectId, { issues })
      } catch (e) {
        patchRead(projectId, { issues: [{ node: null, message: msg(e) }] })
      }
    },

    discard(projectId) {
      patchRead(projectId, { draft: null })
    },

    async accept(projectId) {
      const api = get().api
      const r = get().reads[projectId]
      if (!api || !r?.draft || r.issues.length > 0) return null
      patchRead(projectId, { saving: true, error: null })
      try {
        // An update goes with the hash of the file as it is now: if it changes underneath, conflict.
        const existing = (await get().loadList(projectId)).some((p) => p.id === r.draft!.id)
        const hash = existing ? ((await get().load(projectId, r.draft.id))?.hash ?? null) : null
        const out = await api.savePipeline(projectId, r.draft, hash, r.proposal?.spec ?? null, r.proposal?.questions ?? null)
        if (out.status === 'invalid') {
          patchRead(projectId, { issues: out.issues })
          return null
        }
        if (out.status === 'conflict') {
          patchRead(projectId, { error: 'The pipeline changed on disk while you were reading: nothing written. Reload and try again.' })
          return null
        }
        patchRead(projectId, { accepted: r.draft.id })
        await Promise.all([get().loadList(projectId), get().load(projectId, r.draft.id)])
        return r.draft.id
      } catch (e) {
        patchRead(projectId, { error: msg(e) })
        return null
      } finally {
        patchRead(projectId, { saving: false })
      }
    },

    onChanged(projectId, pipelineId, runId) {
      const pid = Object.keys(get().lists).find((k) => same(k, projectId)) ?? Object.keys(get().views).map((k) => k.split('|')[0]).find((k) => same(k, projectId))
      if (!pid) return
      if (get().lists[pid]) void get().loadList(pid)
      if (get().views[pipelineKey(pid, pipelineId)]) void get().load(pid, pipelineId)
      if (get().runs[runId]) void get().loadRun(pid, pipelineId, runId)
    },
  }
})
