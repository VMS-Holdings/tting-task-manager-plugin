#!/usr/bin/env node
// The calls plugins give each other: checks `provides` and `requires.plugins` against each other and writes plugins/CONNECTIONS.md.
// Usage: node scripts/connections.mjs [--check] [--plugins <dir>]
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT, RANGE_RE, pluginIds, readJson, semverCmp, parseArgs, isMain } from './lib.mjs'

/** `^0.1` takes 0.1.x and `^1.2` takes 1.2.0 up to, not including, 2.0.0. */
export function inRange(version, range) {
  const [, major, minor] = RANGE_RE.exec(range).map(Number)
  const below = major > 0 ? `${major + 1}.0.0` : `0.${minor + 1}.0`
  return semverCmp(version, `${major}.${minor}.0`) >= 0 && semverCmp(version, below) < 0
}

const manifests = (pluginsDir) => pluginIds(pluginsDir).map((id) => readJson(join(pluginsDir, id, 'plugin.json')))
const wants = (m) => m.requires?.plugins ?? []

export function connectionErrors(pluginsDir) {
  const all = manifests(pluginsDir)
  const errors = []
  for (const m of all) {
    for (const want of wants(m)) {
      const at = `${m.id}: requires.plugins "${want.id}"`
      const other = all.find((x) => x.id === want.id)
      if (!other) { errors.push(`${at} is not a plugin here`); continue }
      if (RANGE_RE.test(want.range ?? '') && !inRange(other.version, want.range)) errors.push(`${at}: version ${other.version} is not in ${want.range}`)
      for (const method of want.methods ?? []) {
        if (!(other.provides ?? []).some((p) => p.method === method)) errors.push(`${at} does not provide "${method}"`)
      }
    }
  }
  return errors
}

export function connectionsText(pluginsDir) {
  const all = manifests(pluginsDir)
  const cell = (s) => s.replaceAll('|', '\\|').replace(/\s+/g, ' ')
  const users = (id, method) => all.filter((m) => wants(m).some((w) => w.id === id && w.methods?.includes(method))).map((m) => `\`${m.id}\``)
  const rows = all.flatMap((m) => (m.provides ?? []).map((p) => `| \`${m.id}\` | \`${p.method}\` | ${cell(p.about)} | ${users(m.id, p.method).join(', ')} |`))
  return `# Connections

What each plugin gives other plugins. Written by \`node scripts/connections.mjs\` from \`provides\` and \`requires.plugins\`
in every \`plugin.json\`. Do not edit by hand.

| Plugin | Call | What it gives | Used by |
|---|---|---|---|
${rows.join('\n')}
`
}

if (isMain(import.meta.url)) {
  const args = parseArgs(process.argv.slice(2))
  const pluginsDir = args.plugins ?? join(ROOT, 'plugins')
  const file = join(pluginsDir, 'CONNECTIONS.md')
  const errors = connectionErrors(pluginsDir)
  const text = connectionsText(pluginsDir)
  if (!args.check) writeFileSync(file, text)
  else if (!existsSync(file) || readFileSync(file, 'utf8').replaceAll('\r\n', '\n') !== text) errors.push('plugins/CONNECTIONS.md is out of date: run node scripts/connections.mjs')
  for (const e of errors) console.log(`[fail] ${e}`)
  if (errors.length) process.exit(1)
  console.log('[pass] connections')
}
