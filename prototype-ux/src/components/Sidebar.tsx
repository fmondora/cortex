import { useEffect, useState, type ReactNode } from 'react'
import { Activity, Archive, Bell, ChevronRight, FolderTree, LayoutGrid, Pause, Plus, Settings, SquareTerminal, Workflow } from 'lucide-react'
import * as D from '../data'
import { projectOf, splitChats, useRailBots, useStore, type Layout, type TerminalMode } from '../store'
import { useLiveCount } from './Agentic'
import { BotGlyph } from './Bots'
import { Collapse, RunningDot, Segmented } from './ui'
import { SacredSpaceLogo, TeamSystemLogo, ThemeGallery, useAppTheme } from '../themes/ThemeUI'

const sameView = (a: D.View, b: D.View) => JSON.stringify({ ...a, tab: undefined }) === JSON.stringify({ ...b, tab: undefined })

export function Sidebar() {
  const s = useStore()
  const n = s.loudCount
  const { list, busy, calling } = useRailBots()
  const live = useLiveCount()
  const app = useAppTheme()
  return (
    <aside aria-label="Navigazione" className="flex w-[288px] shrink-0 flex-col border-r border-line bg-side">
      {app.look === 'sacredspace' ? (
        // Orizzontale, con l'ingresso animato una volta: c'è spazio, e il file supera la misura minima.
        <div className="px-6 pt-6 pb-4">
          <SacredSpaceLogo key={app.mode} mode={app.mode} side={25} animate />
          <p className="mt-4 text-[12.5px] text-muted">Cortex · prototipo, dati finti</p>
        </div>
      ) : app.look === 'teamsystem' ? (
        <div className="flex items-center justify-between gap-3 px-6 pt-5 pb-4">
          <TeamSystemLogo className="h-[18px] w-auto text-fg" />
          <span className="text-[12px] text-muted">Cortex · dati finti</span>
        </div>
      ) : (
        <div className="flex items-baseline justify-between px-6 pt-5 pb-4">
          <span className="text-[15px] font-semibold tracking-tight">Cortex</span>
          <span className="text-[12px] text-muted">prototipo · dati finti</span>
        </div>
      )}

      <nav className="min-h-0 flex-1 overflow-y-auto px-3 pb-6">
        <button
          type="button"
          aria-current={s.view.kind === 'attention' ? 'page' : undefined}
          onClick={() => s.go({ kind: 'attention' })}
          className={`flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-[14.5px] transition-colors duration-150 ${
            s.view.kind === 'attention' ? 'bg-active font-medium' : 'hover:bg-hover'
          }`}
        >
          <Bell className="size-4 text-muted" aria-hidden />
          <span className="flex-1 text-left">Attenzioni</span>
          {n > 0 && (
            <span key={n} className="badge-pop min-w-6 rounded-full bg-accent px-2 py-px text-center text-[12px] font-semibold text-on-accent tabular-nums">
              {n}
              <span className="sr-only"> da vedere</span>
            </span>
          )}
        </button>
        <button
          type="button"
          aria-current={s.view.kind === 'running' ? 'page' : undefined}
          onClick={() => s.go({ kind: 'running' })}
          className={`mt-0.5 flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-[14.5px] transition-colors duration-150 ${
            s.view.kind === 'running' ? 'bg-active font-medium' : 'hover:bg-hover'
          }`}
        >
          <Activity className={`size-4 ${live ? 'text-[var(--run)]' : 'text-muted'}`} aria-hidden />
          <span className="flex-1 text-left">In esecuzione ora</span>
          {live > 0 && <span className="min-w-6 rounded-full bg-run px-2 py-px text-center text-[12px] font-semibold text-white tabular-nums">{live}</span>}
        </button>

        <SectionLabel>Progetti</SectionLabel>
        {s.projects.map((p) => (
          <ProjectTree key={p.id} id={p.id} name={p.name} />
        ))}

        <SectionLabel>Bot</SectionLabel>
        {/* Come nella barra stretta: i fissati, quelli al lavoro e quelli che ti cercano. Gli altri in «Tutti i bot». */}
        {list.map((b) => (
          <BotTree key={b.id} bot={b} busy={busy.has(b.id)} calling={calling.has(b.id)} />
        ))}
        <button
          type="button"
          aria-current={s.view.kind === 'bots' ? 'page' : undefined}
          onClick={() => s.go({ kind: 'bots' })}
          className={`mt-0.5 flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left text-[14px] transition-colors duration-150 ${
            s.view.kind === 'bots' ? 'bg-active font-medium' : 'text-muted hover:bg-hover hover:text-fg'
          }`}
        >
          <LayoutGrid className="size-4" aria-hidden />
          <span className="flex-1">Tutti i bot</span>
          <span className="tabular-nums">{s.bots.length}</span>
        </button>
        <button
          type="button"
          onClick={() => s.openNewBot(true)}
          className="flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left text-[14px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
        >
          <Plus className="size-4" aria-hidden />
          Nuovo bot
        </button>
      </nav>

      <div className="border-t border-line px-5 pt-4 pb-5">
        <SettingsPanel compact />
      </div>
    </aside>
  )
}

