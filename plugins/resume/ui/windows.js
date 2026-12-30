// The windows of the list and the forms: make, settings, bring in, and the questions before something is lost.
const LANGS = ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR']
const gapEl = () => h('span', { class: 'gap' })

/** One line of a window: name, field, and why it cannot be kept. */
function winField(id, label, control, { must = false, side = null } = {}) {
  control.id = id
  const err = h('div', { class: 'err', id: `e-${id}`, role: 'alert', hidden: true })
  control.setAttribute('aria-describedby', err.id)
  const wrap = h('div', { class: 'field' }, h('div', { class: 'lab' }, h('label', { for: id }, h('b', {}, label), must && [' *', h('span', { class: 'sr' }, t('ui.required'))]), side), control, err)
  const bad = (why) => { err.hidden = !why; err.textContent = why ?? ''; control.setAttribute('aria-invalid', String(!!why)); if (why) { control.focus(); wrap.scrollIntoView({ block: 'nearest' }) } }
  control.addEventListener('input', () => bad(null))
  return { wrap, bad }
}
function fold(id, label, value, content) {
  const box = h('div', { class: 'unfold' }, h('div', {}, h('div', {}, content)))
  const v = h('span', { class: 'v' }, value)
  const head = h('button', { class: 'fold', type: 'button', id, 'aria-expanded': 'false', onclick: () => { const on = box.classList.toggle('on'); head.setAttribute('aria-expanded', String(on)); if (on) setTimeout(() => box.scrollIntoView({ block: 'nearest' }), 310) } }, h('b', {}, label), v, svg('down', 15))
  return { wrap: h('div', {}, head, box), say: (text) => { v.textContent = text } }
}

// ---------- make, settings ----------
const makeWindow = () => aboutWindow(null)
const settingsWindow = (id) => run(async () => aboutWindow(await call('open', { id })))
function aboutWindow(open) {
  const about = open?.doc.about ?? { name: '', level: 1, lang: LANGS.includes(lang) ? lang : 'en', target: { on: false, title: '', company: '', post: '' } }
  const name = h('input', { class: 'in', value: about.name, placeholder: t('ui.make.name_ph'), autocomplete: 'off', autofocus: true })
  const level = select(String(about.level), [0, 1, 2, 3, 4, 5, 6].map((n) => [String(n), t(`level.${n}`)]), () => {}, { class: 'in' })
  const words = select(about.lang, LANGS.map((l) => [l, t(`lang.${l}`)]), () => langs.say(t(`lang.${words.value}`)), { class: 'in', id: 'make-lang', 'aria-label': t('ui.make.lang') })
  const nameField = winField('make-name', t('ui.make.name'), name, { must: true })
  const langs = fold('make-lang-open', t('ui.make.lang'), t(`lang.${about.lang}`), h('div', { class: 'stack', style: 'gap:6px' }, words, h('div', { class: 'hint' }, t(open ? 'ui.make.lang_change' : 'ui.make.lang_note'))))
  const bring = fold('make-import', t('ui.import'), '', importBox((imp) => { win.close(); reviewWindow(imp, open) }, { into: open }))

  const { target } = about
  const job = h('input', { class: 'in', value: target.title, placeholder: t('ui.ph.experience.role'), autocomplete: 'off' })
  const company = h('input', { class: 'in', value: target.company, autocomplete: 'off' })
  const post = h('textarea', { class: 'in', rows: '4', placeholder: t('ui.make.post_ph') }, target.post)
  const fields = [winField('make-title', t('ui.make.title'), job), winField('make-company', t('ui.make.company'), company), winField('make-post', t('ui.make.post'), post)]
  const box = h('div', { class: 'unfold' + (target.on ? ' on' : '') }, h('div', {}, h('div', { class: 'stack' }, fields.map((f) => f.wrap))))
  const why = h('div', { class: 'hint', style: 'margin-top:6px', hidden: target.on }, t('ui.make.target_note'))
  let aimed = target.on
  const aim = h('div', { class: 'rule' }, switchBox(t('ui.make.target'), () => aimed, (on) => { aimed = on; box.classList.toggle('on', on); why.hidden = on; if (on) setTimeout(() => box.scrollIntoView({ block: 'nearest' }), 310) }, { id: 'make-target' }), why, box)

  const over = (field, input, most) => { const n = letters(input.value.trim()) - most; if (n > 0) field.bad(t('ui.bad.long', { n })); return n > 0 }
  const save = async () => {
    if (!name.value.trim()) return nameField.bad(t('ui.make.name_need'))
    if (over(nameField, name, 100) || over(fields[0], job, 200) || over(fields[1], company, 200) || over(fields[2], post, 10000)) return
    const next = { name: name.value.trim(), level: Number(level.value), lang: words.value, target: { on: aimed, title: job.value.trim(), company: company.value.trim(), post: post.value.trim() } }
    ok.disabled = true
    await run(async () => {
      if (!open) {
        const r = await call('create', next)
        if (!(await apply(r))) return
        win.close()
        S = await call('state')
        return openResume(r.id, 'contact')
      }
      const send1 = ({ force, rev = about.rev } = {}) => call('about.save', { id: open.id, rev, about: next, ...(force && { force }) })
      const r = await send1()
      const mine = O?.id === open.id
      if (mine) V.now[next.lang] = await nowWord(next.lang)
      if (!(await apply(mine ? r : { ...r, open: null }, { mine: { about: next }, again: send1 }))) return
      win.close()
      if (mine && V.tab !== 'finish') { refill(F.body); drawSide() }
      await refresh()
    })
    ok.disabled = false
  }
  const ok = btn(t(open ? 'ui.save' : 'ui.make.go'), save, 'main', { id: 'make-save' })
  name.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) save() })
  const win = dialog({ title: t(open ? 'ui.settings' : 'ui.make.head'), width: 440, foot: [btn(t('ui.cancel'), () => win.close()), gapEl(), ok], onclose: () => { V.files = null },
    body: h('div', { class: 'stack' }, nameField.wrap, winField('make-level', t('ui.make.level'), level).wrap, bring.wrap, langs.wrap, aim) })
}

