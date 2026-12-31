// The video of a plugin's page: 1080 × 1920, without sound. The steps of the page are done once more on the real screen, by the same
// `go` that takes their pictures. What is kept is the screen each time it changed and where was pressed; the cursor, the camera and the
// texts are drawn over that afterwards, so a wait of a minute is half a second in the video.
import { spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { APP } from './rig.mjs'

export const SIZE = { w: 1080, h: 1920 }
const FPS = 30
/** Where the plugin's screen is in the picture. Texts to be read stay between y 288 and 1248, where no phone app draws over them. */
const CARD = { x: 60, y: 588, w: 960, h: 1200 }
/** Widths of the window the steps are done in, narrowest first: in the first one the whole of it is as wide as the card. The last is the picture's own. */
const WINDOWS = [{ w: 480, h: 600 }, { w: 640, h: 800 }, null]
/** How much of the plugin's screen the camera sees, in its own pixels: at the start of a step, where something is pressed, and at the result. */
const SEES = { all: 720, act: 400, result: 460 }
const TITLE_S = 2.4, END_S = 1.6, HOLD_S = 1.5, STEP_MOST_S = 6, STEP_LEAST_S = 3.4
const TYPED = 10
const SAMPLE = { en: 'Example data', ja: 'データは例です', 'zh-Hans': '示例数据', ko: '예시 자료', es: 'Datos de ejemplo', fr: 'Données fictives', 'pt-BR': 'Dados de exemplo' }

// ---- what happens on the screen

const ACTS = new Set(['click', 'dblclick', 'fill', 'press', 'pressSequentially', 'selectOption', 'check', 'uncheck', 'setChecked', 'hover'])
const isPart = (v) => v !== null && typeof v === 'object' && (typeof v.locator === 'function' || typeof v.frameLocator === 'function')
const plainOf = new WeakMap()
const plain = (v) => plainOf.get(v) ?? (v && Object.getPrototypeOf(v) === Object.prototype ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, plain(x)])) : v)

/** The page or a part of it, where every action goes through `rec`. */
export function watched(part, rec) {
  if (Array.isArray(part)) return part.map((p) => watched(p, rec))
  if (!isPart(part)) return part
  const proxy = new Proxy(part, {
    get(t, k) {
      const v = t[k]
      if (typeof v !== 'function') return v
      return (...args) => {
        const given = args.map(plain)
        if (ACTS.has(k) && typeof t.boundingBox === 'function') return rec.act(t, k, given)
        const r = v.apply(t, given)
        if (k === 'reload') return r.then(async (x) => { await rec.begin(); return x })
        return typeof r?.then === 'function' ? r.then(async (x) => { await rec.look(); return watched(x, rec) }) : watched(r, rec)
      }
    },
  })
  plainOf.set(proxy, part)
  return proxy
}

/** The names in quotes in a title, the last one first: that is what is pressed in the end. */
export const namedIn = (title) => [...title.matchAll(/[“‘「『«]\s*([^”’」』»]+?)\s*[”’」』»]/gu)].map((m) => m[1]).reverse()
const PRESSED = 'button, [role="button"], [role="tab"], a, summary, label'

/** `fill` selects what is in a box before it writes the next letters, and a picture can fall in between. */
const NO_SELECTION = '::selection { background: transparent !important; color: inherit !important }'

/**
 * `states`: pictures of the screen, the first is the plugin as it opens. `events`: { act, key, label, x, y, states } for what the person does,
 * { states } for what the screen did by itself. `began`: the picture the step begins with.
 */
