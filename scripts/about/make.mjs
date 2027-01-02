#!/usr/bin/env node
// Runs a released plugin on sample data in every language, photographs its screens and films its steps. It writes what the app's plugin
// pages show, in dist/about/<id>/:
//   <id>-about-<lang>.tar.gz   about.json (texts of that language) and the .webp pictures it names, light and dark
//   <id>-short-<lang>.mp4      the video, 1080 × 1920 without sound
// Usage: node scripts/about/make.mjs <id|--all> [--lang ko,en] [--keep] [--local] [--only video]
//   --keep   reuses the sample data already seeded
//   --local  takes the plugin from plugins/<id> as it is now, before its version is released
//   --only   pictures or video
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT, isMain, languages, parseArgs, pluginIds, readJson } from '../lib.mjs'
import { aboutOf, images } from './about.mjs'
import { film, record } from './film.mjs'
import { CACHE, dataDir, freshData, start, useLocal } from './rig.mjs'
import { launch } from './shots.mjs'

const WIDTH = [[/^(cover|good-)/, 1200], [/^step-/, 1400], [/./, 1800]]
const AT_ONCE = 3

async function one(browser, id, lang, { keep, only }) {
  const plugin = await import(`./${id}.mjs`)
  const sample = readJson(join(ROOT, 'scripts/about/samples', `${lang}.json`))[id]
  const out = join(CACHE, 'shots', lang, id)
  if (!keep || !existsSync(dataDir(id, lang))) {
    freshData(id, lang)
    const p = await start(id, lang, { app: plugin.app?.(lang) })
    let after
    try { after = await plugin.seed(p, sample, lang) } finally { p.stop() }
    await after?.()
  }
  const p = await start(id, lang, { app: plugin.app?.(lang) })
  try {
    if (only !== 'video') { await plugin.shoot(browser, p, sample, lang, out); pack(id, lang, out) }
    if (only !== 'pictures') await short(browser, plugin, p, sample, id, lang, out)
  } finally { p.stop() }
}

async function short(browser, plugin, p, sample, id, lang, out) {
  const about = aboutOf(id, lang)
  const manifest = readJson(join(ROOT, 'plugins', id, 'plugin.json'))
  const steps = []
  const recording = Object.assign(Object.create(browser), { record: async (base, shots) => { steps.push(...await record(browser, base, lang, shots, about.steps)) } })
  await plugin.shoot(recording, p, sample, lang, out)
  steps.sort((a, b) => about.steps.findIndex((s) => s.image === a.image) - about.steps.findIndex((s) => s.image === b.image))
  mkdirSync(join(ROOT, 'dist/about', id), { recursive: true })
  const { long } = await film(browser, { steps, about, name: p.m(manifest.name.replace('$t:', '')), icon: manifest.app?.icon ?? about.icon, manifest, lang, file: join(ROOT, 'dist/about', id, `${id}-short-${lang}.mp4`) })
  console.log(`[short] ${id} ${lang} ${long.toFixed(1)} s`)
}

function run(cmd, args) {
  const r = spawnSync(cmd, args, { encoding: 'utf8' })
  if (r.status !== 0) throw new Error(`${cmd}: ${r.stderr}`)
}

function pack(id, lang, shots) {
  const about = aboutOf(id, lang)
  const stage = join(ROOT, 'dist/about', id, lang)
  rmSync(stage, { recursive: true, force: true })
  mkdirSync(stage, { recursive: true })
  for (const name of images(about)) for (const theme of ['light', 'dark']) {
    const width = WIDTH.find(([re]) => re.test(name))[1]
    run('cwebp', ['-quiet', '-q', '84', '-resize', String(width), '0', join(shots, `${name}-${theme}.png`), '-o', join(stage, `${name}-${theme}.webp`)])
  }
  writeFileSync(join(stage, 'about.json'), JSON.stringify(about))
  run('tar', ['-czf', join(ROOT, 'dist/about', id, `${id}-about-${lang}.tar.gz`), '-C', stage, ...readdirSync(stage).sort()])
  console.log(`[about] ${id} ${lang}`)
}

if (isMain(import.meta.url)) {
  const args = parseArgs(process.argv.slice(2))
  const ids = args.all ? pluginIds() : args._
  const langs = args.lang ? args.lang.split(',') : languages().required
  const jobs = ids.flatMap((id) => langs.map((lang) => [id, lang]))
  const failed = []
  if (args.local) for (const id of ids) await useLocal(id)
  const browser = await launch()
  const worker = async () => { for (let j = jobs.shift(); j; j = jobs.shift()) await one(browser, ...j, args).catch((e) => { failed.push(j.join(' ')); console.error(`[fail] ${j.join(' ')}: ${e.message}`) }) }
  await Promise.all(Array.from({ length: AT_ONCE }, worker))
  await browser.close()
  if (failed.length) process.exit(1)
}
