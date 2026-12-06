// T11: the chat to reopen per place, read at startup from `tauri-state.json`. A module without
// dependencies, so `chats.ts` can consult it without importing `resume.ts` (which imports `chats.ts`).

const restoredChat = new Map<string, string>()

export function setRestoredChat(placeId: string, chatId: string | null | undefined) {
  if (chatId) restoredChat.set(placeId, chatId)
  else restoredChat.delete(placeId)
}

/** The chat saved for the place, only once (then the user decides). */
export function takeRestoredChat(placeId: string): string | null {
  const id = restoredChat.get(placeId) ?? null
  restoredChat.delete(placeId)
  return id
}

export function clearRestoredChats() {
  restoredChat.clear()
}
