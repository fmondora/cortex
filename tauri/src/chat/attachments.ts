// T22f (I22): attachments in area and bot chats, the pure part (limits, labels, kinds, the disabled
// reason). Rust copies the files (`chat/attachments.rs`) and is the only one that touches them.

import type { Attachment } from '../ipc/types'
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

/** The kind of place a chat belongs to, for the attach controls. */
export type AttachPlace = { kind: 'area' } | { kind: 'bot'; provider: string } | { kind: 'cortex' } | { kind: 'ask' }

/**
 * Why 📎, drop and paste are off here, or `null` if they work. Only where the turn can `Read` the
 * copies: area chats (every mode has Read) and Claude Code bots; not Ask (no tools), not the Cortex
 * chat, not a Codex or Qwen Code bot (no verified file read), not a read-only data folder.
 */
export function attachDisabledReason(place: AttachPlace, writable: boolean): string | null {
  if (place.kind === 'ask') return P.attachAsk
  if (place.kind === 'cortex') return P.attachCortex
  if (place.kind === 'bot' && place.provider !== 'claude') return P.attachEngine
  if (!writable) return P.attachReadOnly
  return null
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
