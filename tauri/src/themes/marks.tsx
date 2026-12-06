// Theme marks: the TeamSystem symbol (from the lockup, with currentColor) and the SacredSpace symbol.

import tsLogoRaw from './teamsystem/teamsystem-logo.svg?raw'
import ssSymbol from './sacredspace/logo/sacredspace-simbolo-piccolo.svg'
import ssSymbolInv from './sacredspace/logo/sacredspace-simbolo-piccolo-inverso.svg'
import type { Mode, Resolved } from './theme'

// The lockup without `fill`: with currentColor it takes the surrounding ink. It is our asset, not input.
const TS_INNER = tsLogoRaw.slice(tsLogoRaw.indexOf('>') + 1, tsLogoRaw.lastIndexOf('</svg>'))

export function TeamSystemSymbol({ className = '' }: { className?: string }) {
  return <svg viewBox="66 20 96 94" fill="currentColor" role="img" aria-label="TeamSystem" className={`block ${className}`} dangerouslySetInnerHTML={{ __html: TS_INNER }} />
}

export function SacredSpaceSymbol({ mode, side = 18, className = '' }: { mode: Mode; side?: number; className?: string }) {
  return <img src={mode === 'dark' ? ssSymbolInv : ssSymbol} alt="SacredSpace" width={side} height={side} className={`block ${className}`} />
}

/** The theme's mark, if it has one (Light and Dark do not). */
export function ThemeMark({ r, size = 18, className = '' }: { r: Pick<Resolved, 'look' | 'mode'>; size?: number; className?: string }) {
  if (r.look === 'teamsystem') return <TeamSystemSymbol className={className} />
  if (r.look === 'sacredspace') return <SacredSpaceSymbol mode={r.mode} side={size} className={className} />
  return null
}
