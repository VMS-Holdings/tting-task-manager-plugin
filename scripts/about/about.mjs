// The introduction of a plugin: plugins/<id>/about/about.json names the pictures and texts, plugins/<id>/about/<lang>.json holds the texts.
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT, flatten, readJson } from '../lib.mjs'

const SECTIONS = ['screens', 'good', 'steps']
const LANES = ['from', 'work', 'to']
const IMAGE_RE = /^[a-z][a-z0-9-]{0,40}$/

export const hasAbout = (id, pluginsDir = join(ROOT, 'plugins')) => existsSync(join(pluginsDir, id, 'about', 'about.json'))
/** Picture names, each taken as <name>-light and <name>-dark. */
export const images = (about) => ['cover', ...SECTIONS.flatMap((s) => about[s].map((x) => x.image))]
const texts = (about) => [about.short ?? {}, ...SECTIONS.flatMap((s) => about[s]), ...LANES.flatMap((l) => about.flow?.[l] ?? [])].flatMap((x) => [x.title, x.body]).filter((x) => x !== undefined)

/** What about.json holds, with every `$t:key` replaced by its text in `words`, the file of one language. */
export function withWords(about, words) {
  const flat = flatten(words)
  return JSON.parse(JSON.stringify(about), (_, v) => (typeof v === 'string' && v.startsWith('$t:') ? flat[v.slice(3)] : v))
}
export function aboutOf(id, lang, pluginsDir = join(ROOT, 'plugins')) {
  const at = (name) => readJson(join(pluginsDir, id, 'about', `${name}.json`))
  return withWords(at('about'), at(lang))
}

/** What the first scene of the video says in large letters. The app draws the same scene in its list before the video arrives. */
export const headlineOf = (about) => about.short?.title ?? about.good[0]?.title ?? about.screens[0]?.title

/** The colour of a plugin that names no `app.tile`. */
const TILE_OF = {
  money: 'green', schedule: 'blue', study: 'amber', career: 'teal', health: 'rose', home: 'coral', leisure: 'teal', content: 'rose',
  common: 'blue', shipping: 'teal', social_enterprise: 'green', manufacturing: 'slate', public_sector: 'blue', education: 'amber', store: 'coral',
}
export const tileOf = (manifest) => manifest.app?.tile ?? TILE_OF[manifest.category]

/** What the i18n gate checks when a plugin has an introduction. */
export function checkAbout(dir, langs) {
  const folder = join(dir, 'about')
  if (!existsSync(join(folder, 'about.json'))) return []
  const about = readJson(join(folder, 'about.json'))
  const reasons = []
  const used = new Set()
  for (const v of texts(about)) {
    if (v.startsWith('$t:')) used.add(v.slice(3))
    else reasons.push(`about/about.json: "${v}" must be "$t:<key>"`)
  }
  for (const name of images(about)) if (!IMAGE_RE.test(name ?? '')) reasons.push(`about/about.json: bad picture name "${name}"`)
  for (const lang of langs.required) {
    const file = join(folder, `${lang}.json`)
    if (!existsSync(file)) { reasons.push(`missing about/${lang}.json`); continue }
    const words = flatten(readJson(file))
    const missing = [...used].filter((k) => typeof words[k] !== 'string' || !words[k].trim())
    const extra = Object.keys(words).filter((k) => !used.has(k))
    if (missing.length) reasons.push(`about/${lang}.json: missing ${missing.join(', ')}`)
    if (extra.length) reasons.push(`about/${lang}.json: unused ${extra.join(', ')}`)
  }
  return reasons
}
