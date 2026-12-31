// Drafts: where one begins, and one that is written by answering questions or by hand.
let drFind = '', drGroup = ''
const drExamples = () => ['nda', 'work', 'lease'].map((k) => t('draft.example_' + k))
/** The box to say what is wanted. Used at the start and in the talk. `send(text, file)` */
function drSayBox(send, { rows = 3, examples = true, placeholder = t('draft.say_hint') } = {}) {
  let file = null
  const text = h('textarea', { rows, id: 'say-text', maxlength: 4000, 'aria-label': t('draft.say'), placeholder, oninput: () => paint(), onkeydown: (e) => { if (entered(e) && !e.shiftKey) { e.preventDefault(); go.click() } } })
  const go = btn(t('draft.say_go'), () => { const v = text.value.trim(); if (!v) return text.focus(); send(v, file); text.value = ''; file = null; paint() }, 'main s', { id: 'say-send', icon: 'spark' })
  const held = h('span', { class: 'row tight held' })
  const paint = () => { go.disabled = !text.value.trim(); putIn(held, file && [pill(file.name, 'navy'), icoBtn('x', t('draft.file_drop'), () => { file = null; paint() }, 's')]) }
  const box = h('div', { class: 'saycard' }, text, h('div', { class: 'row' }, btn(t('draft.file'), async () => { const [f] = await pickFiles(false); if (f) { file = f; paint() } }, 'quiet s', { icon: 'link', id: 'say-file' }), held, h('span', { class: 'gap' }), go))
  paint()
  box.fill = (v) => { text.value = v; paint(); text.focus() }
  box.take = (f) => { file = f; paint() }
  return examples ? h('div', { class: 'stack' }, box, h('div', { class: 'row' }, drExamples().map((x) => h('button', { type: 'button', class: 'chip', onclick: () => box.fill(x) }, x)))) : box
}
const drSaved = (files) => keep(files)
async function drStart(args) { const out = await act(() => call('drafts.start', args)); if (out) go('draft', { id: out.id }) }
async function drBlank() {
  const title = await askName(t('draft.blank'), '', { max: 50, ok: t('draft.blank_ok'), label: t('draft.title') })
  if (title == null) return
  if ([...title].length < 2) { say(t('draft.title_short'), { error: true }); return drBlank() }
  drStart({ title })
}
async function drForm(id) {
  const f = await act(() => call('forms.get', { id }))
  if (!f) return
  dialog(f.name, () => [h('p', { class: 'row' }, pill(f.group_name, 'navy'), h('span', { class: 'sub' }, f.about)), h('div', { class: 'preview' }, paper(f.doc))], { width: 780, footer: (close) => [btn(t('common.cancel'), () => close()), btn(t('draft.use'), async () => { await close(); drStart({ form: id }) }, 'main', { id: 'form-ok', autofocus: true })] })
}
/** What can be done with one draft. `done(what, out)` when it was. */
function drMenu(anchor, d, done) {
  const run = async (act_, ask) => { if (ask && !(await confirmAsk(...ask))) return; const out = await act(() => call(`drafts.${act_}`, { id: d.id })); if (out) done(act_, out) }
  menu(anchor, [
    { icon: 'pen', text: t('draft.rename'), run: async () => { const title = await askName(t('draft.rename'), d.title, { max: 50, label: t('draft.title') }); if (title == null) return; if ([...title].length < 2) return say(t('draft.title_short'), { error: true }); done('name', title) } },
    { icon: 'copy', text: t('draft.copy'), run: () => run('copy') },
    d.form && { icon: 'refresh', text: t('draft.reset'), run: () => run('reset', [t('draft.reset_title'), t('draft.reset_text'), t('draft.reset'), true]) }, null,
    { icon: 'trash', text: t('common.delete'), danger: true, run: () => run('delete', [t('draft.delete', { name: d.title }), t('common.no_undo'), t('common.delete'), true]) }], { right: true })
}

