// Drawings: the tab of an item, the screen of a drawing, and the windows that attach files.
const stem = (name) => name.replace(/\.[^.]+$/, '')
const kindOfFile = (f) => (f.ext || /\.([^.]+)$/.exec(f.name)?.[1] || '').toUpperCase().slice(0, 5)
async function takeFile(doc, n) {
  const out = await act(() => call('docs.take', { doc, ...(n != null && { n }) }))
  if (out) keep(out.files)
}

function docsTab(item) {
  const no = item.old ? null : IT.draft ? t('docs.after_edit') : whyOf(item.can.edit)
  const attach = (files) => no ? say(no) : attachWindow(item, files)
  const add = (cls) => fileButton(t('docs.attach'), attach, { multiple: true, cls, icon: 'up', why: no, id: 'doc-attach' })
  const old = btn(t('docs.link'), () => openDocPicker(item), { cls: 'small', icon: 'link', why: no, id: 'doc-link' })
  const run = (method, args, done) => act(() => call(method, args)).then((out) => out && done && say(done))
  const markOf = (d) => [d.stale != null && h('span', { class: 'pill amber' }, svg('warn', 11), t('docs.stale', { rev: revText(d.stale) })), d.stale != null && !item.old && btn(t('docs.still'), () => run('docs.still', { doc: d.item.id }, t('common.saved')), { cls: 'quiet small', why: no }),
    d.newer != null && h('span', { class: 'pill amber' }, svg('lock', 11), t('bom.newer', { rev: revText(d.newer) }))]
  const zone = h('div', { id: 'docs-zone' }, h('div', { class: 'tools' }, !item.old && [add('small main'), old], h('span', { class: 'gap' }), !item.old && !no && h('span', { class: 'dim small' }, t('docs.drop_hint'))),
    item.docs.length ? h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('field.number')), h('th', {}, t('field.name')), h('th', {}, t('field.rev')), h('th', {}, t('field.file')), h('th', {}, t('field.draws')), h('th', {}, h('span', { class: 'sr' }, t('field.memo'))), h('th', {}))),
      h('tbody', {}, item.docs.map((d) => h('tr', { 'data-id': d.link },
        h('td', {}, h('span', { class: 'level' }, h('span', { class: 'thumb type' }, d.file ? kindOfFile(d.file) : svg('file', 15)), itemLink(d.item))), h('td', { class: 'wide named', title: d.item.name }, d.item.name),
        h('td', {}, item.old || no ? revision(d.rev, d.item.changed) : h('button', { type: 'button', class: 'rev-button', 'aria-label': `${d.item.number} ${t('bom.pin_change')}`, title: t('bom.pin_change'), onclick: (e) => versionMenu(e.currentTarget, d.item.id, d.pin, (pin) => run('docs.pin', { link: d.link, pin })) }, revision(d.rev, d.item.changed), d.pin != null && svg('lock', 11), svg('down', 12))),
        h('td', { class: 'dim', title: d.file?.name }, d.file ? [h('b', { class: 'num' }, `#${d.file.n}`), ` ${size(d.file.size)}`] : '-'),
        h('td', { class: 'dim', title: d.draws?.name }, d.draws ? d.draws.id === item.id ? t('docs.this_item') : link(d.draws.number, () => go('item', { id: d.draws.id })) : '-'), h('td', {}, h('span', { class: 'marks' }, markOf(d))),
        h('td', {}, h('span', { class: 'row-acts' }, d.file && icoBtn('get', `${d.item.number} ${t('docs.take')}`, () => takeFile(d.item.id, d.file.n), { size: 15 }), !item.old && icoBtn('cut', `${d.item.number} ${t('docs.unlink')}`, async () => { if (await act(() => call('docs.unlink', { link: d.link }))) say(t('docs.unlinked'), { act: [t('common.undo'), () => run('docs.link', { item: item.id, docs: [d.item.id] })] }) }, { size: 15, why: no })))))))) :
      h('div', { class: 'box' }, empty(t('docs.none'), t('docs.none_body'))))
  return item.old || no ? zone : dropZone(zone, attach)
}
function openDocPicker(item) {
  if (IT.pane?.id === 'doc-picker') return
  const linked = new Set(item.docs.map((d) => d.item.id))
  setPane(itemPicker({ id: 'doc-picker', title: t('docs.link'), add: t('docs.link_do'), kind: 'doc', closed: () => setPane(null),
    onadd: async (docs) => { if (await act(() => call('docs.link', { item: item.id, docs }))) { IT.pane = null; say(t('common.saved')) } },
    no: async (rows) => Object.fromEntries(rows.filter((r) => linked.has(r.id)).map((r) => [r.id, t('docs.linked')])) }))
  byId('doc-picker-find')?.focus()
}

// ---------- attaching ----------
const GOOD_REV = /^([1-9]\d{0,2}|[A-HJ-NPRT-WY]{1,2}|-)$/i
function attachWindow(item, files) {
  const A = { read: true, rows: files.map((file, id) => ({ id, file, up: null, bad: null, name: stem(file.name), number: '', rev: '', draws: item, memo: '', note: null, by: null, found: null, use: false, typed: new Set(), wrong: {} })), job: null, failed: false, done: 0 }
  const whyNumber = (r) => r.number.trim().length > 25 ? t('error.ext_long') : r.wrong.number
  const whyRev = (r) => r.rev.trim() && !GOOD_REV.test(r.rev.trim()) ? t('error.rev_bad', { rev: r.rev.trim() }) : r.wrong.rev
  const usable = () => A.rows.filter((r) => !r.bad)
  const whys = () => [usable().some((r) => !r.up) && t('docs.uploading'), usable().some((r) => !r.use && !r.name.trim()) && t('error.name'), usable().some((r) => !r.use && (whyNumber(r) || whyRev(r))) && t('docs.fix_fields'), !usable().length && t('docs.no_files')].filter(Boolean)
  const foot = () => byId('attach-save')?.replaceWith(button())
  const button = () => btn(t('docs.attach_do', { n: usable().length }), save, { cls: 'main', why: whys(), id: 'attach-save' })
  const text = (r, key, extra = {}) => h('input', { type: 'text', value: r[key], oninput: (e) => { r[key] = e.target.value; r.typed.add(key); delete r.wrong[key]; foot() }, ...extra })
  /** Says what is wrong as it is typed. A redraw on leaving the field would swallow the press on the button that took the person out of it. */
  function judged(r, key, why, extra) {
    const input = text(r, key, extra), says = h('p', { class: 'small red-text long' })
    const look = () => { const w = why(r); input.classList.toggle('bad', !!w); says.hidden = !w; says.textContent = w || '' }
    input.addEventListener('input', look)
    look()
    return [input, says]
  }
  function suggest() {
    A.job?.stop()
    A.failed = false
    const rows = usable().filter((r) => r.up)
    if (!rows.length) return
    A.job = asking('ai.title', { files: rows.map((r) => ({ upload: r.up, name: r.file.name })), read: A.read }, {
      over: () => { A.job = null }, failed: () => { A.failed = true; box.draw() },
      done(out) {
        rows.forEach((r, i) => {
          const s = out.rows[i]
          if (!s) return
          const set = (key, v) => { if (v && !r.typed.has(key)) { r[key] = v; delete r.wrong[key] } }
          set('name', s.title); set('number', s.number); set('rev', s.rev); set('draws', s.draws)
          Object.assign(r, { note: s.note, by: s.by, found: s.item, use: !!s.item })
        })
        box.draw()
      } })
    box.draw()
  }
  async function start() {
    for (const r of A.rows) try { r.up = await upload(r.file); foot() } catch (e) { r.bad = problem(e); box.draw() }
    if (LAYERS.includes(box)) suggest()
  }
  /** What is in stays in: a second press after an error sends only the rest. */
  const done = (...rows) => { A.rows = A.rows.filter((r) => !rows.includes(r)); A.done += rows.length }
  /** Puts the server's refusal at the field it is about. */
  function blame(rows, e) {
    const [, key, vars] = /error\.(ext_used|ext_long|rev_bad)\|(\{.*\})/s.exec(String(e.message)) ?? []
    const r = key && rows[JSON.parse(vars).row]
    if (r) r.wrong[key === 'rev_bad' ? 'rev' : 'number'] = problem(e)
  }
  async function save() {
    A.job?.stop()
    const made = usable().filter((r) => !r.use), next = usable().filter((r) => r.use)
    const out = await act(async () => {
      if (made.length) {
        try { await call('docs.add', { item: item.id, rows: made.map((r) => ({ upload: r.up, name: r.name.trim(), number: r.number.trim() || null, rev: r.rev.trim().replace('-', '').toUpperCase() || null, draws: r.draws?.id ?? null, memo: r.memo.trim() })) }) } catch (e) { blame(made, e); throw e }
        done(...made)
      }
      for (const r of next) {
        await call('docs.file', { doc: r.found.id, upload: r.up, memo: r.memo.trim() })
        if (!item.docs.some((d) => d.item.id === r.found.id)) await call('docs.link', { item: item.id, docs: [r.found.id] })
        done(r)
      }
    })
    if (!out) { if (A.done) refresh(); return box.draw() }
    box.close()
    say(t('docs.attached', { n: A.done }))
  }
  const row = (r) => {
    const [number, numberSays] = judged(r, 'number', whyNumber, { maxlength: 40, 'aria-label': t('field.ext') })
    const [rev, revSays] = judged(r, 'rev', whyRev, { maxlength: 3, class: 'short', 'aria-label': t('field.rev') })
    return h('div', { class: 'attach', 'data-id': r.id }, h('span', { class: 'thumb type' }, kindOfFile(r.file)),
    h('div', { class: 'attach-body' }, h('div', { class: 'bar' }, h('span', { class: 'cut dim small' }, r.file.name), !r.up && !r.bad && spin(), r.by === 'model' && h('span', { class: 'pill teal' }, svg('ai', 11), t('docs.by_ai')), r.note && h('span', { class: 'small dim cut' }, t(r.note)), h('span', { class: 'gap' }), icoBtn('x', `${r.file.name} ${t('docs.leave_out')}`, () => { A.rows.splice(A.rows.indexOf(r), 1); A.rows.length ? box.draw() : box.close() }, { size: 14 })),
      r.bad ? h('p', { class: 'red-text' }, r.bad) : [
        r.found && h('div', { class: 'bar' }, seg(t('docs.how'), r.use ? 'file' : 'new', [['file', t('docs.as_file', { number: r.found.number })], ['new', t('docs.as_new')]], (v) => { r.use = v === 'file'; box.draw() })),
        h('div', { class: 'attach-fields' }, !r.use && [field(t('field.name'), text(r, 'name', { maxlength: 120, 'aria-label': t('field.name') })), field(t('field.ext'), number), field(t('field.rev'), rev),
          field(t('field.draws'), h('button', { type: 'button', class: 'btn chooser', onclick: () => chooseItem({ title: t('field.draws'), keep: (x) => x.kind !== 'doc', none: t('docs.draws_none'), done: (x) => { r.draws = x; r.typed.add('draws'); box.draw() } }) }, h('span', { class: 'cut' }, r.draws ? `${r.draws.number} ${r.draws.name}` : t('docs.draws_none')), svg('down', 12))), numberSays, revSays],
        field(t('field.memo'), text(r, 'memo', { 'aria-label': t('field.memo') }), { cls: 'long' }))]))
  }
  const box = dialog(() => ({
    title: t('docs.attach'),
    body: [h('div', { class: 'tools' }, check(t('docs.read'), A.read, (on) => { A.read = on; suggest() }, { id: 'docs-read' }), h('span', { class: 'dim small' }, t('docs.read_body'))),
      A.job?.live && waitingLine(t(A.read ? 'common.reading_ai' : 'docs.reading_names'), () => { A.job.stop(); box.draw() }), A.failed && note('', 'warn', t('docs.failed')), A.rows.map(row)],
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.shut()), button()],
  }), { cls: 'wide', closed: () => A.job?.stop(), sure: () => !A.rows.some((r) => r.typed.size) || confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true) })
  start()
}

