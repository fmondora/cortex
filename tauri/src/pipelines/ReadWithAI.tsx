// «Leggi con l'AI» (T7): parte dalla mappa di T6. Un turno di agente in sola lettura legge le
// istruzioni e gli agenti della cartella e propone una pipeline; la proposta passa dalla
// validazione di Rust (anche dopo ogni modifica a mano) prima che si possa accettare.
// Accetta salva in .cortex/pipelines/<id>/; Scarta e Modifica restano in memoria.

import { useEffect, useState } from 'react'
import { Check, CircleAlert, Pencil, Plus, ScrollText, Trash2, WandSparkles, X } from 'lucide-react'
import type { Project } from '../ipc/types'
import { usePipelines } from '../state/pipelines'
import { useAgentic } from '../state/agentic'
import { useBotList } from '../state/bots'
import { ConfirmButton } from '../shell/ConfirmButton'
import { Block, Header, pill, Scroll } from '../agentic/AgenticPane'
import { Board } from './PipelinePane'
import { agentsIn, nodeName, orderOf, withoutNode, withStep } from './layout'
import { marketOf, originTag } from '../agentic/origin'

const pillSolid = 'inline-flex items-center gap-1.5 rounded-full bg-fg px-3 py-1 text-[12.5px] text-bg transition-opacity duration-150 hover:opacity-85 disabled:opacity-40'
const mono = 'font-mono text-[11.5px] text-muted'

