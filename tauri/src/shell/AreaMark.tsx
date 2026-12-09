// T22c (I17): the one mark of an area, wherever an area is named with one: sidebar 1, the area header,
// the quick open panel, Attention, Running. Its icon (emoji, a curated lucide icon, an image) or, unset
// (or an image whose file is gone, or a lucide name this build does not know), the initials as before.
//
// `rail`: the content of sidebar 1's square (the square itself is the rail's button): without an icon
// it is exactly the initials span of before. `inline`: a small square of its own, `size` px; without an
// icon nothing (those places had no mark before T22c), unless `fallback="initials"` (the picker).

import type { Project } from '../ipc/types'
import { useAreaIcon } from '../state/areaIcons'
import { lucideIcon } from '../ui/areaIcons'

/** The square's initials: first letter upper-cased + the second of the first word, or the initials of two words. */
export function initials(name: string): string {
  const words = name.trim().split(/[\s_-]+/).filter(Boolean)
  if (words.length === 0) return '?'
  if (words.length > 1) return (words[0][0] + words[1][0]).toUpperCase()
  const w = words[0]
  return w.charAt(0).toUpperCase() + (w.charAt(1) ?? '')
}

type Area = Pick<Project, 'id' | 'name'> & { missing?: boolean }

export function AreaMark({ area, variant = 'inline', size = 20, className = '', fallback = 'none' }: { area: Area; variant?: 'rail' | 'inline'; size?: number; className?: string; fallback?: 'initials' | 'none' }) {
  const icon = useAreaIcon(area.id)
  const curated = icon?.kind === 'lucide' ? lucideIcon(icon.value) : undefined
  const kind = icon?.kind === 'emoji' ? 'emoji' : curated ? 'lucide' : icon?.kind === 'image' && icon.dataUrl ? 'image' : 'initials'
  const dim = area.missing ? 'opacity-55' : ''
  const rail = variant === 'rail'

  let inner
  if (kind === 'emoji') {
    inner = (
      <span aria-hidden className={`leading-none ${dim}`} style={{ fontSize: rail ? 20 : Math.round(size * 0.72) }}>
        {icon!.value}
      </span>
    )
  } else if (kind === 'lucide') {
    const Icon = curated!.Icon
    inner = <Icon aria-hidden className={dim} style={{ width: rail ? 18 : Math.round(size * 0.7), height: rail ? 18 : Math.round(size * 0.7) }} />
  } else if (kind === 'image') {
    inner = <img alt="" aria-hidden draggable={false} src={icon!.dataUrl!} className={`absolute inset-0 size-full rounded-[inherit] object-cover ${dim}`} />
  } else if (!rail && fallback === 'none') {
    // No icon outside sidebar 1: nothing, as before T22c.
    return null
  } else if (rail) {
    // The look of before T22c, unchanged.
    return <span data-initials className={`text-[14px] font-semibold tracking-tight ${dim}`}>{initials(area.name)}</span>
  } else {
    inner = (
      <span data-initials aria-hidden className={`font-semibold tracking-tight ${dim}`} style={{ fontSize: Math.max(8, Math.round(size * 0.42)) }}>
        {initials(area.name)}
      </span>
    )
  }

  if (rail)
    return (
      <span data-testid="area-mark" data-kind={kind} data-area-id={area.id} className="contents">
        {inner}
      </span>
    )
  return (
    <span
      data-testid="area-mark"
      data-kind={kind}
      data-area-id={area.id}
      aria-hidden
      className={`relative inline-grid shrink-0 place-items-center overflow-hidden rounded-[30%] bg-hover text-fg ${className}`}
      style={{ width: size, height: size }}
    >
      {inner}
    </span>
  )
}
