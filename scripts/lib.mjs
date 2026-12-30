// Shared helpers for the plugin repository scripts. No dependencies beyond Node 22.
import { readFileSync, existsSync, readdirSync, statSync } from 'node:fs'
import { join, dirname, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..')

export const PLATFORMS = ['windows-x64', 'macos-arm64', 'macos-x64', 'linux-x64', 'linux-arm64', 'any']
export const SUPPORTED_MANIFEST_VERSIONS = [1]
export const SETTING_TYPES = ['select', 'toggle', 'text', 'time', 'number', 'vault', 'model', 'secret']
/** Where a plugin sits in the app's list: what a person does at home, then what a company does by industry. */
export const CATEGORIES = [
  'money', 'schedule', 'study', 'career', 'health', 'home', 'leisure', 'content',
  'common', 'shipping', 'social_enterprise', 'manufacturing', 'public_sector', 'education', 'store',
]
/** tting-os apps/src/apps/desktop/src/shell/os/icons.ts. Any other name shows a puzzle piece. */
export const ICONS = `
  activity alarm-clock archive award baby banknote barcode bed bell bike book book-open bookmark bot box boxes
  briefcase brush bug building building-2 bus cake calculator calendar calendar-check calendar-days camera car
  chart chart-candlestick chart-column chart-line chart-pie check check-check circle-check clapperboard
  clipboard clipboard-check clipboard-list clock cloud code coffee coins compass contact container cpu credit-
  card database dog dollar-sign download droplet dumbbell factory file-check file-spreadsheet file-text film
  flag flame flask-conical folder folder-open footprints fuel gamepad-2 gauge gift globe graduation-cap hammer
  hand hand-coins handshake hard-hat headphones headset heart heart-pulse history hotel house image inbox key-
  round landmark languages laptop layers layout-dashboard layout-grid library lightbulb link list list-checks
  list-todo lock mail map map-pin medal megaphone message-circle message-square mic monitor moon mountain music
  newspaper notebook notebook-pen package package-check palette pen-line pen-tool percent phone pickaxe piggy-
  bank pill pin plane plug podcast presentation printer puzzle qr-code receipt recycle refresh-cw repeat ribbon
  rocket route ruler scale scan scissors scroll-text search send server settings shapes shield shield-check ship
  shirt shopping-bag shopping-basket shopping-cart smartphone smile sparkles sprout star stethoscope sticky-note
  store sun table tag target tent terminal thermometer ticket timer train-front trending-up trophy truck
  umbrella university user user-check users utensils video volume-2 vote wallet warehouse waves wine workflow
  wrench zap
`.trim().split(/\s+/)
/** Colors behind the icon of a plugin that is an app of its own. tting-os modules/plugins/src/manifest.rs APP_TILES. */
export const TILES = ['amber', 'coral', 'green', 'blue', 'teal', 'rose', 'slate', 'ink']
/** Smallest and largest side of its window, in the same file. */
export const WINDOW_SIDE = [320, 4000]
/** The apps a plugin can be made for. The first one is asked of every plugin. */
export const APPS = ['tting-os', 'tting-task-manager']
/** `minAppVersion` is read by tting-task-manager alone. No version of it is this high, so a plugin that is not for it stays out. */
export const NOT_FOR_TASK_MANAGER = '99.0.0'
/** Widgets on the desktop of tting-os: cells of 148 px with 12 px between them, 1 to 4 each way. */
export const WIDGET = { most: 8, side: [1, 4], id: /^[a-z][a-z0-9_]{0,40}$/ }
export const ID_RE = /^[a-z][a-z0-9_]{1,40}$/
export const SETTING_KEY_RE = /^[a-z][a-z0-9_]{0,40}$/
export const SEMVER_RE = /^\d+\.\d+\.\d+$/
/** The versions of another plugin a plugin works with. */
export const RANGE_RE = /^\^(\d+)\.(\d+)$/
/** A call one plugin gives others. */
export const METHOD_RE = /^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$/
/** Files and folders a plugin bundle may contain. */
export const BUNDLE_ALLOW = ['plugin.json', 'bin', 'ui', 'skills', 'locales', 'scripts', 'migrations', 'LICENSE', 'LICENSE.md', 'NOTICE']

export function readJson(path) {
  return JSON.parse(readFileSync(path, 'utf8'))
}

export function languages(root = ROOT) {
  const l = readJson(join(root, 'languages.json'))
  if (!l.required.includes(l.base)) throw new Error('languages.json: base must be one of required')
  return l
}

export function pluginIds(pluginsDir = join(ROOT, 'plugins')) {
  if (!existsSync(pluginsDir)) return []
  return readdirSync(pluginsDir)
    .filter((d) => !d.startsWith('.') && statSync(join(pluginsDir, d)).isDirectory())
    .filter((d) => existsSync(join(pluginsDir, d, 'plugin.json')))
    .sort()
}

/** Flattens nested locale objects into dotted keys. Non-string leaves are reported as errors by the caller. */
export function flatten(obj, prefix = '', out = {}) {
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k
    if (v !== null && typeof v === 'object' && !Array.isArray(v)) flatten(v, key, out)
    else out[key] = v
  }
  return out
}

export function semverCmp(a, b) {
  const pa = a.split('.').map(Number)
  const pb = b.split('.').map(Number)
  for (let i = 0; i < 3; i++) if (pa[i] !== pb[i]) return pa[i] - pb[i]
  return 0
}

/** Longest text of one version in CHANGELOG.md. It is shown on the plugin's page in the app and travels inside registry.json. */
export const NOTES_MAX_CHARS = 8000

/** The text under `## <version>` in a CHANGELOG.md, or null when that version has no section. */
export function changelogSection(text, version) {
  const lines = text.replaceAll('\r\n', '\n').split('\n')
  const start = lines.findIndex((l) => l.trim() === `## ${version}`)
  if (start < 0) return null
  const len = lines.slice(start + 1).findIndex((l) => l.startsWith('## '))
  return lines.slice(start + 1, len < 0 ? undefined : start + 1 + len).join('\n').trim() || null
}

export function releaseNotes(pluginDir, version) {
  const file = join(pluginDir, 'CHANGELOG.md')
  return existsSync(file) ? changelogSection(readFileSync(file, 'utf8'), version) : null
}

export function walk(dir, base = dir, out = []) {
  if (!existsSync(dir)) return out
  for (const name of readdirSync(dir)) {
    const p = join(dir, name)
    const s = statSync(p)
    if (s.isDirectory()) walk(p, base, out)
    else out.push(p.slice(base.length + 1).split('\\').join('/'))
  }
  return out
}

export function parseArgs(argv) {
  const args = { _: [] }
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i]
    if (a.startsWith('--')) {
      const k = a.slice(2)
      const next = argv[i + 1]
      if (next === undefined || next.startsWith('--')) args[k] = true
      else { args[k] = next; i++ }
    } else args._.push(a)
  }
  return args
}

/** True when the module is the script Node was started with (works on Windows paths too). */
export function isMain(metaUrl) {
  return process.argv[1] !== undefined && metaUrl === pathToFileURL(resolve(process.argv[1])).href
}
