// What can be seen without building: the rules of HARNESS.md, "The contract", that a plugin's files show.
// Manifest, languages, connections and bundles have their own scripts and are not looked at again here.
import { existsSync, readFileSync } from 'node:fs'
import { extname, join } from 'node:path'
import { APPS, ROOT, flatten, readJson, walk } from '../lib.mjs'
import { asked } from './rules.mjs'
import { safetyFindings } from './safety.mjs'
import { built, codeMask, written } from './source.mjs'

export const KIT_CORE = join(ROOT, 'kit/ui/core.js')
export const KIT_PLACE = join(ROOT, 'kit/ui/place.js')
export const EXAMPLE = 'hello'
/** The versions of the contract a plugin can say it keeps in full, and the one `new` writes. */
export const VERSIONS = [1, 2]
export const HARNESS = VERSIONS.at(-1)

const PRESSABLE = new Set(['button', 'a', 'summary'])
const FIELD = new Set(['input', 'select', 'textarea'])
const PRESS_ROLE = /button|tab|option|menuitem|switch|checkbox|radio|link|treeitem|combobox|slider/
const NAME = ['aria-label', 'aria-labelledby', 'title']
const TEXT = ['text', 'textContent', 'innerHTML', 'html']
const STATE = ['aria-selected', 'aria-pressed', 'aria-current', 'aria-checked', 'aria-expanded']
const CHOSEN = /\?\s*['"`][^'"`]*\b(on|sel|selected|active|current|picked|chosen)\b/
const BACKDROP = /behind|scrim|overlay|backdrop|shade|veil|mask|dim/i
/** Off the screen on purpose, such as the box a copy goes through. */
const away = (map) => map.has('hidden') || /true/.test(map.get('aria-hidden') ?? '') || /9999|\b(sr|away|unseen|offscreen|visually-hidden)\b/.test(`${map.get('style')} ${map.get('class')}`)
const has = (map, keys) => keys.some((k) => map.has(k) && !/^(''|""|null|undefined)?$/.test(map.get(k)))
const picture = (text) => /^[\w$]*(svg|ico|icon|glyph|spin|spinner|chevron|arrow|caret|dot)[\w$]*\(/i.test(text) || (/^(['"`])[^\p{L}\p{N}$]*\1$/u.test(text))
const label = (e) => `<${e.tag}${e.map.get('id') ? ` id=${e.map.get('id').replace(/['"]/g, '')}` : e.map.get('class') ? ` class=${e.map.get('class').replace(/\s+/g, ' ').slice(0, 40)}` : ''}>`

/** The rules both ways of building an element share. `open`: something about the element is not known here. */
function judge(e, { open, silent, labelled }) {
  const out = []
  if (away(e.map)) return out
  const role = e.map.get('role') ?? ''
  const press = PRESSABLE.has(e.tag) || (!FIELD.has(e.tag) && PRESS_ROLE.test(role))
  const type = (e.map.get('type') ?? '').replace(/['"]/g, '')
  if (press && !open && silent && !has(e.map, [...NAME, ...TEXT]) && !e.map.has('id')) out.push(['unnamed', `${label(e)} has no text and no aria-label`])
  if (FIELD.has(e.tag) && !open && !labelled && !['hidden', 'submit', 'button'].includes(type) && !has(e.map, [...NAME, 'placeholder', 'id'])) out.push(['unnamed', `${label(e)} has no aria-label`])
  if (e.map.has('onclick') && !press && !FIELD.has(e.tag) && e.tag !== 'label' && !open && !role && !BACKDROP.test(e.map.get('class') ?? '') && !/target|stopPropagation/.test(e.map.get('onclick'))) out.push(['unseen', `${label(e)} can be clicked and is not a button: the assistant cannot see it`])
  if (press && !open && CHOSEN.test(e.map.get('class') ?? '') && !STATE.some((k) => e.map.has(k))) out.push(['unmarked', `${label(e)} shows that it is chosen by its class only`])
  if (e.tag === 'input' && type === 'password' && !e.map.has('data-tting-private')) out.push(['open_secret', `${label(e)} takes a secret and has no data-tting-private`])
  return out
}

export function screenFindings(name, src) {
  const out = []
  const add = (line, found) => { for (const [rule, text] of found) out.push({ rule, text, file: name, line }) }
  if (['.html', '.htm'].includes(extname(name))) {
    const plain = src.replace(/<(script|style)[\s\S]*?<\/\1>|<!--[\s\S]*?-->/gi, (m) => m.replace(/[^\n]/g, ' '))
    html(plain, () => true)
    for (const m of src.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/gi)) code(m[1], src.slice(0, m.index + m[0].indexOf('>') + 1).split('\n').length - 1)
  } else code(src, 0)
  function code(text, above) {
    const mask = codeMask(text)
    // A screen that sets names later may do it for any of its pictures.
    const later = /setAttribute\(\s*['"]aria-label|\.(ariaLabel|title)\s*=[^=]/.test(text)
    for (const e of built(text, mask)) {
      // Only an element right inside another one is known to have no label around it.
      const labelled = !e.within.length || e.within[0].endsWith('()') || e.within.some((w) => /label|field/i.test(w))
      const holds = e.children.some((c) => /['"](button|a)['"]|btn\(|link\(|Btn\(/i.test(c))
      // Without content it may get its text later.
      const found = judge(e, { open: e.open, silent: !later && e.children.length > 0 && e.children.every(picture), labelled })
      add(e.line + above, found.filter(([rule]) => rule !== 'unseen' || !holds))
    }
    html(text, (i) => !mask[i], above)
  }
  function html(text, inText, above = 0) {
    for (const e of written(text, inText)) {
      const filled = [...e.map.keys()].some((k) => k === '${' || /^data-(t|i18n|label|text)/.test(k))
      const words = e.inner.replace(/<[^>]*>/g, ' ').trim()
      add(e.line + above, judge(e, { open: filled, silent: !/[\p{L}\p{N}]/u.test(words), labelled: true }))
    }
  }
  return out
}

/** What still stands from the example a plugin was copied from. */
function exampleLeft(dir) {
  const out = []
  const add = (file, line, text) => out.push({ rule: 'example_left', file, line, text })
  const NAMES = /\bhello[_-]|\bGreeting\b|\bgreet::|\bmod greet\b|\$t:(screens|steps)\.greet\b/
  for (const f of walk(dir).filter((f) => /^(src|ui|skills|migrations|about)\//.test(f) && /\.(rs|js|html|css|md|sql|json)$/.test(f))) {
    if (/(^|\/)(\d+_greetings\.sql|greet\.rs|greet\/)/.test(f)) add(f, 1, 'this file is from the hello example')
    readFileSync(join(dir, f), 'utf8').split('\n').forEach((l, n) => { if (NAMES.test(l)) add(f, n + 1, 'left from the hello example') })
  }
  const [mine, hello] = [dir, join(ROOT, 'plugins', EXAMPLE)].map((d) => readJson(join(d, 'plugin.json')).app)
  if (mine && mine.icon === hello.icon && mine.tile === hello.tile) add('plugin.json', 1, '"app" has the icon and the color of the hello example')
  const en = join(dir, 'locales/en.json')
  const example = join(ROOT, 'plugins', EXAMPLE, 'locales/en.json')
  if (existsSync(en) && existsSync(example)) {
    const theirs = flatten(readJson(example))
    for (const [k, v] of Object.entries(flatten(readJson(en)))) if (v === theirs[k] && /greet|hello/i.test(`${k} ${v}`)) add('locales/en.json', 1, `"${k}" is the text of the hello example`)
  }
  return out
}

/** The dialogs of the browser do not open in the app's frame, and the code goes on as if the person had said no. */
function dialogFindings(files) {
  const all = files.map(([, src]) => src).join('\n')
  const out = []
  for (const [file, src] of files) {
    const mask = codeMask(src)
    for (const m of src.matchAll(/(?<![\w$.])(window\.)?(alert|confirm|prompt)\(/g)) {
      if (!mask[m.index] || (!m[1] && new RegExp(`\\bfunction ${m[2]}\\b|\\b(const|let|var) ${m[2]}\\b|[,{(]\\s*${m[2]}\\s*[,)}=]`).test(all))) continue
      out.push({ rule: 'browser_dialog', file, line: src.slice(0, m.index).split('\n').length, text: `calls ${m[2]}() of the browser, which does nothing in the app` })
    }
  }
  return out
}
/** Motion in the style sheets. */
function motionFindings(files) {
  const plain = files.map(([file, src]) => [file, src.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))])
  const out = []
  for (const [file, src] of plain) for (const m of src.matchAll(/(?<![\w-])transition(?:-property)?:\s*all\b/g)) out.push({ rule: 'moves_all', file, line: src.slice(0, m.index).split('\n').length, text: 'moves every property that changes, also the ones nobody should see moving' })
  const moving = plain.find(([, src]) => /(?<![\w-])(animation|transition):\s*(?!none)[^;}]*\d/.test(src))
  if (moving && !plain.some(([, src]) => src.includes('prefers-reduced-motion'))) out.push({ rule: 'moves_on', file: moving[0], text: 'moves, and has no `@media (prefers-reduced-motion: reduce)`' })
  return out
}
/** What a person has to know before they install a plugin and no text of its page or description says. */
function pageFindings(dir, manifest) {
  const about = join(dir, 'about')
  // From version 2 on `no_short` says the same.
  if (!existsSync(join(about, 'about.json'))) return manifest.ui && asked(manifest.harness, 'no_short') ? [] : [{ rule: 'no_page', file: 'about/about.json', text: 'is missing: in the app nobody sees what the plugin looks like before they install it' }]
  const words = [join(about, 'en.json'), join(dir, 'locales/en.json')].filter(existsSync).map((f) => (f.startsWith(about) ? readFileSync(f, 'utf8') : JSON.stringify(readJson(f).description ?? ''))).join(' ').toLowerCase()
  return (manifest.permissions?.run ?? []).filter((name) => !words.includes(name.toLowerCase())).map((name) => ({ rule: 'untold', file: 'about/en.json', text: `the plugin runs "${name}", and neither its page nor its description says that a person needs it` }))
}
const hasTests = (dir, id) => [...walk(join(dir, 'src')), ...walk(join(dir, 'tests')).map((f) => `../tests/${f}`)].some((f) => f.endsWith('.rs') && /#\[(\w+::)*test\]/.test(readFileSync(join(dir, 'src', f), 'utf8')))
  || walk(join(ROOT, 'scripts/test')).some((f) => f.startsWith(`${id.replaceAll('_', '-')}`) && f.endsWith('.test.mjs'))

/** `{ rule, text, file?, line? }` for each place a plugin's files do not keep the contract. */
export function staticFindings(dir, manifest) {
  const out = []
  const ui = join(dir, 'ui')
  const strict = VERSIONS.includes(manifest.harness)
  const { app, apps } = manifest
  const lacks = manifest.ui ? [['icon', app?.icon], ['tile', app?.tile], ['dock', app?.dock], ['window.width', app?.window?.width], ['window.height', app?.window?.height]].filter(([, v]) => v === undefined || v === null).map(([k]) => k) : []
  if (lacks.length) out.push({ rule: 'no_app', file: 'plugin.json', text: app ? `"app" has no ${lacks.join(', ')}` : 'has no "app": the plugin gets no icon in the Dock and no window of its own' })
  if (!apps?.[APPS[0]]) out.push({ rule: 'no_apps', file: 'plugin.json', text: apps ? `"apps" has no ${APPS[0]}: a plugin is made for it first` : 'has no "apps": nobody can tell which app it is for' })
  if (manifest.ui && !app?.widgets?.length) out.push({ rule: 'no_widget', file: 'plugin.json', text: '"app" has no "widgets": nothing of it shows on the desktop of tting-os' })
  const about = join(dir, 'about/about.json')
  const page = existsSync(about) ? readJson(about) : {}
  const lacking = [['steps', page.steps?.length], ['short.title', page.short?.title]].filter(([, v]) => !v).map(([k]) => k)
  if (manifest.ui && lacking.length) out.push({ rule: 'no_short', file: 'about/about.json', text: existsSync(about) ? `has no ${lacking.join(' and no ')}` : 'is missing: the plugin has no page, and no video on it' })
  const files = (types) => walk(ui).filter((f) => types.includes(extname(f)) && !/\.min\./.test(f)).map((f) => [`ui/${f}`, readFileSync(join(ui, f), 'utf8')])
  for (const [f, src] of files(['.js', '.mjs', '.html', '.htm'])) out.push(...screenFindings(f, src))
  out.push(...dialogFindings(files(['.js', '.mjs'])), ...motionFindings(files(['.css', '.html'])), ...pageFindings(dir, manifest), ...safetyFindings(dir, manifest))
  if (existsSync(join(dir, 'src')) && !hasTests(dir, manifest.id)) out.push({ rule: 'no_tests', file: 'src/tests.rs', text: 'the plugin has no test' })
  const place = join(ui, 'place.js')
  if (existsSync(place) && readFileSync(place, 'utf8') !== readFileSync(KIT_PLACE, 'utf8')) out.push({ rule: 'kit_place', file: 'ui/place.js', text: 'differs from kit/ui/place.js: copy it again with `npm run harness -- sync <id>`' })
  if (strict) {
    const core = join(ui, 'core.js')
    if (manifest.ui && !existsSync(core)) out.push({ rule: 'kit_core', file: 'ui/core.js', text: 'is missing: copy kit/ui/core.js' })
    else if (manifest.ui && readFileSync(core, 'utf8') !== readFileSync(KIT_CORE, 'utf8')) out.push({ rule: 'kit_core', file: 'ui/core.js', text: 'differs from kit/ui/core.js: move your own helpers to another file, then copy it again with `npm run harness -- sync <id>`' })
    if (manifest.id !== EXAMPLE) out.push(...exampleLeft(dir))
  }
  return out
}
