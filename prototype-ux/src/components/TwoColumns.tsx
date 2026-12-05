import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { Bell, Bot as BotIcon, FolderTree, LayoutGrid, PanelLeftClose, PanelLeftOpen, Pause, Plus, Search, Settings, SquareTerminal } from 'lucide-react'
import * as D from '../data'
import { lastChatOf, loudness, projectOf, useRailBots, useSelection, useStore } from '../store'
import { modeOf } from '../bots'
import { BOT_ICONS, BotGlyph } from './Bots'
import { BotAgentsTab, ProjectQueue, SettingsLink, useBot } from './BotSpace'
import { FileTree, useSpaceName } from './Files'
import { ChatList, Group, JobList, SettingsPanel } from './Sidebar'
import { AccessCheck, RunningDot, Segmented } from './ui'

/*
 * Layout «due colonne»: una barra stretta (Attenzioni, progetti, bot, Impostazioni) e una barra
 * contestuale a ciò che è scelto, richiudibile con ⌘B. Un bot si apre come un progetto: stessa barra 2.
 */

const initials = (name: string) => name.charAt(0).toUpperCase() + (name.charAt(1) ?? '')

/* ---------- Barra 1: stretta ---------- */

export function Rail() {
  const s = useStore()
  const sel = useSelection()
  const n = s.loudCount
  const [settings, setSettings] = useState(false)
  const { list, busy, calling } = useRailBots()

  return (
    <aside aria-label="Navigazione" className="relative flex w-[76px] shrink-0 flex-col items-center border-r border-line bg-side">
      <nav className="flex min-h-0 w-full flex-1 flex-col items-center gap-1 overflow-y-auto pt-4 pb-3">
        <RailButton
          label="Attenzioni"
          short="Attenzioni"
          active={sel.kind === 'attention'}
          onClick={() => s.go({ kind: 'attention' })}
          badge={
            n > 0 && (
              <span
                key={n}
                className="badge-pop absolute -top-1 -right-1.5 min-w-5 rounded-full bg-accent px-1.5 py-px text-center text-[11px] font-semibold text-on-accent tabular-nums ring-2 ring-[var(--side)]"
              >
                {n}
                <span className="sr-only"> da vedere</span>
              </span>
            )
          }
        >
          <Bell className="size-[18px]" aria-hidden />
        </RailButton>

        <RailDivider label="Progetti" />
        {s.projects.map((p) => {
          const running = s.jobs.some((j) => j.project === p.id && j.status === 'running')
          const waiting = s.attentions.some((a) => a.project === p.id && loudness(a, s.bots) === 'loud')
          const here = sel.kind === 'project' && sel.id === p.id
          return (
            <RailButton
              key={p.id}
              label={p.name}
              short={p.name}
              active={here}
              // Come Slack: un clic riprende l'ultima chat del progetto; se ci sei già, riapre la barra.
              onClick={() => (here ? s.toggleSide2(true) : s.openProject(p.id))}
              badge={
                running ? (
                  <span className="absolute -top-0.5 -right-0.5 rounded-full ring-2 ring-[var(--side)]">
                    <RunningDot label={`In ${p.name} qualcosa è in corso`} />
                  </span>
                ) : waiting ? (
                  <span className="absolute -top-0.5 -right-0.5 size-2 rounded-full bg-accent ring-2 ring-[var(--side)]">
                    <span className="sr-only">ha qualcosa per te</span>
                  </span>
                ) : null
              }
            >
              <span className="text-[14px] font-semibold tracking-tight">{initials(p.name)}</span>
            </RailButton>
          )
        })}
        <button
          type="button"
          onClick={s.addProject}
          title="Nuovo progetto (nessun bot può agirci finché non lo spunti)"
          aria-label="Nuovo progetto"
          className="mt-0.5 grid size-10 place-items-center rounded-2xl border border-dashed border-line text-muted transition-colors duration-150 hover:border-transparent hover:bg-hover hover:text-fg"
        >
          <Plus className="size-4" aria-hidden />
        </button>

        <RailDivider label="Bot" />
        {list.map((b) => {
          const active = sel.kind === 'bot' && sel.id === b.id
          const why = b.pinned ? 'fissato' : busy.has(b.id) ? 'al lavoro' : calling.has(b.id) ? 'ti cerca' : 'aperto adesso'
          return (
            <RailButton
              key={b.id}
              round
              label={`${b.name} · ${b.paused ? 'in pausa' : why}`}
              short={b.name}
              active={active}
              onClick={() => (active ? s.toggleSide2(true) : s.openBot(b.id))}
              badge={
                <>
                  {busy.has(b.id) ? (
                    <span className="fade-in absolute -top-0.5 -right-0.5 rounded-full ring-2 ring-[var(--side)]">
                      <RunningDot label={`${b.name} è al lavoro`} />
                    </span>
                  ) : (
                    calling.has(b.id) && (
                      <span className="fade-in absolute -top-0.5 -right-0.5 size-2 rounded-full bg-accent ring-2 ring-[var(--side)]">
                        <span className="sr-only">ha qualcosa per te</span>
                      </span>
                    )
                  )}
                  {b.paused && (
                    <span className="fade-in absolute -right-1 -bottom-1 grid size-4 place-items-center rounded-full bg-panel text-muted ring-2 ring-[var(--side)]">
                      <Pause className="size-2.5 fill-current" aria-hidden />
                      <span className="sr-only">in pausa</span>
                    </span>
                  )}
                </>
              }
            >
              {active ? <RailIcon icon={b.icon} /> : <BotGlyph bare icon={b.icon} color={b.color} className={b.paused || b.archived ? 'opacity-45' : ''} />}
            </RailButton>
          )
        })}
        <RailButton
          round
          label={`Tutti i bot: ${s.bots.length}, con ricerca e filtri`}
          short={`Tutti (${s.bots.length})`}
          active={sel.kind === 'bots'}
          onClick={() => s.go({ kind: 'bots' })}
        >
          <LayoutGrid className="size-[17px]" aria-hidden />
        </RailButton>
        <button
          type="button"
          onClick={() => s.openNewBot(true)}
          title="Nuovo bot: da un modello o descritto a parole. Crea la sua cartella."
          className="group mt-0.5 flex w-full flex-col items-center gap-1 px-1.5 py-1"
        >
          <span className="grid size-10 place-items-center rounded-full border border-dashed border-line text-muted transition-colors duration-150 group-hover:border-transparent group-hover:bg-hover group-hover:text-fg">
            <Plus className="size-4" aria-hidden />
          </span>
          <span className="text-[10.5px] leading-tight text-muted group-hover:text-fg">Nuovo bot</span>
        </button>
      </nav>

      <div className="flex w-full flex-col items-center gap-1 border-t border-line pt-3 pb-4">
        <button
          type="button"
          onClick={() => s.toggleSide2()}
          disabled={sel.kind === 'attention' || sel.kind === 'bots'}
          title={`${s.side2Open ? 'Chiudi' : 'Apri'} la barra laterale (⌘B)`}
          aria-label={`${s.side2Open ? 'Chiudi' : 'Apri'} la barra laterale`}
          aria-keyshortcuts="Meta+B Control+B"
          className="grid size-10 place-items-center rounded-2xl text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:opacity-35"
        >
          {s.side2Open ? <PanelLeftClose className="size-[18px]" aria-hidden /> : <PanelLeftOpen className="size-[18px]" aria-hidden />}
        </button>
        <button
          type="button"
          onClick={() => setSettings((o) => !o)}
          aria-expanded={settings}
          aria-haspopup="dialog"
          title="Impostazioni"
          className={`grid size-10 place-items-center rounded-2xl transition-colors duration-150 ${
            settings ? 'bg-active text-fg' : 'text-muted hover:bg-hover hover:text-fg'
          }`}
        >
          <Settings className="size-[18px]" aria-hidden />
          <span className="sr-only">Impostazioni</span>
        </button>
      </div>
      {settings && <SettingsPopover onClose={() => setSettings(false)} />}
    </aside>
  )
}

/** Sul bot scelto l'icona prende il colore del riquadro d'accento. */
function RailIcon({ icon }: { icon: string }) {
  const Icon = BOT_ICONS[icon] ?? BotIcon
  return <Icon className="size-[18px]" aria-hidden />
}

function RailDivider({ label }: { label: string }) {
  return (
    <div className="mt-3 mb-1 w-full px-3" role="separator" aria-label={label}>
      <div className="h-px bg-line" />
      <p className="mt-1.5 text-center text-[9.5px] font-semibold tracking-[0.12em] text-muted/80 uppercase" aria-hidden>
        {label}
      </p>
    </div>
  )
}

function RailButton({
  label,
  short,
  active,
  onClick,
  badge,
  round,
  children,
}: {
  label: string
  short: string
  active: boolean
  onClick(): void
  badge?: ReactNode
  /** I bot sono rotondi, i progetti quadrati. */
  round?: boolean
  children: ReactNode
}) {
  return (
    <button
      type="button"
      title={label}
      aria-current={active ? 'page' : undefined}
      onClick={onClick}
      className="group relative flex w-full flex-col items-center gap-1 px-1.5 py-1"
    >
      {/* La lineetta a sinistra dice dove sei, come nelle barre di Slack e Discord. */}
      <span
        aria-hidden
        className={`absolute top-1/2 left-0 w-1 -translate-y-1/2 rounded-r-full bg-fg transition-[height,opacity] duration-200 ${
          active ? 'h-7 opacity-100' : 'h-2 opacity-0 group-hover:opacity-40'
        }`}
      />
      <span
        className={`relative grid size-10 place-items-center transition-[background-color,color,border-radius] duration-200 ${
          round
            ? `rounded-full ${active ? 'bg-accent text-on-accent' : 'bg-hover text-fg group-hover:bg-active'}`
            : active
              ? 'rounded-xl bg-accent text-on-accent'
              : 'rounded-2xl bg-hover text-fg group-hover:rounded-xl group-hover:bg-active'
        }`}
      >
        {children}
        {badge}
      </span>
      <span className={`max-w-full truncate text-[10.5px] leading-tight ${active ? 'font-medium text-fg' : 'text-muted'}`}>{short}</span>
    </button>
  )
}

