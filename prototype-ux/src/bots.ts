// Creazione e manutenzione dei bot: modelli, piattaforme, capacità, regole dalla chat. Tutto finto.
import { RULES_EMPTY, RULES_HEADING, titleFrom, type BotGroup, type BotMode, type DiffLine, type MemoryMode, type Platform, type Triggers } from './data'

export type TemplateKey = 'tester' | 'revisore' | 'documentarista' | 'vuoto'

export type BotDraft = {
  name: string
  role: string
  /** Il gruppo decide le istruzioni di partenza in `istruzioni/`. */
  group: BotGroup
  icon: string
  color: string
  platform: Platform
  mode: BotMode
  enabled: Record<string, boolean>
  triggers: Triggers
  soul: string
  memoryMode: MemoryMode
}

const rules = `${RULES_HEADING}\n\n${RULES_EMPTY}\n`

/** `{nome}` si sostituisce con il nome scelto al passo 1. */
export const templates: Record<
  TemplateKey,
  { label: string; blurb: string; name: string; role: string; group: BotGroup; icon: string; color: string; soul: string; triggers: Omit<Triggers, 'times'> & { times: { days: string; at: string }[] } }
> = {
  tester: {
    label: 'Tester',
    blurb: 'Prova i Lavori prima che arrivino a te.',
    name: 'Tester',
    role: 'Prova i lavori e ti dice cosa si è rotto.',
    group: 'Qualità',
    icon: 'flask',
    color: 'indigo',
    triggers: { chat: true, times: [{ days: 'ogni giorno', at: '08:00' }] },
    soul: `# {nome}

Sono pignolo ma gentile. Niente ti arriva senza essere stato provato almeno una volta.

## Cosa faccio

- Faccio girare le prove sui Lavori pronti.
- Ti dico cosa si è rotto, con il passo per rifarlo.

## Cosa non faccio

- Non correggo il codice degli altri: propongo un Lavoro.

## Come parlo

- Corto. Prima l'esito, poi i dettagli.

${rules}`,
  },
  revisore: {
    label: 'Revisore',
    blurb: 'Rilegge i diff e fa domande.',
    name: 'Revisore',
    role: 'Rilegge i diff con calma e fa domande.',
    group: 'Qualità',
    icon: 'eye',
    color: 'teal',
    triggers: { chat: true, times: [] },
    soul: `# {nome}

Leggo piano e chiedo prima di giudicare.

## Cosa faccio

- Rileggo i diff dei Lavori pronti.
- Faccio una domanda alla volta, in chat.

## Cosa non faccio

- Non approvo al posto tuo.

${rules}`,
  },
  documentarista: {
    label: 'Documentarista',
    blurb: 'Tiene in ordine README e note.',
    name: 'Documentarista',
    role: 'Tiene aggiornati README e note quando il codice cambia.',
    group: 'Documentazione',
    icon: 'book',
    color: 'amber',
    triggers: { chat: true, times: [{ days: 'nei giorni feriali', at: '18:00' }] },
    soul: `# {nome}

Quando un Lavoro cambia qualcosa, aggiorno la pagina che lo racconta. Scrivo per chi riaprirà il progetto tra sei mesi.

## Cosa faccio

- Aggiorno README e note dopo i Lavori approvati.
- Segnalo le note che contraddicono il codice.

## Cosa non faccio

- Non tocco il codice.

## Come parlo

- Frasi corte, un esempio quando serve.

${rules}`,
  },
  vuoto: {
    label: 'Vuoto',
    blurb: 'Parti da un foglio bianco.',
    name: '',
    role: '',
    group: 'Ricerca',
    icon: 'bot',
    color: 'slate',
    triggers: { chat: true, times: [] },
    soul: `# {nome}

*Chi sono, in due righe.*

## Cosa faccio

-

## Cosa non faccio

-

${rules}`,
  },
}

let tseq = 0
export const tid = () => `tt-${Date.now().toString(36)}-${tseq++}`

export function draftFrom(key: TemplateKey): BotDraft {
  const t = templates[key]
  return {
    name: t.name,
    role: t.role,
    group: t.group,
    icon: t.icon,
    color: t.color,
    platform: 'claude',
    mode: 'ask',
    enabled: {},
    triggers: { chat: t.triggers.chat, times: t.triggers.times.map((x) => ({ ...x, id: tid() })) },
    soul: t.soul,
    memoryMode: 'propose',
  }
}

