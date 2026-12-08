// T23b: talking to Cortex. Pure helpers shared by the composer, the chat store and the transcript.
// The rule is Rust's (`cortex_agent::is_cortex_message`): only a message whose first word is `@cortex`
// (case-insensitive, optionally followed by `,` `:` or `;`) is routed to Cortex.

/** The Cortex chat's place in the UI (sidebar 1), as `chat_target` accepts it. */
export const CORTEX_PLACE = 'cortex'
/** The `projectID` written in the Cortex chat's files (`cortex_agent::OWNER`). */
export const CORTEX_OWNER = 'C0C7E400-0000-4000-8000-00000000C07E'
/** The tools whose results are Cortex actions (a transcript line with Undo). */
export const CORTEX_ACTION_TOOLS = ['cortex_pin_note', 'cortex_unpin_note', 'cortex_open', 'cortex_create_note']

const MENTION = /^\s*@cortex[,:;]*(?=\s|$)/i

/** True when the first word is `@cortex`: `email@cortex.it` and a mid-text `@cortex` are not routed. */
export function isCortexMessage(text: string): boolean {
  return MENTION.test(text)
}

/** The leading `@cortex` and the blanks after it, as typed (the composer shows them as the chip). */
export function mentionPrefix(text: string): string | null {
  const m = /^\s*@cortex[,:;]*(\s+|$)/i.exec(text)
  return m ? m[0] : null
}

/** The request without its leading `@cortex`. */
export function withoutMention(text: string): string {
  const p = mentionPrefix(text)
  return (p === null ? text : text.slice(p.length)).trim()
}

/** The UI place of a chat's `projectID` (the Cortex chat's files carry `CORTEX_OWNER`). */
export const placeOf = (projectId: string) => (projectId.toUpperCase() === CORTEX_OWNER ? CORTEX_PLACE : projectId)

/** The bare tool name of an MCP tool (`mcp__cortex__cortex_pin_note` → `cortex_pin_note`). */
export const bareTool = (name: string) => name.split('__').pop() ?? name

/** A Cortex action's id in a tool result (`{"actionId": …}`), when the tool is an action. */
export function actionIdOf(tool: { name: string; resultPreview?: string } | undefined): string | null {
  if (!tool || !CORTEX_ACTION_TOOLS.includes(bareTool(tool.name))) return null
  const m = /"actionId"\s*:\s*"([^"]+)"/.exec(tool.resultPreview ?? '')
  return m ? m[1] : null
}
