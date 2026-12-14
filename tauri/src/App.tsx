import { useEffect, useRef } from 'react'
import type { IpcClient } from './ipc/client'
import { toCortexError } from './ipc/client'
import { useApp } from './state/store'
import { useChats } from './state/chats'
import { useWork } from './state/work'
import { useAttention } from './state/attention'
import { useFiles } from './state/files'
import { useBots } from './state/bots'
import { NewBotSheet } from './bots/NewBotSheet'
import { placeId } from './bots/model'
import { QuickOpen } from './files/QuickOpen'
import { KnowledgeSearch } from './files/KnowledgeSearch'
import { useSearch } from './state/search'
import { runSearchSmoke } from './files/smokeSearch'
import { runAskSmoke } from './files/smokeAsk'
import { runFilesSmoke } from './files/smoke'
import type { Focus } from './ipc/types'
import { MainPane } from './shell/MainPane'
import { useAgentic } from './state/agentic'
import { usePipelines } from './state/pipelines'
import { useKnowledge } from './state/knowledge'
import { runAgenticSmoke } from './agentic/smoke'
import { runPipelineSmoke } from './pipelines/smoke'
import { runStatesSmoke } from './pipelines/smokeStates'
import { runT9Smoke } from './agentic/smokeT9'
import { runEnglishSmoke } from './shell/smokeEnglish'
import { Rail } from './shell/Rail'
import { ReadOnlyBanner } from './shell/ReadOnlyBanner'
import { Sidebar2 } from './shell/Sidebar2'
import { ThemeProvider, useAppTheme } from './themes/ThemeProvider'
import { L } from './ui/labels'
import { getEntry } from './terminal/registry'
import { runTerminalThemeSmoke } from './terminal/smoke'
import { runTerminalModeSmoke } from './terminal/smokeMode'
import { runUpdatesSmoke } from './shell/smokeUpdates'
import { useUpdates } from './state/updates'
import { TempDataBanner } from './shell/TempDataBanner'
import { runRestoreSmoke } from './shell/smokeRestore'
import { closeTabFromMenu } from './files/NoteTabs'
import { runTabsSmoke } from './files/smokeTabs'
import { runSplitSmoke } from './files/smokeSplit'
import { runEditorSmoke } from './files/smokeEditor'
import { runKnowledgeSmoke } from './files/smokeKnowledge'
import { runKnowledgePerfSmoke } from './files/smokeKnowledgePerf'
import { runKnowledgeWritesSmoke } from './files/smokeKnowledgeWrites'
import { runMcpSmoke } from './mcp/smokeMcp'
import { runReviewSmoke } from './shell/smokeReview'
import { runShellSmoke } from './shell/smokeShell'
import { runUsabilitySmoke } from './mcp/smokeUsability'
import { usePins } from './state/pins'
import { useAreaIcons } from './state/areaIcons'
import { runPinsSmoke } from './files/smokePins'
import { runAreaIconsSmoke } from './shell/smokeAreaIcons'
import { runResumeAllSmoke } from './shell/smokeResumeAll'
import { useChatAgents } from './chat/agents'
import { useCortex } from './state/cortex'
import { runCortexSmoke } from './chat/smokeCortex'
import { runAttachmentsSmoke } from './chat/smokeAttachments'
import { runPasteSmoke } from './chat/smokePaste'
import { CortexToast } from './shell/Toast'
// T11: state restore hooks into startup (`onBoot`) as soon as the module is loaded.
import './state/resume'
import { anyModKey, setPlatform } from './ui/platform'

/** ⌘B (or Ctrl+B) opens and closes sidebar 2. T21c: ⌘, (or Ctrl+,) opens Settings, from anywhere (a
 *  focused text field too: the capture phase sees it first); pressed again it keeps the one dialog. */
export function useSidebarShortcut() {
  const toggle = useApp((s) => s.toggleSidebar2)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!anyModKey(e) || e.altKey || e.shiftKey) return
      if (e.key.toLowerCase() === 'b') {
        e.preventDefault()
        toggle()
      } else if (e.key === ',') {
        e.preventDefault()
        e.stopPropagation()
        useApp.getState().setSettingsOpen(true)
      }
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [toggle])
}

