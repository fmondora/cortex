// «Apri» un'Attenzione o una voce di «In esecuzione»: porta alla cosa giusta del progetto
// (il terminale, la chat, la Sessione) o al bot (T5). Le pipeline arrivano con T7.

import type { AttentionSource, RunningItem } from '../ipc/types'
import { useChats } from '../state/chats'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { botIdOf, isBotPlace, placeId } from '../bots/model'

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
  }
}