// ---------- the screen of a drawing ----------
function docBody(data) {
  const { item, files, board } = data
  const no = item.old ? null : IT.draft ? t('docs.after_edit') : whyOf(item.can.edit)
  const onfiles = (list) => no ? say(no) : newFileWindow(item, list[0])
  const at = files.rows.find((f) => f.n === IT.file) ?? files.rows.find((f) => f.now) ?? files.rows[0]
  const change = !item.old && !IT.draft
  const row = (f) => h('div', { class: 'file' + (f === at ? ' on' : ''), 'data-id': f.n },
    h('div', { class: 'bar' }, h('button', { type: 'button', class: 'file-name', 'aria-pressed': f === at, onclick: () => { IT.file = f.n; IT.zoom = 0; redraw() } }, t('docs.nth', { n: f.n })), f.now && h('span', { class: 'pill green fill' }, t(item.old ? 'docs.then' : 'docs.now')), h('span', { class: 'gap' }),
      !f.now && !item.old && btn(t('docs.restore'), async () => { if (await act(() => call('docs.restore', { doc: item.id, n: f.n }))) { IT.file = null; say(t('docs.restored', { n: f.n })) } }, { cls: 'small', why: no }), icoBtn('get', `${t('docs.nth', { n: f.n })} ${t('docs.take')}`, () => takeFile(item.id, f.n), { size: 15 })),
    h('p', { class: 'small dim' }, `${when(f.at)} · ${who(f.by)}`), h('p', { class: 'file-memo' }, f.memo || h('span', { class: 'dim' }, t('docs.no_memo'))), h('p', { class: 'small dim cut', title: f.name }, `${f.name} · ${size(f.size)}`))
  const pairs = supplierTab({ item, board })
  const page = h('div', { class: 'split doc' },
    h('div', {}, viewer(item, at), !IT.draft && h('div', { class: 'cards two-cards' }, detailCard(item), effectCard(item)), h('section', { class: 'group' }, h('h2', {}, t('nav.suppliers')), pairs)),
    h('aside', {}, !IT.draft && h('div', { class: 'panel' }, kv([t('field.number'), h('b', { class: 'num' }, item.number)], [t('field.ext'), item.ext || '-'], [t('field.rev'), versionOf(item)], [t('field.status'), h('span', {}, status(item.status))],
      [t('field.draws'), h('span', { class: 'bar' }, files.draws ? link(files.draws.number, () => go('item', { id: files.draws.id }), { title: files.draws.name }) : '-', files.draws && files.draws_rev != null && h('span', { class: 'dim small' }, t('docs.drawn_at', { rev: revText(files.draws_rev) })),
        change && icoBtn('pen', t('docs.draws_change'), () => chooseItem({ title: t('field.draws'), keep: (x) => x.kind !== 'doc', none: t('docs.draws_none'), done: (x) => act(() => call('docs.draws', { doc: item.id, draws: x?.id ?? null })) }), { size: 13, why: no, id: 'doc-draws' }))],
      [t('docs.used_in'), h('span', { class: 'pills' }, files.used_in.length ? files.used_in.map((b) => itemLink(b)) : '-')])),
    h('div', { class: 'head files-head' }, h('h2', {}, t('docs.files')), h('span', { class: 'gap' }), change && fileButton(t('docs.new_file'), onfiles, { cls: 'small main', icon: 'up', why: no, id: 'doc-file' })), h('div', { class: 'files' }, files.rows.map(row))))
  return change && !no ? dropZone(page, onfiles) : page
}
const SHOTS = new Map()
function viewer(item, f) {
  const box = h('div', { class: 'viewer panel' })
  const take = f && btn(t('docs.take'), () => takeFile(item.id, f.n), { cls: 'small', icon: 'get' })
  if (!f) { box.append(empty(t('docs.no_file'), t('docs.no_file_body'))); return box }
  const stage = h('div', { class: 'stage', id: 'doc-stage', tabindex: 0, 'aria-label': f.name })
  if (!f.picture) stage.append(h('div', { class: 'empty' }, svg('file', 40), h('b', {}, kindOfFile(f)), h('p', {}, t('error.not_picture')), take))
  else {
    const key = `${item.id}/${f.n}`
    if (!SHOTS.has(key)) { SHOTS.set(key, call('files.data', { doc: item.id, n: f.n }).then((d) => `data:${d.mime};base64,${d.base64}`)); if (SHOTS.size > 12) SHOTS.delete(SHOTS.keys().next().value) }
    const img = h('img', { alt: `${item.name} ${t('docs.nth', { n: f.n })}`, style: IT.zoom ? `width:${IT.zoom * 100}%;max-width:none;max-height:none` : null })
    stage.append(spin())
    SHOTS.get(key).then((src) => { img.src = src; stage.replaceChildren(img) }, (e) => { SHOTS.delete(key); stage.replaceChildren(h('div', { class: 'empty' }, h('p', {}, problem(e)), take)) })
  }
  const zoom = (z) => { IT.zoom = z; redraw() }
  const Z = IT.zoom || 1
  box.append(h('div', { class: 'bar viewer-bar' }, h('b', { class: 'cut' }, f.name), h('span', { class: 'gap' }), f.picture && [icoBtn('minus', t('docs.smaller'), () => zoom(Math.max(1, Z - 0.5)), { size: 14 }), h('span', { class: 'num small dim' }, `${Math.round(Z * 100)}%`), icoBtn('plus', t('docs.bigger'), () => zoom(Math.min(5, Z + 0.5)), { size: 14 }), IT.zoom > 1 && btn(t('docs.fit'), () => zoom(0), { cls: 'quiet small' })]), stage)
  return box
}
function newFileWindow(item, file) {
  const F = { file, memo: '' }
  const save = async () => {
    const out = await act(async () => call('docs.file', { doc: item.id, upload: await upload(F.file), memo: F.memo.trim() }))
    if (!out) return
    box.close()
    IT.file = null
    say(out.same ? t('docs.same') : t('docs.filed', { n: out.n }))
  }
  const box = dialog((close) => ({ title: t('docs.new_file'), body: h('div', { class: 'form' }, h('div', { class: 'note teal' }, svg('file'), h('span', { class: 'cut' }, F.file.name), h('span', { class: 'gap' }), F.file.size != null && h('span', { class: 'dim small' }, size(F.file.size))),
    field(t('field.memo'), h('input', { type: 'text', maxlength: 300, id: 'file-memo', 'aria-label': t('field.memo'), placeholder: t('docs.memo_hint'), value: F.memo, oninput: (e) => { F.memo = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save() } }))),
  foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.shut()), btn(t('docs.new_file_do'), save, { cls: 'main', id: 'file-save' })] }), { sure: () => !F.memo.trim() || confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true) })
}