/** Un bot con una colonna: si espande come un progetto (Chat, File, Impostazioni bot). */
function BotTree({ bot, busy, calling }: { bot: D.Bot; busy: boolean; calling: boolean }) {
  const s = useStore()
  const key = D.botKey(bot.id)
  const open = !!s.expanded[key]
  const here = projectOf(s.view, s.chats, s.jobs) === key
  const filesHere = s.view.kind === 'files' && s.view.project === key
  const cfgHere = s.view.kind === 'file' && s.view.project === key && s.view.path === 'bot.json'
  return (
    <div className="mt-0.5">
      <div className={`flex items-center rounded-xl transition-colors duration-150 ${here && !open ? 'bg-active' : 'hover:bg-hover'}`}>
        <button
          type="button"
          aria-expanded={open}
          aria-label={open ? `Chiudi ${bot.name}` : `Espandi ${bot.name}`}
          onClick={() => (open || here ? s.toggleProject(key) : s.openBot(bot.id))}
          className="grid h-9 w-9 shrink-0 place-items-center rounded-xl"
        >
          <ChevronRight className={`size-4 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
        </button>
        <button type="button" onClick={() => s.openBot(bot.id)} className="flex min-w-0 flex-1 items-center gap-2.5 rounded-xl py-2 pr-3 text-left text-[14.5px]">
          <BotGlyph bare icon={bot.icon} color={bot.color} className={`!size-4 ${bot.paused ? 'opacity-45' : ''}`} />
          <span className={`flex-1 truncate ${bot.paused ? 'text-muted' : ''}`}>{bot.name}</span>
          {bot.paused && <Pause className="size-3 fill-current text-muted" aria-label="in pausa" />}
          {busy ? (
            <RunningDot label="al lavoro" />
          ) : (
            calling && (
              <span className="fade-in size-1.5 rounded-full bg-accent" title="ha qualcosa per te">
                <span className="sr-only">ha qualcosa per te</span>
              </span>
            )
          )}
        </button>
      </div>
      <Collapse open={open}>
        <div className="pb-2 pl-6">
          <Group label="Chat">
            <ChatList id={key} />
          </Group>
          <div className="space-y-0.5 pt-2">
            <button
              type="button"
              aria-current={filesHere ? 'page' : undefined}
              onClick={() => s.go({ kind: 'files', project: key })}
              className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${filesHere ? 'bg-active font-medium' : 'hover:bg-hover'}`}
            >
              <FolderTree className="size-3.5 text-muted" aria-hidden />
              <span className="flex-1">File</span>
              <span className="text-[12px] font-normal text-muted">SOUL, MEMORY, registro</span>
            </button>
            <button
              type="button"
              aria-current={cfgHere ? 'page' : undefined}
              onClick={() => s.go({ kind: 'file', project: key, path: 'bot.json' })}
              className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${cfgHere ? 'bg-active font-medium' : 'hover:bg-hover'}`}
            >
              <Settings className="size-3.5 text-muted" aria-hidden />
              <span className="flex-1">Impostazioni bot</span>
            </button>
          </div>
        </div>
      </Collapse>
    </div>
  )
}

/** Le impostazioni: in fondo alla sidebar unica, o nel pannello di Impostazioni della barra stretta. */
export function SettingsPanel({ compact }: { compact?: boolean }) {
  const s = useStore()
  return (
    <div className="space-y-4">
      <div>
        <p className="mb-2 text-[12.5px] text-muted">Tema dell'app</p>
        <ThemeGallery compact={compact} />
      </div>
      <SettingRow label="Layout">
        <Segmented<Layout>
          label="Layout"
          size="sm"
          value={s.layout}
          onChange={s.setLayout}
          options={[
            { value: 'one', label: 'Una colonna' },
            { value: 'two', label: 'Due colonne' },
          ]}
        />
      </SettingRow>
      <SettingRow label="Terminale">
        <Segmented<TerminalMode>
          label="Dove si vede il terminale"
          size="sm"
          value={s.terminalMode}
          onChange={s.setTerminalMode}
          options={[
            { value: 'tab', label: 'Nella chat' },
            { value: 'sidebar', label: 'Nella barra' },
          ]}
        />
      </SettingRow>
    </div>
  )
}

function SettingRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-3">
      <span className="text-[12.5px] text-muted">{label}</span>
      {children}
    </div>
  )
}

function SectionLabel({ children }: { children: ReactNode }) {
  return <h2 className="mt-7 mb-1.5 px-3 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">{children}</h2>
}

function ProjectTree({ id, name }: { id: string; name: string }) {
  const s = useStore()
  const open = !!s.expanded[id]
  const noteCount = s.notes.filter((n) => n.project === id).length
  const running = s.jobs.some((j) => j.project === id && j.status === 'running')
  const is = (v: D.View) => sameView(s.view, v)
  const here = projectOf(s.view, s.chats, s.jobs) === id

  const filesHere = (s.view.kind === 'files' || s.view.kind === 'file') && s.view.project === id

  return (
    <div className="mt-0.5">
      <div className="flex items-center rounded-xl transition-colors duration-150 hover:bg-hover">
        <button
          type="button"
          aria-expanded={open}
          aria-label={open ? `Chiudi ${name}` : `Espandi ${name}`}
          // Espandere un progetto riprende anche la sua ultima chat, se non ci sei già.
          onClick={() => (open || here ? s.toggleProject(id) : s.openProject(id))}
          className="grid h-9 w-9 shrink-0 place-items-center rounded-xl"
        >
          <ChevronRight className={`size-4 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
        </button>
        <button
          type="button"
          title={`Riprendi l'ultima chat di ${name}`}
          onClick={() => s.openProject(id)}
          className="flex min-w-0 flex-1 items-center gap-2 rounded-xl py-2 pr-3 text-left text-[14.5px] font-medium"
        >
          <span className="flex-1 truncate">{name}</span>
          {running && <RunningDot label="Un lavoro è in corso" />}
        </button>
      </div>

      <Collapse open={open}>
        <div className="pb-2 pl-6">
          <Group label="Chat">
            <ChatList id={id} />
          </Group>
          {/* Le note sono file .md: si trovano in File, nella cartella «Note» fissata in cima. */}
          <div className="pt-2">
            <button
              type="button"
              aria-current={filesHere ? 'page' : undefined}
              onClick={() => s.go({ kind: 'files', project: id })}
              className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${
                filesHere ? 'bg-active font-medium' : 'hover:bg-hover'
              }`}
            >
              <FolderTree className="size-3.5 text-muted" aria-hidden />
              <span className="flex-1">File</span>
              {noteCount > 0 && (
                <span className="text-[12px] font-normal text-muted tabular-nums">
                  {noteCount} {noteCount === 1 ? 'nota' : 'note'}
                </span>
              )}
            </button>
          </div>
          <div className="pt-0.5">
            <button
              type="button"
              aria-current={s.view.kind === 'agents' && s.view.project === id ? 'page' : undefined}
              onClick={() => s.go({ kind: 'agents', project: id })}
              className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${
                s.view.kind === 'agents' && s.view.project === id ? 'bg-active font-medium' : 'hover:bg-hover'
              }`}
            >
              <Workflow className="size-3.5 text-muted" aria-hidden />
              <span className="flex-1">Agenti</span>
              <span className="text-[12px] font-normal text-muted">mappa, pipeline</span>
            </button>
          </div>
          <Group label="Lavori">
            <JobList id={id} />
          </Group>
          <Collapse open={s.terminalMode === 'sidebar'}>
            <div className="pt-2">
              <button
                type="button"
                aria-current={is({ kind: 'terminal', project: id }) ? 'page' : undefined}
                onClick={() => s.go({ kind: 'terminal', project: id })}
                className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-[13px] transition-colors duration-150 ${
                  is({ kind: 'terminal', project: id }) ? 'bg-active font-medium text-fg' : 'text-muted hover:bg-hover hover:text-fg'
                }`}
              >
                <SquareTerminal className="size-3.5" aria-hidden />
                Terminale
              </button>
            </div>
          </Collapse>
        </div>
      </Collapse>
    </div>
  )
}

/** Le chat di un progetto: «+ Nuova chat», le recenti e le Archiviate (richiudibili). */
export function ChatList({ id }: { id: string }) {
  const s = useStore()
  const { recent, archived } = splitChats(s.chats, id)
  const is = (v: D.View) => sameView(s.view, v)
  const [archOpen, setArchOpen] = useState(false)
  const activeArchived = s.view.kind === 'chat' && archived.some((c) => c.id === (s.view as { chatId: string }).chatId)
  useEffect(() => {
    if (activeArchived) setArchOpen(true)
  }, [activeArchived])
  return (
    <>
      <li>
        <button
          type="button"
          onClick={() => s.newChat(id)}
          className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
        >
          <Plus className="size-3.5" aria-hidden />
          Nuova chat
        </button>
      </li>
      {recent.map((c) => (
        <Leaf key={c.id} label={c.title} active={is({ kind: 'chat', chatId: c.id })} onClick={() => s.go({ kind: 'chat', chatId: c.id })} />
      ))}
      {archived.length > 0 && (
        <li className="pt-1">
          <button
            type="button"
            aria-expanded={archOpen}
            onClick={() => setArchOpen((o) => !o)}
            className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <Archive className="size-3.5" aria-hidden />
            <span className="flex-1">Archiviate</span>
            <span className="tabular-nums">{archived.length}</span>
            <ChevronRight className={`size-3.5 transition-transform duration-200 ${archOpen ? 'rotate-90' : ''}`} aria-hidden />
          </button>
          <Collapse open={archOpen}>
            <ul className="pl-3">
              {archived.map((c) => (
                <Leaf
                  key={c.id}
                  label={c.title}
                  muted
                  active={is({ kind: 'chat', chatId: c.id })}
                  onClick={() => s.go({ kind: 'chat', chatId: c.id })}
                  trailing={<span className="shrink-0 text-[11.5px] text-muted tabular-nums">{D.relDay(Date.parse(c.lastActive))}</span>}
                />
              ))}
            </ul>
          </Collapse>
        </li>
      )}
    </>
  )
}

/** I Lavori di un progetto, con il loro stato. */
export function JobList({ id }: { id: string }) {
  const s = useStore()
  const jobs = s.jobs.filter((j) => j.project === id)
  const is = (v: D.View) => sameView(s.view, v)
  return (
    <>
      {jobs.map((j) => (
        <Leaf
          key={j.id}
          label={j.title}
          active={is({ kind: 'job', jobId: j.id })}
          onClick={() => s.go({ kind: 'job', jobId: j.id })}
          trailing={
            j.status === 'running' ? (
              <RunningDot label="in corso" />
            ) : j.status === 'ready' ? (
              <span className="size-1.5 rounded-full bg-accent" title="da rivedere">
                <span className="sr-only">da rivedere</span>
              </span>
            ) : null
          }
        />
      ))}
    </>
  )
}

export function Group({ label, action, children }: { label: string; action?: ReactNode; children: ReactNode }) {
  return (
    <div className="pt-2">
      <div className="flex h-7 items-center justify-between pr-1 pl-3 text-[12.5px] text-muted">
        <span>{label}</span>
        {action}
      </div>
      <ul>{children}</ul>
    </div>
  )
}

export function Leaf({
  label,
  active,
  onClick,
  trailing,
  muted,
}: {
  label: string
  active: boolean
  onClick(): void
  trailing?: ReactNode
  muted?: boolean
}) {
  return (
    <li>
      <button
        type="button"
        aria-current={active ? 'page' : undefined}
        onClick={onClick}
        className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${
          active ? 'bg-active font-medium' : muted ? 'text-muted hover:bg-hover hover:text-fg' : 'hover:bg-hover'
        }`}
      >
        <span key={label} className="fade-in min-w-0 flex-1 truncate">
          {label}
        </span>
        {trailing}
      </button>
    </li>
  )
}
