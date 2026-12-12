// T31c: the agent picker of «New chat», «Continue with another agent» and the area's default agent.

import { useEffect, useRef } from 'react'
import { Check } from 'lucide-react'
import { useWork } from '../state/work'
import { useBots } from '../state/bots'
import { chatAgentChoices, type ChatAgentChoice } from './agents'

/** The picker's rows; with `active` it detects the agents (once) and loads the capabilities. */
export function useAgentChoices(active: boolean): ChatAgentChoice[] {
  const agents = useWork((s) => s.agents)
  const caps = useBots((s) => s.caps)
  useEffect(() => {
    if (!active) return
    void useBots.getState().loadCatalog()
    const w = useWork.getState()
    if (!w.detecting && !w.agents?.some((a) => a.detection)) void w.loadAgents(true)
  }, [active])
  return chatAgentChoices(agents, caps)
}

/** A menu of agents: the disabled ones show their reason. `checked`: a radio menu (the default). */
export function AgentMenu({ label, choices, checked, onPick, onClose, className }: { label: string; choices: ChatAgentChoice[]; checked?: string; onPick(id: string): void; onClose(): void; className?: string }) {
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const onDown = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && onClose()
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [onClose])
  return (
    <div ref={box} role="menu" aria-label={label} className={className ?? 'absolute z-30 mt-1 w-64 rounded-xl border border-line bg-panel p-1.5 text-[13px] text-fg shadow-lg'}>
      {choices.map((c) => (
        <button
          key={c.id}
          type="button"
          role={checked === undefined ? 'menuitem' : 'menuitemradio'}
          aria-checked={checked === undefined ? undefined : checked === c.id}
          disabled={!c.enabled}
          title={c.reason ?? undefined}
          data-testid={`agent-${c.id}`}
          onClick={() => {
            onPick(c.id)
            onClose()
          }}
          className="flex w-full items-start gap-2 rounded-lg px-2 py-1 text-left hover:bg-hover disabled:opacity-55 disabled:hover:bg-transparent"
        >
          {checked !== undefined && <span className="mt-0.5 grid size-3.5 place-items-center">{checked === c.id && <Check className="size-3.5" aria-hidden />}</span>}
          <span className="flex min-w-0 flex-col">
            <span>{c.label}</span>
            {c.reason && <span className="text-[11.5px] text-muted">{c.reason}</span>}
          </span>
        </button>
      ))}
    </div>
  )
}