// ---------- bringing in a resume ----------
const toBase64 = (file) => new Promise((done, no) => {
  const r = new FileReader()
  r.onload = () => done(r.result.slice(r.result.indexOf(',') + 1))
  r.onerror = () => no(new Error('error.import_broken'))
  r.readAsDataURL(file)
})
/** A place for a file or pasted text. `got` gets what was read. `first` is read at once. */
function importBox(got, { first = null } = {}) {
  const picker = h('input', { type: 'file', accept: '.pdf,.docx', hidden: true, onchange: () => { if (picker.files[0]) read(picker.files[0]); picker.value = '' } })
  const text = h('textarea', { class: 'in', id: 'import-text', rows: '5', placeholder: t('ui.imp.paste_ph'), 'aria-label': t('ui.imp.paste') })
  const state = h('div', { 'aria-live': 'polite', hidden: true })
  const rest = h('div', { class: 'stack', style: 'gap:12px' },
    h('div', { class: 'dropbox' }, svg('file', 24), btn(t('ui.imp.pick'), () => picker.click(), '', { id: 'import-pick' }), h('span', { class: 'hint' }, t('ui.imp.drop'))),
    h('div', { class: 'or' }, t('ui.imp.or')), text,
    h('div', { style: 'display:flex;gap:10px;align-items:center' }, h('span', { class: 'hint', style: 'flex:1' }, t('ui.imp.sends')), btn(t('ui.imp.read'), () => (text.value.trim() ? read(text.value) : text.focus()), '', { id: 'import-read' })))
  let turnNo = 0
  async function read(what) {
    const mine = ++turnNo
    rest.hidden = true
    state.hidden = false
    state.replaceChildren(h('div', { class: 'busy', style: 'padding:14px 2px' }, spin(), h('span', { class: 't' }, t('ui.imp.reading')), btn(t('ui.stop'), () => { turnNo++; back() }, 'small')))
    try {
      if (what instanceof File && what.size > 10 * 1024 * 1024) throw new Error('error.import_size')
      const imp = await call('import.read', typeof what === 'string' ? { text: what } : what instanceof File ? { name: what.name, b64: await toBase64(what) } : { path: what.path })
      if (mine === turnNo && state.isConnected) got(imp)
    } catch (e) { if (mine === turnNo) back(errorText(e)) }
  }
  function back(why) {
    rest.hidden = false
    state.hidden = !why
    if (why) { state.replaceChildren(h('div', { class: 'alert bad' }, why)); text.focus() }
  }
  V.files = ([one]) => { if (one && state.isConnected && !rest.hidden) { rest.closest('.unfold')?.classList.add('on'); read(one) } }
  if (first) queueMicrotask(() => read(first))
  return h('div', { class: 'stack', style: 'gap:12px' }, picker, state, rest)
}
function importWindow(first = null) {
  const win = dialog({ title: t('ui.import'), width: 480, onclose: () => { V.files = null }, body: importBox((imp) => { win.close(); reviewWindow(imp) }, { first }) })
}
const readFile = (item) => importWindow(item)