SCREENS.drafts = {
  nav: 'draft',
  load: async () => { const [forms, list] = await Promise.all([call('forms.list'), call('drafts.list')]); return { forms, rows: list.rows } },
  draw({ forms, rows }) {
    const groups = [...new Map(forms.map((f) => [f.group, f.group_name]))]
    const cards = h('div', { class: 'formgrid' })
    const paint = () => {
      const q = drFind.trim().toLowerCase(), shown = forms.filter((f) => (!drGroup || f.group === drGroup) && (!q || (f.name + ' ' + f.about).toLowerCase().includes(q)))
      putIn(cards, !q && !drGroup && h('button', { type: 'button', class: 'card formcard new', id: 'draft-blank', onclick: drBlank }, svg('plus', 20), h('b', {}, t('draft.blank')), h('span', { class: 'sub' }, t('draft.blank_text'))),
        shown.map((f) => h('button', { type: 'button', class: 'card formcard', 'data-form': f.id, onclick: () => drForm(f.id) }, h('span', { class: 'row' }, svg('doc', 18), h('span', { class: 'gap' }), pill(f.group_name, 'k' + (groups.findIndex(([k]) => k === f.group) % 6 + 1))), h('b', {}, f.name), h('span', { class: 'sub' }, f.about))),
        !shown.length && h('p', { class: 'sub' }, t('draft.no_form'), ' ', link(t('draft.blank'), drBlank)))
    }
    paint()
    const done = async (d, what, out) => {
      if (what === 'name') { const cur = await act(() => call('drafts.get', { id: d.id })); if (!cur) return; await act(() => call('drafts.set', { id: d.id, title: out, was: cur.rev })) }
      if (what === 'copy') return go('draft', { id: out.id })
      if (what === 'delete') say(t('common.deleted'))
      reread()
    }
    const box = drSayBox((text, file) => go('talk', { send: { text, file } }))
    this.box = box.querySelector('.saycard')
    return [topBar(t('menu.draft'), rows.length ? comma(rows.length) : null), h('div', { class: 'body draftpage' },
      h('section', {}, h('h2', {}, t('draft.say')), h('p', { class: 'sub' }, t('draft.say_text')), box),
      rows.length > 0 && h('section', {}, h('h2', {}, t('draft.mine')), h('div', { class: 'card rows' }, rows.map((d) => {
        const more = icoBtn('more', t('common.more'), () => drMenu(more, d, (what, out) => done(d, what, out)), 's')
        return h('div', { class: 'drow', 'data-id': d.id }, h('button', { type: 'button', class: 'dopen', 'data-draft': d.id, onclick: () => go('draft', { id: d.id }) }, svg('pen', 15), h('b', { class: 'clip', title: d.title }, d.title), d.sample && pill(t('common.sample')), h('span', { class: 'sub' }, d.form_name || t('draft.blank')), h('span', { class: 'tiny num' }, when(d.changed))), more)
      }))),
      h('section', {}, h('div', { class: 'row' }, h('h2', {}, t('draft.forms')), h('span', { class: 'gap' }), h('input', { type: 'search', class: 'formfind', id: 'form-find', 'aria-label': t('draft.find'), placeholder: t('draft.find'), value: drFind, oninput: (e) => { drFind = e.target.value; paint() } })),
        h('div', { class: 'row' }, [['', t('common.all')], ...groups].map(([k, x]) => h('button', { type: 'button', class: 'chip', 'aria-pressed': String(drGroup === k), onclick: (e) => { drGroup = k; e.currentTarget.parentNode.querySelectorAll('.chip').forEach((c) => c.setAttribute('aria-pressed', String(c === e.currentTarget))); paint() } }, x))), cards))]
  },
  drop(files) { this.box?.take(files[0]) },
  quiet: () => !!byId('say-text')?.value,
}