/** With CORTEX_SMOKE: after the first paint, counts what is really in the DOM and reports it to Rust. */
function useSmokeReport() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const theme = useAppTheme()
  const sent = useRef(false)
  useEffect(() => {
    if (!boot?.smoke || boot.smokeMode || !api || sent.current) return
    sent.current = true
    // setTimeout, not requestAnimationFrame: with the window hidden rAF may never fire.
    setTimeout(() => {
      const projects = document.querySelectorAll('[data-testid="project-tile"]').length
      const missing = document.querySelectorAll('[data-testid="missing-mark"]').length
      const rendered = document.querySelector(`[aria-label="${L.navigation}"]`) !== null
      void api.smokeReport({ rendered, theme: theme.id, projects, missing })
    }, 0)
  }, [boot, api, theme.id])
}

/** T21a: tells Rust the first screen is up (the launch work, index and triage, waits for it). A
 *  MessageChannel turn, not a timer: with the window hidden timers are slowed down. */
function useFirstScreen() {
  const api = useApp((s) => s.api)
  const sent = useRef(false)
  useEffect(() => {
    if (!api || sent.current) return
    sent.current = true
    const ch = new MessageChannel()
    ch.port1.onmessage = () => {
      ch.port1.close()
      void api.firstScreen().catch(() => undefined)
    }
    ch.port2.postMessage(0)
  }, [api])
}

/** Global events from Rust: projects and chats changed, locks, read-only. */
function useAppEvents() {
  const api = useApp((s) => s.api)
  useEffect(() => {
    if (!api) return
    useChats.getState().setApi(api)
    useWork.getState().setApi(api)
    useAttention.getState().setApi(api)
    useFiles.getState().setApi(api)
    useBots.getState().setApi(api)
    useAgentic.getState().setApi(api)
    useKnowledge.getState().setApi(api)
    useSearch.getState().setApi(api)
    usePipelines.getState().setApi(api)
    usePins.getState().setApi(api)
    useCortex.getState().setApi(api)
    void useCortex.getState().loadOff()
    // T22c: the areas' icons (sidebar 1, the area header, quick open, Attention, Running).
    useAreaIcons.getState().setApi(api)
    void useAreaIcons.getState().load()
    // T31c: the areas' default chat agent.
    useChatAgents.getState().setApi(api)
    void useChatAgents.getState().load()
    let off: (() => void) | null = null
    let alive = true
    api
      .subscribe({
        projectsChanged: () => void useApp.getState().refreshProjects(),
        chatsChanged: (projectId) => {
          const chats = useChats.getState()
          void chats.loadIndex(projectId)
          const current = chats.current[projectId]
          if (current && !chats.turns[current]) void chats.openChat(projectId, current)
        },
        lockChanged: (path, owner) => useChats.getState().setLock(path, owner),
        readonlyChanged: (info) => useApp.getState().setDataDir(info),
        terminalsChanged: (projectId) => void useWork.getState().loadTerminals(projectId),
        terminalActivity: (id, kind) => {
          // T10b: Claude received one of your messages: the marks fallback checks whether the «❯ » line is there.
          if (kind === 'promptSubmitted') getEntry(id)?.marks.promptSubmitted()
          else useWork.getState().setActivity(id, kind)
        },
        sessionsChanged: (projectId) => void useWork.getState().loadSessions(projectId),
        attentionsChanged: () => void useAttention.getState().load(),
        runningChanged: () => void useAttention.getState().loadRunning(),
        filesChanged: (e) => useFiles.getState().onFilesChanged(e),
        flushFiles: () =>
          void useFiles
            .getState()
            .flushAll()
            .catch(() => undefined)
            .finally(() => void api.filesFlushed().catch(() => undefined)),
        botsChanged: () => void useBots.getState().refresh(),
        agenticChanged: (projectId) => useAgentic.getState().onChanged(projectId),
        pipelinesChanged: (projectId, pipelineId, runId) => usePipelines.getState().onChanged(projectId, pipelineId, runId),
        // T10a: who holds a Claude session changed (chat ⇄ terminal): lists and «Running».
        sessionOwnerChanged: () => {
          const chats = useChats.getState()
          for (const [pid, idx] of Object.entries(chats.indexes)) if (idx.loaded) void chats.loadIndex(pid)
          void useAttention.getState().loadRunning()
        },
        agentPaused: (n) => useWork.getState().agentPaused(n),
        // T16a: the menu's ⌘W; if the Notes pane has just gone, the next ⌘W closes the window again.
        closeTab: () => {
          if (!closeTabFromMenu()) void api.setNotesTabs(false).catch(() => undefined)
        },
        // T21c: the app menu's «Settings…» (⌘,).
        openSettings: () => useApp.getState().setSettingsOpen(true),
        // T35: the menu's «About …»: the in-app About (version, updates).
        openAbout: () => useApp.getState().setAboutOpen(true),
        // T18c: the search index's progress.
        knowledgeIndexChanged: (s) => useSearch.getState().setStatus(s),
        triageChanged: () => void useAttention.getState().loadTriage(),
        pinsChanged: (projectId) => usePins.getState().onChanged(projectId),
        // T23b: Cortex's actions (the transcript line, the toast) and where it opens things.
        cortexAction: (a) => useCortex.getState().onAction(a),
        cortexOpen: (e) => useCortex.getState().onOpen(e),
        // T25a: About (T35) and the update dot on the rail.
        updateChanged: (v) => useUpdates.getState().set(v),
      })
      .then(
        (f) => (alive ? (off = f) : f()),
        () => undefined,
      )
    return () => {
      alive = false
      off?.()
    }
  }, [api])
}

