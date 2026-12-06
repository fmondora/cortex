// T11: la chat da riaprire per luogo, letta all'avvio da `tauri-state.json`. Un modulo senza
// dipendenze, così `chats.ts` la consulta senza importare `resume.ts` (che importa `chats.ts`).

const restoredChat = new Map<string, string>()

export function setRestoredChat(placeId: string, chatId: string | null | undefined) {
  if (chatId) restoredChat.set(placeId, chatId)
  else restoredChat.delete(placeId)
}

/** La chat salvata per il luogo, una volta sola (poi decide l'utente). */
export function takeRestoredChat(placeId: string): string | null {
  const id = restoredChat.get(placeId) ?? null
  restoredChat.delete(placeId)
  return id
}

export function clearRestoredChats() {
  restoredChat.clear()
}