/** What was read, side by side with where it was put. Nothing is kept before the button. */
async function reviewWindow(imp, into = null) {
  V.now[imp.lang] = await nowWord(imp.lang)
  const asks = (at, key) => (at ?? []).includes(key)
  const mark = (on) => on && h('span', { class: 'badge warn' }, t('ui.imp.check'))
  let no = 0
  const cell = (label, input, ask, cls = '') => { input.id = `imp-${++no}`; if (ask) input.classList.add('ask'); return h('div', { class: 'field ' + cls }, h('div', { class: 'lab' }, h('label', { for: input.id }, label), mark(ask)), input) }
  const line = (value, set) => { const i = h('input', { class: 'in', value: value ?? '', autocomplete: 'off', oninput: () => set(i.value) }); return i }
  const dated = (e, k) => {
    const i = line(showDate(e.f[k], imp.lang), (v) => { e.f[k] = v })
    i.addEventListener('change', async () => { const text = i.value; const r = await call('date.read', { text, lang: imp.lang }).catch(() => null); if (r?.ok && i.value === text) { e.f[k] = r.value; i.value = showDate(r.value, imp.lang) } })
    return i
  }
  const area = (value, set, rows = 3) => { const i = h('textarea', { class: 'in', rows: String(rows), oninput: () => set(i.value) }, value); return i }
  const short = (key) => t(`ui.f.${key}`)

  const name = line(imp.name, (v) => { imp.name = v })
  const words = select(imp.lang, LANGS.map((l) => [l, t(`lang.${l}`)]), (v) => { imp.lang = v }, { class: 'in' })
  const parts = [
    h('div', { class: 'two' }, cell(t('ui.make.name') + ' *', name, false), cell(t('ui.make.lang'), words, false)),
    h('section', {}, h('h3', {}, t('section.contact')), h('div', { class: 'two' }, CONTACT.filter((k) => ['name', 'email', 'phone'].includes(k) || imp.contact[k]).map((k) => cell(short(k), line(imp.contact[k], (v) => { imp.contact[k] = v }), asks(imp.check, `contact.${k}`))))),
    imp.summary && h('section', {}, h('h3', {}, t('section.summary'), mark(asks(imp.check, 'summary'))), Object.assign(area(plainOf(imp.summary), (v) => { imp.summary = richOf(v) }, 4), { ariaLabel: t('section.summary') })),
    ...imp.sections.filter((s) => s.entries.length).map((s) => {
      const list = h('div', {})
      const draw = () => list.replaceChildren(...s.entries.map((e, i) => h('div', { class: 'ent' },
        h('div', { class: 'ent-top' }, h('span', {}, comma(i + 1)), icoBtn('x', t('ui.imp.leave_out'), () => { s.entries.splice(i, 1); draw() })),
        ownFields(s.kind).filter((k) => e.f[k] || FORM[s.kind].must.includes(k)).map((k) => cell(short(k), ['start', 'end', 'year'].includes(k) ? dated(e, k) : line(e.f[k], (v) => { e.f[k] = v }), asks(e.check, k), k === 'text' || k === 'about' ? 'w' : '')),
        (e.did ?? []).length > 0 && cell(short('did'), area(e.did.map(plainOf).join('\n'), (v) => { e.did = v.split('\n').map(richOf).filter(Boolean) }, Math.min(8, e.did.length + 1)), (e.check ?? []).some((c) => c.startsWith('did')), 'w'))))
      draw()
      return h('section', {}, h('h3', {}, t(`section.${s.kind}`)), list)
    }),
    imp.left?.length > 0 && h('section', {}, h('h3', {}, t('ui.imp.left')), h('p', { class: 'hint', style: 'margin-bottom:6px' }, t('ui.imp.left_note')), h('div', { class: 'preview-line', style: 'white-space:pre-wrap' }, imp.left.join('\n'))),
  ]
  let place = 'new'
  const where = into && h('div', { class: 'radios', role: 'radiogroup', 'aria-label': t('ui.imp.where') }, ['new', 'this'].map((v) => h('label', { class: 'radio', style: 'min-height:34px;font-size:13px' }, h('input', { type: 'radio', name: 'imp-where', value: v, checked: v === place, onchange: () => { place = v } }), t(`ui.imp.as_${v}`))))
  const save = async () => {
    if (!imp.name.trim()) { say(t('ui.make.name_need'), { error: true }); return name.focus() }
    ok.disabled = true
    await run(async () => {
      const r = await call('import.save', { import: imp, ...(place === 'this' && { into: into.id }) })
      if (!(await apply(r, { problem: (p) => p.kind === 'required' && (say(t('ui.imp.need', { fields: p.fields.map((f) => t(`ui.f.${f}`)).join(', ') }), { error: true, ms: 6000 }), true) }))) return
      win.close()
      S = await call('state')
      if (O && !(await leave())) return refresh()
      await openResume(r.id ?? into.id, 'contact')
    })
    ok.disabled = false
  }
  const ok = btn(t('ui.imp.go'), save, 'main', { id: 'import-save' })
  const win = dialog({ title: t('ui.imp.review'), width: 'min(92vw, 980px)', cls: 'review', foot: [btn(t('ui.cancel'), () => win.close()), gapEl(), where, ok],
    body: [h('div', { class: 'raw', tabindex: '0' }, h('h3', {}, t('ui.imp.raw')), imp.cut && h('div', { class: 'alert', style: 'margin-bottom:10px' }, t('ui.imp.cut')), h('p', {}, imp.text)),
      h('div', { class: 'got' }, h('div', { class: 'alert' }, t(imp.by === 'rules' ? 'ui.imp.by_rules' : 'ui.imp.by_model')), parts)] })
  win.el.querySelector('.dlg-body').scrollTop = 0
}

