// T17: the user-facing name of a project is «Area». The glossary values, the grammar, the detector
// that every rendered screen goes through (`setup.ts`), and a scan of the UI sources: no string
// literal or JSX text says «project» except identifiers, `data-testid` values and file names.
import { readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import ts from 'typescript'
import { describe, expect, it } from 'vitest'
import { AREA_ALLOWLIST, projectStrings, saysProject } from '../ui/areaWords'
import { L, P, T } from '../ui/labels'
import { areaFixtureData } from './fixtureData'

// Built from pieces, so that the planted words are not in the test data allowlist (`fixtureData.ts`).
const PRO = 'Pro' + 'ject'
const pro = PRO.toLowerCase()

describe('T17 glossary', () => {
  it('no glossary value says the old name', () => {
    for (const [k, v] of [...Object.entries(L), ...Object.entries(P)]) expect(saysProject(v), `${k}: ${v}`).toBeNull()
    const samples: string[] = [
      T.areaMenu('alfa'),
      T.botOnThisArea('Revisore'),
      T.usesInEnabledAreas(2),
      T.tempData('/tmp/x'),
      T.areaSettings('github'),
      T.confirmAreaDefault('Bash(ls)'),
      T.confirmAreaServers('github'),
      T.tryInAreaFolder('npm'),
      T.enablePluginLocal('lint'),
      T.enablePluginRemote('lint', 'github'),
      T.pluginsInstalledInArea(3),
      T.runCommandsQuestion(['make'], false, false),
      T.runCommandsQuestion(['make', 'test'], true, true),
    ]
    for (const s of samples) expect(saysProject(s), s).toBeNull()
  })

  it('grammar: an area, the area’s, Enabled areas, Add area, No areas yet, Pick an area', () => {
    expect(L.projects).toBe('Areas')
    expect(L.addProject).toBe('Add area')
    expect(L.enabledProjects).toBe('Enabled areas')
    expect(L.noProjects).toBe('No areas yet')
    expect(L.pickProject).toBe('Pick an area')
    expect(L.startAnyway).toBe('Start anyway in the area folder')
    expect([L.projectBar, L.projectPane, L.projectSections, L.projectBots, L.projectAgents]).toEqual(['Area bar', 'Area pane', 'Area sections', 'Area bots', 'Area agents'])
    expect([L.areaName, L.areaTheme, L.area, L.allAreas]).toEqual(['Area name', 'Area theme', 'Area', 'All areas'])
    expect(P.projectFolder).toBe('area folder')
    expect(P.areaThemeNote).toMatch(/^An area’s theme/)
    expect(P.confirmEditMainFolder).toContain('the area’s main folder')
    expect(T.confirmAreaServers('x')).toContain('the area’s hooks')
    expect(T.areaMenu('alfa')).toBe('Area alfa')
    expect(P.noChatsInArea).toBe('No chats in this area.')
    expect(T.tempData('/tmp/x')).toContain('areas, chats and state')
    // No «a area» anywhere in the glossary.
    for (const v of [...Object.values(L), ...Object.values(P), ...samples()]) expect(v, v).not.toMatch(/\ba area/i)
  })
})

function samples(): string[] {
  return [T.areaMenu('x'), T.botOnThisArea('x'), T.usesInEnabledAreas(1), T.tempData('x'), T.areaSettings('x'), T.confirmAreaDefault('x'), T.confirmAreaServers('x'), T.tryInAreaFolder('x')]
}

describe('T17 detector', () => {
  it('bites: text, aria-label, title, placeholder and button values', () => {
    document.body.innerHTML = `
      <p>${PRO} bar</p>
      <button aria-label="${PRO}s">x</button>
      <span title="The ${pro} theme">y</span>
      <input placeholder="${PRO} name" />
      <input type="button" value="Add ${pro}" />
      <p>${L.projectBar}</p>`
    const found = projectStrings(document.body).map((f) => f.text)
    expect(found.sort()).toEqual([`${PRO} bar`, `${PRO} name`, `${PRO}s`, `Add ${pro}`, `The ${pro} theme`].sort())
    document.body.innerHTML = ''
  })

  it('bites with the real allowlist of every screen (setup.ts), a bare word included', () => {
    document.body.innerHTML = `<p>${pro}</p><p>No chats in this ${pro}.</p><span aria-label="${PRO} theme"></span>`
    expect(projectStrings(document.body, areaFixtureData()).map((f) => f.text).sort()).toEqual([`${PRO} theme`, `No chats in this ${pro}.`, pro].sort())
    expect(areaFixtureData().filter((d) => saysProject(d))).toEqual([])
    // A file's contents shown as they are (`data-verbatim`) are data; the same word outside is not.
    document.body.innerHTML = `<dl data-verbatim><dt>memory</dt><dd>${pro}</dd></dl><p>${pro}</p>`
    expect(projectStrings(document.body, areaFixtureData())).toEqual([{ text: pro, why: `word «${pro}»` }])
    document.body.innerHTML = ''
  })

  it('data may say it, and so may the file names on disk', () => {
    const name = `My ${pro}`
    document.body.innerHTML = `<p>${name}</p><p>Opened ${name}</p><p>${P.readsAreasFrom} /tmp/x/${pro}s.json</p><p>${pro}-settings.json</p>`
    expect(projectStrings(document.body, [name])).toEqual([])
    expect(projectStrings(document.body).map((f) => f.text)).toEqual([name, `Opened ${name}`])
    expect(AREA_ALLOWLIST).toHaveLength(2)
    document.body.innerHTML = ''
  })
})

/* ---------- The UI sources ---------- */

const SRC = join(process.cwd(), 'src')
function files(dir: string, out: string[] = []): string[] {
  for (const f of readdirSync(dir)) {
    const p = join(dir, f)
    if (statSync(p).isDirectory()) {
      if (f !== 'test') files(p, out)
    } else if (/\.tsx?$/.test(f) && !/^smoke/i.test(f)) out.push(p)
  }
  return out
}

/** Literals that are identifiers, not words: kind values, `data-testid`s, event and key names, the
 *  Swift file name. Never JSX text. */
const IDENT = /^(projects?|projects?-[a-z-]+|project:|\/projects\.json|\[data-testid="projects?-[a-z-]+"\])$/

/** A literal that ends up on screen even if it looks like an identifier: a branch of `a ? b : c`, the
 *  fallback of `a ?? b` / `a || b`, or a whole `{…}` in JSX. */
function shown(n: ts.Node): boolean {
  const p = n.parent
  if (!p) return false
  if (ts.isJsxExpression(p)) return true
  if (ts.isConditionalExpression(p)) return (p.whenTrue === n || p.whenFalse === n) && !!findJsx(p)
  if (ts.isBinaryExpression(p)) return p.right === n && [ts.SyntaxKind.QuestionQuestionToken, ts.SyntaxKind.BarBarToken].includes(p.operatorToken.kind) && !!findJsx(p)
  return false
}
/** The nearest JSX `{…}` around `n`, within the same expression. */
function findJsx(n: ts.Node): ts.Node | null {
  for (let p = n.parent; p; p = p.parent) {
    if (ts.isJsxExpression(p)) return p
    if (ts.isConditionalExpression(p) || ts.isBinaryExpression(p) || ts.isParenthesizedExpression(p)) continue
    return null
  }
  return null
}

function oldNameInSource(file: string): string[] {
  const text = readFileSync(file, 'utf8')
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, file.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const out: string[] = []
  const visit = (n: ts.Node) => {
    let t: string | null = null
    const jsx = ts.isJsxText(n)
    if (jsx || ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n) || ts.isTemplateHead(n) || ts.isTemplateMiddle(n) || ts.isTemplateTail(n)) t = (n as ts.LiteralLikeNode).text
    if (t && saysProject(t) && !ts.isImportDeclaration(n.parent) && !ts.isExportDeclaration(n.parent) && !(n.parent && ts.isLiteralTypeNode(n.parent))) {
      const clean = t.replace(/\s+/g, ' ').trim()
      if (jsx || !IDENT.test(clean) || shown(n)) out.push(`${file.slice(SRC.length + 1)}:${sf.getLineAndCharacterOfPosition(n.getStart()).line + 1}: ${clean}`)
    }
    ts.forEachChild(n, visit)
  }
  visit(sf)
  return out
}

