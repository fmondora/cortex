// I segni dei temi: il simbolo TeamSystem (dal lockup, con currentColor) e il simbolo SacredSpace.

import tsLogoRaw from './teamsystem/teamsystem-logo.svg?raw'
import ssSymbol from './sacredspace/logo/sacredspace-simbolo-piccolo.svg'
import ssSymbolInv from './sacredspace/logo/sacredspace-simbolo-piccolo-inverso.svg'
import type { Mode, Resolved } from './theme'

// Il lockup senza `fill`: con currentColor prende l'inchiostro intorno. È un asset nostro, non input.
const TS_INNER = tsLogoRaw.slice(tsLogoRaw.indexOf('>') + 1, tsLogoRaw.lastIndexOf('</svg>'))

export function TeamSystemSymbol({ className = '' }: { className?: string }) {
  return <svg viewBox="66 20 96 94" fill="currentColor" role="img" aria-label="TeamSystem" className={`block ${className}`} dangerouslySetInnerHTML={{ __html: TS_INNER }} />
}

export function SacredSpaceSymbol({ mode, side = 18, className = '' }: { mode: Mode; side?: number; className?: string }) {
  return <img src={mode === 'dark' ? ssSymbolInv : ssSymbol} alt="SacredSpace" width={side} height={side} className={`block ${className}`} />
}

/** Il segno del tema, se ne ha uno (Chiaro e Scuro no). */
export function ThemeMark({ r, size = 18, className = '' }: { r: Pick<Resolved, 'look' | 'mode'>; size?: number; className?: string }) {
  if (r.look === 'teamsystem') return <TeamSystemSymbol className={className} />
  if (r.look === 'sacredspace') return <SacredSpaceSymbol mode={r.mode} side={size} className={className} />
  return null
}