// ---------- bringing in experiences ----------
/** Experiences written down in the Job applications plugin. They have no company, so the person writes it for each one picked. */
function experiencesWindow() {
  const { rows, read_on: readOn } = V.experiences
  const here = new Set(section('experience').entries.filter((e) => e.from?.plugin === 'job_applications').map((e) => e.from.id))
  const picked = new Map()
  const count = () => { ok.disabled = !picked.size; ok.textContent = t('ui.bring.take', { n: picked.size }) }
  const row = (x, i) => {
    const line = (value = '') => h('input', { class: 'in', value, maxlength: '200', autocomplete: 'off' })
    const company = line(), role = line(x.title)
    const must = winField(`bring-company-${i}`, t('ui.f.company'), company, { must: true })
    const more = h('div', { class: 'two', hidden: true }, must.wrap, winField(`bring-role-${i}`, t('ui.f.role'), role).wrap)
    const pick = h('button', { class: 'choice', type: 'button', role: 'checkbox', 'aria-checked': 'false', disabled: here.has(x.id), onclick: () => {
      const on = !picked.has(x.id)
      on ? picked.set(x.id, { company, role, bad: must.bad }) : picked.delete(x.id)
      pick.setAttribute('aria-checked', String(on))
      more.hidden = !on
      if (on) company.focus()
      count()
    } }, h('span', { class: 'check', 'aria-hidden': 'true' }, svg('ok', 12)), h('span', {}, h('b', {}, x.title), here.has(x.id) && [' ', h('span', { class: 'badge' }, t('ui.bring.here'))], x.period && h('small', {}, x.period), h('span', { class: 'story' }, x.body)))
    return h('div', { class: 'brought' }, pick, more)
  }
  const take = async () => {
    const empty = [...picked.values()].filter((p) => !p.company.value.trim())
    empty.reverse().forEach((p) => p.bad(t('ui.bad.required')))
    if (empty.length) return
    ok.disabled = true
    await run(async () => {
      const r = await call('experiences.take', { id: O.id, rows: rows.filter((x) => picked.has(x.id)).map((x) => ({ id: x.id, company: picked.get(x.id).company.value, role: picked.get(x.id).role.value })) })
      if (!(await apply(r))) return
      const n = picked.size
      win.close()
      if (F?.kind === 'experience' && !F.dirty) await pickEntry(r.id, true)
      say(t('ui.bring.done', { n }), { act: [t('ui.undo'), () => step('undo')], ms: 8000 })
    })
    ok.disabled = false
  }
  const ok = btn('', take, 'main', { id: 'bring-take' })
  count()
  const win = dialog({ title: t('ui.bring.open'), width: 560, foot: [btn(t('ui.cancel'), () => win.close()), gapEl(), ok],
    body: h('div', { class: 'stack' }, h('p', { class: 'hint' }, t('ui.bring.hint'), readOn && ` ${t('ui.bring.read', { date: dateOf(readOn) })}`), h('div', { class: 'choices' }, rows.map(row))) })
}