export function recorder(page) {
  const rec = { states: [], events: [], began: 0 }
  const labelOf = (part) => part.evaluate((el) => (el.innerText || el.getAttribute('aria-label') || '').replace(/\s+/g, ' ').trim().slice(0, 80)).catch(() => '')
  const snap = async () => {
    const shot = await page.screenshot({ type: 'jpeg', quality: 92, style: NO_SELECTION })
    if (!rec.states.length || !shot.equals(rec.states.at(-1))) rec.states.push(shot)
    return rec.states.length - 1
  }
  const now = () => rec.states.length - 1
  rec.look = async () => { const before = now(); const s = await snap(); if (s !== before) rec.events.push({ states: [s] }) }
  /** Once the page is there. A script that loads it again is setting up what the step begins with. */
  rec.begin = async () => { await page.waitForTimeout(1500); rec.began = await snap(); rec.events.length = 0 }
  rec.act = async (target, kind, args) => {
    const one = target.first()
    await one.scrollIntoViewIfNeeded({ timeout: 10_000 }).catch(() => {})
    await rec.look()
    const box = await one.boundingBox().catch(() => null)
    const e = { act: kind, key: `${kind} ${target} ${JSON.stringify(args)}`, label: await labelOf(one), states: [], ...(box && { x: box.x + Math.min(box.width / 2, 160), y: box.y + box.height / 2 }) }
    const note = async () => { const s = await snap(); if (s !== e.states.at(-1)) e.states.push(s) }
    const text = kind === 'fill' && typeof args[0] === 'string' ? args[0] : ''
    const typed = text.length > 1 && await one.evaluate((el) => el.tagName === 'TEXTAREA' || el.isContentEditable || (el.tagName === 'INPUT' && ['text', 'search', ''].includes(el.getAttribute('type') ?? ''))).catch(() => false)
    if (typed) for (let i = 1; i < TYPED; i++) { const n = Math.floor(text.length * i / TYPED); if (n && n !== Math.floor(text.length * (i - 1) / TYPED)) { await target.fill(text.slice(0, n)); await note() } }
    const done = await target[kind](...args)
    await page.waitForTimeout(60)
    await note()
    await page.waitForTimeout(300)
    await note()
    rec.events.push(e)
    return done
  }
  /**
   * A script may stop before the button its title names, since a press would change what the other pictures show. The cursor goes there and
   * nothing is pressed.
   */
  rec.point = async (f, title) => {
    const free = namedIn(title).filter((name) => !rec.events.some((e) => e.act && e.label === name))
    for (const name of free) for (const one of (await f.locator(PRESSED).filter({ hasText: name, visible: true }).all()).reverse()) {
      if (await labelOf(one) !== name || await one.isDisabled().catch(() => true)) continue
      await one.scrollIntoViewIfNeeded({ timeout: 2000 }).catch(() => {})
      await rec.look()
      const box = await one.boundingBox()
      const onTop = await one.evaluate((el) => { const b = el.getBoundingClientRect(), at = el.ownerDocument.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2); return !!at && el.contains(at) })
      if (!box || !onTop) continue
      rec.events.push({ act: 'click', point: true, key: `point ${name}`, label: name, x: box.x + Math.min(box.width / 2, 160), y: box.y + box.height / 2, states: [] })
      return
    }
  }
  rec.end = async (box) => { rec.box = box ?? null; rec.last = await snap(); return rec }
  return rec
}

/** Does the steps of a page in the order of `about.steps`. `shots` is what the plugin's script gives to `take`; pictures of no step are left out. */
export async function record(browser, base, lang, shots, steps) {
  const out = []
  for (const s of steps.map((x) => { const shot = shots.find((one) => one.name === x.image); return shot && { ...shot, title: x.title } }).filter(Boolean)) {
    let why = null
    for (const size of WINDOWS) {
      try { out.push(await once(browser, base, lang, s, size ?? { w: s.w ?? 1280, h: s.h ?? 800 }, size !== null)); why = null; break } catch (e) { why = e; console.error(`[short] ${lang} ${s.name}${size ? ` at ${size.w}` : ''}: ${e.message.split('\n')[0]}`) }
    }
    if (why) throw new Error(`${lang} video ${s.name}: ${why.message.split('\n')[0]}`)
  }
  return out
}

/** `narrow`: the screen has to fit, else a wider window is tried. */
async function once(browser, base, lang, s, { w, h }, narrow) {
  const context = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 3, locale: lang, timezoneId: 'Asia/Seoul', colorScheme: 'light' })
    try {
      await s.before?.(context)
      const page = await context.newPage()
      if (narrow) page.setDefaultTimeout(8000)
      await page.goto(`${base}/?theme=light`)
      const f = page.frameLocator('#f')
      await f.locator('body').waitFor()
      const rec = recorder(page)
      await rec.begin()
      const over = () => page.evaluate(() => { const e = document.getElementById('f').contentDocument.documentElement; return e.scrollWidth - e.clientWidth })
      if (narrow && await over() > 8) throw new Error('the screen is wider than the window')
      await s.go?.(watched(f, rec), watched(page, rec))
      await page.waitForTimeout(500)
      await page.evaluate(() => document.getElementById('f').contentDocument.activeElement?.blur())
      await rec.point(f, s.title)
      await rec.end(await s.clip?.(f))
      return { image: s.name, w, h, ...rec, opens: s.opens === 'result' ? rec.last : 0 }
    } finally { await context.close() }
}

