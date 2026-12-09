// The same JSON samples read by `cargo test` (src-tauri/tests/ipc_samples.rs).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { toBytes, toCortexError } from '../ipc/client'
import {
  isBotCapabilityList,
  isBotsLoad,
  isBotTasks,
  isBotTemplate,
  isMemoryView,
  isProjectQueue,
  isRequestOutcome,
  isSoulProposal,
  isSoulVersion,
  isFileContent,
  isFilesChanged,
  isFileStatus,
  isFileTree,
  isHit,
  isWriteOutcome,
  isAgentInfo,
  isAttention,
  isAttentionsLoad,
  isFullSettings,
  isFullSettingsPatch,
  isRunningItem,
  isThemesLoad,
  isApproveResult,
  isAppSettingsPatch,
  isBootInfo,
  isChatEvent,
  isChatIndex,
  isConversation,
  isAttachOutcome,
  isMessage,
  isCortexError,
  isDataDirInfo,
  isRealDataStatus,
  isProjectsLoad,
  isSessionDiff,
  isSessionLogEvent,
  isSessionsLoad,
  isSmokeReport,
  isTerminalSettings,
  isTerminalsLoad, isAgenticMap, isAgentDetail, isMarketplacesView, isMcpProbe, isPluginActionResult,
  isPipelineSummary, isPipelineView, isRunView, isNotaryCheck, isPipelineProposal, isInferProgress, isSaveOutcome,
  isOwnerChanged, isFolderCheck, isPausedNotice, isTerminalRecord, isKnowledgeSources, isKnowledgeDoc, isSearchResults, isIndexStatus,
  isMcpRegistryView, isMcpScopeView, isMcpCall, isPinsView, isCortexAction, isCortexOpen } from '../ipc/types'

const sample = (name: string): Record<string, any> => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8'))