// ---------- questions ----------
/** Buttons as answers. Closing the window any other way is the `last` one. */
function askWindow({ title, body, answers, last, width = 420 }) {
  return new Promise((done) => {
    let said = last
    const win = dialog({ title, width, body, onclose: () => done(said), foot: answers.map((a) => (a ? btn(a.label, () => { said = a.is; win.close() }, a.cls ?? '', { id: `ask-${a.is}` }) : gapEl())) })
    win.el.querySelector('.main')?.focus()
  })
}
const askLeave = () => askWindow({ title: t('ui.leave.head'), body: h('p', {}, t('ui.leave.body')), last: 'stay',
  answers: [{ label: t('ui.leave.drop'), is: 'drop', cls: 'danger' }, null, { label: t('ui.leave.stay'), is: 'stay' }, { label: t('ui.save'), is: 'save', cls: 'main' }] })
const askGone = (again) => askWindow({ title: t('ui.gone.head'), body: h('p', {}, t('ui.gone.body')), last: 'back',
  answers: [{ label: t('ui.gone.drop'), is: 'drop', cls: 'danger' }, null, again && { label: t('ui.gone.new'), is: 'new', cls: 'main' }].filter((a) => a !== false) })

/** Both texts, only where they differ. */
function askConflict(p, mine = {}) {
  const [kind] = (p.part ?? '').split('/')
  const now = p.now ?? {}
  const rows = []
  const words = (v) => (v == null || v === '' ? h('span', { class: 'hint' }, t('ui.clash.none')) : v)
  const add = (label, a, b) => { if (!alike(a ?? '', b ?? '')) rows.push([label, a, b]) }
  const lines = (list) => (list?.length ? h('ul', {}, list.map((d) => h('li', {}, richNodes(d, true)))) : null)
  if (mine.f) {
    const theirs = entryBody(kind, now)
    for (const k of ownFields(kind)) if (mine.f[k] !== undefined) add(t(`ui.f.${k}`), ['start', 'end', 'year'].includes(k) ? showDate(theirs.f[k]) : theirs.f[k], ['start', 'end', 'year'].includes(k) ? showDate(mine.f[k]) : mine.f[k])
    if (mine.did && !alike(theirs.did, mine.did.map(cleanRich).filter(Boolean))) rows.push([t('ui.f.did'), lines(theirs.did), lines(mine.did)])
    if (mine.about_on !== undefined && theirs.about_on !== !!mine.about_on) rows.push([t('ui.about_on'), t(theirs.about_on ? 'ui.on' : 'ui.off'), t(mine.about_on ? 'ui.on' : 'ui.off')])
  } else if (mine.contact) {
    const theirs = contactBody(now).contact
    for (const k of CONTACT) if (mine.contact[k] !== undefined) add(t(`ui.f.${k}`), theirs[k], mine.contact[k])
    for (const k of HIDES) if (mine.contact[`hide_${k}`] !== undefined && theirs[`hide_${k}`] !== mine.contact[`hide_${k}`]) rows.push([`${t(`ui.f.${k}`)}, ${t('ui.show_on_paper')}`, t(theirs[`hide_${k}`] ? 'ui.off' : 'ui.on'), t(mine.contact[`hide_${k}`] ? 'ui.off' : 'ui.on')])
  } else if (mine.about) {
    add(t('ui.make.name'), now.name, mine.about.name)
    add(t('ui.make.level'), t(`level.${now.level}`), t(`level.${mine.about.level}`))
    add(t('ui.make.lang'), t(`lang.${now.lang}`), t(`lang.${mine.about.lang}`))
    for (const k of ['title', 'company', 'post']) add(t(`ui.make.${k}`), now.target?.[k], mine.about.target[k])
  } else if (mine.text !== undefined) {
    const theirs = cleanRich(typeof now === 'string' ? now : now.text ?? '')
    if (theirs !== cleanRich(mine.text)) rows.push([t('section.summary'), theirs && richNodes(theirs, true), mine.text && richNodes(mine.text, true)])
  }
  return askWindow({ title: t('ui.clash.head'), width: 620, last: 'back',
    body: h('div', { class: 'versus' }, h('p', {}, t('ui.clash.body')), rows.map(([label, a, b]) => h('section', {}, h('h3', {}, label), h('div', { class: 'two' },
      h('div', { class: 'side-by' }, h('small', {}, t('ui.clash.theirs')), words(a)), h('div', { class: 'side-by mine' }, h('small', {}, t('ui.clash.mine')), words(b)))))),
    answers: [{ label: t('ui.clash.back'), is: 'back' }, null, { label: t('ui.clash.use_theirs'), is: 'theirs' }, { label: t('ui.clash.keep_mine'), is: 'mine', cls: 'main' }] })
}