// ---- when it is shown

/** One step in seconds from its start: which picture, where the cursor and the camera are, what is pressed. `skip`: events the step before has shown. */
export function planStep(step, skip = 0, from = null) {
  const long = (e) => (e.act ? 0.95 : 0.5) + (e.states.length > 2 ? e.states.length * 0.07 : 0)
  let events = step.events.slice(skip)
  let first = events.length ? step.events.slice(0, step.events.length - events.length).at(-1)?.states.at(-1) ?? step.began ?? 0 : step.last
  // What does not fit is left out from the front: a step is about what is done last.
  while (events.length > 1 && events.reduce((n, e) => n + long(e), 0) > STEP_MOST_S - HOLD_S) { first = events[0].states.at(-1) ?? first; events = events.slice(1) }
  const acts = events.filter((e) => e.act && e.x !== undefined)
  const start = acts[0] ?? { x: step.box ? step.box.x + step.box.width / 2 : step.w / 2, y: step.box ? step.box.y : 0 }
  const states = [{ t: 0, state: first, fade: 0 }]
  const cursor = [{ t: 0, ...(from ?? { x: Math.min(step.w - 40, start.x + 170), y: Math.min(step.h - 40, start.y + 210) }) }]
  const camera = [{ t: 0, x: start.x, y: start.y, sees: SEES.all }]
  const presses = []
  let t = 0.35
  for (const e of events) {
    if (e.act && e.x !== undefined) {
      cursor.push({ ...cursor.at(-1), t }, { t: t + 0.4, x: e.x, y: e.y })
      camera.push({ ...camera.at(-1), t }, { t: t + 0.45, x: e.x, y: e.y, sees: Math.max(SEES.act, step.w <= WINDOWS[1].w ? step.w * 0.9 : 0) })
      t += 0.45
      if (e.act !== 'hover') presses.push({ t, x: e.x, y: e.y })
      t += 0.1
    }
    const typing = e.states.length > 2
    for (const [i, state] of e.states.entries()) { states.push({ t, state, fade: typing && i ? 0 : 0.14 }); t += typing ? 0.07 : 0.12 }
    t += e.act ? 0.28 : 0.38
  }
  if (states.at(-1).state !== step.last) states.push({ t, state: step.last, fade: 0.18 })
  return { states, cursor, camera, presses, acts: acts.length, changed: [first, step.last], box: step.box, t, long: Math.max(STEP_LEAST_S, t + HOLD_S) }
}

/** How many events at the start of a step the step before has shown: the same presses, and what the screen did by itself after them. */
export const shared = (before, step) => {
  const acts = (s) => s?.events.flatMap((e, at) => (e.act ? [{ key: e.key, at }] : [])) ?? []
  const x = acts(before), y = acts(step)
  let n = 0
  while (n < x.length && n < y.length && x[n].key === y[n].key) n++
  // With no press after them, what the screen did by itself is what this step is about.
  return n ? y[n]?.at ?? y[n - 1].at + 1 : 0
}

/** The step before went to a button without pressing it, and this one does press it: that has been seen too. */
const seen = (before, step) => {
  const n = shared(before, step), last = before?.events.at(-1)
  if (!last?.point || step.events[n]?.label !== last.label) return n
  const next = step.events.findIndex((e, i) => i > n && e.act)
  return next < 0 ? n + 1 : next
}

/**
 * Everything in seconds. The video opens with the line of the page over the plugin as it is when it is opened: that is the picture before it
 * plays. A first step that begins on an empty screen says `opens: 'result'` in its picture, and the video opens with what the step ends with.
 */
export function plan(steps, titles) {
  let at = TITLE_S
  const parts = steps.map((s, i) => {
    const p = { ...planStep(s, seen(steps[i - 1], s)), step: i, title: titles[i], from: at }
    at += p.long
    return p
  })
  return { parts, title: TITLE_S, end: at, long: at + END_S }
}

// ---- how it is drawn

