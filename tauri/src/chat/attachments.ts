// T22f (I22): attachments in area and bot chats, the pure part (limits, labels, kinds, the disabled
// reason). Rust copies the files (`chat/attachments.rs`) and is the only one that touches them.

import type { Attachment, Capability } from '../ipc/types'
import { P } from '../ui/labels'

/** As Rust: at most 10 files per message, 20 MB each. */
export const MAX_ATTACHMENTS = 10
export const MAX_ATTACHMENT_BYTES = 20 * 1024 * 1024

/** «12 KB» below 1 MB, «1.4 MB» from there (the same form as the prompt's block). */
export function sizeLabel(bytes: number): string {
  const MB = 1024 * 1024
  return bytes < MB ? `${Math.max(1, Math.ceil(bytes / 1024))} KB` : `${(bytes / MB).toFixed(1)} MB`
}

const IMAGE = /^image\/(png|jpeg|gif|webp|bmp)$/
/** Shown as a thumbnail and in the image viewer (formats the web view draws). */
export const isImage = (a: Pick<Attachment, 'mime'>) => IMAGE.test(a.mime)
/** Opened as a read-only item (text or Markdown). */
export const isTextLike = (a: Pick<Attachment, 'mime'>) => a.mime.startsWith('text/') || a.mime === 'application/json'
export const isMarkdown = (a: Pick<Attachment, 'mime' | 'name'>) => a.mime === 'text/markdown' || /\.(md|markdown)$/i.test(a.name)

/** The kind of place a chat belongs to, for the attach controls. T32a: an area chat's `agent` (T31c; absent =
 *  Claude Code). */
export type AttachPlace = { kind: 'area'; agent?: string | null } | { kind: 'bot'; provider: string } | { kind: 'cortex' } | { kind: 'ask' }

/** T32a: an engine whose turns read attached files: Claude Code, or one whose file read the probe verified
 *  (`fileRead`, as Rust's `capability().file_read`). Capabilities not loaded yet: only Claude Code. */
export function engineReadsFiles(provider: string, caps: Capability[]): boolean {
  if (provider === 'claude') return true
  return caps.find((c) => c.provider === provider)?.fileRead === 'yes'
}

/**
 * Why 📎, drop and paste are off here, or `null` if they work. Only where the turn can read the
 * copies: area chats and bot chats whose engine reads files (Claude Code; T32a: any engine whose
 * `fileRead` the probe verified, from `caps`); not Ask (no tools), not the Cortex chat, not a
 * read-only data folder.
 */
export function attachDisabledReason(place: AttachPlace, writable: boolean, caps: Capability[] = []): string | null {
  if (place.kind === 'ask') return P.attachAsk
  if (place.kind === 'cortex') return P.attachCortex
  if (place.kind === 'bot' && !engineReadsFiles(engineName(place.provider), caps)) return P.attachEngine
  if (place.kind === 'area' && place.agent && !engineReadsFiles(engineName(place.agent), caps)) return P.attachEngine
  if (!writable) return P.attachReadOnly
  return null
}

/** T32b (N3): an engine's name as Rust reads it (`parse_agent`: trimmed, lower case). */
function engineName(agent: string): string {
  return agent.trim().toLowerCase()
}

/** At most this many names from one paste event go to Rust. */
const MAX_PASTED_NAMES = 1000

/**
 * T32b (L1): the file names a paste event shows: its `File`s, the names a Finder copy writes as text (one per
 * line), the last segment of its `file:` URLs. Each in both Unicode forms (a name on disk may be decomposed) and,
 * with a `/`, also with `:` (the Finder shows a `:` of the name as `/`). Rust attaches only the pasteboard's
 * files named here, so a pasteboard changed after the event adds nothing.
 */
export function pastedNames(files: File[], text: string, uriList: string): string[] {
  const out = new Set<string>()
  const add = (n: string) => {
    if (!n || n.length > 1024) return
    for (const v of n.includes('/') ? [n, n.replaceAll('/', ':')] : [n]) {
      out.add(v.normalize('NFC'))
      out.add(v.normalize('NFD'))
    }
  }
  const lines = (s: string) => s.split(/\r\n|\r|\n/).filter((l) => l.trim() !== '')
  for (const f of files) add(f.name)
  for (const l of lines(text)) add(l)
  for (const l of lines(uriList)) {
    const u = l.trim()
    if (!/^file:/i.test(u)) continue
    try {
      add(decodeURIComponent(u.replace(/[?#].*$/, '').replace(/\/+$/, '').split('/').pop() ?? ''))
    } catch {
      // A bad escape: no name.
    }
  }
  return [...out].slice(0, MAX_PASTED_NAMES)
}

/** A Blob's bytes as base64 (a pasted screenshot on its way to Rust). */
export async function toBase64(blob: Blob): Promise<string> {
  const buf = new Uint8Array(await blob.arrayBuffer())
  let s = ''
  for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode(...buf.subarray(i, i + 0x8000))
  return btoa(s)
}

/** Bytes as a `data:` URL (the CSP allows `data:` images; the asset protocol stays off). */
export function dataUrl(bytes: Uint8Array, mime: string): string {
  let s = ''
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return `data:${mime};base64,${btoa(s)}`
}

/** The tab reference of an attachment opened read-only in Knowledge. */
export const attachmentRef = (path: string) => `attachment:${path}`
export const pathOfRef = (ref: string) => (ref.startsWith('attachment:') ? ref.slice('attachment:'.length) : null)
