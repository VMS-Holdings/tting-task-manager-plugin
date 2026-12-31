// The statement for the other side: the pages as the server lays them out, and beside them what goes on them.
const PAPER_LANGS = ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR']
const ZOOMS = [0.5, 0.65, 0.8, 1, 1.25, 1.5, 2]
const NS = 'http://www.w3.org/2000/svg'

function drawPaper() {
  frame('paper', () => [h('header', { id: 'top', class: 'top' }), h('div', { class: 'paper' }, h('div', { id: 'desk', class: 'desk', tabindex: '0', 'aria-label': t('paper_set.preview'), onscroll: pageNow }), h('aside', { id: 'side', class: 'side' }), h('div', { id: 'zoom', class: 'zoom' }))])
  drawTop()
  if (!S.paper) return region('desk', 'wait', () => h('div', { class: 'wait' }, h('div', { class: 'bar' }, h('i'))))
  const p = S.paper
  // As large as the desk is wide, until the person chooses.
  U.zoom ??= ZOOMS.findLast((z) => z <= 1 && p.size[0] * z <= byId('desk').clientWidth - 36) ?? ZOOMS[0]
  region('desk', JSON.stringify([lang, p.pages, U.zoom, p.set.mark, p.logo?.length, p.sign?.length]), () => p.pages.map((ops, n) => page(ops, n)))
  region('zoom', JSON.stringify([lang, U.zoom, p.pages.length]), () => [icon('minus', t('paper_set.zoom_out'), () => zoom(-1), { id: 'zoom-out', disabled: U.zoom === ZOOMS[0] }), h('span', { class: 'num', 'aria-label': t('paper_set.zoom') }, intl('NumberFormat', { style: 'percent' }).format(U.zoom)), icon('plus', t('paper_set.zoom_in'), () => zoom(1), { id: 'zoom-in', disabled: U.zoom === ZOOMS.at(-1) }), h('span', { class: 'num', id: 'page-now', role: 'status' })])
  region('side', JSON.stringify([lang, U.id]), drawSide)
  pageNow()
}
const zoom = (way) => { U.zoom = ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, ZOOMS.indexOf(U.zoom) + way))]; draw() }
function pageNow() {
  if (!byId('page-now') || !S.paper) return
  const desk = byId('desk').getBoundingClientRect(), all = [...document.querySelectorAll('#desk .page')]
  const n = all.findLastIndex((x) => x.getBoundingClientRect().top < desk.top + desk.height / 2)
  put('page-now', t('paper_set.page', { n: Math.max(0, n) + 1, all: all.length }))
}
/** One page out of its list of texts, lines and pictures, in points from the upper left. */
function page(ops, n) {
  const [w, tall] = S.paper.size
  const el = (tag, props, text) => { const x = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(props)) if (v != null) x.setAttribute(k, v); if (text != null) x.textContent = text; return x }
  const svg = el('svg', { viewBox: `0 0 ${w} ${tall}`, class: 'page', ...(n === 0 && { id: 'paper-page' }), role: 'img', 'aria-label': `${t('calc.paper')} ${n + 1}. ${ops.filter((o) => o.t === 'text').map((o) => o.v).join(' ').slice(0, 1500)}`, style: `width:${Math.round(w * U.zoom)}px;height:${Math.round(tall * U.zoom)}px` })
  for (const o of ops) {
    if (o.t === 'text') svg.append(el('text', { x: o.x, y: o.y, 'font-size': o.s, 'font-weight': o.b ? 700 : 400, 'text-anchor': { l: 'start', c: 'middle', r: 'end' }[o.a], fill: o.c ?? '#111' }, o.v))
    else if (o.t === 'line') svg.append(el('line', { x1: o.x, y1: o.y, x2: o.x2, y2: o.y2, 'stroke-width': o.w, stroke: o.c ?? '#111' }))
    else if (o.t === 'rect') svg.append(el('rect', { x: o.x, y: o.y, width: o.w, height: o.h, fill: o.c }))
    else if (o.t === 'pic' && S.paper[o.n]) svg.append(el('image', { x: o.x, y: o.y, width: o.w, height: o.h, href: S.paper[o.n], preserveAspectRatio: 'xMinYMin meet' }))
    else if (o.t === 'mark' && o.v) svg.append(el('text', { x: w / 2, y: tall / 2, 'font-size': Math.min(110, (w * 1.4) / Math.max(4, o.v.length)), 'font-weight': 700, 'text-anchor': 'middle', fill: '#111', opacity: 0.08, transform: `rotate(-35 ${w / 2} ${tall / 2})` }, o.v))
  }
  return svg
}