/**
 * A headline cut where its line may be broken. The name of a button in quotes stays whole. In Japanese and Chinese no line begins with a particle,
 * an ending or a closing mark, nor ends between a number and what it counts or after a word that leans on the next one. The page gets this as text.
 */
export function pieces(text, lang) {
  if (!/^(ja|zh)/.test(lang)) return text.split(/(?<=\s)(?![^‘“「«]*(?:[”」»]|’(?!\p{Script=Latin})))/u)
  const zh = lang.startsWith('zh'), leans = /^[在和与把将用到从再并就为按对向给被让点每这那几一不有后可先已想做合]$/u
  const stays = /^(?:(?![「『（《“‘])\p{P}|ー|[ぁ-ん]$|[ぁ-ん]?(?:から|まで|だけ|ずつ|ない|ごとに?|ばいい|おく|つい|ます|ました|ません|です|する|します)$)/u
  const cut = (t) => /^[「『（《“‘]/u.test(t) ? [t] : t.split(zh ? /(?<=[中里上])(?=点)/ : /(?=ばいい)|(?<=ばいい)/).flatMap((x) => [...new Intl.Segmenter(lang, { granularity: 'word' }).segment(x)].map((w) => w.segment))
  const joins = (last, w) => stays.test(w) || /\d[かヶ ]?$/.test(last) || (/[ァ-ヶー]$/.test(last) && /^[ァ-ヶ]/.test(w))
    || (/^\p{Script=Han}$/u.test(w) && (zh ? !leans.test(w) && !/[，、。：；]$/.test(last) : /\p{Script=Han}$/u.test(last))) || (zh && /(?:^|\p{P})\p{Script=Han}$/u.test(last))
  const out = []
  for (const w of text.split(/([「『（《“‘][^」』）》”’]*[」』）》”’])/u).flatMap(cut)) { if (out.length && joins(out.at(-1), w)) out[out.length - 1] += w; else if (w) out.push(w) }
  return out
}

/** The colour of a plugin that names no `app.tile`. */
const TILE_OF = {
  money: 'green', schedule: 'blue', study: 'amber', career: 'teal', health: 'rose', home: 'coral', leisure: 'teal', content: 'rose',
  common: 'blue', shipping: 'teal', social_enterprise: 'green', manufacturing: 'slate', public_sector: 'blue', education: 'amber', store: 'coral',
}

/** Names the app draws with another picture of lucide (`ICONS` in its shell/os/icons.ts). */
const DRAWN_AS = { chart: 'chart-candlestick', table: 'table-2' }
const iconPaths = async (name) => (await import(join(APP, `src/apps/desktop/node_modules/lucide-react/dist/esm/icons/${DRAWN_AS[name] ?? name}.mjs`))).__iconData.node
const token = (name) => new RegExp(`--${name}:\\s*(#[0-9a-f]{6})`, 'i').exec(readFileSync(join(APP, 'src/modules/ui/src/tokens.css'), 'utf8'))?.[1]

/** Runs in the page: draws any moment of the video on a canvas. */
async function studio({ plan, steps, words, look, SIZE, CARD, SEES }) {
  const c = document.querySelector('canvas'), g = c.getContext('2d')
  const load = (src) => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = no; i.src = src })
  const pictures = await Promise.all(steps.map((s) => Promise.all(s.states.map((b) => load(`data:image/jpeg;base64,${b}`)))))
  const font = (px, weight = 700) => `${weight} ${px}px ${look.font}`
  const ease = (x) => (x <= 0 ? 0 : x >= 1 ? 1 : x < 0.5 ? 4 * x ** 3 : 1 - (-2 * x + 2) ** 3 / 2)
  const between = (keys, t) => {
    const i = keys.findLastIndex((k) => k.t <= t), a = keys[Math.max(0, i)], b = keys[i + 1]
    if (!b) return a
    const p = ease((t - a.t) / (b.t - a.t))
    return Object.fromEntries(Object.keys(a).map((k) => [k, a[k] + (b[k] - a[k]) * p]))
  }

  /** Where two pictures differ, in pixels of the plugin's screen. */
  function differs(s, [a, b]) {
    const w = 160, h = Math.round(w * steps[s].h / steps[s].w), k = steps[s].w / w
    const read = (i) => { const x = new OffscreenCanvas(w, h).getContext('2d'); x.drawImage(pictures[s][i], 0, 0, w, h); return x.getImageData(0, 0, w, h).data }
    const [p, q] = [read(a), read(b)]
    let box = null
    for (let i = 0; i < p.length; i += 4) if (Math.abs(p[i] - q[i]) + Math.abs(p[i + 1] - q[i + 1]) + Math.abs(p[i + 2] - q[i + 2]) > 36) {
      const x = i / 4 % w, y = Math.floor(i / 4 / w)
      box = box ? { l: Math.min(box.l, x), t: Math.min(box.t, y), r: Math.max(box.r, x), b: Math.max(box.b, y) } : { l: x, t: y, r: x, b: y }
    }
    return box && { x: box.l * k, y: box.t * k, width: (box.r - box.l + 1) * k, height: (box.b - box.t + 1) * k }
  }
  const tall = CARD.h / CARD.w
  /** The camera on a box: its middle when it fits, else its beginning, where the reading starts. */
  const on = (box, sees) => ({ sees, x: box.width <= sees ? box.x + box.width / 2 : box.x + sees / 2 - 12, y: box.height <= sees * tall ? box.y + box.height / 2 : box.y + sees * tall / 2 - 12 })
  for (const p of plan.parts) {
    const box = differs(p.step, p.changed) ?? p.box ?? { x: 0, y: 0, width: steps[p.step].w, height: steps[p.step].h }
    p.result = on(box, steps[p.step].w <= 640 ? steps[p.step].w : Math.min(SEES.all, Math.max(SEES.result, Math.min(box.width + 48, SEES.all))))
    if (!p.acts) p.camera = [{ t: 0, ...on(box, SEES.all) }]
    p.camera.push({ ...p.camera.at(-1), t: Math.max(p.camera.at(-1).t, p.t - 0.15) }, { t: p.t + 0.4, ...p.result }, { t: p.long, ...p.result, sees: p.result.sees * 0.95 })
  }

  const cache = new Map()
  /** Lines of about the same width, broken between words, in letters small enough for `most` lines and `high` pixels. */
  function lines(text, px, width, most, high = Infinity) {
    const id = `${px}|${text}`
    if (cache.has(id)) return cache.get(id)
    const words = pieces(text, look.lang)
    const fill = (size, max) => { g.font = font(size); const out = ['']; for (const w of words) { if (out.at(-1) && g.measureText((out.at(-1) + w).trimEnd()).width > max) out.push(''); out[out.length - 1] += w } return out.map((l) => l.trim()) }
    let size = px
    const fits = (rows) => rows.length <= most && rows.length * size * 1.28 <= high && rows.every((l) => g.measureText(l).width <= width)
    while (size > 34 && !fits(fill(size, width))) size -= 2
    const n = fill(size, width).length
    let lo = width / 2, hi = width
    while (hi - lo > 4) { const mid = (lo + hi) / 2; if (fill(size, mid).length <= n) hi = mid; else lo = mid }
    const made = { size, rows: fill(size, hi) }
    cache.set(id, made)
    return made
  }
  const write = ({ size, rows }, x, y, color = look.ink) => { g.font = font(size); g.fillStyle = color; g.textAlign = 'left'; g.textBaseline = 'top'; rows.forEach((r, i) => g.fillText(r, x, y + i * size * 1.28)) }
  const round = (x, y, w, h, r) => { g.beginPath(); g.roundRect(x, y, w, h, r) }

  function icon(x, y, px) {
    round(x, y, px, px, px * 0.24); g.fillStyle = look.tile; g.fill()
    g.save(); g.translate(x + px * 0.22, y + px * 0.22); g.scale(px * 0.56 / 24, px * 0.56 / 24)
    g.strokeStyle = '#fff'; g.lineWidth = 2; g.lineCap = g.lineJoin = 'round'
    for (const [tag, a] of look.icon) {
      const n = (k) => Number(a[k] ?? 0)
      const p = new Path2D(tag === 'path' ? a.d : undefined)
      if (tag === 'circle') p.arc(n('cx'), n('cy'), n('r'), 0, 7)
      if (tag === 'ellipse') p.ellipse(n('cx'), n('cy'), n('rx'), n('ry'), 0, 0, 7)
      if (tag === 'rect') p.roundRect(n('x'), n('y'), n('width'), n('height'), n('rx'))
      if (tag === 'line') { p.moveTo(n('x1'), n('y1')); p.lineTo(n('x2'), n('y2')) }
      if (tag === 'polyline' || tag === 'polygon') { a.points.trim().split(/\s+/).map((q) => q.split(',').map(Number)).forEach(([u, v], i) => (i ? p.lineTo(u, v) : p.moveTo(u, v))); if (tag === 'polygon') p.closePath() }
      g.stroke(p)
    }
    g.restore()
  }

  /** The plugin's screen in its card at second `t` of a step. */
  function screen(p, t, cursor = true) {
    const s = steps[p.step], cam = between(p.camera, t)
    const sees = Math.min(cam.sees, s.w, s.h / tall)
    const left = Math.max(0, Math.min(s.w - sees, cam.x - sees / 2)), top = Math.max(0, Math.min(s.h - sees * tall, cam.y - sees * tall / 2))
    const k = CARD.w / sees
    g.save()
    round(CARD.x, CARD.y, CARD.w, CARD.h, 36); g.fillStyle = '#fff'; g.fill(); g.clip()
    const put = (i) => { const pic = pictures[p.step][i], d = pic.width / s.w; g.drawImage(pic, left * d, top * d, sees * d, sees * tall * d, CARD.x, CARD.y, CARD.w, CARD.h) }
    const i = p.states.findLastIndex((x) => x.t <= t), now = p.states[i], a = now.fade ? Math.min(1, (t - now.t) / now.fade) : 1
    if (a < 1) put(p.states[i - 1].state)
    g.globalAlpha = a; put(now.state); g.globalAlpha = 1
    const place = (o) => [CARD.x + (o.x - left) * k, CARD.y + (o.y - top) * k]
    if (cursor && p.acts && t < p.t + 0.5) {
      const press = p.presses.findLast((x) => x.t <= t && t < x.t + 0.4)
      if (press) { const q = (t - press.t) / 0.4, [x, y] = place(press); g.beginPath(); g.arc(x, y, 18 + 62 * q, 0, 7); g.globalAlpha = 0.45 * (1 - q); g.fillStyle = look.tile; g.fill(); g.globalAlpha = 1 }
      const [x, y] = place(between(p.cursor, t))
      g.save(); g.globalAlpha = Math.min(1, (p.t + 0.5 - t) / 0.2); g.translate(x, y); g.scale(press && t < press.t + 0.12 ? 2.5 : 2.9, press && t < press.t + 0.12 ? 2.5 : 2.9)
      const arrow = new Path2D('M0 0 L0 17.5 L4.6 13.4 L7.6 20.4 L10.6 19.1 L7.7 12.3 L13.6 12.1 Z')
      g.lineJoin = 'round'; g.lineWidth = 2.6; g.strokeStyle = '#fff'; g.stroke(arrow); g.fillStyle = '#1c1b1a'; g.fill(arrow); g.restore()
    }
    g.restore()
    round(CARD.x, CARD.y, CARD.w, CARD.h, 36); g.strokeStyle = look.edge; g.lineWidth = 2; g.stroke()
  }
  function around() {
    icon(90, 132, 84)
    g.font = font(42, 600); g.fillStyle = look.ink; g.textBaseline = 'middle'; g.textAlign = 'left'; g.fillText(words.name, 196, 176)
    g.font = font(28, 500); g.fillStyle = look.ink2; g.textAlign = 'center'; g.fillText(words.sample, SIZE.w / 2, 1846)
  }

  window.draw = (t) => {
    g.fillStyle = look.ground; g.fillRect(0, 0, SIZE.w, SIZE.h)
    if (t >= plan.end) {
      const q = ease((t - plan.end) / 0.25)
      g.globalAlpha = q
      icon(SIZE.w / 2 - 120, 610 + 24 * (1 - q), 240)
      const name = lines(words.name, 84, 860, 2)
      g.font = font(name.size); g.textAlign = 'center'; g.textBaseline = 'top'; g.fillStyle = look.ink
      name.rows.forEach((r, i) => g.fillText(r, SIZE.w / 2, 920 + i * name.size * 1.28))
      const line = lines(words.title, 46, 820, 2)
      g.font = font(line.size, 500); g.fillStyle = look.ink2
      line.rows.forEach((r, i) => g.fillText(r, SIZE.w / 2, 950 + name.rows.length * name.size * 1.28 + i * line.size * 1.34))
      g.globalAlpha = 1
      return
    }
    around()
    if (t < plan.title) {
      const all = lines(words.title, 104, 900, 3, 280)
      write(all, 90, 288 + Math.max(0, (270 - all.rows.length * all.size * 1.28) / 2))
      const s = steps[0], whole = { x: s.w / 2, y: 0 }
      return screen({ ...plan.parts[0], step: 0, camera: [{ t: 0, ...whole, sees: SEES.all }, { t: plan.title, ...whole, sees: Math.min(SEES.all, s.w) * 0.96 }], states: [{ t: 0, state: s.opens, fade: 0 }] }, t, false)
    }
    const p = plan.parts.findLast((x) => x.from <= t), u = t - p.from, q = ease(u / 0.2)
    screen(p, u)
    const many = plan.parts.length > 1
    if (many) { round(90, 300, 76, 76, 38); g.fillStyle = look.tile; g.fill(); g.font = font(42); g.fillStyle = '#fff'; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(String(p.step + 1), 128, 340) }
    g.globalAlpha = q
    write(lines(p.title, 64, many ? 790 : 900, 3), (many ? 196 : 90) + 24 * (1 - q), 298)
    g.globalAlpha = 1
  }
  window.frames = (from, to, fps) => { const out = []; for (let i = from; i < to; i++) { window.draw(i / fps); out.push(c.toDataURL('image/jpeg', 0.95).slice(23)) } return out }
}