/** What is on screen, with the window in front: from the selection, the pane and the current chat or terminal. */
export function currentFocus(visible: boolean): Focus {
  const sel = useApp.getState().selection
  if (!visible || (sel.kind !== 'project' && sel.kind !== 'bot')) return { terminalId: null, chatId: null }
  // A bot is a «place» `bot:<UUID>`: its chat on screen creates no Attention, like project chats.
  const pid = sel.kind === 'bot' ? placeId(sel.id) : sel.id
  const work = useWork.getState()
  const pane = work.pane[pid] ?? 'chat'
  return {
    terminalId: pane === 'terminal' ? (work.currentTerminal[pid] ?? null) : null,
    chatId: pane === 'chat' ? (useChats.getState().current[pid] ?? null) : null,
  }
}

/**
 * Reports the focus to Rust (`set_focus`): a terminal that rings while you look at it, or a chat that
 * fails while open, creates no Attention. Sent only when it changes.
 */
function useFocusReport() {
  const api = useApp((s) => s.api)
  useEffect(() => {
    if (!api) return
    let last = ''
    const visible = () => document.visibilityState === 'visible' && document.hasFocus()
    const report = () => {
      const f = currentFocus(visible())
      const key = `${f.terminalId}|${f.chatId}`
      if (key === last) return
      last = key
      void api.setFocus(f).catch(() => undefined)
    }
    report()
    const offs = [useApp.subscribe(report), useWork.subscribe(report), useChats.subscribe(report)]
    window.addEventListener('focus', report)
    window.addEventListener('blur', report)
    document.addEventListener('visibilitychange', report)
    return () => {
      offs.forEach((f) => f())
      window.removeEventListener('focus', report)
      window.removeEventListener('blur', report)
      document.removeEventListener('visibilitychange', report)
    }
  }, [api])
}

/**
 * With CORTEX_SMOKE=chat (debug only): creates a chat in the first project, sends «ciao» from the UI,
 * waits for the end of the turn and asks Rust to reread the chat from disk and print the outcome.
 */
function useChatSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'chat' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    useChats.getState().setApi(api)
    void (async () => {
      const chats = useChats.getState()
      const id = await chats.newChat(project.id)
      if (!id) return
      await chats.send(project.id, id, 'ciao', () => void api.smokeChatReport(project.id, id))
    })()
  }, [boot, api])
}

