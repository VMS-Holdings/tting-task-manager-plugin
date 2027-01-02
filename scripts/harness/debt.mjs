// harness/debt.json: what plugins from before the contract still lack, as a number for each rule. The checks stop only what is more
// than that, so the list can only get shorter. A plugin with "harness" has no debt.
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT } from '../lib.mjs'
import { RULES, asked, count } from './rules.mjs'

export const DEBT = join(ROOT, 'harness/debt.json')

export const readDebt = (file = DEBT) => (existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')).plugins : {})

/** One plugin to a line, so that two branches rarely change the same one. */
export function writeDebt(plugins, file = DEBT) {
  const lines = Object.keys(plugins).filter((id) => Object.keys(plugins[id]).length).sort().map((id) => {
    const rules = Object.keys(RULES).filter((r) => plugins[id][r]).map((r) => `"${r}": ${plugins[id][r]}`)
    return `    "${id}": { ${rules.join(', ')} }`
  })
  writeFileSync(file, `{\n  "about": "What each plugin still lacks of HARNESS.md. Written by npm run harness -- debt.",\n  "plugins": {\n${lines.join(',\n')}\n  }\n}\n`)
}

/**
 * What a plugin's findings mean. `seen`: the kinds of rules that were looked at, since the rest says nothing about the debt.
 * `over`: findings that stop the change, by rule. `paid`: rules with less than the list says. `next`: what a later version of the
 * contract asks for than the plugin says it keeps, which stops nothing.
 */
export function judge(manifest, findings, seen, debt) {
  const found = count(findings)
  const allowed = manifest.harness ? {} : debt[manifest.id] ?? {}
  const now = Object.keys(RULES).filter((r) => seen.includes(RULES[r].seen))
  const looked = now.filter((r) => asked(manifest.harness, r))
  const over = looked.filter((r) => (found[r] ?? 0) > (allowed[r] ?? 0)).map((rule) => ({ rule, allowed: allowed[rule] ?? 0, findings: findings.filter((f) => f.rule === rule) }))
  const paid = looked.filter((r) => (found[r] ?? 0) < (allowed[r] ?? 0)).map((rule) => ({ rule, from: allowed[rule], to: found[rule] ?? 0 }))
  const owed = Object.fromEntries(looked.filter((r) => found[r] && allowed[r]).map((r) => [r, found[r]]))
  return { over, paid, owed, next: now.filter((r) => found[r] && !asked(manifest.harness, r)) }
}