describe('IPC samples shared with Rust', () => {
  it('CortexAction and CortexOpen (T23b)', () => {
    const a = sample('cortex-action.json')
    expect(isCortexAction(a)).toBe(true)
    expect(isCortexAction({ ...a, extra: 1 })).toBe(false)
    expect(isCortexAction({ ...a, state: 'maybe' })).toBe(false)
    const { undoable: _u, ...noUndo } = a
    expect(isCortexAction(noUndo)).toBe(false)
    const o = sample('cortex-open.json')
    expect(isCortexOpen(o)).toBe(true)
    expect(isCortexOpen({ ...o, target: 'terminal' })).toBe(false)
    expect(isCortexOpen({ ...o, extra: 1 })).toBe(false)
  })
  it('PinsView (T23a)', () => {
    const v = sample('pins-view.json')
    expect(isPinsView(v)).toBe(true)
    expect(isPinsView({ ...v, extra: 1 })).toBe(false)
    expect(isPinsView({ ...v, paths: [1] })).toBe(false)
    const { dropped: _d, ...without } = v
    expect(isPinsView(without)).toBe(false)
  })
  it('BootInfo', () => {
    const b = sample('boot-info.json')
    expect(isBootInfo(b)).toBe(true)
    // One field less or more does not pass.
    const { smoke: _drop, ...without } = b
    expect(isBootInfo(without)).toBe(false)
    expect(isBootInfo({ ...b, extra: 1 })).toBe(false)
    const { smokeMode: _mode, ...noMode } = b
    expect(isBootInfo(noMode)).toBe(false)
  })
  it('DataDirInfo', () => {
    expect(isDataDirInfo(sample('data-dir-other-instance.json'))).toBe(true)
    expect(isDataDirInfo(sample('data-dir-protected.json'))).toBe(true)
    expect(isDataDirInfo({ ...sample('data-dir-protected.json'), readonlyReason: { kind: 'boh' } })).toBe(false)
  })
  it('RealDataStatus (T8)', () => {
    const list = sample('real-data-status.json') as unknown[]
    expect(list.every(isRealDataStatus)).toBe(true)
  })
  it('ProjectsLoad', () => {
    expect(isProjectsLoad(sample('projects-warning.json'))).toBe(true)
  })
  it('AppSettingsPatch', () => {
    expect(isAppSettingsPatch(sample('settings-patch.json'))).toBe(true)
    expect(isAppSettingsPatch({ variant: 'viola' })).toBe(false)
    // T21c: the optional width, a number or null (back to the default).
    expect(isAppSettingsPatch({ sidebar2Width: 320 })).toBe(true)
    expect(isAppSettingsPatch({ sidebar2Width: 'wide' })).toBe(false)
  })
  it('CortexError', () => {
    const e = sample('error-readonly.json')
    expect(isCortexError(e)).toBe(true)
    expect(toCortexError(e)).toEqual(e)
    expect(toCortexError(new Error('x'))).toEqual({ kind: 'io', message: 'x' })
  })
  it('ChatEvent: every turn event', () => {
    const events = sample('chat-events.json') as unknown as unknown[]
    expect(events.length).toBeGreaterThan(5)
    for (const e of events) expect(isChatEvent(e), JSON.stringify(e)).toBe(true)
    const types = new Set(events.map((e) => (e as { type: string }).type))
    for (const t of ['turnStarted', 'textDelta', 'toolStarted', 'toolFinished', 'permissionDenied', 'failed', 'stalled', 'finished']) expect(types).toContain(t)
    expect(isChatEvent({ type: 'textDelta', messageId: 'x', text: 'a' })).toBe(false)
    expect(isChatEvent({ type: 'boh' })).toBe(false)
  })
  it('ChatIndex and Conversation', () => {
    expect(isChatIndex(sample('chat-index.json'))).toBe(true)
    const c = sample('conversation.json')
    expect(isConversation(c)).toBe(true)
    expect(isConversation({ ...c, extra: 1 })).toBe(false)
    expect(isConversation({ ...c, mode: 'scrivi' })).toBe(false)
  })
  it('T22f: a message with attachments, and what attach_files answers', () => {
    const s = sample('chat-attachments.json') as { conversation: unknown; attachOutcome: unknown }
    expect(isConversation(s.conversation)).toBe(true)
    expect(isAttachOutcome(s.attachOutcome)).toBe(true)
    const c = s.conversation as { messages: Record<string, unknown>[] }
    const user = c.messages.find((m) => m.role === 'user')!
    expect(isMessage(user)).toBe(true)
    expect(isMessage({ ...user, attachments: [{ name: 'a', path: 'p', size: '3', mime: 'x' }] })).toBe(false)
    expect(isMessage({ ...user, attachments: undefined })).toBe(true)
  })
  it('conflict error', () => {
    const e = sample('error-conflict.json')
    expect(isCortexError(e)).toBe(true)
    expect(toCortexError(e)).toEqual(e)
  })
  it('SmokeReport', () => {
    expect(isSmokeReport(sample('smoke-report.json'))).toBe(true)
  })
  it('T2: terminals, terminal settings, agents', () => {
    const t = sample('terminals-load.json')
    expect(isTerminalsLoad(t)).toBe(true)
    expect(t.terminals[1].status).toEqual({ kind: 'exited', code: 0 })
    expect(isTerminalsLoad({ ...t, terminals: [{ ...t.terminals[0], status: { kind: 'boh' } }] })).toBe(false)
    expect(isTerminalSettings(sample('terminal-settings.json'))).toBe(true)
    const agents = sample('agent-infos.json') as unknown as unknown[]
    expect(agents.every(isAgentInfo)).toBe(true)
  })
  it('T2: Sessions, diff, log, Approve', () => {
    expect(isSessionsLoad(sample('sessions-load.json'))).toBe(true)
    const d = sample('session-diff.json')
    expect(isSessionDiff(d)).toBe(true)
    expect(d.text).toBe('2 file · +3 −1')
    const events = sample('session-log-events.json') as unknown as unknown[]
    expect(events.every(isSessionLogEvent)).toBe(true)
    expect(isApproveResult(sample('approve-result.json'))).toBe(true)
  })
  it('T3: Attention, «Running», full settings', () => {
    const a = sample('attentions-load.json')
    expect(isAttentionsLoad(a)).toBe(true)
    expect(isAttention({ ...a.attentions[0], kind: 'boh' })).toBe(false)
    expect(isAttention({ ...a.attentions[0], actions: ['open', 'boh'] })).toBe(false)
    const running = sample('running.json') as unknown as Record<string, unknown>[]
    expect(running.length).toBeGreaterThan(0)
    expect(running.every(isRunningItem)).toBe(true)
    expect(isRunningItem({ ...running[0], startedBy: { type: 'nessuno' } })).toBe(false)
    const full = sample('app-settings.json')
    expect(isFullSettings(full)).toBe(true)
    // T21c: `sidebar2Width` is optional (a file without it is still valid).
    const { sidebar2Width: _w, ...older } = full.app
    expect(isFullSettings({ ...full, app: older })).toBe(true)
    expect(isThemesLoad(full.themes)).toBe(true)
    // Agent environment variables arrive by name only.
    expect(isFullSettings({ ...full, agents: [{ ...full.agents[1], environment: { OPENAI_API_KEY: 'x' } }] })).toBe(false)
    expect(isFullSettingsPatch(sample('settings-full-patch.json'))).toBe(true)
    expect(isFullSettingsPatch({ chat: { defaultMode: 'tutto', inactivityTimeout: 60, autoArchiveDays: 4 } })).toBe(false)
    // The BootInfo's custom theme carries its tokens.
    const notte = sample('boot-info.json').themes.find((t: { custom: boolean }) => t.custom)
    expect(notte.tokens.colors.accent.light).toBe('#3065ab')
  })
  it('T4: tree, contents, saves, events and ⌘P as Rust sends them', () => {
    const tree = sample('files-tree.json')
    expect(isFileTree(tree)).toBe(true)
    expect(isFileTree({ ...tree, nodes: [{ ...tree.nodes[0], kind: 'the folder' }] })).toBe(false)
    const contents = sample('file-contents.json') as unknown as Record<string, unknown>[]
    expect(contents.every(isFileContent)).toBe(true)
    // Text only for text contents.
    expect(isFileContent({ ...contents[1], text: 'x' })).toBe(false)
    expect(isFileContent({ ...contents[0], text: undefined })).toBe(false)
    const outs = sample('write-outcomes.json') as unknown as unknown[]
    expect(outs.every(isWriteOutcome)).toBe(true)
    expect(isFilesChanged(sample('files-changed.json'))).toBe(true)
    const hits = sample('quick-open.json') as unknown as unknown[]
    expect(hits.length).toBe(1)
    expect(hits.every(isHit)).toBe(true)
    expect(isFileStatus(sample('file-status.json'))).toBe(true)
  })
  it('bot (T5)', () => {
    const load = sample('bots-load.json')
    expect(isBotsLoad(load)).toBe(true)
    expect(isBotsLoad({ ...load, bots: [{ ...load.bots[0], activity: 'dorme' }] })).toBe(false)
    expect(isBotsLoad({ ...load, bots: [{ ...load.bots[0], config: { ...load.bots[0].config, extra: 1 } }] })).toBe(false)
    expect((sample('bot-templates.json') as unknown as unknown[]).every(isBotTemplate)).toBe(true)
    expect(isBotCapabilityList(sample('bot-capabilities.json'))).toBe(true)
    expect(isMemoryView(sample('bot-memory.json'))).toBe(true)
    expect((sample('soul-history.json') as unknown as unknown[]).every(isSoulVersion)).toBe(true)
    expect(isSoulProposal(sample('soul-proposal.json'))).toBe(true)
    expect(isBotTasks(sample('bot-tasks.json'))).toBe(true)
    expect((sample('bot-outcomes.json') as unknown as unknown[]).every(isRequestOutcome)).toBe(true)
    expect(isRequestOutcome({ status: 'queued' })).toBe(false)
    expect(isProjectQueue(sample('project-queue.json'))).toBe(true)
    const att = sample('attentions-bots.json')
    expect(isAttentionsLoad(att)).toBe(true)
    expect(isAttention({ ...att.attentions[1], quiet: false })).toBe(false)
  })
  it('mappa agentica (T6)', () => {
    const map = sample('agentic-map.json')
    expect(isAgenticMap(map)).toBe(true)
    expect(isAgenticMap({ ...map, agents: [{ ...map.agents[0], platforms: ['copilot'] }] })).toBe(false)
    expect(isAgenticMap({ ...map, mcp: [{ ...map.mcp[0], env: {} }] })).toBe(false)
    const d = sample('agent-detail.json')
    expect(isAgentDetail(d)).toBe(true)
    expect(isAgentDetail({ ...d, runs: [{ ...d.runs[0], status: 'boh' }] })).toBe(false)
    expect(isMarketplacesView(sample('marketplaces.json'))).toBe(true)
    expect((sample('mcp-probes.json') as unknown as unknown[]).every(isMcpProbe)).toBe(true)
    expect((sample('plugin-actions.json') as unknown as unknown[]).every(isPluginActionResult)).toBe(true)
  })
  it('pipeline (T7)', () => {
    const list = sample('pipelines-list.json') as unknown as unknown[]
    expect(list.every(isPipelineSummary)).toBe(true)
    const v = sample('pipeline-view.json')
    expect(isPipelineView(v)).toBe(true)
    expect(isPipelineView({ ...v, pipeline: { ...v.pipeline, nodes: [{ ...v.pipeline.nodes[1], schema: 'BOH' }] } })).toBe(false)
    expect(isPipelineView({ ...v, pipeline: { ...v.pipeline, nodes: [{ ...v.pipeline.nodes[0], extra: 1 }] } })).toBe(false)
    const r = sample('run-view.json')
    expect(isRunView(r)).toBe(true)
    expect(isRunView({ ...r, record: { ...r.record, status: 'boh' } })).toBe(false)
    expect(isRunView({ ...r, record: { ...r.record, startedBy: { type: 'pipeline', id: 'x' } } })).toBe(true)
    expect((sample('notary-check.json') as unknown as unknown[]).every(isNotaryCheck)).toBe(true)
    expect(isPipelineProposal(sample('proposal.json'))).toBe(true)
    expect((sample('infer-progress.json') as unknown as unknown[]).every(isInferProgress)).toBe(true)
    expect((sample('save-outcomes.json') as unknown as unknown[]).every(isSaveOutcome)).toBe(true)
    expect(isSaveOutcome({ status: 'saved' })).toBe(false)
  })
  it('T10a: chat and terminal, pause, busy folder', () => {
    expect(isCortexError(sample('error-session-busy.json'))).toBe(true)
    expect(isCortexError(sample('error-agent-limit.json'))).toBe(true)
    expect(isOwnerChanged(sample('session-owner.json'))).toBe(true)
    expect(isOwnerChanged({ claudeSessionId: 'x', owner: null })).toBe(true)
    expect(isFolderCheck(sample('folder-check.json'))).toBe(true)
    expect(isPausedNotice(sample('agent-paused.json'))).toBe(true)
    expect(isPausedNotice({ ...sample('agent-paused.json'), reason: 'boh' })).toBe(false)
    const c = sample('conversation.json')
    expect(isConversation(c)).toBe(true)
    expect(c.terminalSpans).toHaveLength(2)
    expect(isConversation({ ...c, terminalSpans: [{ terminalID: 'x' }] })).toBe(false)
    expect(isConversation({ ...c, messages: [{ ...c.messages[0], via: 'altro' }] })).toBe(false)
    expect(isChatIndex(sample('chat-index.json'))).toBe(true)
    const t = sample('terminals-load.json')
    expect(isTerminalsLoad(t)).toBe(true)
    expect(t.terminals[1].terminal.chatID).toBeTruthy()
    expect(isTerminalRecord({ ...t.terminals[1].terminal, stopReason: 'boh' })).toBe(false)
    const s = sample('terminal-settings.json')
    expect(s.agentIdleMinutes).toBe(45)
    const { agentIdleMinutes: _a, maxLiveAgents: _m, colors: _c, claudeThemeColors: _t, shellMarks: _s, ...old } = s
    expect(isTerminalSettings(old)).toBe(true)
    // T10b: the new keys, and a wrong value refused.
    expect(s.colors).toBe('classic')
    expect(isTerminalSettings({ ...s, colors: 'arcobaleno' })).toBe(false)
  })
  it('knowledge (T18a)', () => {
    const s = sample('knowledge-sources.json')
    expect(isKnowledgeSources(s)).toBe(true)
    expect(isKnowledgeSources({ ...s, history: [{ ...s.history[0], kind: 'note' }] })).toBe(false)
    const docs = sample('knowledge-docs.json') as unknown as Record<string, unknown>[]
    expect(docs.every(isKnowledgeDoc)).toBe(true)
    // A doc that says it can be written is refused: these items are read-only by type.
    expect(isKnowledgeDoc({ ...docs[0], readOnly: false })).toBe(false)
  })
  it('knowledge search (T18c)', () => {
    const r = sample('knowledge-search.json')
    expect(isSearchResults(r)).toBe(true)
    expect(isSearchResults({ ...r, hits: [{ ...r.hits[0], group: 'mcp' }] })).toBe(false)
    expect(isSearchResults({ ...r, hits: [{ ...r.hits[0], snippet: [{ text: 'x' }] }] })).toBe(false)
    const statuses = sample('knowledge-index-status.json') as unknown as Record<string, unknown>[]
    expect(statuses.every(isIndexStatus)).toBe(true)
    expect(isIndexStatus({ ...statuses[0], state: 'done' })).toBe(false)
  })
  it('MCP registry, scope and call log (T18b)', () => {
    const r = sample('mcp-registry.json')
    expect(isMcpRegistryView(r)).toBe(true)
    // A secret's value never comes back to the UI: a secret row with a value is refused.
    const withValue = { ...r, entries: [{ ...r.entries[0], env: [{ key: 'API_KEY', kind: 'secret', value: 'x' }] }] }
    expect(isMcpRegistryView(withValue)).toBe(false)
    // Only added entries are editable.
    expect(isMcpRegistryView({ ...r, entries: [{ ...r.entries[1], editable: true }] })).toBe(false)
    expect(isMcpScopeView(sample('mcp-scope.json'))).toBe(true)
    const calls = sample('mcp-calls.json') as unknown as Record<string, unknown>[]
    expect(calls.every(isMcpCall)).toBe(true)
    // Never arguments or results.
    expect(isMcpCall({ ...calls[0], arguments: { q: 'x' } })).toBe(false)
    expect(isMcpCall({ ...calls[0], result: 'x' })).toBe(false)
    const input = sample('mcp-entry-input.json')
    expect(input.env[0]).toEqual({ key: 'API_KEY', value: null, secret: true })
  })
  it('PTY bytes from the raw Channel', () => {
    expect(toBytes(new Uint8Array([104, 105]).buffer)).toEqual(new Uint8Array([104, 105]))
    expect(toBytes([240, 159, 152, 128])).toEqual(new Uint8Array([240, 159, 152, 128]))
  })
})
