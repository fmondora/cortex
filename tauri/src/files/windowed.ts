// T21a: windowed rows. A long list (the Knowledge tree, the notes list) renders only the rows in its
// scroll viewport plus an overscan, each at a fixed height, inside a box as tall as all the rows (the
// spacer). The scroll viewport is the nearest scrolling ancestor (the column scrolls, not the list).
// With no layout (jsdom) there is no scrolling ancestor: a default viewport of 600 px.

import { useCallback, useLayoutEffect, useRef, useState } from 'react'

/** Without layout (tests): the viewport assumed, in px. */
export const DEFAULT_VIEWPORT = 600
/** Rows rendered above and below the viewport. */
export const OVERSCAN = 8

/**
 * The rows to render, `[start, end)`: those intersecting the viewport, plus `overscan` on each side.
 * `offset` is where the viewport starts in the list's own coordinates (scrollTop minus the list's top
 * inside the scroller; negative when the list starts below the viewport's top).
 */
export function windowRange(offset: number, viewport: number, count: number, rowHeight: number, overscan = OVERSCAN): [number, number] {
  if (count <= 0 || rowHeight <= 0) return [0, 0]
  const top = Math.max(0, offset)
  const bottom = Math.max(0, offset + Math.max(0, viewport))
  const start = Math.max(0, Math.floor(top / rowHeight) - overscan)
  const end = Math.min(count, Math.ceil(bottom / rowHeight) + overscan)
  return [Math.min(start, end), end]
}

/** The scrollTop that brings row `index` fully into view (unchanged when it already is). */
export function scrollFor(index: number, rowHeight: number, listTop: number, scrollTop: number, viewport: number): number {
  const rowTop = listTop + index * rowHeight
  if (rowTop < scrollTop) return rowTop
  if (rowTop + rowHeight > scrollTop + viewport) return rowTop + rowHeight - viewport
  return scrollTop
}

function scrollerOf(el: HTMLElement | null): HTMLElement | null {
  for (let p = el?.parentElement ?? null; p; p = p.parentElement) {
    const o = getComputedStyle(p).overflowY
    if (o === 'auto' || o === 'scroll' || o === 'overlay') return p
  }
  return null
}

type Geometry = { offset: number; viewport: number; listTop: number; scroller: HTMLElement | null }

function measure(list: HTMLElement | null): Geometry {
  const scroller = scrollerOf(list)
  if (!list || !scroller) return { offset: 0, viewport: DEFAULT_VIEWPORT, listTop: 0, scroller: null }
  const listTop = list.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop
  // A scroller with no height yet (not laid out): as without layout.
  const viewport = scroller.clientHeight || DEFAULT_VIEWPORT
  return { offset: scroller.scrollTop - listTop, viewport, listTop, scroller }
}

/**
 * Windowing for `count` rows of `rowHeight` px. Put `ref` on the list box (give it `height: total`
 * and `position: relative`); render rows `start..end` at `top: i * rowHeight`. `reveal(i)` scrolls row
 * `i` into view and renders it at once.
 */
export function useWindow(count: number, rowHeight: number, overscan = OVERSCAN) {
  const ref = useRef<HTMLDivElement>(null)
  const [range, setRange] = useState<[number, number]>(() => windowRange(0, DEFAULT_VIEWPORT, count, rowHeight, overscan))
  const [scroller, setScroller] = useState<HTMLElement | null>(null)
  const sync = useCallback(() => {
    const g = measure(ref.current)
    const next = windowRange(g.offset, g.viewport, count, rowHeight, overscan)
    setRange((cur) => (cur[0] === next[0] && cur[1] === next[1] ? cur : next))
    setScroller((cur) => (cur === g.scroller ? cur : g.scroller))
  }, [count, rowHeight, overscan])
  // After every render: what is above the list may have changed height (a group folded).
  useLayoutEffect(() => sync())
  useLayoutEffect(() => {
    if (!scroller) return
    scroller.addEventListener('scroll', sync, { passive: true })
    const ro = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => sync())
    ro?.observe(scroller)
    return () => {
      scroller.removeEventListener('scroll', sync)
      ro?.disconnect()
    }
  }, [scroller, sync])
  const reveal = useCallback(
    (index: number) => {
      const g = measure(ref.current)
      if (!g.scroller) return
      const to = scrollFor(index, rowHeight, g.listTop, g.scroller.scrollTop, g.viewport)
      if (to !== g.scroller.scrollTop) g.scroller.scrollTop = to
      sync()
    },
    [rowHeight, sync],
  )
  return { ref, start: Math.min(range[0], count), end: Math.min(range[1], count), total: count * rowHeight, reveal }
}