// ---------- ideas ----------
/** Fifteen sentences to choose from. Nothing is chosen at first. */
function manyWindow(title, add) {
  const id = O.id
  const role = h('input', { class: 'in', value: title, autocomplete: 'off', oninput: () => { go1.disabled = !role.value.trim() } })
  const level = select(String(O.doc.about.level), [0, 1, 2, 3, 4, 5, 6].map((n) => [String(n), t(`level.${n}`)]), () => {}, { class: 'in' })
  const skills = []
  const skillBox = chipsInput({ id: 'many-skills', label: t('ui.sum.skills'), placeholder: t('ui.chip_ph'), list: skills, most: 5 })
  const picked = new Set()
  const out = h('div', { class: 'stack', style: 'gap:10px', 'aria-live': 'polite' })
  const seen = []
  let turnNo = 0
  const ask = async () => {
    skillBox.take()
    const mine = ++turnNo
    picked.clear()
    count()
    go1.disabled = true
    out.replaceChildren(h('div', { class: 'busy' }, spin(), h('span', { class: 't' }, t('ui.ai.writing')), btn(t('ui.stop'), () => { turnNo++; go1.disabled = false; out.replaceChildren() }, 'small')))
    const r = await call('ai.many', { id, title: role.value.trim(), level: Number(level.value), skills, not: seen.slice(-30) }).catch((e) => ({ ok: false, why: errorText(e) }))
    if (mine !== turnNo) return
    go1.disabled = false
    if (!r.ok || !r.list?.length) return out.replaceChildren(h('div', { class: 'fail-line' }, r.why ?? t('ui.ai.failed'), btn(t('ui.ai.retry'), ask, 'small')))
    seen.push(...r.list)
    out.replaceChildren(h('div', { class: 'choices' }, r.list.map((x) => {
      const b = h('button', { class: 'choice', type: 'button', role: 'checkbox', 'aria-checked': 'false', onclick: () => { const on = !picked.has(x); on ? picked.add(x) : picked.delete(x); b.setAttribute('aria-checked', String(on)); count() } }, h('span', { class: 'check', 'aria-hidden': 'true' }, svg('ok', 12)), h('span', {}, richNodes(x, true)))
      return b
    })))
  }
  const go1 = h('button', { class: 'btn', type: 'button', id: 'many-go', onclick: ask, disabled: !title.trim() }, svg('spark', 15), t('ui.many.go'))
  const ok = btn('', () => { win.close(); add([...picked]) }, 'main', { id: 'many-take' })
  const count = () => { ok.disabled = !picked.size; ok.textContent = t('ui.many.take', { n: picked.size }) }
  count()
  const win = dialog({ title: t('ui.ai.many'), width: 620, foot: [btn(t('ui.cancel'), () => win.close()), gapEl(), ok], onclose: () => { turnNo++ },
    body: h('div', { class: 'stack' }, winField('many-title', t('ui.sum.title'), role).wrap, winField('many-level', t('ui.make.level'), level).wrap,
      h('div', {}, h('div', { class: 'lab' }, h('label', { for: 'many-skills' }, h('b', {}, t('ui.sum.skills')), ' ', t('ui.up_to', { n: 5 }))), skillBox),
      h('div', {}, go1), out) })
}