describe('T17 sources', () => {
  it('no UI string literal or JSX text says the old name (smoke helpers excluded)', () => {
    const all = files(SRC)
    expect(all.length).toBeGreaterThan(50)
    expect(all.flatMap(oldNameInSource)).toEqual([])
  })

  it('the well-known sites now take their words from the glossary', () => {
    const src = (f: string) => readFileSync(join(SRC, f), 'utf8')
    expect(src('shell/Rail.tsx')).toContain('T.areaMenu(project.name)')
    expect(src('shell/Rail.tsx')).toContain('aria-label={L.areaName}')
    expect(src('shell/Sidebar2.tsx')).toContain('aria-label={L.areaTheme}')
    expect(src('bots/AllBots.tsx')).toContain('aria-label={L.area}')
    expect(src('chat/Messages.tsx')).toContain('L.areaMcpServers')
    expect(src('chat/ChatList.tsx')).toContain('P.noChatsInArea')
    expect(src('sessions/AgentsList.tsx')).toContain('P.notGitRepo')
    expect(src('sessions/NewSession.tsx')).toContain('P.notGitRepoNoSessions')
    expect(src('shell/TempDataBanner.tsx')).toContain('T.tempData')
    expect(src('pipelines/PipelinePane.tsx')).toContain('T.runCommandsQuestion')
  })

  it('the source scan bites', () => {
    const tmp = join(process.cwd(), 'node_modules', '.t17-bite.tsx')
    const quote = "'"
    const body =
      `export const A = () => <p>No ${pro}s</p>\nexport const b = ${quote}${PRO} name${quote}\nexport const ok = ${quote}${pro}-tile${quote}\n` +
      `export const C = (x: boolean) => <p>{x ? ${quote}gone${quote} : ${quote}${pro}${quote}}</p>\nexport const kind = (k: string) => k === ${quote}${pro}${quote}\n`
    writeFileSync(tmp, body)
    try {
      const found = oldNameInSource(tmp)
      expect(found).toHaveLength(3)
    } finally {
      rmSync(tmp)
    }
  })
})
