// «Nuova nota da template», per tema (dal prototipo, ripuliti dai contenuti finti). Nessuno dei
// design system ha un template di nota in markdown: sono letture dei sistemi (carta intestata
// SacredSpace, copertina da board deck TeamSystem), non file ufficiali.

import type { Look } from './theme'

export type NoteTemplateId = 'ariosa' | 'ts-copertina' | 'ss-carta'

export type NoteTemplate = {
  id: NoteTemplateId
  name: string
  hint: string
  /** Il tema a cui appartiene: si propone per primo quando quel tema è attivo. `cortex`: Chiaro e Scuro. */
  look: Look
  /** Titolo da cui nasce il nome del file («Nota.md», «Nota 2.md»…). */
  title: string
  body(space: string, today: string): string
}

export const NOTE_TEMPLATES: NoteTemplate[] = [
  {
    id: 'ariosa',
    name: 'Airy note',
    hint: 'Title and body, nothing else',
    look: 'cortex',
    title: 'Note',
    body: (space, today) => `# Title\n\nOne line to say what it is about, then the rest.\n\n## Notes\n\n- \n\n> ${space} · ${today}\n`,
  },
  {
    id: 'ts-copertina',
    name: 'Project note · cover',
    hint: 'The title states the conclusion, source at the bottom',
    look: 'teamsystem',
    title: 'Project note',
    body: (space, today) =>
      `# The title states the conclusion\n\n**In one sentence**: the point goes at the top, the title says what was found.\n\n## What we know\n\n- **The first point in bold**: why it matters.\n- **A limit stated in the same sentence**: where it does not hold.\n\n## Next steps\n\n1. \n\nSource: ${space}, ${today}.\n`,
  },
  {
    id: 'ss-carta',
    name: 'Page on letterhead',
    hint: 'One column, Garamond at 62 characters, sharp corners',
    look: 'sacredspace',
    title: 'Page',
    body: (space, today) =>
      `# A page\n\nThe text starts here, left-aligned and never justified. One column only, no more than sixty-two characters per line.\n\n## Section\n\n> A quotation, if needed.\n\n${space}, ${today}\n`,
  },
]

export const templateById = (id?: string) => NOTE_TEMPLATES.find((t) => t.id === id)

/** Prima i template del tema attivo, poi gli altri. */
export function templatesFor(look: Look) {
  return { mine: NOTE_TEMPLATES.filter((t) => t.look === look), rest: NOTE_TEMPLATES.filter((t) => t.look !== look) }
}

/** Data di oggi come la scrive una persona: «5 dicembre 2026». */
export const todayLabel = (d = new Date()) => d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })
