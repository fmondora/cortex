import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import {
  Activity,
  Archive,
  Bell,
  Bot as BotIcon,
  FolderTree,
  MessageCircle,
  PanelLeftClose,
  PanelLeftOpen,
  Pause,
  Plus,
  Settings,
  SquareTerminal,
  UserRound,
} from 'lucide-react'
import * as D from '../data'
import { lastChatOf, projectOf, useStore } from '../store'
import { modeOf } from '../bots'
import { ArchivedBotsList, BOT_ICONS, BotGlyph } from './Bots'
import { FileTree } from './Files'
import { ChatList, Group, JobList, SettingsPanel } from './Sidebar'
import { AccessCheck, RunningDot, Segmented } from './ui'

/*
 * Layout «due colonne»: una barra stretta (Attenzioni, progetti, bot, Impostazioni) e una barra
 * contestuale a ciò che è scelto, richiudibile con ⌘B. Il riquadro principale resta una cosa sola.
 */

type Selection = { kind: 'attention' } | { kind: 'project'; id: string } | { kind: 'bot'; id: string }

/** Cosa è scelto nella barra stretta: si deduce dalla vista, così non c'è uno stato in più da tenere allineato. */
export function useSelection(): Selection {
  const s = useStore()
  if (s.view.kind === 'attention') return { kind: 'attention' }
  if (s.view.kind === 'bot') return { kind: 'bot', id: s.view.botId }
  const p = projectOf(s.view, s.chats, s.jobs)
  return p ? { kind: 'project', id: p } : { kind: 'attention' }
}

const initials = (name: string) => name.charAt(0).toUpperCase() + (name.charAt(1) ?? '')

/* ---------- Barra 1: stretta ---------- */

export function Rail() {
  const s = useStore()
  const sel = useSelection()
  const n = s.attentions.length
  const [settings, setSettings] = useState(false)
  const [archived, setArchived] = useState<number | null>(null)
  const archivedCount = s.bots.filter((b) => b.archived).length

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
          const waiting = s.attentions.some((a) => a.project === p.id)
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
        {s.bots
          .filter((b) => !b.archived)
          .map((b) => {
            const waiting = s.attentions.some((a) => a.botId === b.id)
            const active = sel.kind === 'bot' && sel.id === b.id
            return (
              <RailButton
                key={b.id}
                label={b.paused ? `${b.name} · in pausa` : b.name}
                short={b.name}
                active={active}
                onClick={() => (active ? s.toggleSide2(true) : s.go({ kind: 'bot', botId: b.id }))}
                badge={
                  <>
                    {waiting && (
                      <span className="fade-in absolute -top-0.5 -right-0.5 size-2 rounded-full bg-accent ring-2 ring-[var(--side)]">
                        <span className="sr-only">ha qualcosa per te</span>
                      </span>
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
                {active ? <RailIcon icon={b.icon} /> : <BotGlyph bare icon={b.icon} color={b.color} className={b.paused ? 'opacity-45' : ''} />}
              </RailButton>
            )
          })}
        <button
          type="button"
          onClick={() => s.openNewBot(true)}
          title="Nuovo bot: da un modello o descritto a parole"
          className="group mt-0.5 flex w-full flex-col items-center gap-1 px-1.5 py-1"
        >
          <span className="grid size-10 place-items-center rounded-2xl border border-dashed border-line text-muted transition-colors duration-150 group-hover:border-transparent group-hover:bg-hover group-hover:text-fg">
            <Plus className="size-4" aria-hidden />
          </span>
          <span className="text-[10.5px] leading-tight text-muted group-hover:text-fg">Nuovo bot</span>
        </button>
        {archivedCount > 0 && (
          <button
            type="button"
            aria-haspopup="dialog"
            aria-expanded={archived !== null}
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect()
              setArchived((v) => (v === null ? r.top : null))
            }}
            title="Bot archiviati"
            className={`mt-1 flex items-center gap-1 rounded-full px-2 py-1 text-[11px] transition-colors duration-150 ${
              archived !== null ? 'bg-active text-fg' : 'text-muted hover:bg-hover hover:text-fg'
            }`}
          >
            <Archive className="size-3" aria-hidden />
            <span className="tabular-nums">{archivedCount}</span>
            <span className="sr-only">bot archiviati</span>
          </button>
        )}
      </nav>

      <div className="flex w-full flex-col items-center gap-1 border-t border-line pt-3 pb-4">
        <button
          type="button"
          onClick={() => s.toggleSide2()}
          disabled={sel.kind === 'attention'}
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
      {archived !== null && archivedCount > 0 && <ArchivedPopover top={archived} onClose={() => setArchived(null)} />}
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
    <div className="my-2 w-full px-4" role="separator" aria-label={label}>
      <div className="h-px bg-line" />
    </div>
  )
}