// ---------- one draft ----------
let DR = null
const drHere = (me) => DR === me && R.name === 'draft'
SCREENS.draft = {
  full: true,
  load: ({ id }) => call('drafts.get', { id }),
  draw(d) {
    const old = DR?.d.id === d.id ? DR : null
    clearTimeout(old?.timer)
    DR = { d, ans: structuredClone(d.answers ?? {}), write: d.free || !d.form, open: old?.open ?? new Set([(d.groups.find((g) => !g.done) ?? d.groups[0])?.key]), force: false, timer: 0, waiting: '', busy: null, last: '', tab: old?.tab ?? 'asks', ed: null, bad: false }
    const page = h('div', { class: 'drpage' + (d.form ? '' : ' free'), id: 'dr-page', 'data-tab': DR.tab }, d.form && h('div', { class: 'asks', id: 'dr-asks' }), h('div', { class: 'drright', id: 'dr-right' }))
    return [h('header', { class: 'top', id: 'dr-top' }), d.form && h('div', { class: 'seg rvtabs', id: 'dr-tabs' }), page]
  },
  shown() { drTop(); drAsks(); drPaper(); if (!DR.d.form) DR.ed.focus() },
  leave: async () => { if (!(await drFlush())) return false; clearTimeout(DR?.timer); DR = null; return true },
  quiet: () => { drSoft(); return true },
  save: () => drFlush(),
}
async function drSoft() {
  const me = DR
  if (!me) return
  try {
    await takeIn(async () => {
      const d = await call('drafts.get', { id: me.d.id })
      return () => { if (d.rev !== me.d.rev) drTakeIn(d); else { me.d.title = d.title; drTop() } }
    }, () => !drHere(me) || !!me.waiting || !!me.busy || !!me.asking)
  } catch (e) { if (drHere(me) && /gone/.test(e.message)) { me.waiting = ''; sayError(e); back('drafts') } }
}
function drTakeIn(d) { const me = DR; me.d = d; me.ans = structuredClone(d.answers ?? {}); me.write = d.free || !d.form; me.force = false; drTop(); drAsks(); drPaper() }
function drTop() {
  const { d } = DR
  const down = btn(t('review.download'), () => menu(down, ['docx', 'txt'].map((as) => ({ text: t('review.as_' + as), run: async () => { if (!(await drFlush())) return; const out = await act(() => call('drafts.export', { id: d.id, as })); if (out) drSaved(out.files) } })), { right: true }), '', { icon: 'in', id: 'dr-down' })
  const run = async (what, then) => { if (!(await drFlush())) return; if (what === 'review' && byId('dr-desk').textContent.replace(/\s/g, '').length < 20) return say(t('error.short_text'), { error: true }); const out = await act(() => call(`drafts.${what}`, { id: d.id })); if (out) then(out) }
  const more = icoBtn('more', t('common.more'), () => drMenu(more, d, async (what, out) => {
    if (what === 'name') { if (await drSet({ title: out })) { d.title = out; drTop() } }
    if (what === 'copy') go('draft', { id: out.id })
    if (what === 'delete') { DR.waiting = ''; say(t('common.deleted')); back('drafts') }
    if (what === 'reset') { DR.waiting = ''; const now = await act(() => call('drafts.get', { id: d.id })); if (now) { drTakeIn(now); say(t('draft.reset_done')) } }
  }), 'line')
  put('dr-top', icoBtn('left', t('common.back'), () => back('drafts')), h('b', { class: 'clip', title: d.title }, d.title), h('span', { class: 'tiny', id: 'dr-saved', role: 'status' }), h('span', { class: 'gap' }), down,
    btn(t('draft.review'), () => run('review', (o) => go('review', { id: o.review })), '', { icon: 'scale', id: 'dr-review' }), btn(t('draft.keep'), () => run('keep', (o) => { say(t('draft.kept')); go('detail', { id: o.contract }) }), 'main', { id: 'dr-keep' }), more)
  drSavedText()
  if (d.form) put('dr-tabs', [['asks', t('draft.tab_asks')], ['paper', t('review.tab_paper')]].map(([k, x]) => h('button', { type: 'button', 'aria-pressed': String(DR.tab === k), onclick: () => drTab(k) }, x)))
}
const drTab = (k) => { DR.tab = k; byId('dr-page').dataset.tab = k; byId('dr-tabs')?.querySelectorAll('button').forEach((b, i) => b.setAttribute('aria-pressed', String((k === 'asks') === !i))) }
function drSavedText() { const el = byId('dr-saved'); if (el) putIn(el, DR.bad ? [t('review.not_saved'), ' ', link(t('common.again'), () => { DR.bad = false; drFlush() })] : DR.waiting || DR.busy ? t('review.saving') : t('review.saved')) }