/** Skills by group. What is pressed becomes one line. */
function skillsWindow(add) {
  const id = O.id
  let group = 'tools'
  const did = []
  const didBoxes = chipsInput({ id: 'sk-did', label: t('ui.skills.did'), placeholder: t('ui.skills.did_ph'), list: did, most: 10, onchange: () => count() })
  const chosen = []
  const own = h('input', { class: 'in', id: 'sk-own', placeholder: t('ui.skills.own_ph'), 'aria-label': t('ui.skills.own'), autocomplete: 'off', hidden: true, oninput: () => count() })
  const kinds = select(group, ['tools', 'languages', 'work', 'together', 'own'].map((k) => [k, t(`ui.skills.${k}`)]), (v) => { group = v; own.hidden = v !== 'own'; if (v === 'own') own.focus(); count() }, { class: 'in' })
  /** The line goes into the resume, so its group is named in the language of the resume. */
  const title = () => (group === 'own' ? own.value.trim() : O.groups[group])
  const out = h('div', { class: 'stack', style: 'gap:10px', 'aria-live': 'polite' })
  const made = h('div', { class: 'preview-line', id: 'sk-line' })
  let list = []
  let turnNo = 0
  const line = () => (chosen.length ? `${title() ? title() + ': ' : ''}${chosen.join(', ')}` : '')
  const count = () => { go1.disabled = !(did.length || didBoxes.typing()) || !title(); ok.disabled = !chosen.length; made.replaceChildren(line() || h('span', { class: 'hint' }, t('ui.skills.line_none'))) }
  const draw = () => out.replaceChildren(...(list.length ? [h('div', { class: 'chips' }, list.map((x) => {
    const b = h('button', { class: 'chip' + (chosen.includes(x) ? ' on' : ''), type: 'button', 'aria-pressed': String(chosen.includes(x)), onclick: () => { const at = chosen.indexOf(x); at < 0 ? chosen.push(x) : chosen.splice(at, 1); b.classList.toggle('on', at < 0); b.setAttribute('aria-pressed', String(at < 0)); count() } }, x)
    return b
  }))] : []))
  const ask = async () => {
    didBoxes.take()
    const mine = ++turnNo
    go1.disabled = true
    out.replaceChildren(h('div', { class: 'busy' }, spin(), h('span', { class: 't' }, t('ui.skills.looking')), btn(t('ui.stop'), () => { turnNo++; draw(); count() }, 'small')))
    const r = await call('ai.skills', { id, group: title(), did }).catch((e) => ({ ok: false, why: errorText(e) }))
    if (mine !== turnNo) return
    count()
    if (!r.ok) return out.replaceChildren(h('div', { class: 'fail-line' }, r.why ?? t('ui.ai.failed'), btn(t('ui.ai.retry'), ask, 'small')))
    list = [...chosen, ...(r.list ?? []).filter((x) => !chosen.includes(x))]
    list.length ? draw() : out.replaceChildren(h('div', { class: 'hint' }, t('ui.skills.none')))
  }
  const go1 = h('button', { class: 'btn', type: 'button', id: 'sk-go', onclick: ask }, svg('spark', 15), t('ui.skills.look'))
  const ok = btn(t('ui.ai.take'), () => { win.close(); add(line()) }, 'main', { id: 'sk-take' })
  const win = dialog({ title: t('ui.skills.find'), width: 500, foot: [btn(t('ui.cancel'), () => win.close()), gapEl(), ok], onclose: () => { turnNo++ },
    body: h('div', { class: 'stack' }, winField('sk-group', t('ui.skills.group'), kinds).wrap, own,
      h('div', {}, h('div', { class: 'lab' }, h('label', { for: 'sk-did' }, h('b', {}, t('ui.skills.did')))), didBoxes),
      h('div', {}, go1), out, h('div', {}, h('div', { class: 'lab' }, h('b', {}, t('ui.skills.line'))), made)) })
  count()
}
