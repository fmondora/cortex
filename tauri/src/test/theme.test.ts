import { describe, expect, it } from 'vitest'
import { effectiveThemeId, resolveTheme, selectedChoice, themeName, variantLabels } from '../themes/theme'

describe('theme resolution', () => {
  it('the project wins over the app', () => {
    expect(effectiveThemeId('teamsystem', 'sacredspace')).toBe('teamsystem')
  })
  it("without a project theme the app's applies", () => {
    expect(effectiveThemeId(null, 'sacredspace')).toBe('sacredspace')
    expect(effectiveThemeId(undefined, 'teamsystem')).toBe('teamsystem')
  })
  it('with nothing, system applies', () => {
    expect(effectiveThemeId(null, null)).toBe('system')
  })
  it('an unknown id is skipped, down to system', () => {
    expect(effectiveThemeId('boh', 'teamsystem')).toBe('teamsystem')
    expect(effectiveThemeId('boh', 'nemmeno')).toBe('system')
    expect(effectiveThemeId(null, 'notte-blu')).toBe('system')
  })
  it('system segue la variante o macOS', () => {
    expect(resolveTheme('system', 'auto', true)).toEqual({ id: 'system', look: 'cortex', mode: 'dark' })
    expect(resolveTheme('system', 'auto', false).mode).toBe('light')
    expect(resolveTheme('system', 'dark', false).mode).toBe('dark')
  })
  it('TeamSystem and SacredSpace have their own look', () => {
    expect(resolveTheme('teamsystem', 'light', true)).toEqual({ id: 'teamsystem', look: 'teamsystem', mode: 'light' })
    expect(resolveTheme('sacredspace', 'dark', false).look).toBe('sacredspace')
  })
  it('the chosen card and the names', () => {
    expect(selectedChoice('system', 'auto')).toBe('auto')
    expect(selectedChoice('system', 'light')).toBe('light')
    expect(selectedChoice('sacredspace', 'dark')).toBe('sacredspace')
    expect(selectedChoice('sconosciuto', 'dark')).toBe('dark')
    expect(variantLabels('sacredspace').dark).toBe('Inverse')
    expect(themeName('notte-blu', [{ id: 'notte-blu', name: 'Notte blu' }])).toBe('Notte blu')
  })
})
