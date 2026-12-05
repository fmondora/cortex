import type { ReactNode } from 'react'
import { Bell, ChevronRight, Eye, FlaskConical, Plus, SquareTerminal } from 'lucide-react'
import * as D from '../data'
import { useStore, type TerminalMode, type Theme } from '../store'
import { Collapse, RunningDot, Segmented } from './ui'

const sameView = (a: D.View, b: D.View) => JSON.stringify({ ...a, tab: undefined }) === JSON.stringify({ ...b, tab: undefined })

export function Sidebar() {
  const s = useStore()
  const n = s.attentions.length
  return (
    <aside aria-label="Navigazione" className="flex w-[288px] shrink-0 flex-col border-r border-line bg-side">
      <div className="flex items-baseline justify-between px-6 pt-5 pb-4">
        <span className="text-[15px] font-semibold tracking-tight">Cortex</span>
        <span className="text-[12px] text-muted">prototipo · dati finti</span>
      </div>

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
            <span className="min-w-6 rounded-full bg-accent px-2 py-px text-center text-[12px] font-semibold text-on-accent tabular-nums">
              {n}
              <span className="sr-only"> da vedere</span>
            </span>
          )}
        </button>

        <SectionLabel>Progetti</SectionLabel>
        {D.projects.map((p) => (
          <ProjectTree key={p.id} id={p.id} name={p.name} />
        ))}

        <SectionLabel>Bot</SectionLabel>
        {D.bots.map((b) => {
          const Icon = b.id === 'tester' ? FlaskConical : Eye
          const active = s.view.kind === 'bot' && s.view.botId === b.id
          return (
            <button
              key={b.id}
              type="button"
              aria-current={active ? 'page' : undefined}
              onClick={() => s.go({ kind: 'bot', botId: b.id })}
              className={`flex w-full items-center gap-3 rounded-xl px-3 py-2 text-[14.5px] transition-colors duration-150 ${
                active ? 'bg-active font-medium' : 'hover:bg-hover'
              }`}
            >
              <Icon className="size-4 text-muted" aria-hidden />
              {b.name}
            </button>
          )
        })}
      </nav>

      <div className="space-y-4 border-t border-line px-5 pt-4 pb-5">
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
        <SettingRow label="Tema">
          <Segmented<Theme>
            label="Tema"
            size="sm"
            value={s.theme}
            onChange={s.setTheme}
            options={[
              { value: 'system', label: 'Auto' },
              { value: 'light', label: 'Chiaro' },
              { value: 'dark', label: 'Scuro' },
            ]}
          />
        </SettingRow>
      </div>
    </aside>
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
  const chats = s.chats.filter((c) => c.project === id)
  const notes = s.notes.filter((n) => n.project === id)
  const jobs = s.jobs.filter((j) => j.project === id)
  const running = jobs.some((j) => j.status === 'running')
  const is = (v: D.View) => sameView(s.view, v)

  return (
    <div className="mt-0.5">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => s.toggleProject(id)}
        className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-[14.5px] transition-colors duration-150 hover:bg-hover"
      >
        <ChevronRight className={`size-4 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
        <span className="flex-1 text-left font-medium">{name}</span>
        {running && <RunningDot label="Un lavoro è in corso" />}
      </button>

      <Collapse open={open}>
        <div className="pb-2 pl-6">
          <Group
            label="Chat"
            action={
              <button
                type="button"
                aria-label={`Nuova chat in ${name}`}
                title="Nuova chat"
                onClick={() => s.newChat(id)}
                className="grid size-6 place-items-center rounded-md text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
              >
                <Plus className="size-3.5" aria-hidden />
              </button>
            }
          >
            {chats.map((c) => (
              <Leaf key={c.id} label={c.title} active={is({ kind: 'chat', chatId: c.id })} onClick={() => s.go({ kind: 'chat', chatId: c.id })} />
            ))}
          </Group>
          <Group label="Note">
            {notes.map((n) => (
              <Leaf key={n.id} label={n.title} active={is({ kind: 'note', noteId: n.id })} onClick={() => s.go({ kind: 'note', noteId: n.id })} />
            ))}
          </Group>
          <Group label="Lavori">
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

function Group({ label, action, children }: { label: string; action?: ReactNode; children: ReactNode }) {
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

function Leaf({ label, active, onClick, trailing }: { label: string; active: boolean; onClick(): void; trailing?: ReactNode }) {
  return (
    <li>
      <button
        type="button"
        aria-current={active ? 'page' : undefined}
        onClick={onClick}
        className={`flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${
          active ? 'bg-active font-medium' : 'hover:bg-hover'
        }`}
      >
        <span className="min-w-0 flex-1 truncate">{label}</span>
        {trailing}
      </button>
    </li>
  )
}
