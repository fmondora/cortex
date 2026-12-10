// The bot's round icon: symbol + color from bot.json, with the status dot.

import { BookOpen, Bot, Eye, FlaskConical, PenLine, Search, Shield, Sparkles, Wrench, type LucideIcon } from 'lucide-react'
import type { BotView } from '../ipc/types'
import { colorOf } from './model'
import { ActivityDot, type DotTone } from '../ui/ActivityDot'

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

/** The bot's tone: paused > running > queued > seeking (T28a keeps this order for bots). */
export function botTone(v: BotView): DotTone | null {
  const seeking = v.activity === 'seeking' || v.pendingMemory > 0 || v.soulProposal
  if (v.config.paused) return 'paused'
  if (v.activity === 'running') return 'running'
  if (v.activity === 'queued') return 'queued'
  return seeking ? 'wants' : null
}

/** Dot: green while working, yellow when queued, filled if it wants you; none when stopped. */
export function StatusDot({ v }: { v: BotView }) {
  const tone = botTone(v)
  return tone ? <ActivityDot tone={tone} testId="bot-dot" /> : null
}
