// T22f (I22): a user message's attachments in the transcript. Images: a thumbnail from the local copy
// (bytes through `read_attachment`, shown as a `data:` URL; never the network, the asset protocol stays
// off). Other files: icon, name and size. A click opens it in Cortex: an image in a read-only viewer,
// text or Markdown as a read-only item in Knowledge; any other file is shown in Finder. The context menu
// has «Show in Finder». A copy that is gone shows «File no longer available».

import { createContext, useContext, useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from 'react'
import { createPortal } from 'react-dom'
import { X } from 'lucide-react'
import type { Attachment } from '../ipc/types'
import { useApp } from '../state/store'
import { openItemInPane } from '../files/FilesPane'
import { L, P } from '../ui/labels'
import { AttachmentGlyph } from './Composer'
import { attachmentRef, dataUrl, isImage, isTextLike, sizeLabel } from './attachments'

/** The place (area or `bot:<id>`) whose chat shows the attachments: where a text one opens. */
export const AttachmentPlaceContext = createContext<string | null>(null)

/** Thumbnails already read, by path (a re-render or a scroll back does not read them again): the most
 *  recent ones only, so a long session with many screenshots does not keep them all in memory. */
const THUMBS_KEPT = 48
const thumbs = new Map<string, string>()
export const forgetThumbnails = () => thumbs.clear()
const cachedThumb = (path: string): string | null => {
  const u = thumbs.get(path)
  if (u === undefined) return null
  thumbs.delete(path)
  thumbs.set(path, u)
  return u
}
const keepThumb = (path: string, url: string) => {
  thumbs.delete(path)
  thumbs.set(path, url)
  while (thumbs.size > THUMBS_KEPT) thumbs.delete(thumbs.keys().next().value as string)
}

function useThumbnail(a: Attachment, enabled: boolean): { url: string | null; gone: boolean } {
  const api = useApp((s) => s.api)
  const [url, setUrl] = useState<string | null>(() => cachedThumb(a.path))
  const [gone, setGone] = useState(false)
  useEffect(() => {
    if (!enabled || !api) return
    const cached = cachedThumb(a.path)
    if (cached) return setUrl(cached)
    let live = true
    api.readAttachment(a.path).then(
      (bytes) => {
        const u = dataUrl(bytes, a.mime)
        keepThumb(a.path, u)
        if (live) setUrl(u)
      },
      () => live && setGone(true),
    )
    return () => {
      live = false
    }
  }, [api, a.path, a.mime, enabled])
  return { url, gone }
}

function ImageViewer({ a, url, onClose, onReveal }: { a: Attachment; url: string; onClose(): void; onReveal(): void }) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null
    ref.current?.focus()
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        onClose()
      }
    }
    document.addEventListener('keydown', onKey, true)
    return () => {
      document.removeEventListener('keydown', onKey, true)
      prev?.focus?.()
    }
  }, [onClose])
  // On document.body: the rows of a long (virtualised) chat are transformed, and a `fixed` child of a
  // transformed row would be placed and clipped by the row.
  return createPortal(
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/60 p-8" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} tabIndex={-1} role="dialog" aria-modal="true" aria-label={a.name} data-testid="image-viewer" className="flex max-h-full max-w-full flex-col overflow-hidden rounded-2xl bg-panel shadow-2xl outline-none">
        <header className="flex items-center gap-2 border-b border-line px-4 py-2 text-[13px]">
          <span className="min-w-0 flex-1 truncate">{a.name}</span>
          <span className="text-muted">{L.readOnly}</span>
          <button type="button" onClick={onReveal} className="rounded-full border border-line px-3 py-0.5 hover:bg-hover">
            {L.showInFinder}
          </button>
          <button type="button" onClick={onClose} aria-label={L.close} title={L.close} className="grid size-7 place-items-center rounded-full hover:bg-hover">
            <X className="size-4" aria-hidden />
          </button>
        </header>
        <img src={url} alt={a.name} className="max-h-[80vh] max-w-[80vw] object-contain" draggable={false} />
      </div>
    </div>,
    document.body,
  )
}

