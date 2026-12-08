// «New note from template», per theme (from the prototype, cleaned of fake content). None of the design
// systems has a markdown note template: these are readings of the systems (SacredSpace letterhead,
// TeamSystem board deck cover), not official files.
//
// T23b: the definitions live in `note-templates.json`, the one source both sides read: this module
// imports it, Rust embeds it (`cortex_agent::templates`) for Cortex's `cortex_create_note`. A body's
// `{{space}}` is the area's name, `{{today}}` today's date as `todayLabel` writes it.

import type { Look } from './theme'
import source from './note-templates.json'

export type NoteTemplateId = 'ariosa' | 'ts-copertina' | 'ss-carta'

export type NoteTemplate = {
  id: NoteTemplateId
  name: string
  hint: string
  /** The theme it belongs to: offered first when that theme is active. `cortex`: Light and Dark. */
  look: Look
  /** Title the file name comes from («Note.md», «Note 2.md»…). */
  title: string
  body(space: string, today: string): string
}

type TemplateSource = { id: NoteTemplateId; name: string; hint: string; look: Look; title: string; body: string }

/** A body with its placeholders filled in one pass (every occurrence; the values are taken literally). */
export const renderTemplate = (body: string, space: string, today: string) => body.replace(/\{\{(space|today)\}\}/g, (_, k: string) => (k === 'space' ? space : today))

export const NOTE_TEMPLATES: NoteTemplate[] = (source as TemplateSource[]).map((t) => ({ ...t, body: (space: string, today: string) => renderTemplate(t.body, space, today) }))

export const templateById = (id?: string) => NOTE_TEMPLATES.find((t) => t.id === id)

/** The active theme's templates first, then the others. */
export function templatesFor(look: Look) {
  return { mine: NOTE_TEMPLATES.filter((t) => t.look === look), rest: NOTE_TEMPLATES.filter((t) => t.look !== look) }
}

/** Today's date as a person writes it: «5 December 2026». */
export const todayLabel = (d = new Date()) => d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })
