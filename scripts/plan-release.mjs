#!/usr/bin/env node
// Decides what the release workflow builds: plugins that pass the i18n gate, have a version that is not released yet,
// one matrix entry per target platform. Writes GitHub Actions outputs when GITHUB_OUTPUT is set.
// --every-version also plans versions that are already released (build check on pull requests).
// --platform plans that one only, or `any` for a plugin that has no build of its own.
// Usage: node scripts/plan-release.mjs <gate.json> [--every-version] [--platform linux-x64]
import { appendFileSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { ROOT, readJson, parseArgs, isMain } from './lib.mjs'
import { currentRepo } from './build-registry.mjs'

const RUNNER = {
  'windows-x64': 'windows-latest',
  'macos-arm64': 'macos-15',
  'macos-x64': 'macos-15-intel',
  'linux-x64': 'ubuntu-22.04',
  'linux-arm64': 'ubuntu-22.04-arm',
  any: 'ubuntu-latest',
}

export function plan(gateResult, released, pluginsDir = join(ROOT, 'plugins'), only = null) {
  const include = []
  for (const id of gateResult.passed) {
    const m = readJson(join(pluginsDir, id, 'plugin.json'))
    if (released(`${id}-v${m.version}`)) continue
    for (const platform of m.platforms.filter((p) => !only || p === only || p === 'any')) include.push({ id, version: m.version, platform, runner: RUNNER[platform] })
  }
  return { include }
}

/** The tags of the published releases. A tag alone does not count: GitHub makes it before the release, so a release that broke off leaves only the tag. */
function publishedTags() {
  const r = spawnSync('gh', ['api', '--paginate', `repos/${currentRepo()}/releases?per_page=100`, '--jq', '.[] | select(.draft | not) | .tag_name'], { encoding: 'utf8' })
  if (r.status !== 0) throw new Error(`cannot list the releases: ${r.stderr}`)
  return new Set(r.stdout.split('\n').filter(Boolean))
}

if (isMain(import.meta.url)) {
  const args = parseArgs(process.argv.slice(2))
  const result = JSON.parse(readFileSync(args._[0], 'utf8'))
  const published = args['every-version'] ? new Set() : publishedTags()
  const matrix = plan(result, (tag) => published.has(tag), undefined, args.platform)
  for (const f of result.failed) console.log(`::warning::${f.id} is left out of this release: it fails the i18n gate (${f.reasons.length} problems)`)
  for (const e of matrix.include) console.log(`[plan] ${e.id} ${e.version} ${e.platform}`)
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `matrix=${JSON.stringify(matrix)}\nany=${matrix.include.length > 0}\n`)
  }
}