// ---------- saving ----------
/** `what`: 'fill' after an answer, 'doc' after writing on the paper. */
function drLater(what, ms) { const me = DR; me.waiting = what; me.bad = false; drSavedText(); clearTimeout(me.timer); me.timer = setTimeout(() => { if (DR === me) drFlush() }, ms) }
async function drFlush() {
  const me = DR
  if (!me) return true
  clearTimeout(me.timer)
  if (me.busy) await me.busy
  if (!me.waiting) return true
  const what = me.waiting
  me.waiting = ''
  me.busy = what === 'fill' ? drFill(me) : drSet({ doc: me.ed.doc() }, me)
  const ok = await me.busy
  me.busy = null
  if (!ok) { me.waiting ||= what; me.bad = true }
  if (DR === me) drSavedText()
  return ok && me.waiting ? drFlush() : ok
}
async function drClash(me, out, now, mine) {
  if (await clash(now, mine)) return out.conflict.rev
  const d = await call('drafts.get', { id: me.d.id })
  me.waiting = ''
  if (DR === me) drTakeIn(d)
  return null
}
async function drSet(change, me = DR, was = me.d.rev) {
  try {
    const out = await call('drafts.set', { id: me.d.id, ...change, was })
    if (out.conflict) { const rev = await drClash(me, out, ...(change.doc ? rvApart(out.conflict.now, rvWords(change.doc)) : [out.conflict.now, change.title])); return rev == null || drSet(change, me, rev) }
    me.d.rev = out.rev
    if (change.doc) { me.d.free = true; me.d.doc = change.doc; me.force = false }
    if (out.gaps) { me.d.gaps = out.gaps; if (DR === me) drGaps() }
    return true
  } catch (e) { drFailed(me, e, change.doc && rvWords(change.doc)); return /gone/.test(e.message) }
}
const drFailed = (me, e, words) => say(errorText(e), { error: true, ms: 9000, act: /gone/.test(e.message) && words ? [t('review.copy_mine'), () => copyText(words)] : null })
async function drFill(me, was = me.d.rev) {
  const answers = structuredClone(me.ans)
  try {
    const out = await call('drafts.fill', { id: me.d.id, answers, was, ...(me.force && { force: true }) })
    if (out.conflict) { const rev = await drClash(me, out, rvApart(out.conflict.now, rvWords(me.d.doc))[0], drTold(me)); return rev == null || drFill(me, rev) }
    if (out.free) { if (await drAsk(me)) return drFill(me, was); return true }
    const old = me.d.doc
    Object.assign(me.d, { doc: out.doc, groups: out.groups, gaps: out.gaps, notes: out.notes, rev: out.rev, answers, free: false })
    if (DR !== me) return true
    me.write = false
    drAsks(true)
    drPaper(old)
    return true
  } catch (e) { drFailed(me, e, rvWords(me.d.doc)); return /gone/.test(e.message) }
}
/** The answer that was being written, by its name. */
function drTold(me) {
  const f = me.d.groups.flatMap((g) => g.fields).find((x) => x.key === me.last), v = me.ans[me.last]
  if (!f) return ''
  const name = (x) => f.options.find((o) => o.value === x)?.name ?? x
  return `${f.name}: ${Array.isArray(v) ? v.map((x) => (typeof x === 'object' ? x.name : name(x))).join(', ') : name(v)}`
}
/** Answers write the paper anew, so what was written by hand goes away. */
async function drAsk(me) {
  if (await confirmAsk(t('draft.free_title'), t('draft.free_text'), t('draft.free_ok'), true)) { me.force = true; return true }
  me.waiting = ''
  me.ans = structuredClone(me.d.answers ?? {})
  if (DR === me) drAsks()
  return false
}

