// T28a (I29): the activity dot shared by bots and areas in bar 1. Presentation only: each caller maps
// its own state to a tone. The pulse is `motion-safe:` only, so under `prefers-reduced-motion: reduce`
// the dot is steady.

export type DotTone = 'paused' | 'running' | 'queued' | 'wants'

export const DOT_TONE_CLASS: Record<DotTone, string> = {
  paused: 'bg-muted',
  running: 'bg-[var(--add-fg)] motion-safe:animate-pulse',
  queued: 'bg-[#c98a1b]',
  wants: 'bg-[var(--del-fg)]',
}

/** Size, ring and corner of the dot on a 40 px tile. */
export const DOT_SHAPE = 'size-3 rounded-full ring-2 ring-[var(--side)]'
export const DOT_CORNER = 'absolute -right-0.5 -bottom-0.5'

export function ActivityDot({ tone, testId, corner = true }: { tone: DotTone; testId: string; corner?: boolean }) {
  return <span data-testid={testId} data-tone={tone} aria-hidden className={`${corner ? `${DOT_CORNER} ` : 'block '}${DOT_SHAPE} ${DOT_TONE_CLASS[tone]}`} />
}
