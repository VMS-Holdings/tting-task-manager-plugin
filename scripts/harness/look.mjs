// How a screen looks and answers, as far as it can be measured: text that cannot be read in one of the two themes, a page wider than
// its window, buttons too small to hit, a focus nobody sees, values as the computer writes them. What needs an eye is in
// harness/criteria.json. The functions here run in the page, so each one stands alone.

/** Narrow: a plugin beside another pane. The other width is the one of its own window. */
export const NARROW = 480
/** Text under this contrast is paler than any color of the app on any surface of the app: `--ink3` on `--accent-soft` has 2.52. */
export const FAINT = 2.5
/** The smaller side of what is pressed, in pixels (WCAG 2.2, 2.5.8). */
export const SMALL = 24
/** Text for reading should have this much (WCAG 2.2, 1.4.3). What has less is told to the judge and stops nothing: the app's own `--ink3` has less. */
const READABLE = 4.5
const MOST_TABBED = 24

/** Every finding once, by the kind of element: a list of 200 rows has one. */
export function measure({ faint: FAINT, small: SMALL, readable: READABLE }) {
  const doc = document.getElementById('f').contentDocument, win = doc.defaultView
  const root = doc.scrollingElement ?? doc.documentElement
  // What is on its way to its color is not there yet. One that goes round for ever has no end.
  for (const a of doc.getAnimations()) try { a.finish() } catch { /* it spins */ }
  const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true })
  const read = new Map()
  /** Any color the browser knows, as [r, g, b, a]. */
  const rgba = (c) => {
    if (!read.has(c)) {
      canvas.clearRect(0, 0, 1, 1)
      canvas.fillStyle = '#000'
      canvas.fillStyle = c
      canvas.fillRect(0, 0, 1, 1)
      const d = canvas.getImageData(0, 0, 1, 1).data
      read.set(c, [d[0], d[1], d[2], d[3] / 255])
    }
    return read.get(c)
  }
  const over = (top, under) => { const a = top[3] + under[3] * (1 - top[3]); return a ? [0, 1, 2].map((i) => (top[i] * top[3] + under[i] * under[3] * (1 - top[3])) / a).concat(a) : [0, 0, 0, 0] }
  const light = (c) => { const [r, g, b] = c.map((v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4 }); return 0.2126 * r + 0.7152 * g + 0.0722 * b }
  const contrast = (a, b) => { const [x, y] = [light(a), light(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05) }
  const style = (e, part) => win.getComputedStyle(e, part)
  const seen = (e) => { const r = e.getBoundingClientRect(); return r.width > 1 && r.height > 1 && e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && !e.closest('[aria-hidden="true"],[hidden],[inert]') }
  const kind = (e) => `<${e.tagName.toLowerCase()}${typeof e.className === 'string' && e.className.trim() ? ` class="${e.className.trim().replace(/\s+/g, ' ').slice(0, 50)}"` : e.id ? ` id="${e.id}"` : ''}>`
  const said = (e) => (e.innerText || e.getAttribute('aria-label') || e.title || e.value || '').replace(/\s+/g, ' ').trim().slice(0, 40)
  /** What is behind the text of `e`, or null when a picture is and nobody can tell. */
  const behind = (e) => {
    let on = [0, 0, 0, 0]
    for (let x = e; x; x = x.parentElement) {
      const s = style(x)
      if (s.backgroundImage !== 'none' || /^(IMG|VIDEO|CANVAS|SVG)$/i.test(x.tagName)) return null
      // What floats lies on something that is not its parent.
      if (x !== e && on[3] < 1 && ['absolute', 'fixed'].includes(style(x).position) && rgba(s.backgroundColor)[3] === 0) return null
      on = over(on, rgba(s.backgroundColor))
      if (on[3] > 0.99) return on
    }
    // A widget has no ground of its own: it lies on the card the app draws.
    return over(on, rgba(style(root).getPropertyValue('--panel').trim() || '#fff'))
  }
  const faint = new Map(), pale = new Map(), small = new Map(), raw = new Set()
  const RAW = /^(undefined|null)$|\[object \w+\]|\bInvalid Date\b|\b\d{4}-\d\d-\d\dT\d\d:\d\d|\bNaN\b/
  const walk = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT)
  const range = doc.createRange()
  for (let n = 0; walk.nextNode() && n < 4000; n++) {
    const text = walk.currentNode.nodeValue.replace(/\s+/g, ' ').trim(), e = walk.currentNode.parentElement
    if (!text || !e || /^(SCRIPT|STYLE|TEXTAREA|OPTION|TITLE)$/.test(e.tagName) || !seen(e)) continue
    range.selectNodeContents(walk.currentNode)
    const r = range.getBoundingClientRect()
    if (r.width < 2 || r.height < 2) continue
    if (RAW.test(text) && !e.closest('code,pre,kbd,samp,[data-raw]')) raw.add(text.slice(0, 60))
    if (e.closest(':disabled,[aria-disabled="true"]') || !/[\p{L}\p{N}]/u.test(text)) continue
    const s = style(e)
    const at = behind(e)
    if (!at) continue
    let shown = rgba(s.webkitTextFillColor || s.color)
    for (let x = e; x; x = x.parentElement) shown = [...shown.slice(0, 3), shown[3] * Number(style(x).opacity)]
    const c = contrast(over(shown, at), at)
    const k = kind(e)
    const into = c < FAINT ? faint : c < READABLE ? pale : null
    if (into && (into.get(k)?.contrast ?? 99) > c) into.set(k, { what: k, text: text.slice(0, 40), contrast: c })
  }
  // A small button is hard to hit only when the next one is so near that it is pressed instead. A side given in % is what the bar of a
  // chart says, such as how long a voyage takes: that one is not a choice of the design.
  const side = (e, r, at) => (/%$/.test(e.style[at]) ? SMALL : r[at])
  const press = [...doc.querySelectorAll('button,a[href],summary,select,input:not([type=hidden]),[role=button],[role=tab],[role=switch],[role=menuitem],[role=option]')].filter((e) => seen(e) && !e.disabled).map((e) => {
    const r = e.getBoundingClientRect()
    return { e, r, x: r.x + r.width / 2, y: r.y + r.height / 2, tiny: Math.min(side(e, r, 'width'), side(e, r, 'height')) < SMALL - 0.5 }
  })
  for (const a of press.filter((p) => p.tiny && !/^(A|INPUT)$/.test(p.e.tagName))) {
    const next = press.find((b) => b !== a && !b.e.contains(a.e) && !a.e.contains(b.e) && (b.tiny
      ? Math.hypot(a.x - b.x, a.y - b.y) < SMALL - 0.5
      : Math.hypot(a.x - Math.max(b.r.left, Math.min(a.x, b.r.right)), a.y - Math.max(b.r.top, Math.min(a.y, b.r.bottom))) < SMALL / 2 - 0.5))
    if (next && !small.has(kind(a.e))) small.set(kind(a.e), { what: kind(a.e), text: said(a.e), size: `${Math.round(a.r.width)}×${Math.round(a.r.height)}`, next: said(next.e) })
  }
  const wide = root.scrollWidth - root.clientWidth
  const out = wide > 1 ? [...doc.body.querySelectorAll('*')].filter((e) => seen(e) && e.getBoundingClientRect().right > root.clientWidth + 1 && ![...e.children].some((c) => c.getBoundingClientRect().right > root.clientWidth + 1)).slice(0, 3).map(kind) : []
  const texts = (m) => [...m.values()].map((x) => ({ ...x, contrast: x.contrast.toFixed(1) }))
  return { width: root.clientWidth, wide: wide > 1 ? wide : 0, out: [...new Set(out)], faint: texts(faint), pale: texts(pale), small: [...small.values()], raw: [...raw].slice(0, 5) }
}

