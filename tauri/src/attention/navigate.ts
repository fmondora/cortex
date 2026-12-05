// «Apri» un'Attenzione o una voce di «In esecuzione»: porta alla cosa giusta del progetto
// (il terminale, la chat, la Sessione). Bot e pipeline arrivano con T5 e T7.

import type { AttentionSource, RunningItem } from '../ipc/types'
import { useChats } from '../state/chats'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

export function openSource(projectId: string | null | undefined, source: { type: AttentionSource['type'] | RunningItem['kind']; id: string }) {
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
