// The rotation plan and the sign on/off notice to print, and the lists as sheets.
const DOC_LANGS = ['ko', 'en', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const PAGE = { plan: [1123, 794], notice: [794, 1123] } // A4 at 96 dpi
function monthsOn(date, n) {
  const [y, m, day] = date.split('-').map(Number)
  const last = new Date(Date.UTC(y, m + n, 0)).getUTCDate()
  return new Date(Date.UTC(y, m - 1 + n, Math.min(day, last))).toISOString().slice(0, 10)
}

async function openDoc(kind) {
  const plan = kind === 'plan'
  let groups = []
  if (!plan) try { groups = (await call('carry.list', { vessel: null })).groups } catch (e) { return sayError(e) }
  const own = R.vessel ?? S.vessels[0]?.id ?? null
  const F = { vessel: own, from: S.today, to: monthsOn(S.today, 3), lang, company: S.company ?? '', place: '', text: null, group: Math.max(0, groups.findIndex((g) => g.vessel_id === R.vessel)) }
  const D = { html: null, empty: false, writing: false, saving: false, unsaved: false, turn: 0, write: 0 }
  const nobody = !plan && !groups.length
  const input = () => (plan ? { kind, vessel: F.vessel, from: F.from, to: F.to, on: null, place: '', company: F.company, lang: F.lang, text: null }
    : { kind, vessel: groups[F.group].vessel_id, from: null, to: null, on: groups[F.group].on, place: F.place, company: F.company, lang: F.lang, text: F.text })

  const [width, height] = PAGE[kind]
  const frame = h('iframe', { id: 'doc-frame', title: t('doc.preview'), sandbox: '' }), byRules = () => h('p', { class: 'hint amber' }, t('doc.written_by_rules'))
  const page = h('div', { class: 'page' }, frame)
  frame.style.width = width + 'px'
  const stage = h('div', { class: 'stage' }), foot = h('div', { class: 'set' }), side = h('div', { class: 'note' }), writeSlot = h('span')
  const text = h('textarea', { id: 'doc-text', rows: 9, disabled: nobody, oninput: () => { F.text = text.value; D.unsaved = true; put2(side); soon() } })
  const put2 = (node, ...kids) => node.replaceChildren(...kids.filter(Boolean))
  const look = async () => {
    if (nobody || (plan && !(F.from && F.to))) return
    const mine = ++D.turn
    D.waiting = true
    paint()
    try {
      const r = await call('doc.preview', input())
      if (mine !== D.turn) return
      if (r.html !== D.html) frame.srcdoc = r.html
      Object.assign(D, { html: r.html, empty: r.empty, failed: false })
      if (F.text === null && r.text != null) text.value = r.text
    } catch (e) { if (mine !== D.turn) return; D.failed = true; sayError(e) }
    D.waiting = false
    paint()
  }
  const soon = later(look, 350)
  const set = (o, wait = look) => { Object.assign(F, o); wait() }
  /** Another change or language is told by another text. */
  const switchTo = async (key, value) => {
    if (F.text?.trim() && !await confirmAsk(t('doc.reset'), t('doc.reset_body'), t('doc.reset_yes'), true)) return void (byId('doc-' + key).value = F[key])
    Object.assign(D, { write: D.write + 1, writing: false, unsaved: false })
    put2(side)
    set({ [key]: value, text: null })
  }
  const write = async () => {
    if (D.writing) { D.write++; D.writing = false; return paint() }
    const mine = ++D.write
    D.writing = true
    paint()
    const { vessel, on, place, lang } = input()
    try {
      const r = await call('doc.notice_text', { vessel, on, place, lang })
      if (mine !== D.write) return
      const set = r.by === 'rules'
      text.value = r.text
      F.text = set ? null : r.text
      D.unsaved = !set
      put2(side, set && byRules())
      look()
    } catch (e) { if (mine !== D.write) return; sayError(e) }
    D.writing = false
    paint()
  }
  const save = async () => {
    D.saving = true
    paint()
    try {
      const { file } = await call('doc.save', input())
      await saveFile(file)
      D.unsaved = false
      say(t('doc.saved'), { ms: 8000 })
    } catch (e) { sayError(e) }
    D.saving = false
    paint()
  }
  const remember = (company) => { if (company !== S.company) call('settings.company', { company }).then(() => { S.company = company }, sayError) }
  function fit() {
    if (!frame.isConnected) return
    const scale = (stage.clientWidth - 24) / width
    const shown = Math.min(height, (stage.clientHeight - 24) / scale)
    frame.style.transform = `scale(${scale})`
    frame.style.height = shown + 'px'
    page.style.height = shown * scale + 'px'
  }
  function paint() {
    keepFocus(win.box, () => {
      const message = nobody ? 'doc.no_group' : D.empty ? 'doc.empty' : null
      if (message || D.html == null) stage.replaceChildren(h('div', { class: 'first' }, message ? h('p', {}, t(message)) : D.failed ? btn(t('error.retry'), look) : spin()))
      else if (!frame.isConnected) { stage.replaceChildren(page); frame.srcdoc = D.html }
      stage.classList.toggle('waiting', !!D.waiting && !message)
      fit()
      text.readOnly = D.writing
      put2(writeSlot, btn(D.writing ? [spin(), t('plan.stop')] : [svg('spark', 13), t('doc.write')], write, 'small', { id: 'doc-write', disabled: nobody }))
      put2(foot, h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(), 'quiet'), btn([D.saving ? spin() : svg('save', 14), t('doc.save')], save, 'accent', { id: 'doc-save', disabled: nobody || D.empty || D.html == null || D.saving || D.writing || D.failed }))
    })
  }
  const field = (label, control) => h('label', {}, h('span', { class: 'hint' }, t(label)), control)
  const tongue = (code) => new Intl.DisplayNames([code], { type: 'language' }).of(code)
  const resized = later(fit, 80)
  addEventListener('resize', resized)
  const win = openWin({
    title: () => t('doc.' + kind), w: 800, cls: plan ? 'paper across' : 'paper', dirty: () => D.unsaved, again: () => { frame.title = t('doc.preview'); if (side.firstChild) put2(side, byRules()); paint() }, onclose: () => { D.turn++; D.write++; removeEventListener('resize', resized) },
    make: () => ({
      body: [h('div', { class: 'choices' },
        plan ? [field('doc.vessel', select(F.vessel, S.vessels.map((v) => [v.id, v.name]), (v) => set({ vessel: Number(v) }), { id: 'doc-vessel' })),
          field('doc.from', dateBox(F.from, (v) => set({ from: v }, soon), { id: 'doc-from' })), field('doc.to', dateBox(F.to, (v) => set({ to: v }, soon), { id: 'doc-to' }))]
          : [field('doc.group', select(F.group, groups.length ? groups.map((g, i) => [i, `${g.vessel} · ${d(g.on)} · ${t('common.people', { n: g.n })}`]) : [['', '–']], (v) => switchTo('group', Number(v)), { id: 'doc-group', disabled: nobody })),
            field('doc.place', h('input', { id: 'doc-place', value: F.place, maxlength: 100, disabled: nobody, oninput: (e) => set({ place: e.target.value }, soon) }))],
        field('doc.lang', select(F.lang, DOC_LANGS.map((x) => [x, tongue(x)]), (v) => switchTo('lang', v), { id: 'doc-lang', disabled: nobody })),
        field('doc.company', h('input', { id: 'doc-company', value: F.company, maxlength: 60, disabled: nobody, oninput: (e) => set({ company: e.target.value }, soon), onchange: (e) => remember(e.target.value.trim()) })),
        !plan && h('div', {}, h('div', { class: 'set' }, h('label', { class: 'hint', for: 'doc-text' }, t('doc.text')), h('span', { class: 'gap' }), writeSlot), text, side)), stage],
      foot,
    }),
  })
  paint()
  look()
}

let exporting = false
/** The list as it is filtered now, as a sheet in the downloads folder. */
async function exportSheet(what, filters) {
  if (exporting) return
  exporting = true
  try {
    const { file, name } = await call('export', { what, filters })
    await saveFile(file)
    say(t('common.downloaded', { name }))
  } catch (e) { sayError(e) }
  exporting = false
}