function RevealMenu({ x, y, onReveal, onClose }: { x: number; y: number; onReveal(): void; onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const down = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && onClose()
    const key = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    document.addEventListener('mousedown', down)
    document.addEventListener('keydown', key)
    return () => {
      document.removeEventListener('mousedown', down)
      document.removeEventListener('keydown', key)
    }
  }, [onClose])
  return createPortal(
    <div ref={ref} role="menu" style={{ left: x, top: y }} className="fixed z-40 w-44 rounded-xl border border-line bg-panel p-1 text-[13px] shadow-lg">
      <button
        type="button"
        role="menuitem"
        autoFocus
        onClick={() => {
          onClose()
          onReveal()
        }}
        className="w-full rounded-lg px-3 py-1.5 text-left hover:bg-hover"
      >
        {L.showInFinder}
      </button>
    </div>,
    document.body,
  )
}

function AttachmentItem({ a, exists }: { a: Attachment; exists: boolean | undefined }) {
  const api = useApp((s) => s.api)
  const place = useContext(AttachmentPlaceContext)
  const image = isImage(a)
  const { url, gone: unreadable } = useThumbnail(a, image && exists === true)
  const [viewing, setViewing] = useState(false)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const gone = exists === false || unreadable
  const reveal = () => void api?.revealAttachment(a.path).catch(() => undefined)
  if (gone)
    return (
      <li data-testid="attachment-missing" data-path={a.path} className="flex items-center gap-1.5 rounded-xl border border-dashed border-line px-2.5 py-1 text-[12.5px] text-muted">
        <AttachmentGlyph a={a} />
        <span className="max-w-[220px] truncate">{a.name}</span>
        <span>· {P.fileGone}</span>
      </li>
    )
  const open = () => {
    if (image) return url && setViewing(true)
    if (isTextLike(a) && place) return openItemInPane(place, { kind: 'attachment', ref: attachmentRef(a.path), title: a.name }, true)
    reveal()
  }
  const onContextMenu = (e: ReactMouseEvent) => {
    e.preventDefault()
    setMenu({ x: e.clientX, y: e.clientY })
  }
  return (
    <li data-testid="attachment" data-path={a.path} data-kind={image ? 'image' : 'file'}>
      {image ? (
        <button type="button" onClick={open} onContextMenu={onContextMenu} title={`${a.name} · ${sizeLabel(a.size)}`} className="block overflow-hidden rounded-xl border border-line bg-bubble hover:opacity-90">
          {url ? <img data-testid="attachment-thumb" src={url} alt={a.name} draggable={false} className="h-24 max-w-[200px] object-cover" /> : <span className="block h-24 w-32" aria-busy="true" aria-label={a.name} />}
        </button>
      ) : (
        <button type="button" onClick={open} onContextMenu={onContextMenu} className="flex max-w-[280px] items-center gap-2 rounded-xl border border-line bg-bubble px-3 py-1.5 text-left text-[13px] hover:bg-hover">
          <AttachmentGlyph a={a} className="size-4 shrink-0" />
          <span className="min-w-0 truncate">{a.name}</span>
          <span className="shrink-0 text-[12px] text-muted">{sizeLabel(a.size)}</span>
        </button>
      )}
      {menu && <RevealMenu x={menu.x} y={menu.y} onReveal={reveal} onClose={() => setMenu(null)} />}
      {viewing && url && <ImageViewer a={a} url={url} onClose={() => setViewing(false)} onReveal={reveal} />}
    </li>
  )
}

export function AttachmentList({ attachments }: { attachments: Attachment[] }) {
  const api = useApp((s) => s.api)
  const [exists, setExists] = useState<Record<string, boolean>>({})
  const key = attachments.map((a) => a.path).join('\n')
  useEffect(() => {
    if (!api) return
    let live = true
    const paths = key.split('\n')
    api.attachmentsExist(paths).then(
      (r) => live && setExists(Object.fromEntries(paths.map((p, i) => [p, r[i] ?? false]))),
      () => undefined,
    )
    return () => {
      live = false
    }
  }, [api, key])
  return (
    <ul className="mt-1.5 flex flex-wrap justify-end gap-1.5" aria-label={L.attachedFiles} data-testid="message-attachments">
      {attachments.map((a) => (
        <AttachmentItem key={a.path} a={a} exists={exists[a.path]} />
      ))}
    </ul>
  )
}