export function ReadWithAI({ place }: { place: Project }) {
  const pid = place.id
  const r = usePipelines((s) => s.reads[pid])
  const api = usePipelines((s) => s.api)
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  const map = useAgentic((s) => s.maps[pid])
  const [editing, setEditing] = useState(false)
  const [allInv, setAllInv] = useState(false)
  const [add, setAdd] = useState('')

  // Si legge all'apertura (e con «Rileggi»), non a ogni render.
  useEffect(() => {
    if (api && !usePipelines.getState().reads[pid]) void usePipelines.getState().read(pid)
  }, [api, pid])

  const st = usePipelines.getState()
  const draft = r?.draft ?? null
  const reading = !r || r.status === 'reading' || r.status === 'asking'
  const inv = r?.proposal ? (allInv ? r.proposal.inventory : r.proposal.inventory.slice(0, 6)) : []
  const inDraft = draft ? agentsIn(draft) : []
  const addable = (r?.proposal?.inventory ?? []).filter((a) => a.kind === 'agent' && !inDraft.includes(a.id))
  const commands = draft ? draft.nodes.flatMap((n) => (n.kind === 'gate' && n.schema === 'COMMAND' && n.command ? [n.command] : [])) : []
  const valid = !!draft && (r?.issues.length ?? 1) === 0
  const toAgent = (path: string) => useAgentic.getState().go(pid, { type: 'agent', path })
  const accept = async () => {
    const id = await usePipelines.getState().accept(pid)
    if (id) {
      void useAgentic.getState().load(pid)
      useAgentic.getState().go(pid, { type: 'pipeline', id })
    }
  }

  return (
    <div className="flex h-full flex-col" data-testid="read-with-ai">
      <Header place={pid} name={place.name} crumbs={["Leggi con l'AI"]} />
      <Scroll>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-[color-mix(in_oklab,var(--accent)_12%,transparent)]">
            <WandSparkles className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="text-[26px] font-semibold tracking-tight">Leggi con l'AI · {place.name}</h1>
            <p className="mt-1 max-w-[760px] text-[15px] leading-7 text-muted">
              Un turno di agente in sola lettura (Read, Glob, Grep) legge le istruzioni e gli agenti di questa cartella, fa l'inventario e propone come potrebbero cooperare. Niente viene scritto finché non
              accetti; gli id che ci sono restano quelli.
            </p>
          </div>
          <button type="button" disabled={reading} onClick={() => void st.read(pid)} className={pill}>
            Rileggi
          </button>
        </div>

        <Block title={reading ? (r?.status === 'asking' ? `Letti ${r.files.length} file · l'agente propone…` : `Sto leggendo… ${r?.files.length ?? 0}/${r?.total ?? '…'}`) : `Letti ${r?.files.length ?? 0} file`}>
          {r && r.files.length === 0 && !reading ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Niente da leggere: in questa cartella non ci sono istruzioni né agenti.</p>
          ) : (
            <pre data-testid="read-files" className="max-h-[180px] overflow-y-auto rounded-2xl bg-hover px-4 py-3 font-mono text-[12px] leading-6 text-muted">
              {(r?.files ?? []).map((f, i) => (
                <span key={i} className="fade-in block">
                  <span className="text-[var(--run)]">✓</span> {f}
                </span>
              ))}
              {reading && <span className="pulse-soft block">…</span>}
            </pre>
          )}
        </Block>

        {r?.status === 'error' && (
          <p role="alert" className="mt-4 rounded-2xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
            {r.error}
          </p>
        )}

        {r?.status === 'done' && r.proposal && (
          <div className="view-enter">
            <Block title={`Inventario · ${r.proposal.inventory.length}`} hint="Dalla mappa del sistema agentico: chi c'è, cosa fa, con quali strumenti.">
              {r.proposal.inventory.length === 0 ? (
                <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Inventario vuoto.</p>
              ) : (
                <>
                  <ul data-testid="inventory" className="grid gap-2.5 md:grid-cols-2 xl:grid-cols-3">
                    {inv.map((x) => (
                      <li key={`${x.kind}:${x.id}`} className="item-enter rounded-2xl border border-line bg-panel px-4 py-3">
                        {x.kind === 'agent' ? (
                          <button type="button" onClick={() => toAgent(x.path)} className="font-mono text-[13.5px] font-medium hover:underline">
                            {x.name}
                          </button>
                        ) : (
                          <span className="font-mono text-[13.5px] font-medium">{x.name}</span>
                        )}
                        <span className="ml-2 rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">{x.kind}</span>
                        {x.kind === 'agent' && (
                          <span data-testid="origin-badge" className="ml-1 rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">
                            {originTag(x.origin, x.location, marketOf(x.plugin))}
                          </span>
                        )}
                        <p className={`truncate ${mono} text-[11px]`}>{x.plugin ? `plugin ${x.plugin}` : x.path}</p>
                        <p className="mt-1.5 line-clamp-3 text-[12.5px] leading-5">{x.description || '—'}</p>
                        {x.tools.length > 0 && <p className={`mt-1 truncate ${mono}`}>{x.tools.join(', ')}</p>}
                      </li>
                    ))}
                  </ul>
                  {r.proposal.inventory.length > 6 && (
                    <button type="button" onClick={() => setAllInv((v) => !v)} className={`${pill} mt-2`}>
                      {allInv ? 'Meno' : `Tutti e ${r.proposal.inventory.length}`}
                    </button>
                  )}
                </>
              )}
            </Block>

            {!draft ? (
              <Block title="Pipeline proposta">
                <div className="rounded-3xl border border-dashed border-line p-5">
                  <p className="text-[15px] font-medium">{r.proposal.pipeline ? 'Proposta scartata' : 'Nessuna proposta'}</p>
                  <p className="mt-1 max-w-[640px] text-[14px] leading-6 text-muted">{r.proposal.note || (r.proposal.issues[0]?.message ?? 'Niente da proporre.')}</p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    {r.proposal.pipeline && (
                      <button type="button" onClick={() => void st.setDraft(pid, r.proposal!.pipeline)} className={pill}>
                        Riprendi la proposta
                      </button>
                    )}
                    <button type="button" onClick={() => useAgentic.getState().go(pid, { type: 'map' })} className={pill}>
                      Torna alla mappa
                    </button>
                  </div>
                </div>
              </Block>
            ) : (
              <Block
                title="Pipeline proposta"
                action={
                  r.accepted === draft.id ? (
                    <button type="button" onClick={() => useAgentic.getState().go(pid, { type: 'pipeline', id: draft.id })} className={pillSolid}>
                      Già accettata · Apri
                    </button>
                  ) : (
                    <span className="flex items-center gap-1.5">
                      <button type="button" onClick={() => st.discard(pid)} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                        <X className="size-3.5" aria-hidden /> Scarta
                      </button>
                      <button type="button" onClick={() => setEditing((v) => !v)} aria-pressed={editing} className={`${pill} ${editing ? '!bg-active !text-fg' : ''}`}>
                        <Pencil className="size-3.5" aria-hidden /> {editing ? 'Fatto' : 'Modifica'}
                      </button>
                      <ConfirmButton
                        label={
                          <>
                            <Check className="size-3.5" aria-hidden /> Accetta
                          </>
                        }
                        question={
                          commands.length > 0
                            ? `Accetti una pipeline che eseguirà ${commands.length === 1 ? 'un comando' : 'comandi'}: ${commands.join(' · ')}?`
                            : r.proposal.updates
                              ? `Sostituisce la pipeline «${r.proposal.updates}». Accetti?`
                              : 'Accetti?'
                        }
                        confirmLabel="Accetta"
                        needsConfirm={commands.length > 0 || !!r.proposal.updates}
                        disabled={!valid || r.saving}
                        onConfirm={() => void accept()}
                        className={pillSolid}
                      />
                    </span>
                  )
                }
              >
                <div data-testid="proposal" data-valid={valid} className="rounded-3xl border border-[color-mix(in_oklab,var(--accent)_30%,transparent)] bg-[color-mix(in_oklab,var(--accent)_4%,var(--bg))] p-4">
                  {r.proposal.note && <p className="mb-2 text-[13.5px] text-muted">{r.proposal.note}</p>}
                  {editing ? (
                    <input
                      value={draft.name}
                      onChange={(e) => void st.setDraft(pid, { ...draft, name: e.target.value })}
                      aria-label="Nome della pipeline"
                      className="w-full max-w-[560px] rounded-xl border border-line bg-panel px-3 py-1.5 text-[18px] font-semibold tracking-tight outline-none focus-visible:border-[var(--ring)]"
                    />
                  ) : (
                    <h2 className="text-[18px] font-semibold tracking-tight">{draft.name}</h2>
                  )}
                  {draft.goal && <p className="mt-0.5 text-[14px] text-muted">{draft.goal}</p>}
                  <p className={`${mono} mt-0.5 text-[11px]`}>
                    .cortex/pipelines/{draft.id}/pipeline.json{r.proposal.updates ? ' · aggiorna quella che c\'è' : ' · nuova'} · {draft.nodes.filter((n) => n.kind === 'step').length} passi ·{' '}
                    {draft.nodes.filter((n) => n.kind === 'gate').length} cancelli · {draft.edges.filter((e) => e.kind === 'challenge').length} sfide
                  </p>
                  <div className="mt-3">
                    <Board
                      p={draft}
                      states={{}}
                      agents={r.proposal.inventory.filter((x) => x.kind === 'agent').map((x) => x.id)}
                      origins={Object.fromEntries(r.proposal.inventory.filter((x) => x.kind === 'agent' && (x.origin !== 'repo' || x.location !== 'local')).map((x) => [x.id, originTag(x.origin, x.location, marketOf(x.plugin))]))}
                    />
                  </div>
                  {r.issues.length > 0 ? (
                    <div role="alert" data-testid="proposal-issues" className="mt-3 rounded-2xl border border-[var(--del-fg)] bg-[var(--del-bg)] px-3 py-2 text-[13px] text-[var(--del-fg)]">
                      <p className="font-medium">Non si può accettare finché non è valida:</p>
                      <ul className="mt-1 list-disc pl-5">
                        {r.issues.map((i, n) => (
                          <li key={n}>
                            {i.node && <span className="font-mono">{i.node}: </span>}
                            {i.message}
                          </li>
                        ))}
                      </ul>
                    </div>
                  ) : (
                    <p className="mt-2 inline-flex items-center gap-1.5 text-[12.5px] text-[var(--add-fg)]">
                      <Check className="size-3.5" aria-hidden /> Validata da Cortex: grafo senza giri, cancelli con proprietario, agenti che esistono.
                    </p>
                  )}
                  {r.error && (
                    <p role="alert" className="mt-2 text-[13px] text-[var(--del-fg)]">
                      {r.error}
                    </p>
                  )}
                  {r.proposal.renamed.length > 0 && (
                    <p className={`mt-2 ${mono}`} title="Gli id proposti dall'AI sono stati riportati a quelli che esistono già.">
                      id tenuti: {r.proposal.renamed.map(([a, b]) => `${a} → ${b}`).join(' · ')}
                    </p>
                  )}
                  {editing && (
                    <div className="fade-in mt-3 rounded-2xl border border-line bg-panel p-3">
                      <p className="text-[12.5px] text-muted">Togli un passo (le consegne si ricuciono) o aggiungine uno in coda. Solo in memoria: ogni modifica passa di nuovo dalla validazione.</p>
                      <ul className="mt-2 flex flex-wrap gap-1.5">
                        {orderOf(draft).map((n) => (
                          <li key={n.id} className="inline-flex items-center gap-1 rounded-full border border-line py-0.5 pr-1 pl-2.5 text-[12.5px]">
                            <span className={n.kind === 'step' ? 'font-mono' : ''}>{nodeName(n, bots)}</span>
                            <button
                              type="button"
                              disabled={draft.nodes.length <= 1}
                              onClick={() => void st.setDraft(pid, withoutNode(draft, n.id))}
                              aria-label={`Togli ${nodeName(n, bots)}`}
                              className="grid size-5 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-[var(--del-bg)] hover:text-[var(--del-fg)] disabled:opacity-30"
                            >
                              <Trash2 className="size-3" aria-hidden />
                            </button>
                          </li>
                        ))}
                      </ul>
                      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                        <select value={add} onChange={(e) => setAdd(e.target.value)} aria-label="Agente da aggiungere" className="rounded-full border border-line bg-bg px-3 py-1 text-[13px]">
                          <option value="">Aggiungi un passo…</option>
                          {addable.map((a) => (
                            <option key={a.id} value={a.id}>
                              {a.name}
                            </option>
                          ))}
                        </select>
                        <button
                          type="button"
                          disabled={!add}
                          onClick={() => {
                            const a = addable.find((x) => x.id === add)
                            if (a) void st.setDraft(pid, withStep(draft, a.id, a.description))
                            setAdd('')
                          }}
                          className={pill}
                        >
                          <Plus className="size-3.5" aria-hidden /> Aggiungi in coda
                        </button>
                        <span className="flex-1" />
                        <button type="button" onClick={() => void st.setDraft(pid, r.proposal!.pipeline)} className={pill}>
                          Ripristina la proposta
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </Block>
            )}

            {r.proposal.weaknesses.length > 0 && (
              <Block title={`Debolezze trovate · ${r.proposal.weaknesses.length}`}>
                <ul data-testid="weaknesses" className="space-y-1.5 rounded-3xl border border-line bg-panel p-4">
                  {r.proposal.weaknesses.map((w, i) => (
                    <li key={i} className="flex items-start gap-2 text-[13.5px] leading-6">
                      <CircleAlert className="mt-1 size-3.5 shrink-0 text-[var(--del-fg)]" aria-hidden />
                      {w}
                    </li>
                  ))}
                </ul>
              </Block>
            )}

            <p className="mt-6 flex items-center gap-1.5 text-[12.5px] text-muted">
              <ScrollText className="size-3.5" aria-hidden /> Letto da {map ? 'mappa del sistema agentico' : 'cartella'} · un turno di Claude Code in sola lettura, nella cartella del progetto.
            </p>
          </div>
        )}
      </Scroll>
    </div>
  )
}
