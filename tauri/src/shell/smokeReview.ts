// CORTEX_SMOKE=review (T14, debug only): the review fixes through the real IPC, with the data prepared
// by `scripts/smoke-t14.sh` in /tmp (one git project, the fake Claude). From the webview it creates a
// workspace Session, then sends a FORGED workspace (the Session's id with the main folder's path) to
// `set_chat_workspace` and `open_terminal` (R-2): both must land in the Session's worktree. The Claude
// terminal now holds the worktree, so Discard must be refused (R-4). Rust rereads the chat and the
// Session from disk and prints the line (`smoke_review_report`).

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'

export async function runReviewSmoke(api: IpcClient, projects: Project[]): Promise<void> {
  const report: Record<string, unknown> = {}
  try {
    const project = projects.find((p) => !p.missing)
    if (!project) throw new Error('no project')
    const v = await api.createWorkspaceSession(project.id, 'T14 review')
    const forged = { sessionID: v.session.id, path: project.rootPath, title: 'forged' }
    report.sessionId = v.session.id
    const chat = await api.createChat(project.id)
    report.chatId = chat.id
    const moved = await api.setChatWorkspace(project.id, chat.id, forged)
    report.chatPath = moved.workspace.path ?? null
    const t = await api.openTerminal(project.id, 'claude', forged, 80, 24, false, () => undefined)
    report.terminalPath = t.workingPath
    try {
      await api.discardSession(v.session.id)
      report.discardRefused = false
    } catch (e) {
      report.discardRefused = true
      report.discardMessage = String((e as Error)?.message ?? e)
    }
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeReviewReport(report)
}