// ---------- what goes on it ----------
async function setPaper(method, args) {
  const id = U.id
  try {
    await queue(async () => { const p = await call(method, { id, ...(typeof args === 'function' ? args() : args) }); if (U.id === id && U.view === 'paper') { await quiet(); S.paper = p; draw() } })
    return true
  } catch (e) { if (!isGone(e, id)) sayError(e); setAgain(); return false }
}
const setOne = (k, v) => setPaper('paper.set', { set: { [k]: v } })
function drawSide() {
  const set = () => S.paper.set
  /** A text that saves itself when the person leaves it. A refused one stays in the field. */
  const text = (id, label, get, send, more = {}) => {
    let held1 = null
    const done = () => { if (drawing || held1 === null) return; const v = held1; if (v === String(get() ?? '')) { held1 = null; return } send(v).then((ok) => { if (ok && held1 === v) held1 = null; setAgain() }) }
    const node = h('input', { class: 'in', id, 'aria-label': label, placeholder: label, autocomplete: 'off', maxlength: 200, ...more, oninput: () => { held1 = node.value }, onblur: done, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); done() } if (e.key === 'Escape' && held1 !== null) { held1 = null; setAgain() } } })
    return live(node, (n) => { const v = held1 ?? String(get() ?? ''); if (n.value !== v) n.value = v })
  }
  const tick1 = (k, label) => h('label', { class: 'check' }, live(h('input', { type: 'checkbox', id: `paper-${k}`, onchange: (e) => setOne(k, e.target.checked) }), (n) => { n.checked = !!set()[k] }), h('span', {}, label))
  const seg1 = (k, label, all) => part(() => set()[k], () => seg(label, all.map(([v, x]) => [v, x, { 'data-key': `${k}-${v}` }]), set()[k], (v) => setOne(k, v)))
  const picture1 = (name, label = true) => {
    const pick = h('input', { type: 'file', class: 'hide', id: `paper-${name}`, tabindex: '-1', accept: 'image/png,image/jpeg', 'aria-label': t(`paper_set.${name}`), onchange: async () => {
      const file = pick.files[0]
      pick.value = ''
      if (!file) return
      if (!['image/png', 'image/jpeg'].includes(file.type)) return say(t('error.picture_type'), { error: true })
      if (file.size > 2 * MB) return say(t('error.limit_picture'), { error: true })
      setPaper('paper.picture', { name, data: await base64(file) })
    } })
    return h('div', { class: 'pic' }, pick, label && h('span', { class: 'lb' }, t(`paper_set.${name}`)), part(() => S.paper[name]?.length, () => S.paper[name] ? [h('img', { src: S.paper[name], alt: t(`paper_set.${name}`) }), link(t('paper_set.remove'), () => setPaper('paper.picture', { name, data: null }), { 'data-key': `${name}-x` })] : btn(t('paper_set.pick'), () => pick.click(), 'small', { 'data-key': `${name}-pick` }), 'set'))
  }
  const head = (n) => text(`paper-head-${n}`, t(`paper_set.head${n + 1}`), () => set().head[n], (v) => setPaper('paper.set', () => ({ set: { head: set().head.map((x, i) => (i === n ? v.trim() : x)) } })))
  const zone = (title, ...x) => h('section', {}, h('h3', {}, title), x)
  return [h('section', { class: 'savebox' }, btn(t('paper_set.save'), savePaper, 'main', { id: 'paper-save' }), h('p', { class: 'hint' }, t('paper_set.print'))),
    zone(t('paper_set.lang'), live(h('select', { class: 'sel', id: 'paper-lang', 'aria-label': t('paper_set.lang'), onchange: (e) => setOne('lang', e.target.value) }, options(PAPER_LANGS.map((l) => [l, new Intl.DisplayNames([l], { type: 'language' }).of(l)]))), (n) => { n.value = set().lang })),
    zone(t('paper_set.head'), [0, 1, 2, 3].map(head), picture1('logo')),
    zone(t('paper_set.sign'), picture1('sign', false), h('div', { class: 'opt' }, h('span', { class: 'lb' }, t('paper_set.height')), text('paper-sign-height', t('paper_set.height'), () => set().sign_height, async (v) => { const n = Number(readNum(v).value); if (!(n > 0)) { say(t('error.number'), { error: true }); return false } return setOne('sign_height', Math.round(n)) }, { class: 'in num s', inputmode: 'numeric', maxlength: 4 })),
      h('div', { class: 'opt' }, h('span', { class: 'lb' }, t('paper_set.side')), seg1('sign_side', t('paper_set.side'), ['left', 'center', 'right'].map((v) => [v, t(`paper_set.${v}`)]))), h('div', { class: 'opt' }, h('span', { class: 'lb' }, t('paper_set.pages')), seg1('sign_pages', t('paper_set.pages'), ['all', 'last'].map((v) => [v, t(`paper_set.${v}`)])))),
    zone(t('paper_set.mark'), text('paper-mark', t('paper_set.mark'), () => set().mark, (v) => setOne('mark', v.trim()), { maxlength: 40 })),
    zone(t('paper_set.include'), h('div', { class: 'stack' }, tick1('notes', t('paper_set.notes')), tick1('note', t('paper_set.note')), tick1('agreed', t('paper_set.agreed')))),
    h('section', {}, link(t('paper_set.clear'), async () => { if (await confirmAsk(t('paper_set.clear_ask'), t('paper_set.clear_body'), t('paper_set.clear'), true)) setPaper('paper.clear', {}) }, { id: 'paper-clear', class: 'link dem' }))]
}
let keeping = false
async function savePaper() {
  if (keeping) return
  keeping = true
  const b = byId('paper-save')
  b.disabled = true
  b.prepend(spin())
  try {
    const { file, name } = await queue(() => call('paper.save', { id: U.id }))
    // The app may not answer, such as in a preview: the file is made all the same.
    const kept = await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 8000))])
    say(t('paper_set.saved', { name: kept?.name ?? name }))
  } catch (e) { sayError(e) }
  keeping = false
  if (b.isConnected) { b.disabled = false; b.querySelector('.spin')?.remove() }
}