/** «Descrivilo a parole»: una bozza già pronta, che riprende la descrizione. Nessun modello viene chiamato. */
export function draftFromWords(text: string): BotDraft {
  const clean = text.replace(/\s+/g, ' ').trim()
  const t = clean.toLowerCase()
  const icon = /prov|test/.test(t) ? 'flask' : /doc|readme|not[ae]/.test(t) ? 'book' : /riles|revis|diff/.test(t) ? 'eye' : 'sparkles'
  const doing = titleFrom(clean, 60).replace(/…$/, '')
  return {
    ...draftFrom('vuoto'),
    name: 'Aiutante',
    role: titleFrom(clean, 70),
    group: icon === 'flask' || icon === 'eye' ? 'Qualità' : icon === 'book' ? 'Documentazione' : /casa|spesa|bollett|piant/.test(t) ? 'Casa' : 'Ricerca',
    icon,
    color: 'pink',
    soul: `# {nome}

Mi hai descritto così: «${clean}». Parto da qui e mi correggi strada facendo.

## Cosa faccio

- ${doing}.
- Ti scrivo quando trovo qualcosa che merita la tua attenzione.

## Cosa non faccio

- Non agisco sui progetti che non sono spuntati.
- Non cambio niente senza dirtelo.

## Come parlo

- Frasi corte, in italiano.

${rules}`,
  }
}

