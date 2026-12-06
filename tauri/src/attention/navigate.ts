// «Apri» un'Attenzione o una voce di «In esecuzione»: porta alla cosa giusta del progetto
// (il terminale, la chat, la Sessione), al bot (T5) o alla pipeline del giro (T7).

import type { AttentionSource, RunningItem } from '../ipc/types'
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
