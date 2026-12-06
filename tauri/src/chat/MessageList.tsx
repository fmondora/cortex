// The message list. It follows the bottom only if you were already there; otherwise «↓ new messages».
// Above VIRTUAL_THRESHOLD items it is virtualized (@tanstack/react-virtual).

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { ArrowDown } from 'lucide-react'
import { MessageRow, type Item, type MessageActions } from './Messages'

export const VIRTUAL_THRESHOLD = 200
/** Within these pixels from the bottom you are «at the bottom». */
export const BOTTOM_SLACK = 48

export function isAtBottom(el: { scrollHeight: number; scrollTop: number; clientHeight: number }): boolean {
  return el.scrollHeight - el.scrollTop - el.clientHeight <= BOTTOM_SLACK
}

type Props = {
  items: Item[]
  /** Changes with every new content (messages or streaming text). */
  version: string
  busy: boolean
  actions: MessageActions
  /** Changes when the user sends: back to the bottom anyway. */
  sentAt: number
  footer?: ReactNode
}

function Plain({ items, busy, actions }: Pick<Props, 'items' | 'busy' | 'actions'>) {
  return (
    <>
      {items.map((it, i) => (
        <MessageRow key={it.kind === 'msg' ? it.message.id : it.id} item={it} last={i === items.length - 1} busy={busy} actions={actions} />
      ))}
    </>
  )
}

function Virtual({ items, busy, actions, scroller }: Pick<Props, 'items' | 'busy' | 'actions'> & { scroller: () => HTMLDivElement | null }) {
  const v = useVirtualizer({
    count: items.length,
    getScrollElement: scroller,
    estimateSize: () => 96,
    overscan: 8,
    getItemKey: (i) => {
      const it = items[i]
      return it.kind === 'msg' ? it.message.id : it.id
    },
  })
  return (
    <div style={{ height: v.getTotalSize(), position: 'relative' }} data-virtual>
      {v.getVirtualItems().map((row) => (
        <div key={row.key} data-index={row.index} ref={v.measureElement} style={{ position: 'absolute', top: 0, left: 0, width: '100%', transform: `translateY(${row.start}px)` }}>
          <MessageRow item={items[row.index]} last={row.index === items.length - 1} busy={busy} actions={actions} />
        </div>
      ))}
    </div>
  )
}

export function MessageList({ items, version, busy, actions, sentAt, footer }: Props) {
  const ref = useRef<HTMLDivElement>(null)
  const atBottom = useRef(true)
  const [unseen, setUnseen] = useState(false)
  const scroller = useCallback(() => ref.current, [])

  const toBottom = useCallback(() => {
    const el = ref.current
    if (!el) return
    el.scrollTop = el.scrollHeight
    atBottom.current = true
    setUnseen(false)
  }, [])

  // New content: follow only if you were at the bottom.
  useLayoutEffect(() => {
    if (atBottom.current) toBottom()
    else setUnseen(true)
  }, [version, toBottom])

  // The user sent: back to the bottom.
  useLayoutEffect(() => {
    if (sentAt) toBottom()
  }, [sentAt, toBottom])

  useEffect(() => {
    const el = ref.current
    if (!el) return
    const onScroll = () => {
      atBottom.current = isAtBottom(el)
      if (atBottom.current) setUnseen(false)
    }
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => el.removeEventListener('scroll', onScroll)
  }, [])

  return (
    <div className="relative min-h-0 flex-1">
      <div ref={ref} className="h-full overflow-y-auto" data-testid="message-scroller" style={{ overflowAnchor: 'none' }}>
        <div className="mx-auto w-full max-w-[var(--read)] px-6 pt-6 pb-4">
          {items.length > VIRTUAL_THRESHOLD ? <Virtual items={items} busy={busy} actions={actions} scroller={scroller} /> : <Plain items={items} busy={busy} actions={actions} />}
          {footer}
        </div>
      </div>
      {unseen && (
        <button
          type="button"
          onClick={toBottom}
          className="absolute bottom-3 left-1/2 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] shadow-md hover:bg-hover"
        >
          <ArrowDown className="size-3.5" aria-hidden />
          new messages
        </button>
      )}
    </div>
  )
}