function RailButton({
  label,
  short,
  active,
  onClick,
  badge,
  children,
}: {
  label: string
  short: string
  active: boolean
  onClick(): void
  badge?: ReactNode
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
        className={`relative grid size-10 place-items-center rounded-2xl transition-[background-color,color,border-radius] duration-200 ${
          active ? 'rounded-xl bg-accent text-on-accent' : 'bg-hover text-fg group-hover:rounded-xl group-hover:bg-active'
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

/** I bot archiviati, accanto al pulsantino in fondo ai bot della barra stretta. */
function ArchivedPopover({ top, onClose }: { top: number; onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null)
  useDismiss(ref, onClose)
  return (
    <div
      ref={ref}
      role="dialog"
      aria-label="Bot archiviati"
      style={{ top: Math.max(12, Math.min(top - 16, window.innerHeight - 320)) }}
      className="palette-enter fixed left-[84px] z-40 w-[300px] rounded-2xl border border-line bg-panel p-3 shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
    >
      <h2 className="px-2 pt-1 pb-2 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Bot archiviati</h2>
      <ArchivedBotsList onOpen={onClose} />
      <p className="px-2 pt-2 text-[12px] leading-5 text-muted">Non girano e non compaiono nella barra. Le loro caselle restano com'erano.</p>
    </div>
  )
}

function SettingsPopover({ onClose }: { onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null)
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
  }, [onClose])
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

type ProjectTab = 'files' | 'agents' | 'chat'

export function Side2() {
  const s = useStore()
  const sel = useSelection()
  // Le Attenzioni non hanno una seconda barra: la lista sta nel riquadro principale, larga e ariosa.
  const open = s.side2Open && sel.kind !== 'attention'
  return (
    <div
      inert={!open}
      className={`shrink-0 overflow-hidden border-line bg-side transition-[width] duration-200 ease-out ${open ? 'w-[280px] border-r' : 'w-0'}`}
    >
      <aside aria-label="Barra contestuale" className={`flex h-full w-[280px] flex-col transition-opacity duration-150 ${open ? 'opacity-100' : 'opacity-0'}`}>
        {sel.kind === 'project' && <ProjectSide key={sel.id} id={sel.id} />}
        {sel.kind === 'bot' && <BotSide key={sel.id} id={sel.id} />}
      </aside>
    </div>
  )
}

function SideHeader({ title, sub, trailing }: { title: string; sub?: string; trailing?: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-2 px-5 pt-5 pb-3">
      <div className="min-w-0">
        <h2 className="truncate text-[16px] font-semibold tracking-tight">{title}</h2>
        {sub && <p className="text-[12.5px] text-muted">{sub}</p>}
      </div>
      {trailing}
    </div>
  )
}

/** La scheda che corrisponde a ciò che si vede nel riquadro principale. */
function naturalTab(v: D.View): ProjectTab {
  if (v.kind === 'files' || v.kind === 'file') return 'files'
  if (v.kind === 'job' || v.kind === 'terminal') return 'agents'
  return 'chat'
}

function ProjectSide({ id }: { id: string }) {
  const s = useStore()
  const project = s.projects.find((p) => p.id === id)
  const natural = naturalTab(s.view)
  const [tab, setTab] = useState<ProjectTab>(natural)
  useEffect(() => setTab(natural), [natural])
  const running = s.jobs.filter((j) => j.project === id && j.status === 'running').length
  const noteCount = s.notes.filter((n) => n.project === id).length

  return (
    <>
      <SideHeader
        title={project?.name ?? id}
        sub={running ? `${running} ${running === 1 ? 'agente in esecuzione' : 'agenti in esecuzione'}` : 'progetto'}
        trailing={running > 0 && <span className="mt-2"><RunningDot label="in esecuzione" /></span>}
      />
      <div className="px-4 pb-2">
        <Segmented<ProjectTab>
          label="Sezione del progetto"
          size="sm"
          value={tab}
          onChange={setTab}
          options={[
            { value: 'files', label: 'File' },
            { value: 'agents', label: 'Agenti' },
            { value: 'chat', label: 'Chat' },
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
                {noteCount > 0 && <span className="tabular-nums">{noteCount} note</span>}
              </button>
            </>
          )}
          {tab === 'agents' && <AgentsTab id={id} />}
          {tab === 'chat' && (
            <ul>
              <ChatList id={id} />
            </ul>
          )}
        </div>
      </div>

      <ProjectBots id={id} />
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

/** Lato progetto delle caselle: quali bot possono agire qui. Stesso stato della barra del bot. */
function ProjectBots({ id }: { id: string }) {
  const s = useStore()
  const bots = s.bots.filter((b) => !b.archived)
  const on = bots.filter((b) => b.enabled[id]).length
  return (
    <section aria-label="Bot su questo progetto" className="border-t border-line px-3 pt-3 pb-4">
      <div className="flex items-baseline justify-between px-3 pb-1">
        <h3 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Bot</h3>
        <span className="text-[12px] text-muted tabular-nums">
          {on} di {bots.length} possono agire
        </span>
      </div>
      <ul>
        {bots.map((b) => (
          <li key={b.id}>
            <AccessCheck botId={b.id} project={id} label={b.name} />
          </li>
        ))}
      </ul>
    </section>
  )
}

function BotSide({ id }: { id: string }) {
  const s = useStore()
  const bot = s.bots.find((b) => b.id === id)
  if (!bot) return null
  const tab = s.view.kind === 'bot' ? (s.view.tab ?? 'profile') : 'profile'
  const waitsInChat = s.attentions.some((a) => a.botId === id && a.target.kind === 'bot' && a.target.tab === 'chat')
  const items: { tab: 'profile' | 'activity' | 'chat'; label: string; icon: typeof BotIcon; dot?: boolean }[] = [
    { tab: 'profile', label: 'Profilo', icon: UserRound },
    { tab: 'activity', label: 'Attività', icon: Activity },
    { tab: 'chat', label: 'Chat', icon: MessageCircle, dot: waitsInChat },
  ]
  const on = s.projects.filter((p) => bot.enabled[p.id]).length

  return (
    <>
      <SideHeader
        title={bot.name}
        sub={`${bot.archived ? 'archiviato · ' : bot.paused ? 'in pausa · ' : ''}${modeOf(bot.mode).short}`}
        trailing={<BotGlyph icon={bot.icon} color={bot.color} size="sm" />}
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-4">
        <ul className="space-y-0.5">
          {items.map((it) => {
            const active = tab === it.tab
            return (
              <li key={it.tab}>
                <button
                  type="button"
                  aria-current={active ? 'page' : undefined}
                  onClick={() => s.go({ kind: 'bot', botId: id, tab: it.tab })}
                  className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${
                    active ? 'bg-active font-medium' : 'hover:bg-hover'
                  }`}
                >
                  <it.icon className="size-3.5 text-muted" aria-hidden />
                  <span className="flex-1">{it.label}</span>
                  {it.dot && (
                    <span className="size-1.5 rounded-full bg-accent">
                      <span className="sr-only">ti aspetta</span>
                    </span>
                  )}
                </button>
              </li>
            )
          })}
        </ul>

        <section aria-label="Progetti abilitati" className="mt-6">
          <div className="flex items-baseline justify-between px-3 pb-1">
            <h3 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Progetti abilitati</h3>
            <span className="text-[12px] text-muted tabular-nums">
              {on} di {s.projects.length}
            </span>
          </div>
          <p className="px-3 pb-2 text-[12.5px] leading-5 text-muted">Li vede tutti, agisce solo su quelli spuntati.</p>
          <ul>
            {s.projects.map((p) => (
              <li key={p.id}>
                <AccessCheck botId={id} project={p.id} label={p.name} />
              </li>
            ))}
          </ul>
        </section>
      </div>
    </>
  )
}
