// «Apri» un'Attenzione o una voce di «In esecuzione»: porta alla cosa giusta del progetto
// (il terminale, la chat, la Sessione), al bot (T5) o alla pipeline del giro (T7).

import type { AttentionSource, RunningItem } from '../ipc/types'
import { useAttention } from '../state/attention'
import { useChats } from '../state/chats'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { botIdOf, isBotPlace, placeId } from '../bots/model'
import { useAgentic } from '../state/agentic'
import { usePipelines } from '../state/pipelines'

/** Apre la pipeline di un giro, sulla scheda Agenti: `<runId>` o `<runId>:<gateId>`. */
async function openRun(pid: string, source: string) {
  const [runId, gateId] = source.split(':')
  const work = useWork.getState()
  work.setPane(pid, 'agents')
  const pipelineId = await usePipelines.getState().pipelineOfRun(pid, runId)
  if (pipelineId) useAgentic.getState().go(pid, { type: 'pipeline', id: pipelineId, run: runId, node: gateId })
}

export function openSource(projectId: string | null | undefined, source: { type: AttentionSource['type'] | RunningItem['kind']; id: string }, botId?: string | null) {
  // Bot: si apre il bot (le Impostazioni per la memoria, la chat per il resto).
  const bot = botId ?? (source.type === 'bot' || source.type === 'memory' ? source.id.split(':')[0] : null)
  if (bot && (source.type === 'bot' || source.type === 'memory' || !projectId || isBotPlace(projectId))) {
    const id = botIdOf(bot) ?? bot
    useApp.getState().select({ kind: 'bot', id })
    useWork.getState().setPane(placeId(id), source.type === 'memory' ? 'settings' : 'chat')
    if (source.type === 'chat' || source.type === 'chatTurn') void useChats.getState().openChat(placeId(id), source.id)
    return
  }
  if (!projectId) return
  const pid = useApp.getState().boot?.projects.projects.find((p) => p.id.toUpperCase() === projectId.toUpperCase())?.id
  if (!pid) return
  useApp.getState().select({ kind: 'project', id: pid })
  const work = useWork.getState()
  switch (source.type) {
    case 'terminal':
      work.setPane(pid, 'terminal')
      work.selectTerminal(pid, source.id)
      break
    case 'chat':
    case 'chatTurn':
      work.setPane(pid, 'chat')
      void useChats.getState().openChat(pid, source.id)
      break
    case 'session':
      work.openSession(pid, source.id)
      break
    case 'pipeline':
      void openRun(pid, source.id)
      break
  }
}

/** T12: line 2 of a running item leads to whoever started it (the bot, the chat, the pipeline
 *  run, the bot of a schedule). `false` when there is nowhere to go (you, an agent). */
export function canOpenStarter(item: Pick<RunningItem, 'startedBy' | 'botId' | 'projectId'>): boolean {
  const s = item.startedBy
  if (s.type === 'user' || s.type === 'agent') return false
  if (s.type === 'schedule') return !!item.botId
  if (s.type === 'chat' || s.type === 'terminal') return !!item.projectId
  return true
}

export function openStarter(item: Pick<RunningItem, 'startedBy' | 'botId' | 'projectId'>) {
  const s = item.startedBy
  switch (s.type) {
    case 'bot':
      openSource(null, { type: 'bot', id: s.id }, s.id)
      return
    case 'schedule':
      if (item.botId) {
        useApp.getState().select({ kind: 'bot', id: botIdOf(item.botId) ?? item.botId })
        useWork.getState().setPane(placeId(botIdOf(item.botId) ?? item.botId), 'settings')
      }
      return
    case 'chat':
      openSource(item.projectId, { type: 'chat', id: s.id })
      return
    case 'terminal':
      openSource(item.projectId, { type: 'terminal', id: s.id })
      return
    case 'pipeline': {
      // A bot step has no project of its own: the run's project is on the pipeline item.
      const run = useAttention.getState().running.find((r) => r.kind === 'pipeline' && r.sourceId === s.id)
      openSource(item.projectId ?? run?.projectId, { type: 'pipeline', id: s.id })
      return
    }
  }
}