function useDismiss(ref: RefObject<HTMLDivElement | null>, onClose: () => void) {
  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const t = e.target as HTMLElement
      if (!ref.current?.contains(t) && !t.closest('[aria-haspopup="dialog"]')) onClose()
    }
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [ref, onClose])
}

function SettingsPopover({ onClose }: { onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null)
  useDismiss(ref, onClose)
  return (
    <div
      ref={ref}
      role="dialog"
      aria-label="Impostazioni"
      className="palette-enter absolute bottom-4 left-full z-40 ml-2 w-[340px] rounded-2xl border border-line bg-panel p-5 shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
    >
      <h2 className="mb-4 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Impostazioni</h2>
      <SettingsPanel />
      <p className="mt-4 text-[12px] leading-5 text-muted">⌘B apre e chiude la seconda barra. Tutto resta solo in memoria.</p>
    </div>
  )
}

/* ---------- Barra 2: contestuale ---------- */

type SpaceTab = 'files' | 'agents' | 'chat'

export function Side2() {
  const s = useStore()
  const sel = useSelection()
  // Le Attenzioni e «Tutti i bot» non hanno una seconda barra: la lista sta nel riquadro principale.
  const open = s.side2Open && (sel.kind === 'project' || sel.kind === 'bot')
  return (
    <div
      inert={!open}
      className={`shrink-0 overflow-hidden border-line bg-side transition-[width] duration-200 ease-out ${open ? 'w-[280px] border-r' : 'w-0'}`}
    >
      <aside aria-label="Barra contestuale" className={`flex h-full w-[280px] flex-col transition-opacity duration-150 ${open ? 'opacity-100' : 'opacity-0'}`}>
        {sel.kind === 'project' && <SpaceSide key={sel.id} id={sel.id} />}
        {sel.kind === 'bot' && <SpaceSide key={D.botKey(sel.id)} id={D.botKey(sel.id)} />}
      </aside>
    </div>
  )
}

function SideHeader({ title, sub, trailing }: { title: string; sub?: string; trailing?: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-2 px-5 pt-5 pb-3">
      <div className="min-w-0">
        <h2 className="truncate text-[16px] font-semibold tracking-tight">{title}</h2>
        {sub && <p className="truncate text-[12.5px] text-muted">{sub}</p>}
      </div>
      {trailing}
    </div>
  )
}

/** La scheda che corrisponde a ciò che si vede nel riquadro principale. */
function naturalTab(v: D.View): SpaceTab {
  if (v.kind === 'files' || v.kind === 'file') return 'files'
  if (v.kind === 'job' || v.kind === 'terminal') return 'agents'
  return 'chat'
}

/**
 * La barra 2 di un progetto e quella di un bot sono la stessa: File, Agenti, Chat.
 * Cambia solo il fondo: i bot abilitati (progetto) o i progetti abilitati e le Impostazioni (bot).
 */