// ---------- the questions ----------
async function drAnswer(key, value, ms = 150) {
  const me = DR
  me.ans[key] = value
  me.last = key
  if (me.d.free && !me.force) { if (me.asking) return; me.asking = true; const ok = await drAsk(me); me.asking = false; if (!ok) return }
  if (DR === me) drLater('fill', ms)
}
function drAsks(again = false) {
  const at = byId('dr-asks')
  if (!at) return
  const { groups } = DR.d, shape = JSON.stringify(groups.map((g) => [g.key, g.fields.map((f) => [f.key, f.kind, f.options.map((o) => o.value)])]))
  if (!again || DR.shape !== shape) { DR.shape = shape; putIn(at, h('p', { class: 'tiny askhead' }, t('draft.asks_text')), groups.map(drSection)) }
  groups.forEach((g, n) => {
    const box = at.querySelector(`[data-group="${g.key}"]`), open = DR.open.has(g.key)
    const left = DR.d.gaps.filter((x) => g.fields.some((f) => f.key === x.f)).length
    const head = box.querySelector(':scope > button')
    head.setAttribute('aria-expanded', String(open))
    putIn(head, g.done && h('span', { class: 'pill good', role: 'img', 'aria-label': t('draft.done') }, svg('tick', 12)), h('span', {}, g.name), !g.done && left > 0 && h('span', { class: 'pill mid' }, t('draft.gaps', { n: left })), h('span', { class: 'n num' }, `${comma(n + 1)}/${comma(groups.length)}`), h('span', { class: 'ico chev' }, svg('down', 14)))
    box.querySelector(':scope > .in').hidden = !open
    for (const f of g.fields) {
      const el = box.querySelector(`[data-field-of="${f.key}"]`), note = box.querySelector(`[data-note-of="${f.key}"]`)
      el.hidden = !f.show
      const words = f.note || DR.d.notes?.find((x) => x.f === f.key)?.x || ''
      note.textContent = words
      note.hidden = !f.show || !words
      const label = el.querySelector('.name')
      if (label && label.textContent !== f.name) label.textContent = f.name
    }
    box.querySelectorAll('.nest').forEach((x) => { x.hidden = [...x.children].every((c) => c.hidden) })
  })
}
function drSection(g) {
  const parts = []
  for (const f of g.fields) {
    const both = [drField(f), h('p', { class: 'bad', 'data-note-of': f.key, role: 'status' })]
    if (f.nest) { if (!parts.at(-1)?.matches?.('.nest')) parts.push(h('div', { class: 'nest' })); parts.at(-1).append(...both) } else parts.push(...both)
  }
  return h('section', { class: 'card group', 'data-group': g.key }, h('button', { type: 'button', onclick: () => { DR.open.has(g.key) ? DR.open.delete(g.key) : DR.open.add(g.key); drAsks(true) } }), h('div', { class: 'in' }, parts))
}
function drField(f) {
  const value = DR.ans[f.key], small = ['percent', 'number'].includes(f.kind)
  const props = { 'data-answer': f.key, id: 'a-' + f.key, onfocus: () => drPoint(f.key) }
  const wrap = (input, tag = 'label') => h('div', { class: 'field' + (small && f.nest ? ' small' : ''), 'data-field-of': f.key }, h(tag, tag === 'label' ? { for: 'a-' + f.key, class: 'name' } : { class: 'lab name' }, f.name), input, f.hint && h('p', { class: 'tiny' }, f.hint))
  if (f.kind === 'text') return wrap(h('input', { ...props, maxlength: 300, autocomplete: 'off', value: value ?? '', oninput: (e) => drAnswer(f.key, e.target.value) }))
  if (f.kind === 'long') return wrap(h('textarea', { ...props, rows: 3, maxlength: 4000, value: value ?? '', oninput: (e) => drAnswer(f.key, e.target.value) }))
  if (f.kind === 'date') return wrap(h('input', { ...props, type: 'date', max: '9999-12-31', value: value ?? '', oninput: (e) => drAnswer(f.key, e.target.value) }))
  if (f.kind === 'radio' || f.kind === 'checks') {
    const many = f.kind === 'checks', on = (v) => (many ? (DR.ans[f.key] ?? []).includes(v) : DR.ans[f.key] === v)
    return wrap(h('div', { class: 'row', role: many ? 'group' : 'radiogroup', 'aria-label': f.name, 'data-answer': f.key }, f.options.map((o, i) => h('label', { class: 'row tight' }, h('input', { type: many ? 'checkbox' : 'radio', name: 'a-' + f.key, id: i ? null : 'a-' + f.key, 'data-value': o.value, checked: on(o.value), onfocus: () => drPoint(f.key), onchange: (e) => drAnswer(f.key, many ? f.options.map((x) => x.value).filter((v) => (v === o.value ? e.target.checked : on(v))) : o.value, 0) }), o.name))), 'span')
  }
  if (f.kind === 'items') return wrap(drItems(f), 'span')
  return wrap(h('div', { class: 'unit', style: `--unit:${f.unit ? 20 + [...f.unit].reduce((n, c) => n + (c > '\u1100' ? 13 : 8), 0) : 11}px` }, numberBox(value, (v) => drAnswer(f.key, v), props), f.unit && h('span', {}, f.unit)))
}
/** Goods with a number and a price. Their sum is the plugin's own to say in the paper; here it is only shown. */
function drItems(f) {
  const box = h('div', { class: 'items', 'data-answer': f.key })
  const rows = structuredClone(DR.ans[f.key] ?? [])
  if (!rows.length) rows.push({ name: '', n: '', price: '' })
  // A row has no id of its own. By its name the cursor finds it again when others came before it.
  const nameOf = (r, i) => `${r.name}#${rows.slice(0, i).filter((x) => x.name === r.name).length}`
  const send = () => { sum(); box.querySelectorAll('.item').forEach((el, i) => { el.dataset.id = nameOf(rows[i], i) }); drAnswer(f.key, rows.filter((r) => r.name || r.n || r.price)) }
  const total = h('p', { class: 'tiny num', role: 'status' }), each = []
  const sum = () => { let all = 0, any = false; rows.forEach((r, i) => { const ok = r.n !== '' && r.price !== '', v = Number(r.n) * Number(r.price); if (ok) { all += v; any = true } if (each[i]) each[i].textContent = ok ? money(Math.round(v * 100) / 100) : '' }); total.textContent = any ? t('draft.items_sum', { sum: money(Math.round(all * 100) / 100) }) : '' }
  const paint = (focus) => {
    each.length = 0
    putIn(box, rows.map((r, i) => { const s = h('span', { class: 'tiny num' }); each.push(s); return h('div', { class: 'item', 'data-id': nameOf(r, i) },
      h('input', { id: i ? null : 'a-' + f.key, 'aria-label': t('draft.item_name'), placeholder: t('draft.item_name'), maxlength: 120, value: r.name, oninput: (e) => { r.name = e.target.value; send() } }), icoBtn('x', t('draft.item_drop'), () => { rows.splice(i, 1); if (!rows.length) rows.push({ name: '', n: '', price: '' }); paint(); send() }, 's'),
      h('div', { class: 'itemnums' }, numberBox(r.n, (v) => { r.n = v; send() }, { 'aria-label': t('draft.item_n'), placeholder: t('draft.item_n') }), h('span', { 'aria-hidden': 'true' }, '×'), numberBox(r.price, (v) => { r.price = v; send() }, { 'aria-label': t('draft.item_price'), placeholder: t('draft.item_price') })), s) }),
    h('div', { class: 'row' }, link(t('draft.item_add'), () => { rows.push({ name: '', n: '', price: '' }); paint(true) }), h('span', { class: 'gap' }), total))
    sum()
    if (focus) [...box.querySelectorAll('.item')].at(-1).querySelector('input').focus()
  }
  paint()
  return box
}
/** Shows where in the paper an answer stands, while its box is in use. */
function drPoint(key) { const right = byId('dr-right'); right?.querySelectorAll('.at').forEach((e) => e.classList.remove('at')); right?.querySelectorAll(`[data-f="${key}"]`).forEach((e) => e.classList.add('at')) }
function drToAsk(key) {
  const g = DR.d.groups.find((x) => x.fields.some((f) => f.key === key))
  if (!g) return
  DR.open.add(g.key)
  drTab('asks')
  drAsks(true)
  const el = byId('a-' + key)
  el?.closest('.field')?.scrollIntoView({ block: 'center', behavior: calm() ? 'auto' : 'smooth' })
  el?.focus({ preventScroll: true })
}

