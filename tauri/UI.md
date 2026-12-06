# Interface uniformity (T9 §3) and English UI (T13a)

The glossary lives in [`src/ui/labels.ts`](src/ui/labels.ts): constants (`L`), labels composed with
a piece of data (functions in `L`, with their patterns in `TEMPLATES`), the one tab order
(`PROJECT_PANE_TABS`, `BOT_PANE_TABS`, `SIDEBAR_TABS`) and `chatTitle()`. No i18n framework: plain
constants, keyed so that a second language could be added later.

Two checks run on the real DOM:

- «a level does not repeat its parent»: [`src/ui/navCheck.ts`](src/ui/navCheck.ts), used by
  `src/test/labels.test.tsx` and by the T9 smoke in the test window (`noRepeats`);
- «nothing on screen is Italian»: [`src/ui/italian.ts`](src/ui/italian.ts) (accented letters,
  elisions such as «l'agente», common Italian words that are not English words). It runs after
  **every** vitest test on whatever is on screen (`src/test/setup.ts`), in `labels.test.tsx` next to
  the glossary check, and in the `english` smoke (`scripts/smoke-t13a.sh`) on 18 screens of the real
  window. The allowlist is the fixture data only (`src/test/fixtureData.ts`: the string literals of
  the test files, not the test titles, and the strings of `ipc-samples/`), because the user's data
  (project names, chat messages, files, old notary entries) may be Italian.

Levels, from the top: **thing** (active rail item = sidebar title) › **section** (sidebar tab = pane
tab) › **breadcrumbs** (from the level below the tab) › **title** (`h1`).

## Glossary

Sentence case everywhere. One name per concept.

| Concept | Label | Replaces (Italian, before T13a) |
|---|---|---|
| Pane tabs, in this order | Chat · Terminal · Files · Agents | `Chat · Terminale · File · Agenti` |
| Sidebar tabs (project and bot; Terminal lives only in the pane) | Chat · Files · Agents | `Chat · File · Agenti` |
| Bot pane tabs | Chat · Files · Agents · Settings | `… · Impostazioni` |
| Conversation with Claude or a bot | Chat | `Chat` |
| Default chat title (on disk it stays `Nuova conversazione`, as Swift writes it) | New chat | `Nuova chat` |
| Worktree + Cortex agent | Session / Sessions / New session | `Sessione` / `Sessioni` / `Nuova sessione` |
| The Claude process under a chat | Claude session | `sessione di Claude` |
| The current launch of the app | this launch | `questa apertura` |
| Rail item: what needs you | Attention (`aria-label` «Attention: N, M urgent») | `Attenzioni` |
| Rail item and page of what runs | Running (`aria-label` «Running: N» / «Running: nothing») | `In corso` |
| Strip and section of what runs now | Running now | `In esecuzione ora` |
| Rail sections | Projects · Bots | `Progetti · Bot` |
| Bot list | All bots (N) (visible in the rail: «All (N)», full `aria-label`) | `Tutti i bot (N)` |
| New bot / Add project | New bot / Add project | `Nuovo bot` / `Aggiungi progetto` |
| App or bot settings | Settings (also in the bot: the context is enough) | `Impostazioni` |
| Settings tabs | Appearance · Chat · Terminal · Agents · Data | `Aspetto · Chat · Terminale · Agenti · Dati` |
| Agentic system map (entry and breadcrumb) | Map | `Mappa` |
| Marketplace | Marketplace | `Marketplace` |
| Read the folder and propose a pipeline | Read with AI | `Leggi con l'AI` |
| Chat permission modes | Ask · Accept edits · Approve for me · Full access | `Chiedi · Accetta modifiche · Approva per me · Accesso completo` |
| Chat modes | Read · Plan · Edit | `Lettura · Plan · Modifica` |
| A terminal paused while idle | Paused · idle | `In pausa · inattivo` |
| A terminal paused by the live-agent limit | Paused · limit | `In pausa · tetto` |
| A terminal that was live when Cortex closed | Paused · restart | `In pausa · riavvio` |
| Hand a chat to the terminal and back | Continue in terminal · Back to chat | `Continua nel terminale · Torna alla chat` |
| Reopen a paused terminal | Reopen | `Riapri` |
| Gates, proposals, memories | Approve · Reject | `Approva · Respingi` / `Rifiuta` |
| Open a folder in macOS | Show in Finder | `Mostra nel Finder` |
| Session states | Running · Waiting for you · Completed · Error · Interrupted | `In corso · Ti aspetta · Completata · Errore · Interrotta` |
| Notary entry kinds (stored codes `giro`, `passo`, `cancello`, `sfida`, `domanda`, `dove`) | run · step · gate · challenge · question · where | the codes themselves |
| Notary verdicts (stored `accettata`, `respinta`) | accepted · rejected | the codes themselves |
| Lock owner (stored `terminale`, `sessione`) | terminal · session | the codes themselves |

Dates and times use the English locale (`en-GB`: «6 Dec, 10:15»).

## Names kept on disk

The interface translates them; the files keep them, so the Swift app and existing data keep working:
`Nuova conversazione` (default chat title), `Server MCP del progetto` and `Modifica` (permission
grants stored in a chat), the notary kinds and verdicts, the lock kinds, the old SOUL.md section
`Regole dalla chat` (still read; new files get «Rules from the chat»). See the README («Names kept for
compatibility») for the full list.

## Before T13a: the T9 pass

T9 made the navigation uniform: sentence case instead of small caps, the one tab order in sidebar and
pane, no level repeating its parent (no «Chat › Chat», no «Files» `h1` under the Files tab, no
«Marketplace › Marketplace» breadcrumb), the bot settings called «Settings», the default chat title
shown as «New chat», «this launch» instead of «this session» for the app launch. T13a translated the
same labels and every other visible text to English.

## Icons

Left as they are: `Sparkles` (skill) and `WandSparkles` («Read with AI») are different concepts;
`MessageSquare` stays only in «Used by». No icon stood for the same concept in two ways.

## Outside the automatic checks

- The map cards («Instructions», «Agents», «Commands», …) are content `h2`: the «Agents» card (the
  subagents) sits under the «Agents» tab but is not a navigation level, and the check looks only at
  the `h1`.
- Content (Attention rows, messages, file names, titles chosen by the user) is data: the tests accept
  it when it matches the fixture data. A chat the user calls «Chat» stays «Chat»; an Italian file name
  stays Italian.
- Texts that Claude or another agent writes (answers, pipeline proposals) follow the language of the
  conversation: the prompts Cortex sends are English and ask the model to answer in the user's
  language.