/**
 * With CORTEX_SMOKE=chat-terminal (debug only, fake CLI): chat, «ciao», Continue in terminal, one line
 * in the PTY, Back to chat, second turn; Rust rereads the chat and the fake's log and prints the outcome.
 */
function useChatTerminalSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'chat-terminal' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    useChats.getState().setApi(api)
    let chatId = ''
    const turn = (text: string) =>
      new Promise<void>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`turn «${text}» never ended`)), 20_000)
        void useChats
          .getState()
          .send(project.id, chatId, text, () => {
            clearTimeout(timer)
            resolve()
          })
          .then((ok) => {
            if (!ok) {
              clearTimeout(timer)
              reject(new Error(`turn «${text}» refused`))
            }
          })
      })
    void (async () => {
      const id = await useChats.getState().newChat(project.id)
      if (!id) throw new Error('chat not created')
      chatId = id
      await turn('ciao')
      const decoder = new TextDecoder()
      let text = ''
      let wanted: (t: string) => boolean = () => false
      let hit: () => void = () => undefined
      const until = (pred: (t: string) => boolean) =>
        new Promise<void>((resolve, reject) => {
          const timer = setTimeout(() => reject(new Error('the terminal does not answer')), 10_000)
          wanted = pred
          hit = () => {
            clearTimeout(timer)
            resolve()
          }
          if (pred(text)) hit()
        })
      const PROMPT = 'claude-finto pronto> '
      const count = (t: string) => t.split(PROMPT).length - 1
      const ready = until((t) => count(t) >= 1)
      const info = await api.continueInTerminal(project.id, id, 80, 24, false, (b) => {
        text += decoder.decode(b, { stream: true })
        if (wanted(text)) hit()
      })
      await ready
      const echoed = until((t) => t.includes('eco: riga dal terminale') && count(t) >= 2)
      await api.writeTerminal(info.terminal.id, 'riga dal terminale\r')
      await echoed
      await api.returnToChat(id)
      await useChats.getState().loadIndex(project.id)
      await useChats.getState().openChat(project.id, id)
      await turn('di nuovo in chat')
      await api.smokeChatTerminalReport(project.id, id, null)
    })().catch((e) => void api.smokeChatTerminalReport(project.id, chatId, String((e as Error)?.message ?? e)).catch(() => undefined))
  }, [boot, api])
}

/** A finished terminal line: the real output, not the echo of what was typed. */
export const outputLine = (text: string, line: string) => new RegExp(`(^|\\n)${line}\\r?\\n`).test(text)

/**
 * With CORTEX_SMOKE=terminal (debug only): opens the shell (`/bin/sh` from the terminal settings) in
 * the first project, types `echo cortex-ok`, reads the output from the Channel, closes it and has Rust
 * check that the terminal is gone from the file too.
 */
function useTerminalSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'terminal' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void (async () => {
      const decoder = new TextDecoder()
      let text = ''
      let finish: (ok: boolean) => void = () => undefined
      const done = new Promise<boolean>((r) => (finish = r))
      const info = await api.openTerminal(project.id, 'shell', {}, 80, 24, false, (b) => {
        text += decoder.decode(b, { stream: true })
        if (outputLine(text, 'cortex-ok')) finish(true)
      })
      const id = info.terminal.id
      await api.writeTerminal(id, 'echo cortex-ok\r')
      const received = await Promise.race([done, new Promise<boolean>((r) => setTimeout(() => r(false), 10_000))])
      await api.closeTerminal(id)
      await api.smokeTerminalReport(project.id, id, received)
    })().catch((e) => console.error('smoke terminal', e))
  }, [boot, api])
}

/**
 * With CORTEX_SMOKE=session (debug only): a Session with the fake agent (`custom` in agents.json) in
 * the first project, wait for the end, diff, Approve; Rust rereads sessions.json and checks the merge.
 */
function useSessionSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'session' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void (async () => {
      let finish: () => void = () => undefined
      const finished = new Promise<void>((r) => (finish = r))
      const v = await api.startSession(project.id, 'crea la pagina', 'custom', null, (e) => {
        if (e.kind === 'finished') finish()
      })
      if (!v.agentRunning) finish()
      await finished
      const diff = await api.sessionDiff(v.session.id)
      await api.approveSession(v.session.id)
      await api.smokeSessionReport(v.session.id, diff.files.length)
    })().catch((e) => console.error('smoke session', e))
  }, [boot, api])
}

