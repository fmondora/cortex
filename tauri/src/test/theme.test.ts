import { describe, expect, it } from 'vitest'
import { effectiveThemeId, resolveTheme, selectedChoice, themeName, variantLabels } from '../themes/theme'

describe('risoluzione del tema', () => {
  it('il progetto vince sull’app', () => {
    expect(effectiveThemeId('teamsystem', 'sacredspace')).toBe('teamsystem')
  })
  it('senza tema di progetto vale quello dell’app', () => {
    expect(effectiveThemeId(null, 'sacredspace')).toBe('sacredspace')
    expect(effectiveThemeId(undefined, 'teamsystem')).toBe('teamsystem')
  })
  it('senza niente vale system', () => {
    expect(effectiveThemeId(null, null)).toBe('system')
  })
  it('un id sconosciuto si salta, fino a system', () => {
    expect(effectiveThemeId('boh', 'teamsystem')).toBe('teamsystem')
    expect(effectiveThemeId('boh', 'nemmeno')).toBe('system')
    expect(effectiveThemeId(null, 'notte-blu')).toBe('system')
  })
  it('system segue la variante o macOS', () => {
    expect(resolveTheme('system', 'auto', true)).toEqual({ id: 'system', look: 'cortex', mode: 'dark' })
    expect(resolveTheme('system', 'auto', false).mode).toBe('light')
    expect(resolveTheme('system', 'dark', false).mode).toBe('dark')
  })
  it('TeamSystem e SacredSpace hanno il loro look', () => {
    expect(resolveTheme('teamsystem', 'light', true)).toEqual({ id: 'teamsystem', look: 'teamsystem', mode: 'light' })
    expect(resolveTheme('sacredspace', 'dark', false).look).toBe('sacredspace')
  })
  it('la scheda scelta e i nomi', () => {
    expect(selectedChoice('system', 'auto')).toBe('auto')
    expect(selectedChoice('system', 'light')).toBe('light')
    expect(selectedChoice('sacredspace', 'dark')).toBe('sacredspace')
    expect(selectedChoice('sconosciuto', 'dark')).toBe('dark')
    expect(variantLabels('sacredspace').dark).toBe('Inverse')
    expect(themeName('notte-blu', [{ id: 'notte-blu', name: 'Notte blu' }])).toBe('Notte blu')
  })
})