/** Il titolo di SOUL.md segue il nome, finché comincia con «# ». */
export const withName = (soul: string, name: string) =>
  soul.replace('{nome}', name || 'Senza nome').replace(/^# .*$/m, `# ${name || 'Senza nome'}`)

/* ---------- Piattaforme ---------- */

export const platforms: { id: Platform; label: string; cli: string }[] = [
  { id: 'claude', label: 'Claude', cli: 'Claude Code · claude' },
  { id: 'codex', label: 'Codex', cli: 'codex' },
  { id: 'qwen', label: 'Qwen', cli: 'Qwen Code · qwen' },
  { id: 'grok', label: 'Grok', cli: 'Grok Build · grok' },
]

export type Cap = 'sì' | 'no' | 'da verificare'

/**
 * Dal README di Cortex: quello che è stato provato a mano (28–30/11/2026) è «sì» o «no»;
 * il resto resta «da verificare». Nessuna certezza inventata.
 */
export const capabilities: { label: string; note: string; v: Record<Platform, Cap> }[] = [
  {
    label: 'Fa un giro senza terminale',
    note: 'un prompt, poi esce: i default provati il 28/11',
    v: { claude: 'sì', codex: 'sì', qwen: 'sì', grok: 'sì' },
  },
  {
    label: 'Continua la conversazione',
    note: 'secondo turno che ricorda il primo, provato il 29/11',
    v: { claude: 'sì', codex: 'sì', qwen: 'sì', grok: 'sì' },
  },
  {
    label: 'Modifica i file senza chiedere',
    note: 'acceptEdits, workspace-write, auto-edit',
    v: { claude: 'sì', codex: 'sì', qwen: 'sì', grok: 'sì' },
  },
  {
    label: 'Resta chiuso nel worktree',
    note: 'Claude con Bash può uscire dal worktree; Codex ha la sua sandbox',
    v: { claude: 'no', codex: 'sì', qwen: 'da verificare', grok: 'da verificare' },
  },
  {
    label: 'Riapre la stessa sessione',
    note: '«Riapri» riprende la sessione solo con Claude',
    v: { claude: 'sì', codex: 'da verificare', qwen: 'da verificare', grok: 'da verificare' },
  },
  { label: '«Approva per me»', note: 'non provato su nessuna', v: { claude: 'da verificare', codex: 'da verificare', qwen: 'da verificare', grok: 'da verificare' } },
  { label: 'Legge MEMORY.md a ogni giro', note: 'lo farebbe Cortex, non la CLI: da progettare', v: { claude: 'da verificare', codex: 'da verificare', qwen: 'da verificare', grok: 'da verificare' } },
]

/* ---------- Permessi ---------- */

export const modes: { id: BotMode; label: string; short: string; help: string; danger?: boolean }[] = [
  { id: 'ask', label: 'Chiedi', short: 'chiede prima di agire', help: 'Propone e aspetta il tuo sì in Attenzioni. Da solo non tocca niente.' },
  {
    id: 'accept',
    label: 'Accetta modifiche',
    short: 'accetta le modifiche',
    help: 'Apre i Lavori e modifica i file senza chiedere; per comandi e rete chiede. Tu rivedi il diff.',
  },
  {
    id: 'auto',
    label: 'Approva per me',
    short: 'approva per te',
    help: 'Un controllo automatico dice sì alle richieste a basso rischio e ti gira le altre. Tu rivedi il diff.',
  },
  {
    id: 'full',
    label: 'Accesso completo',
    short: 'accesso completo',
    help: 'Nessuna conferma, nessuna revisione: applica il Lavoro da solo. Solo su progetti di cui ti fidi.',
    danger: true,
  },
]

export const modeOf = (m: BotMode) => modes.find((x) => x.id === m) ?? modes[0]

/* ---------- Trigger ---------- */

export const DAYS = ['ogni giorno', 'nei giorni feriali', 'il lunedì', 'il venerdì']

export const timeLabel = (t: { days: string; at: string }) => `${t.days} alle ${t.at.replace(/^0(\d)/, '$1')}`

export function triggersLabel(t: Triggers) {
  const parts = [...(t.chat ? ['messaggi in chat'] : []), ...t.times.map(timeLabel)]
  return parts.length ? parts.join(' · ') : 'solo quando lo chiedi'
}

/* ---------- «D'ora in poi …» ---------- */

const FROM_NOW = /(d['’]?\s?ora in (?:poi|avanti)|da (?:ora|adesso|oggi|qui) in (?:poi|avanti)|d['’]?\s?ora innanzi|in futuro|la prossima volta)/i

/** La regola dentro un «d'ora in poi …», oppure null se il messaggio non ne contiene una. */
export function ruleFrom(text: string): string | null {
  const m = FROM_NOW.exec(text)
  if (!m) return null
  const after = text.slice(m.index + m[0].length).replace(/^[\s,:;–—-]+/, '')
  let r = (after.trim() ? after : text.slice(0, m.index)).trim().replace(/[\s.!…,;:]+$/, '')
  r = r.replace(/^(per favore|per piacere|ti prego di)\s+/i, '')
  if (!r) return null
  return `${r.charAt(0).toUpperCase()}${r.slice(1)}.`
}

/** Dove va la regola in SOUL.md, e il diff piccolo da mostrare nella scheda. */
export function ruleDiff(soul: string, rule: string): { next: string; lines: DiffLine[] } {
  const line = `- ${rule}`
  const rows = soul.replace(/\s+$/, '').split('\n')
  const h = rows.findIndex((r) => r.trim() === RULES_HEADING)
  if (h === -1) {
    const last = [...rows].reverse().find((r) => r.trim()) ?? ''
    return {
      next: `${rows.join('\n')}\n\n${RULES_HEADING}\n\n${line}\n`,
      lines: [['ctx', last], ['add', ''], ['add', RULES_HEADING], ['add', ''], ['add', line]],
    }
  }
  let end = rows.findIndex((r, i) => i > h && r.startsWith('## '))
  if (end === -1) end = rows.length
  const ph = rows.findIndex((r, i) => i > h && i < end && r.trim() === RULES_EMPTY)
  if (ph !== -1) {
    const next = [...rows.slice(0, ph), line, ...rows.slice(ph + 1)]
    return { next: `${next.join('\n')}\n`, lines: [['ctx', RULES_HEADING], ['ctx', ''], ['del', RULES_EMPTY], ['add', line]] }
  }
  let last = end - 1
  while (last > h && !rows[last].trim()) last--
  const next = [...rows.slice(0, last + 1), line, ...rows.slice(last + 1)]
  const ctx: DiffLine[] = last - 1 > h ? [['ctx', rows[last - 1]], ['ctx', rows[last]]] : [['ctx', rows[last]]]
  return { next: `${next.join('\n')}\n`, lines: [...ctx, ['add', line]] }
}

/* ---------- Ricordi finti per «Simula un ricordo» ---------- */

export const memoryPool: Record<string, string[]> = {
  tester: [
    'Su gittana le prove girano solo con la rete spenta.',
    'Quando una prova fallisce due volte di fila, scrivilo in chat prima di proporre un Lavoro.',
    'Su finance i numeri sono finti: non segnalarli come errori.',
  ],
  revisore: [
    'Preferisci una domanda sola per diff, non un elenco.',
    'In gittana l\'ordine della lista attrezzi è per peso, dal più pesante.',
    'I diff sotto le dieci righe non hanno bisogno di commenti.',
  ],
  default: [
    'I nomi dei file sono in minuscolo, con il trattino.',
    'Le note lunghe le preferisci divise per titoli.',
    'Il venerdì pomeriggio niente Lavori nuovi.',
    'Su finance i numeri sono finti: non segnalarli come errori.',
  ],
}

export const duration = (ms: number) => {
  const s = Math.round(ms / 1000)
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60 ? `${s % 60} s` : ''}`.trim()
}
