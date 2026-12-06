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
import { runFilesSmoke } from './files/smoke'
import type { Focus } from './ipc/types'
import { MainPane } from './shell/MainPane'
import { useAgentic } from './state/agentic'
import { usePipelines } from './state/pipelines'
import { runAgenticSmoke } from './agentic/smoke'
import { runPipelineSmoke } from './pipelines/smoke'
import { runT9Smoke } from './agentic/smokeT9'
import { runEnglishSmoke } from './shell/smokeEnglish'
import { Rail } from './shell/Rail'
import { ReadOnlyBanner } from './shell/ReadOnlyBanner'
import { Sidebar2 } from './shell/Sidebar2'
import { ThemeProvider, useAppTheme } from './themes/ThemeProvider'
import { L } from './ui/labels'
import { getEntry } from './terminal/registry'
import { runTerminalThemeSmoke } from './terminal/smoke'
import { TempDataBanner } from './shell/TempDataBanner'
import { runRestoreSmoke } from './shell/smokeRestore'
// T11: la ripresa dello stato si aggancia all'avvio (`onBoot`) appena il modulo è caricato.
import './state/resume'

/** ⌘B (o Ctrl+B) apre e chiude la barra 2. */
export function useSidebarShortcut() {
  const toggle = useApp((s) => s.toggleSidebar2)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'b') {
        e.preventDefault()
        toggle()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [toggle])
}

/** Con CORTEX_SMOKE: dopo il primo disegno conta ciò che è davvero nel DOM e lo riporta a Rust. */
function useSmokeReport() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const theme = useAppTheme()
  const sent = useRef(false)
  useEffect(() => {
    if (!boot?.smoke || boot.smokeMode || !api || sent.current) return
    sent.current = true
    // setTimeout e non requestAnimationFrame: con la finestra nascosta rAF può non arrivare mai.
    setTimeout(() => {
      const projects = document.querySelectorAll('[data-testid="project-tile"]').length
      const missing = document.querySelectorAll('[data-testid="missing-mark"]').length
      const rendered = document.querySelector(`[aria-label="${L.navigation}"]`) !== null
      void api.smokeReport({ rendered, theme: theme.id, projects, missing })
    }, 0)
  }, [boot, api, theme.id])
}

/** Eventi globali da Rust: progetti e chat cambiati, lock, sola lettura. */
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
    usePipelines.getState().setApi(api)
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
          // T10b: Claude ha ricevuto un tuo messaggio: il ripiego dei segni guarda se la riga «❯ » c'è.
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
        // T10a: chi tiene una sessione di Claude è cambiato (chat ⇄ terminale): elenchi e «In corso».
        sessionOwnerChanged: () => {
          const chats = useChats.getState()
          for (const [pid, idx] of Object.entries(chats.indexes)) if (idx.loaded) void chats.loadIndex(pid)
          void useAttention.getState().loadRunning()
        },
        agentPaused: (n) => useWork.getState().agentPaused(n),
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

/** Ciò che è a schermo, con la finestra in primo piano: dalla selezione, dal riquadro e dalla chat o dal terminale correnti. */
export function currentFocus(visible: boolean): Focus {
  const sel = useApp.getState().selection
  if (!visible || (sel.kind !== 'project' && sel.kind !== 'bot')) return { terminalId: null, chatId: null }
  // Il bot è un «posto» `bot:<UUID>`: la sua chat a schermo non crea Attenzioni, come quelle dei progetti.
  const pid = sel.kind === 'bot' ? placeId(sel.id) : sel.id
  const work = useWork.getState()
  const pane = work.pane[pid] ?? 'chat'
  return {
    terminalId: pane === 'terminal' ? (work.currentTerminal[pid] ?? null) : null,
    chatId: pane === 'chat' ? (useChats.getState().current[pid] ?? null) : null,
  }
}

/**
 * Riporta a Rust il fuoco (`set_focus`): un terminale che suona mentre lo guardi, o una chat che
 * fallisce mentre è aperta, non creano Attenzioni. Si manda solo quando cambia.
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
 * Con CORTEX_SMOKE=chat (solo debug): crea una chat nel primo progetto, invia «ciao» dall'interfaccia,
 * aspetta la fine del turno e chiede a Rust di rileggere la chat dal disco e stampare l'esito.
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
 * Con CORTEX_SMOKE=chat-terminal (solo debug, CLI finto): chat, «ciao», Continua nel terminale,
 * una riga nel PTY, Torna alla chat, secondo turno; Rust rilegge chat e log del finto e stampa l'esito.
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

/** Riga di un terminale finita: l'output vero, non l'eco di ciò che si è scritto. */
export const outputLine = (text: string, line: string) => new RegExp(`(^|\\n)${line}\\r?\\n`).test(text)

/**
 * Con CORTEX_SMOKE=terminal (solo debug): apre la shell (`/bin/sh` dalle impostazioni del terminale)
 * nel primo progetto, scrive `echo cortex-ok`, legge l'output dal Channel, chiude e fa controllare a
 * Rust che il terminale sia sparito anche dal file.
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
 * Con CORTEX_SMOKE=session (solo debug): Sessione con l'agente finto (`custom` in agents.json) nel
 * primo progetto, attesa della fine, diff, Approva; Rust rilegge sessions.json e controlla il merge.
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
 * Con CORTEX_SMOKE=attention (solo debug): apre nel primo progetto un terminale `gemini` (l'agente
 * finto in /tmp suona la campanella e tace), aspetta l'Attenzione di quel terminale, la fa rileggere
 * dal disco a Rust (deve essere aperta), la risolve con «Ho visto» e chiede a Rust il rapporto finale.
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
 * Con CORTEX_SMOKE=bot (T5, solo debug): crea un bot dal template «Tester» dall'interfaccia, lo
 * abilita sul primo progetto, lo fa girare (col Claude finto, che chiama gli strumenti Cortex),
 * aspetta il registro e chiede a Rust di controllare registro, proposta e memoria in attesa.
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

/** Con CORTEX_SMOKE=files (T4, solo debug): le misure della scheda File (vedi `files/smoke.ts`). */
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

/** Con CORTEX_SMOKE=agentic (T6, solo debug): la mappa dal vivo (vedi `agentic/smoke.ts`). */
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

/** Con CORTEX_SMOKE=pipeline (T7, solo debug): la Fonderia dal vivo (vedi `pipelines/smoke.ts`). */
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

/** Con CORTEX_SMOKE=t9 (T9, solo debug): tabelle e agenti dei plugin locali (vedi `agentic/smokeT9.ts`). */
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

/** With CORTEX_SMOKE=english (T13a, debug only): no Italian on any screen (see `shell/smokeEnglish.ts`). */
function useEnglishSmoke() {
  const boot = useApp((s) => s.boot)
  const api = useApp((s) => s.api)
  const started = useRef(false)
  useEffect(() => {
    if (boot?.smokeMode !== 'english' || !api || started.current) return
    started.current = true
    void runEnglishSmoke(api, boot.projects.projects)
  }, [boot, api])
}

/** Con CORTEX_SMOKE=terminal-theme (T10b, solo debug): palette e segni della shell (vedi `terminal/smoke.ts`). */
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

/** Con CORTEX_SMOKE=restore (T11, solo debug): due avvii, la ripresa (vedi `shell/smokeRestore.ts`). */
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

export function Shell() {
  useSidebarShortcut()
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
  useAgenticSmoke()
  usePipelineSmoke()
  useT9Smoke()
  useEnglishSmoke()
  useTerminalThemeSmoke()
  useRestoreSmoke()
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
      <NewBotSheet />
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
      (b) => init(b, api),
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
