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
    name: 'Nota ariosa',
    hint: 'Titolo e corpo, niente altro',
    look: 'cortex',
    title: 'Nota',
    body: (space, today) => `# Titolo\n\nUna riga per dire di cosa parla, poi il resto.\n\n## Appunti\n\n- \n\n> ${space} · ${today}\n`,
  },
  {
    id: 'ts-copertina',
    name: 'Nota di progetto · copertina',
    hint: 'Il titolo dice la conclusione, fonte in fondo',
    look: 'teamsystem',
    title: 'Nota di progetto',
    body: (space, today) =>
      `# Il titolo dice la conclusione\n\n**In una frase**: l'argomento va in alto, il titolo dice che cosa si è scoperto.\n\n## Cosa sappiamo\n\n- **Il primo punto in grassetto**: perché conta.\n- **Un limite detto nella stessa frase**: dove non vale.\n\n## Prossimi passi\n\n1. \n\nFonte: ${space}, ${today}.\n`,
  },
  {
    id: 'ss-carta',
    name: 'Pagina su carta intestata',
    hint: 'Una colonna, Garamond a 62 battute, angoli vivi',
    look: 'sacredspace',
    title: 'Pagina',
    body: (space, today) =>
      `# Una pagina\n\nIl testo comincia qui, allineato a sinistra e mai giustificato. Una colonna sola, non più di sessantadue battute per riga.\n\n## Sezione\n\n> Una citazione, se serve.\n\n${space}, ${today}\n`,
  },
]

export const templateById = (id?: string) => NOTE_TEMPLATES.find((t) => t.id === id)

/** Prima i template del tema attivo, poi gli altri. */
export function templatesFor(look: Look) {
  return { mine: NOTE_TEMPLATES.filter((t) => t.look === look), rest: NOTE_TEMPLATES.filter((t) => t.look !== look) }
}

/** Data di oggi come la scrive una persona: «5 dicembre 2026». */
export const todayLabel = (d = new Date()) => d.toLocaleDateString('it-IT', { day: 'numeric', month: 'long', year: 'numeric' })