/**
 * With CORTEX_SMOKE=attention (debug only): opens a `gemini` terminal in the first project (the fake
 * agent in /tmp rings the bell and goes quiet), waits for that terminal's Attention, has Rust reread it
 * from disk (it must be open), resolves it with «Seen» and asks Rust for the final report.
 */
function useAttentionSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'attention' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void (async () => {
      const info = await api.openTerminal(project.id, 'gemini', {}, 80, 24, false, () => undefined)
      const tid = info.terminal.id
      const deadline = Date.now() + 15_000
      let found: string | null = null
      while (!found && Date.now() < deadline) {
        const r = await api.listAttentions()
        found = r.attentions.find((a) => a.source.type === 'terminal' && a.source.id === tid)?.id ?? null
        if (!found) await new Promise((r) => setTimeout(r, 200))
      }
      let persistedOpen = false
      if (found) {
        const onDisk = await api.smokeAttentionFile(found)
        persistedOpen = !!onDisk && !onDisk.resolvedAt
        await api.resolveAttention(found, 'ack')
      }
      await api.smokeAttentionReport(found, tid, persistedOpen)
    })().catch((e) => console.error('smoke attention', e))
  }, [boot, api])
}

/**
 * With CORTEX_SMOKE=bot (T5, debug only): creates a bot from the «Tester» template from the UI, enables
 * it on the first project, runs it (with the fake Claude, which calls the Cortex tools), waits for the
 * log and asks Rust to check the log, the proposal and the pending memory.
 */
function useBotSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'bot' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void (async () => {
      const bots = useBots.getState()
      bots.setApi(api)
      await bots.loadCatalog()
      const tester = useBots.getState().templates.find((t) => t.key === 'tester')
      if (!tester) throw new Error('tester template missing')
      const v = await bots.create({ ...tester.draft, enabledProjects: [], triggers: { ...tester.draft.triggers, schedules: [] } })
      if (!v) throw new Error(useBots.getState().error ?? 'bot not created')
      await bots.setEnabled(v.config.id, project.id, true)
      useApp.getState().select({ kind: 'bot', id: v.config.id })
      await api.runBotNow(v.config.id, 'Do the test round.')
      const deadline = Date.now() + 20_000
      while (Date.now() < deadline) {
        const b = await api.getBot(v.config.id)
        const logs = await api.botLogs(v.config.id)
        if (logs.length > 0 && b.activity !== 'running' && b.activity !== 'queued') break
        await new Promise((r) => setTimeout(r, 200))
      }
      await api.smokeBotReport(v.config.id, project.id)
    })().catch((e) => console.error('smoke bot', e))
  }, [boot, api])
}

/**
 * With CORTEX_SMOKE=bot-session-proposal (T12, debug only): a bot in «Accept edits» enabled on the
 * first project asks `cortex_start_session` (fake Claude, through the MCP relay). Nothing starts:
 * a botProposal Attention appears; Approve it through IPC, then Rust checks the Session, the
 * worktree and who «Running» says started it.
 */
function useBotSessionSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'bot-session-proposal' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void (async () => {
      const bots = useBots.getState()
      bots.setApi(api)
      await bots.loadCatalog()
      const tester = useBots.getState().templates.find((t) => t.key === 'tester')
      if (!tester) throw new Error('tester template missing')
      const v = await bots.create({ ...tester.draft, name: 'Reviewer', permissionMode: 'acceptEdits', enabledProjects: [], triggers: { ...tester.draft.triggers, schedules: [] } })
      if (!v) throw new Error(useBots.getState().error ?? 'bot not created')
      await bots.setEnabled(v.config.id, project.id, true)
      await api.runBotNow(v.config.id, 'Start a Session to fix the tests.')
      const deadline = Date.now() + 20_000
      let proposalId: string | null = null
      while (!proposalId && Date.now() < deadline) {
        const b = await api.getBot(v.config.id)
        const list = await api.listAttentions()
        const a = list.attentions.find((x) => x.kind === 'botProposal' && x.botId === v.config.id && !x.resolvedAt)
        if (a && b.activity !== 'running' && b.activity !== 'queued') proposalId = a.id
        else await new Promise((r) => setTimeout(r, 200))
      }
      const before = await api.smokeWorktrees(project.id)
      let approved = false
      if (proposalId) {
        const a = (await api.listAttentions()).attentions.find((x) => x.id === proposalId)
        const buttons = a?.actions.includes('approve') && a.actions.includes('reject')
        if (buttons) approved = !!(await api.resolveAttention(proposalId, 'approve')).resolvedAt
      }
      await api.smokeBotSessionReport(v.config.id, project.id, !!proposalId, before, approved)
    })().catch((e) => console.error('smoke bot-session-proposal', e))
  }, [boot, api])
}

/**
 * With CORTEX_SMOKE=checks-triage (T20b, debug only): Rust creates the bots and a Session, runs a bot
 * turn whose fake Claude calls `cortex_run_check` (ok, undeclared, a passed command, timeout), then
 * gives a `#triage` note to the opted-in bot; it prints the line and exits.
 */
function useChecksTriageSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'checks-triage' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void api.smokeChecksTriage(project.id).catch((e) => console.error('smoke checks-triage', e))
  }, [boot, api])
}

/** With CORTEX_SMOKE=files (T4, debug only): the Files tab measurements (see `files/smoke.ts`). */
function useFilesSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'files' || !api || started.current) return
    started.current = true
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) return
    void runFilesSmoke(api, project)
  }, [boot, api])
}

/** With CORTEX_SMOKE=agentic (T6, debug only): the live map (see `agentic/smoke.ts`). */
function useAgenticSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'agentic' || !api || started.current) return
    started.current = true
    void runAgenticSmoke(api, boot.projects.projects)
  }, [boot, api])
}

/** With CORTEX_SMOKE=pipeline (T7, debug only): the Foundry live (see `pipelines/smoke.ts`). */
function usePipelineSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'pipeline' || !api || started.current) return
    started.current = true
    void runPipelineSmoke(api, boot.projects.projects)
  }, [boot, api])
}

/** With CORTEX_SMOKE=pipeline-states (T22e, debug only): States view, zoom, popover (see `pipelines/smokeStates.ts`). */
function useStatesSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'pipeline-states' || !api || started.current) return
    started.current = true
    void runStatesSmoke(api, boot.projects.projects)
  }, [boot, api])
}

/** With CORTEX_SMOKE=t9 (T9, debug only): tables and local plugin agents (see `agentic/smokeT9.ts`). */
function useT9Smoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 't9' || !api || started.current) return
    started.current = true
    void runT9Smoke(api, boot.projects.projects)
  }, [boot, api])
}

/** With CORTEX_SMOKE=english (T13a, debug only): no Italian on any screen (see `shell/smokeEnglish.ts`).
 *  T17: `areas` walks the same screens looking for «Project»; `areas-plant` plants one (bite test). */
function useEnglishSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    const mode = boot?.smokeMode
    if (!boot || (mode !== 'english' && mode !== 'areas' && mode !== 'areas-plant') || !api || started.current) return
    started.current = true
    void runEnglishSmoke(api, boot.projects.projects, mode)
  }, [boot, api])
}

/** With CORTEX_SMOKE=terminal-theme (T10b, debug only): palette and shell marks (see `terminal/smoke.ts`). */
function useTerminalThemeSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'terminal-theme' || !api || started.current) return
    started.current = true
    void runTerminalThemeSmoke(api, boot.projects.projects)
  }, [boot, api])
}

/**
 * T25a: once the window has painted, the updater may run its first check (never on the cold-open
 * path; an inert build starts nothing). With CORTEX_SMOKE=updates the smoke drives it
 * (see `shell/smokeUpdates.ts`).
 */