/** How everything that can have the focus looks without it, so that `focused` can tell. */
export function unfocused() {
  const doc = document.getElementById('f').contentDocument, win = doc.defaultView
  const still = Object.assign(doc.createElement('style'), { textContent: '*,*::before,*::after{transition:none!important}' })
  doc.head.append(still)
  const LOOK = ['outlineStyle', 'outlineWidth', 'outlineColor', 'boxShadow', 'borderTopColor', 'borderBottomColor', 'borderTopWidth', 'backgroundColor', 'color', 'textDecorationLine', 'opacity', 'transform']
  window.lookOf = (e) => {
    const all = [[e, null], [e, '::before'], [e, '::after'], [e.parentElement, null], [e.parentElement?.parentElement, null], ...[...e.children].slice(0, 6).map((c) => [c, null]), [e.nextElementSibling, null]]
    return all.filter(([x]) => x).map(([x, part]) => { const s = win.getComputedStyle(x, part); return LOOK.map((k) => (k.startsWith('outline') && s.outlineStyle === 'none' ? '' : s[k])).join('|') }).join('\n')
  }
  window.before = new WeakMap()
  for (const e of doc.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex],[contenteditable]')) window.before.set(e, window.lookOf(e))
  document.getElementById('f').focus()
  win.focus()
}
/** The element that has the focus now, and whether anything about it says so. Null when it is on none that was there before. */
export function focused() {
  const e = document.getElementById('f').contentDocument.activeElement
  if (!e || e === e.ownerDocument.body || !window.before.has(e)) return null
  const what = `<${e.tagName.toLowerCase()}${typeof e.className === 'string' && e.className.trim() ? ` class="${e.className.trim().replace(/\s+/g, ' ').slice(0, 50)}"` : e.id ? ` id="${e.id}"` : ''}>`
  const text = (e.innerText || e.getAttribute('aria-label') || e.title || e.placeholder || '').replace(/\s+/g, ' ').trim().slice(0, 40)
  return { what, text, shows: window.lookOf(e) !== window.before.get(e) }
}

