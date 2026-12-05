import type { Look } from './theme'

// «Nuova nota da template». Nessuno dei due design system ha un template di nota in markdown:
// queste sono letture dei sistemi (carta intestata SacredSpace, copertina da board deck TeamSystem),
// non file ufficiali. Lo dice anche il README.

export type NoteTemplateId = 'ariosa' | 'ts-copertina' | 'ss-carta'

export type NoteTemplate = {
  id: NoteTemplateId
  name: string
  hint: string
  /** Il tema a cui appartiene: viene proposto per primo quando quel tema è attivo. `cortex`: Chiaro e Scuro. */
  look: Look
  slug: string
  body(space: string, today: string): string
}

export const NOTE_TEMPLATES: NoteTemplate[] = [
  {
    id: 'ariosa',
    name: 'Nota ariosa',
    hint: 'Titolo e corpo, niente altro',
    look: 'cortex',
    slug: 'nota',
    body: (space, today) =>
      `# Una nota nuova\n\nScrivi qui, con calma. Una riga per dire di cosa parla, poi il resto.\n\n## Appunti\n\n- Il primo punto.\n- Il secondo, se c'è.\n\n> ${space} · ${today}`,
  },
  {
    id: 'ts-copertina',
    name: 'Nota di progetto · copertina',
    hint: 'Lastra blu, titolo che dice la conclusione, fonte in fondo',
    look: 'teamsystem',
    slug: 'nota-di-progetto',
    body: (space, today) =>
      `# Il prototipo dei temi è pronto da provare, senza dati veri\n\n**La conclusione sta nel titolo**: l'argomento va nella linguetta in alto a destra, il titolo dice cosa si è scoperto.\n\n## Cosa sappiamo\n\n- **Tre temi reggono tutta l'interfaccia**: chat, file, Agenti e bot cambiano insieme.\n- **Il tema del progetto vince su quello dell'app**: come nell'app Swift, se non è impostato vale quello globale.\n- **Un limite detto nella stessa frase**: Roboto si vede solo se è installato, altrimenti Helvetica Neue.\n\n## Prossimi passi\n\n1. Provare la variante scura.\n2. Decidere se la barra 1 segue il progetto.\n\nFonte: prova interna su ${space}, ${today}. Dati finti.`,
  },
  {
    id: 'ss-carta',
    name: 'Pagina su carta intestata',
    hint: 'Logo in alto a sinistra, Garamond a 62 battute, angoli vivi',
    look: 'sacredspace',
    slug: 'pagina',
    body: (space, today) =>
      `# Una pagina\n\nIl testo comincia sotto il logo, allineato a sinistra e mai giustificato. Una colonna sola, non più di sessantadue battute per riga.\n\n## Il recinto\n\nUn quadrato separa uno spazio dal resto. Il lato inferiore è aperto: lo spazio non si chiude su di sé.\n\n> Tutto il resto è bianco, nero e spazio vuoto.\n\n${space}, ${today}`,
  },
]

export const templateById = (id?: string) => NOTE_TEMPLATES.find((t) => t.id === id)

/** Prima i template del tema attivo, poi gli altri. */
export function templatesFor(look: Look) {
  const mine = NOTE_TEMPLATES.filter((t) => t.look === look)
  const rest = NOTE_TEMPLATES.filter((t) => t.look !== look)
  return { mine, rest }
}