function SpaceSide({ id }: { id: string }) {
  const s = useStore()
  const bot = useBot(id)
  const name = useSpaceName(id)
  const natural = naturalTab(s.view)
  const [tab, setTab] = useState<SpaceTab>(natural)
  useEffect(() => setTab(natural), [natural])
  const running = s.jobs.filter((j) => (bot ? j.botId === bot.id : j.project === id) && j.status === 'running').length
  const noteCount = s.notes.filter((n) => n.project === id).length
  const waitsInChat = s.attentions.some((a) => a.target.kind === 'chat' && s.chats.find((c) => c.id === (a.target as { chatId: string }).chatId)?.project === id)

  return (
    <>
      <SideHeader
        title={name}
        sub={
          bot
            ? `${bot.group} · ${bot.archived ? 'archiviato' : bot.paused ? 'in pausa' : running ? 'al lavoro' : modeOf(bot.mode).short}`
            : running
              ? `${running} ${running === 1 ? 'agente in esecuzione' : 'agenti in esecuzione'}`
              : 'progetto'
        }
        trailing={
          bot ? (
            <BotGlyph icon={bot.icon} color={bot.color} size="sm" round />
          ) : (
            running > 0 && (
              <span className="mt-2">
                <RunningDot label="in esecuzione" />
              </span>
            )
          )
        }
      />
      <div className="px-4 pb-2">
        <Segmented<SpaceTab>
          label={bot ? 'Sezione del bot' : 'Sezione del progetto'}
          size="sm"
          value={tab}
          onChange={setTab}
          options={[
            { value: 'files', label: 'File' },
            { value: 'agents', label: running ? `Agenti · ${running}` : 'Agenti' },
            { value: 'chat', label: waitsInChat ? 'Chat •' : 'Chat' },
          ]}
        />
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-3 pt-2 pb-4">
        <div key={tab} className="fade-in">
          {tab === 'files' && (
            <>
              <div className="px-1">
                <FileTree project={id} compact />
              </div>
              <button
                type="button"
                onClick={() => s.go({ kind: 'files', project: id })}
                className="mt-3 flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
              >
                <FolderTree className="size-3.5" aria-hidden />
                <span className="flex-1">Vista File a tutta larghezza</span>
                {!bot && noteCount > 0 && <span className="tabular-nums">{noteCount} note</span>}
              </button>
            </>
          )}
          {tab === 'agents' && (bot ? <BotAgentsTab bot={bot} /> : <AgentsTab id={id} />)}
          {tab === 'chat' && (
            <ul>
              <ChatList id={id} />
            </ul>
          )}
        </div>
      </div>

      {bot ? <BotProjects bot={bot} /> : <ProjectBots id={id} />}
    </>
  )
}

function AgentsTab({ id }: { id: string }) {
  const s = useStore()
  const jobs = s.jobs.filter((j) => j.project === id)
  const running = jobs.filter((j) => j.status === 'running')
  const termActive =
    (s.view.kind === 'terminal' && s.view.project === id) ||
    (s.view.kind === 'chat' && s.view.tab === 'terminal' && projectOf(s.view, s.chats, s.jobs) === id)
  // Il terminale segue l'impostazione: voce a sé, o scheda Terminale dell'ultima chat.
  const openTerminal = () => {
    if (s.terminalMode === 'sidebar') return s.go({ kind: 'terminal', project: id })
    const c = lastChatOf(s.chats, id)
    if (c) s.go({ kind: 'chat', chatId: c.id, tab: 'terminal' })
  }
  return (
    <>
      <ProjectQueue project={id} />
      <Group label="In esecuzione">
        {running.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Nessun agente al lavoro.</li>}
        {running.map((j) => (
          <li key={j.id}>
            <button
              type="button"
              onClick={() => s.go({ kind: 'job', jobId: j.id })}
              className="flex w-full items-start gap-2.5 rounded-lg px-3 py-2 text-left transition-colors duration-150 hover:bg-hover"
            >
              <span className="mt-1.5">
                <RunningDot label="in esecuzione" />
              </span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[14px]">{j.title}</span>
                <span className="block text-[12px] text-muted">
                  {j.by ? `agente di ${j.by}` : 'agente'} · {j.steps?.find((st) => !st.done)?.label ?? 'in corso'}
                </span>
              </span>
            </button>
          </li>
        ))}
      </Group>
      <Group label="Terminali">
        <li>
          <button
            type="button"
            aria-current={termActive ? 'page' : undefined}
            onClick={openTerminal}
            className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${
              termActive ? 'bg-active font-medium' : 'hover:bg-hover'
            }`}
          >
            <SquareTerminal className="size-3.5 text-muted" aria-hidden />
            <span className="flex-1">zsh</span>
            <span className="text-[12px] font-normal text-muted">{s.terminalMode === 'tab' ? 'nella chat' : 'pronto'}</span>
          </button>
        </li>
      </Group>
      <Group label="Lavori">
        {jobs.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Ancora nessun lavoro.</li>}
        <JobList id={id} />
      </Group>
    </>
  )
}

/**
 * Lato progetto delle caselle: solo i bot abilitati qui, non tutti e 50. Stesso stato della barra del bot.
 * Un bot spento resta in lista finché non cambi progetto, così si può rispuntare.
 */
function ProjectBots({ id }: { id: string }) {
  const s = useStore()
  const [open, setOpen] = useState(true)
  const enabledNow = s.bots.filter((b) => b.enabled[id] && !b.archived).map((b) => b.id)
  const [seen, setSeen] = useState<string[]>(enabledNow)
  const enabledKey = enabledNow.join(',')
  useEffect(() => setSeen((prev) => [...new Set([...prev, ...enabledKey.split(',').filter(Boolean)])]), [enabledKey])
  const list = s.bots.filter((b) => seen.includes(b.id) && !b.archived)
  const on = list.filter((b) => b.enabled[id]).length
  const [adding, setAdding] = useState(false)
  const [q, setQ] = useState('')
  const needle = q.trim().toLowerCase()
  const candidates = adding
    ? s.bots.filter((b) => !b.archived && !b.enabled[id] && (!needle || b.name.toLowerCase().includes(needle))).slice(0, 6)
    : []
  return (
    <section aria-label="Bot su questo progetto" className="border-t border-line px-3 pt-2 pb-3">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="flex w-full items-baseline justify-between rounded-lg px-3 py-1.5 text-left transition-colors duration-150 hover:bg-hover"
      >
        <h3 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Bot abilitati</h3>
        <span className="text-[12px] text-muted tabular-nums">
          {on} di {s.bots.length} possono agire
        </span>
      </button>
      {open && (
        <div className="fade-in">
          <ul className="max-h-48 overflow-y-auto">
            {list.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Nessun bot può agire qui. Gli altri guardano soltanto.</li>}
            {list.map((b) => (
              <li key={b.id}>
                <AccessCheck botId={b.id} project={id} label={b.name} />
              </li>
            ))}
          </ul>
          {adding ? (
            <div className="mt-1 px-1">
              <label className="flex items-center gap-2 rounded-full border border-line bg-panel px-3 py-1.5">
                <Search className="size-3.5 text-muted" aria-hidden />
                <input
                  autoFocus
                  value={q}
                  onChange={(e) => setQ(e.target.value)}
                  onKeyDown={(e) => e.key === 'Escape' && (setAdding(false), setQ(''))}
                  placeholder="Abilita un bot…"
                  aria-label="Cerca un bot da abilitare su questo progetto"
                  className="min-w-0 flex-1 bg-transparent text-[13.5px] focus:outline-none"
                />
              </label>
              <ul className="mt-1">
                {candidates.map((b) => (
                  <li key={b.id}>
                    <button
                      type="button"
                      onClick={() => {
                        s.toggleBotProject(b.id, id, true)
                        setAdding(false)
                        setQ('')
                      }}
                      className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[13.5px] transition-colors duration-150 hover:bg-hover"
                    >
                      <BotGlyph bare icon={b.icon} color={b.color} className="!size-3.5" />
                      <span className="min-w-0 flex-1 truncate">{b.name}</span>
                      <span className="text-[11.5px] text-muted">{b.group}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setAdding(true)}
              className="mt-1 flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
            >
              <Plus className="size-3.5" aria-hidden /> Abilita un altro bot
            </button>
          )}
        </div>
      )}
    </section>
  )
}

/** Lato bot delle caselle, e la voce che apre il modulo Impostazioni bot. */
function BotProjects({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const on = s.projects.filter((p) => bot.enabled[p.id]).length
  return (
    <section aria-label="Progetti abilitati" className="border-t border-line px-3 pt-3 pb-3">
      <div className="flex items-baseline justify-between px-3 pb-1">
        <h3 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Progetti abilitati</h3>
        <span className="text-[12px] text-muted tabular-nums">
          {on} di {s.projects.length}
        </span>
      </div>
      <ul className="max-h-40 overflow-y-auto">
        {s.projects.map((p) => (
          <li key={p.id}>
            <AccessCheck botId={bot.id} project={p.id} label={p.name} />
          </li>
        ))}
      </ul>
      <div className="mt-1 border-t border-line pt-1">
        <SettingsLink bot={bot} />
      </div>
    </section>
  )
}
