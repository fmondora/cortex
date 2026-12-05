import { useEffect, useRef, useState } from 'react'
import { terminalIntro } from '../data'

// Finto terminale: griglia monospazio, qualche comando di giocattolo. Nessun processo vero.
const history: Record<string, string[]> = {}

export function TerminalMock({ project }: { project: string }) {
  const prompt = `~/prove/${project} $`
  const [lines, setLines] = useState<string[]>(() => history[project] ?? terminalIntro[project] ?? [])
  const [cmd, setCmd] = useState('')
  const endRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    history[project] = lines
    endRef.current?.scrollIntoView({ block: 'end' })
  }, [lines, project])

  const run = () => {
    const c = cmd.trim()
    let out: string[]
    if (c === 'clear') out = []
    else {
      const res =
        c === '' ? [] : c.startsWith('echo ') ? [c.slice(5)] : c === 'pwd' ? [`/prove/${project}`] : ['(prototipo: comando non eseguito)']
      out = [...lines, `${prompt} ${c}`, ...res]
    }
    setLines(out)
    setCmd('')
  }

  return (
    <div className="flex h-full justify-center px-8 pt-4 pb-8">
      <div
        className="flex w-full max-w-[880px] flex-col overflow-hidden rounded-3xl border border-line bg-term"
        onClick={() => inputRef.current?.focus()}
      >
        <div className="flex items-center justify-between px-5 py-3 text-[12.5px] text-muted">
          <span>terminale · {project}</span>
          <span>finto, solo per vedere</span>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-5 font-mono text-[13.5px] leading-[1.7]">
          {lines.map((l, i) => (
            <div key={i} className={`whitespace-pre-wrap ${l.startsWith('~/') ? '' : 'text-muted'}`}>
              {l || ' '}
            </div>
          ))}
          <div className="flex items-center gap-2">
            <span>{prompt}</span>
            <input
              ref={inputRef}
              value={cmd}
              aria-label="Comando del terminale finto"
              onChange={(e) => setCmd(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && run()}
              spellCheck={false}
              className="min-w-0 flex-1 bg-transparent caret-[var(--accent)] focus:outline-none"
            />
          </div>
          <div ref={endRef} />
        </div>
      </div>
    </div>
  )
}
