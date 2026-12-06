// The bot's round icon: symbol + color from bot.json, with the status dot.

import { BookOpen, Bot, Eye, FlaskConical, PenLine, Search, Shield, Sparkles, Wrench, type LucideIcon } from 'lucide-react'
import type { BotView } from '../ipc/types'
import { colorOf } from './model'

export const SYMBOLS: Record<string, LucideIcon> = {
  bot: Bot,
  flask: FlaskConical,
  eye: Eye,
  book: BookOpen,
  sparkles: Sparkles,
  search: Search,
  wrench: Wrench,
  shield: Shield,
  pen: PenLine,
}

export function BotGlyph({ symbol, color, size = 32 }: { symbol: string; color: string; size?: number }) {
  const Icon = SYMBOLS[symbol] ?? Bot
  return (
    <span aria-hidden className="grid shrink-0 place-items-center rounded-full text-white" style={{ width: size, height: size, background: colorOf(color) }}>
      <Icon style={{ width: size * 0.5, height: size * 0.5 }} />
    </span>
  )
}

/** Dot: green while working, yellow when queued, filled if it wants you; none when stopped. */
export function StatusDot({ v }: { v: BotView }) {
  const seeking = v.activity === 'seeking' || v.pendingMemory > 0 || v.soulProposal
  const cls = v.config.paused
    ? 'bg-muted'
    : v.activity === 'running'
      ? 'bg-[var(--add-fg)] animate-pulse'
      : v.activity === 'queued'
        ? 'bg-[#c98a1b]'
        : seeking
          ? 'bg-[var(--del-fg)]'
          : ''
  if (!cls) return null
  return <span data-testid="bot-dot" aria-hidden className={`absolute -right-0.5 -bottom-0.5 size-3 rounded-full ring-2 ring-[var(--side)] ${cls}`} />
}