/** `about`: the page in the language of the video. */
export async function film(browser, { steps, about, name, icon, manifest, lang, file }) {
  const shown = about.steps.filter((s) => steps.some((x) => x.image === s.image))
  if (!shown.length) throw new Error(`${lang}: no step of the page was taken with \`take\``)
  const made = plan(steps, shown.map((s) => s.title))
  const color = token(`app-${manifest.app?.tile ?? TILE_OF[manifest.category]}`) ?? '#5f6b7a'
  const page = await browser.newPage({ viewport: { width: 400, height: 300 } })
  const mix = (hex, part) => `#${[1, 3, 5].map((i) => Math.round(parseInt(hex.slice(i, i + 2), 16) * part + 255 * (1 - part)).toString(16).padStart(2, '0')).join('')}`
  try {
    await page.setContent(`<!doctype html><html lang="${lang}"><canvas width="${SIZE.w}" height="${SIZE.h}"></canvas>`)
    await page.evaluate(`window.pieces = ${pieces}`)
    await page.evaluate(studio, {
      plan: made, steps: steps.map((s) => ({ w: s.w, h: s.h, last: s.last, opens: s.opens ?? 0, states: s.states.map((b) => b.toString('base64')) })),
      words: { name, title: about.short?.title ?? about.good[0]?.title ?? about.screens[0]?.title ?? name, sample: SAMPLE[lang] },
      look: { lang, tile: color, ground: mix(color, 0.16), edge: mix(color, 0.4), ink: '#1c1b1a', ink2: '#5d5a55', icon: await iconPaths(icon), font: '-apple-system, "Helvetica Neue", sans-serif' },
      SIZE, CARD, SEES,
    })
    const total = Math.round(made.long * FPS)
    const ffmpeg = spawn('ffmpeg', ['-loglevel', 'error', '-y', '-f', 'image2pipe', '-c:v', 'mjpeg', '-framerate', String(FPS), '-i', '-', '-an',
      '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-preset', 'medium', '-crf', '23', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-movflags', '+faststart', file], { stdio: ['pipe', 'ignore', 'pipe'] })
    let said = ''
    ffmpeg.stderr.on('data', (d) => { said += d })
    ffmpeg.stdin.on('error', () => {})
    const closed = new Promise((ok, no) => { ffmpeg.on('error', no); ffmpeg.on('close', (code) => (code ? no(new Error(`ffmpeg: ${said}`)) : ok())) })
    for (let i = 0; i < total; i += 15) for (const b of await page.evaluate(([a, z, fps]) => window.frames(a, z, fps), [i, Math.min(total, i + 15), FPS])) if (!ffmpeg.stdin.write(Buffer.from(b, 'base64'))) await Promise.race([new Promise((r) => ffmpeg.stdin.once('drain', r)), closed])
    ffmpeg.stdin.end()
    await closed
    return made
  } finally { await page.close() }
}