const quote = (x) => `${x.what}${x.text ? ` "${x.text}"` : ''}`

/**
 * Looks at the place that is open: light and dark at the width of its window, and narrow. `add(rule, text)` takes the findings,
 * `picture(name)` is called for each look that is worth a picture. `pale` gets the texts that can be read and only just.
 */
export async function lookAt(page, add, { width, height, name = 'the first screen', focus = false, picture = async () => {}, pale = new Map() }) {
  const see = () => page.run(measure, { faint: FAINT, small: SMALL, readable: READABLE })
  const wait = () => new Promise((r) => setTimeout(r, 250))
  for (const [theme, w] of [['light', width], ['dark', width], ...(width > NARROW ? [['light', NARROW]] : [])]) {
    await page.size(w, height)
    await page.run((t) => window.theme(t), theme)
    await wait()
    const now = await see()
    for (const x of now.faint) add('faint', `${quote(x)} has a contrast of ${x.contrast} in the ${theme} theme`, `${x.what} ${theme}`)
    for (const x of now.pale) if (!pale.has(`${x.what} ${theme}`)) pale.set(`${x.what} ${theme}`, `${quote(x)} ${x.contrast} ${theme}`)
    if (now.wide) add('sideways', `${name} is ${now.wide} px wider than a window of ${w} px${now.out.length ? `: ${now.out.join(', ')}` : ''}`, `${name} ${w}`)
    for (const x of now.small) add('small', `${quote(x)} is ${x.size} px, right beside "${x.next}"`, x.what)
    for (const x of now.raw) add('raw_value', `the screen shows "${x}"`, x.replace(/\d+/g, '0'))
    await picture(`${name}, ${w === width ? `${theme} theme` : `${w} px wide`}`)
  }
  await page.size(width, height)
  await page.run((t) => window.theme(t), 'light')
  if (!focus) return
  await page.run(unfocused)
  const done = new Set()
  for (let n = 0; n < MOST_TABBED; n++) {
    for (const type of ['keyDown', 'keyUp']) await page.input('dispatchKeyEvent', { type, key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 })
    const at = await page.run(focused)
    if (!at) continue
    if (!at.shows && !done.has(at.what)) add('no_focus', `${quote(at)} looks the same with the focus on it`, at.what)
    done.add(at.what)
  }
}

/** What the style sheets of a plugin use, for the judge: many sizes, corners and colors beside each other look put together. */
export function styleCounts(css) {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '')
  const all = (re) => [...new Set([...text.matchAll(re)].map((m) => m[1].trim()))]
  return {
    font_sizes: all(/font-size:\s*([\d.]+(?:px|rem|em))/g), font_weights: all(/font-weight:\s*(\w+)/g), corners: all(/border-radius:\s*([\d.]+(?:px|rem|%))/g),
    shadows: all(/box-shadow:\s*([^;}]+)/g).filter((v) => v !== 'none').length, gaps: all(/(?:^|[\s;{])gap:\s*([\d.]+px)/g), own_colors: all(/(#[0-9a-f]{3,8}|(?:rgb|hsl|oklch)a?\([^)]*\))/gi).length,
  }
}