function useUpdatesAfterPaint() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (!boot || !api || started.current) return
    started.current = true
    const smoke = boot.smokeMode === 'updates'
    // A timer, not requestAnimationFrame: a hidden window (the smokes) gets no frames. Effects run
    // after the paint, so this is already off the cold-open path.
    const id = setTimeout(() => {
      void (async () => {
        const variant = smoke ? await api.smokeUpdatesReport({ phase: 'start', found: null, tamperedRefused: false, error: null }).catch(() => '') : ''
        await useUpdates.getState().windowShown(api)
        if (smoke) await runUpdatesSmoke(api, variant ?? '')
      })()
    }, 0)
    return () => clearTimeout(id)
  }, [boot, api])
}

/** With CORTEX_SMOKE=terminal-mode (T24a, debug only): a Claude terminal's explicit mode (see `terminal/smokeMode.ts`). */
function useTerminalModeSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'terminal-mode' || !api || started.current) return
    started.current = true
    void runTerminalModeSmoke(api, boot.projects.projects)
  }, [boot, api])
}

/** With CORTEX_SMOKE=restore (T11, debug only): two launches, the restore (see `shell/smokeRestore.ts`). */
function useRestoreSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'restore' || !api || started.current) return
    started.current = true
    void runRestoreSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=tabs (T16a, debug only): two launches, tabs and their restore (see `files/smokeTabs.ts`). */
function useTabsSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'tabs' || !api || started.current) return
    started.current = true
    void runTabsSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=split (T19a, debug only): two launches, the split layout and its restore (see `files/smokeSplit.ts`). */
function useSplitSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'split' || !api || started.current) return
    started.current = true
    void runSplitSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=editor (T19b, debug only): the live-preview editor, its round trip and font (see `files/smokeEditor.ts`). */
function useEditorSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'editor' || !api || started.current) return
    started.current = true
    void runEditorSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=knowledge-sources (T18a, debug only): the Knowledge pane's sources (see `files/smokeKnowledge.ts`). */
function useKnowledgeSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'knowledge-sources' || !api || started.current) return
    started.current = true
    void runKnowledgeSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=knowledge-perf (T21a, debug only): the cold open of a large area (see `files/smokeKnowledgePerf.ts`). */
function useKnowledgePerfSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'knowledge-perf' || !api || started.current) return
    started.current = true
    void runKnowledgePerfSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=knowledge-writes (T21b, debug only): an agent writing into an open area (see `files/smokeKnowledgeWrites.ts`). */
function useKnowledgeWritesSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'knowledge-writes' || !api || started.current) return
    started.current = true
    void runKnowledgeWritesSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=mcp-registry (T18b, debug only): MCP registry and agent scope (see `mcp/smokeMcp.ts`). */
function useMcpSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'mcp-registry' || !api || started.current) return
    started.current = true
    void runMcpSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=knowledge-search (T18c, debug only): the search index through the UI (see `files/smokeSearch.ts`). */
function useSearchSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'knowledge-search' || !api || started.current) return
    started.current = true
    void runSearchSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=knowledge-ask (T18d, debug only): Ask with citations and a scoped bot turn (see `files/smokeAsk.ts`). */
function useAskSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'knowledge-ask' || !api || started.current) return
    started.current = true
    void runAskSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=shell-usability (T21c, debug only): one switcher, the editor header, sidebar 2's width and texts, ⌘, (see `shell/smokeShell.ts`). */
function useShellSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'shell-usability' || !api || started.current) return
    started.current = true
    void runShellSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=pinned-notes (T23a, debug only): pins from the menus, reorder, a rename and a delete on disk, a relaunch (see `files/smokePins.ts`). */
function usePinsSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'pinned-notes' || !api || started.current) return
    started.current = true
    void runPinsSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=area-icons (T22c, debug only): one icon per kind, a relaunch, the five places, one removed (see `shell/smokeAreaIcons.ts`). */
function useAreaIconsSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'area-icons' || !api || started.current) return
    started.current = true
    void runAreaIconsSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=resume-all (T22d, debug only): a rich state, a relaunch, the whole state compared, a crash (see `shell/smokeResumeAll.ts`). */
function useResumeAllSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'resume-all' || !api || started.current) return
    started.current = true
    void runResumeAllSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=talk-to-cortex (T23b, debug only): «@cortex pinna kpi-acqua», Undo, an ambiguous name (see `chat/smokeCortex.ts`). */
function useCortexSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'talk-to-cortex' || !api || started.current) return
    started.current = true
    void runCortexSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=chat-attachments (T22f, debug only): an image and a PDF in an area chat and in a bot chat, a relaunch (see `chat/smokeAttachments.ts`). */
function useAttachmentsSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'chat-attachments' || !api || started.current) return
    started.current = true
    void runAttachmentsSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=chat-paste-files (T32a, debug only): two files on a private pasteboard pasted in an area chat and a bot chat (see `chat/smokePaste.ts`). */
function usePasteSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'chat-paste-files' || !api || started.current) return
    started.current = true
    void runPasteSmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=mcp-ask-usability (T21d, debug only): Add MCP tested before saving, the note kept, Ask titles, plain search results (see `mcp/smokeUsability.ts`). */
function useUsabilitySmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'mcp-ask-usability' || !api || started.current) return
    started.current = true
    void runUsabilitySmoke(api, boot)
  }, [boot, api])
}

/** With CORTEX_SMOKE=review (T14, debug only): forged workspaces and a held worktree (see `shell/smokeReview.ts`). */
function useReviewSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'review' || !api || started.current) return
    started.current = true
    void runReviewSmoke(api, boot.projects.projects)
  }, [boot, api])
}

export function Shell() {
  useFirstScreen()
  useSidebarShortcut()
  useTabsSmoke()
  useSplitSmoke()
  useEditorSmoke()
  useKnowledgeSmoke()
  useKnowledgePerfSmoke()
  useKnowledgeWritesSmoke()
  useMcpSmoke()
  useSearchSmoke()
  useAskSmoke()
  useShellSmoke()
  useUsabilitySmoke()
  usePinsSmoke()
  useAreaIconsSmoke()
  useResumeAllSmoke()
  useCortexSmoke()
  useAttachmentsSmoke()
  usePasteSmoke()
  useSmokeReport()
  useAppEvents()
  useChatSmoke()
  useChatTerminalSmoke()
  useTerminalSmoke()
  useSessionSmoke()
  useAttentionSmoke()
  useFilesSmoke()
  useBotSmoke()
  useBotSessionSmoke()
  useChecksTriageSmoke()
  useAgenticSmoke()
  usePipelineSmoke()
  useStatesSmoke()
  useT9Smoke()
  useEnglishSmoke()
  useTerminalThemeSmoke()
  useTerminalModeSmoke()
  useUpdatesAfterPaint()
  useRestoreSmoke()
  useReviewSmoke()
  useFocusReport()

  return (
    <div className="flex h-full flex-col">
      <ReadOnlyBanner />
      <TempDataBanner />
      <div className="flex min-h-0 flex-1">
        <Rail />
        <Sidebar2 />
        <MainPane />
      </div>
      <QuickOpen />
      <KnowledgeSearch />
      <NewBotSheet />
      <CortexToast />
    </div>
  )
}

export default function App({ api }: { api: IpcClient }) {
  const boot = useApp((s) => s.boot)
  const bootError = useApp((s) => s.bootError)
  const init = useApp((s) => s.init)
  const failBoot = useApp((s) => s.failBoot)

  useEffect(() => {
    api.bootInfo().then(
      (b) => {
        setPlatform(b.platform)
        init(b, api)
      },
      (e) => failBoot(toCortexError(e)),
    )
  }, [api, init, failBoot])

  return (
    <ThemeProvider>
      {bootError ? (
        <div role="alert" className="mx-auto max-w-[560px] px-8 py-24 text-[15px] leading-7">
          <h1 className="text-[22px] font-semibold">{L.notStarted}</h1>
          <p className="mt-2 text-muted">{bootError.message}</p>
        </div>
      ) : boot ? (
        <Shell />
      ) : (
        <div className="h-full" aria-busy="true" />
      )}
    </ThemeProvider>
  )
}
