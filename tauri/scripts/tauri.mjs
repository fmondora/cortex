#!/usr/bin/env node
// T35 (docs/impl/T35-updates-in-about.md §1.4): `npm run tauri …` runs the Tauri CLI through this file so that
// every `build` and `bundle`, local or in CI, gets CFBundleVersion = the short commit hash (macOS «Version X (Y)»).
// The hash comes from CORTEX_COMMIT when it is a hex hash, else from `git rev-parse --short=7 HEAD`; without either
// nothing is added. The config goes right after the subcommand, so an explicit `--config` given later wins (the
// CLI merges its `--config` values in order). Every other command passes through untouched.
// CORTEX_TAURI_DRY_RUN=1 prints the argv as JSON instead of running the CLI (smoke-t25b).
import { execFileSync, spawnSync } from 'node:child_process'
import { createRequire } from 'node:module'

const args = process.argv.slice(2)

function commit() {
  const env = (process.env.CORTEX_COMMIT ?? '').trim()
  if (/^[0-9a-f]{7,40}$/.test(env)) return env.slice(0, 7)
  try {
    const out = execFileSync('git', ['rev-parse', '--short=7', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
    return /^[0-9a-f]{7,40}$/.test(out) ? out : null
  } catch {
    return null
  }
}

const sub = args.findIndex((a) => !a.startsWith('-'))
if (sub >= 0 && (args[sub] === 'build' || args[sub] === 'bundle') && !args.includes('--help') && !args.includes('-h')) {
  const c = commit()
  if (c) args.splice(sub + 1, 0, '--config', JSON.stringify({ bundle: { macOS: { bundleVersion: c } } }))
}

if (process.env.CORTEX_TAURI_DRY_RUN === '1') {
  process.stdout.write(JSON.stringify(args) + '\n')
  process.exit(0)
}
const cli = createRequire(import.meta.url).resolve('@tauri-apps/cli/tauri.js')
const r = spawnSync(process.execPath, [cli, ...args], { stdio: 'inherit' })
process.exit(r.status ?? 1)
