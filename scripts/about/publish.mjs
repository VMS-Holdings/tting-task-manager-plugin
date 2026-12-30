#!/usr/bin/env node
// Releases what make.mjs made as <id>-about-v<n>, one more than the last: the pack and the video of every language. The registry
// workflow then signs their addresses. A page without its video is refused. Packs that were not made again are taken from the last one.
// Usage: node scripts/about/publish.mjs <id|--all>
import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT, isMain, languages, parseArgs, pluginIds } from '../lib.mjs'

const gh = (args) => {
  const r = spawnSync('gh', args, { cwd: ROOT, encoding: 'utf8' })
  if (r.status !== 0) throw new Error(r.stderr)
  return r.stdout
}

/** The number of the newest introduction among these tags, 0 when there is none. */
export const lastOf = (id, tags) => Math.max(0, ...tags.map((t) => Number(new RegExp(`^${id}-about-v(\\d+)$`).exec(t)?.[1] ?? 0)))

/** What a page is released with, and what of it is not there. */
export function filesOf(id, langs, made) {
  const packs = langs.map((lang) => `${id}-about-${lang}.tar.gz`), shorts = langs.map((lang) => `${id}-short-${lang}.mp4`)
  return { files: [...packs, ...shorts], packs: packs.filter((f) => !made(f)), shorts: shorts.filter((f) => !made(f)) }
}

if (isMain(import.meta.url)) {
  const args = parseArgs(process.argv.slice(2))
  const tags = JSON.parse(gh(['release', 'list', '--limit', '1000', '--json', 'tagName'])).map((r) => r.tagName)
  for (const id of args.all ? pluginIds() : args._) {
    const dir = join(ROOT, 'dist/about', id), last = lastOf(id, tags)
    const { files, packs, shorts } = filesOf(id, languages().required, (f) => existsSync(join(dir, f)))
    if (shorts.length) throw new Error(`no video yet: ${shorts.join(', ')}. Run node scripts/about/make.mjs ${id} --only video`)
    if (packs.length && !last) throw new Error(`not made yet: ${packs.join(', ')}. Run node scripts/about/make.mjs ${id}`)
    if (packs.length) gh(['release', 'download', `${id}-about-v${last}`, '--dir', dir, ...packs.flatMap((f) => ['--pattern', f])])
    const tag = `${id}-about-v${last + 1}`
    gh(['release', 'create', tag, ...files.map((f) => join(dir, f)), '--title', `${id} introduction ${last + 1}`, '--notes', `Pictures, texts and video of the ${id} page in the app.`, '--latest=false'])
    console.log(`[about] ${tag}`)
  }
  gh(['workflow', 'run', 'registry.yml'])
}
