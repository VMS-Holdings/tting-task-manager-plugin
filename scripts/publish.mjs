#!/usr/bin/env node
// Uploads the bundles built by the release workflow: one GitHub release per plugin version, never marked Latest.
// Usage: node scripts/publish.mjs <artifacts-dir>   (expects <dir>/<anything>/<id>-<ver>-<platform>.tar.gz[.sha256])
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { ROOT, readJson, releaseNotes, walk, parseArgs, isMain } from './lib.mjs'

const TRIES = 3
const WAIT_MS = 15_000

export function groupAssets(files) {
  const byId = new Map()
  for (const f of files) {
    const m = /(?:^|\/)([a-z][a-z0-9_]{1,40})-(\d+\.\d+\.\d+)-([a-z0-9-]+)\.tar\.gz(\.sha256)?$/.exec(f)
    if (!m) continue
    const key = `${m[1]}@${m[2]}`
    if (!byId.has(key)) byId.set(key, { id: m[1], version: m[2], files: [] })
    byId.get(key).files.push(f)
  }
  return [...byId.values()]
}

/** One try. A try that broke off can leave a tag without a release, or a draft: both end as a published release here. */
function put(gh, { tag, paths, create }) {
  const seen = gh(['release', 'view', tag, '--json', 'isDraft', '-q', '.isDraft'])
  if (seen.status !== 0) return gh(['release', 'create', tag, ...paths, ...create])
  const up = gh(['release', 'upload', tag, ...paths, '--clobber'])
  if (up.status !== 0 || seen.stdout.trim() !== 'true') return up
  return gh(['release', 'edit', tag, '--draft=false', '--latest=false'])
}

/** Publishes every release, trying again when GitHub fails. One that does not get through does not hold up the others. Returns those that failed. */
export async function publishAll(releases, gh, wait = (ms) => new Promise((r) => setTimeout(r, ms))) {
  const failed = []
  for (const one of releases) {
    let r
    for (let n = 1; n <= TRIES; n++) {
      if (n > 1) await wait(WAIT_MS * (n - 1))
      r = put(gh, one)
      if (r.status === 0) break
      console.log(`::warning::${one.tag}: try ${n} of ${TRIES} failed: ${r.stderr.trim()}`)
    }
    if (r.status === 0) console.log(`[publish] ${one.tag}: ${one.paths.length} files`)
    else failed.push(one.tag)
  }
  return failed
}

if (isMain(import.meta.url)) {
  const args = parseArgs(process.argv.slice(2))
  const dir = args._[0] ?? join(ROOT, 'dist')
  const sha = process.env.GITHUB_SHA
  const releases = groupAssets(walk(dir)).map((g) => {
    const manifest = readJson(join(ROOT, 'plugins', g.id, 'plugin.json'))
    if (manifest.version !== g.version) throw new Error(`${g.id}: built ${g.version} but plugin.json says ${manifest.version}`)
    const notes = releaseNotes(join(ROOT, 'plugins', g.id), g.version)
    if (!notes) throw new Error(`${g.id}: CHANGELOG.md has no text under "## ${g.version}"`)
    return {
      tag: `${g.id}-v${g.version}`,
      paths: g.files.map((f) => join(dir, f)),
      create: ['--title', `${g.id} ${g.version}`, '--notes', notes, '--latest=false', ...(sha ? ['--target', sha] : [])],
    }
  })
  const failed = await publishAll(releases, (args) => spawnSync('gh', args, { encoding: 'utf8' }))
  if (failed.length) throw new Error(`not released: ${failed.join(', ')}. The next release run builds them again`)
}