// ---------- the paper ----------
function drPaper(old = null) {
  const { d } = DR, right = byId('dr-right')
  let desk = byId('dr-desk')
  if (DR.write) {
    if (old || !right.querySelector('.write')) DR.ed = null
    if (!DR.ed) DR.ed = editor(d.doc, { label: d.title, hint: t('draft.write_here'), onChange: () => { DR.d.free = true; drLater('doc', 1000) }, onGap: (f) => d.form && drToAsk(f) }); else DR.ed.set(d.doc)
    putIn(right, DR.ed.bar, h('div', { class: 'tools drbar', id: 'dr-gaps' }), h('div', { class: 'desk', id: 'dr-desk' }, DR.ed.sheet))
    return drGaps()
  }
  DR.ed = null
  const sheet = paper(d.doc, { onGap: drToAsk })
  sheet.addEventListener('click', (e) => { const a = e.target.closest('.ans'); if (a && getSelection().isCollapsed) drToAsk(a.dataset.f) })
  if (!desk || right.querySelector('.write')) { desk = h('div', { class: 'desk', id: 'dr-desk' }); putIn(right, h('div', { class: 'tools drbar', id: 'dr-gaps' }), desk) }
  const top = desk.scrollTop
  desk.replaceChildren(sheet)
  desk.style.scrollBehavior = 'auto'; desk.scrollTop = top; desk.style.scrollBehavior = ''
  drGaps()
  if (!old) return
  const words = (doc) => { const m = new Map(); for (const b of doc.b) for (const s of [...(b.s ?? []), ...(b.rows ?? []).flat(2)]) if (s.f) m.set(s.f, [...(m.get(s.f) ?? []), s.x]); return m }
  const was = words(old), seen = {}, fresh = []
  for (const e of sheet.querySelectorAll('[data-f]')) { const f = e.dataset.f, i = (seen[f] = (seen[f] ?? -1) + 1); if (was.get(f)?.[i] !== e.textContent) fresh.push(e) }
  const lines = new Set(rvWords(old).split('\n'))
  d.doc.b.forEach((b, n) => { const x = rvWords({ b: [b] }); if (x && !x.split('\n').every((l) => lines.has(l)) && !fresh.some((e) => sheet.children[n].contains(e))) fresh.push(sheet.children[n]) })
  fresh.forEach((e) => e.classList.add('fresh'))
  const see = fresh.find((e) => e.dataset.f === DR.last) ?? fresh[0]
  if (see) { const r = see.getBoundingClientRect(), k = desk.getBoundingClientRect(); if (r.top < k.top + 40 || r.bottom > k.bottom - 40) showIn(desk, see) }
  drPoint(DR.last)
}
let drGapAt = -1
function drGaps() {
  const bar = byId('dr-gaps'), { d } = DR
  if (!bar) return
  const n = d.gaps.length
  const next = () => {
    drGapAt = (drGapAt + 1) % n
    const g = d.gaps[drGapAt], all = [...byId('dr-desk').querySelectorAll('.blank, [data-gap]')], el = all.find((e) => e.dataset.f && e.dataset.f === g.f) ?? all.filter((e) => e.textContent === g.x)[0] ?? all[drGapAt]
    drTab('paper')
    showIn(byId('dr-desk'), el)
    if (d.form && !DR.write) return drToAsk(g.f)
    if (el) { byId('dr-desk').querySelector('.write')?.focus({ preventScroll: true }); getSelection().selectAllChildren(el) }
  }
  putIn(bar, n ? h('button', { type: 'button', class: 'tool gapbtn', id: 'dr-gap', onclick: next }, svg('warn', 14), t('draft.gaps_left', { n })) : h('span', { class: 'tiny pad' }, svg('tick', 13), t('draft.no_gaps')), h('span', { class: 'gap' }),
    n > 1 && drGapList(n), d.form && !DR.write && btn(t('draft.by_hand'), () => { DR.write = true; drPaper(); DR.ed.focus() }, 's', { icon: 'pen', id: 'dr-hand' }), d.form && DR.write && h('span', { class: 'tiny pad' }, t(d.free ? 'draft.is_free' : 'draft.will_free')))
  bar.hidden = !n && !d.form
}
function drGapList(n) { const b = h('button', { type: 'button', class: 'tool', id: 'dr-gaplist', 'aria-haspopup': 'menu', onclick: () => menu(b, DR.d.gaps.slice(0, 30).map((g, i) => ({ text: g.x, run: () => { drGapAt = i - 1; byId('dr-gap').click() } })), { right: true }) }, t('draft.gap_list'), svg('down', 13)); return n ? b : null }
