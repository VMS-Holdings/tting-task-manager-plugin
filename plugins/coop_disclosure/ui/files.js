// The papers that go up with the disclosure, the list of checks, and the mark that it was handed in.
function drawFiles() {
  return [
    F.locked && h('p', { class: 'strip' }, svg('lock', 16), h('span', {}, t('ui.items.locked'))),
    h('div', { class: 'files' },
      h('section', { class: 'papers', id: 'papers' }, h('header', {}, h('h2', {}, t('ui.files.papers')), h('span', { class: 'sub num' }, t('ui.files.ready', { n: F.attachments.filter((a) => a.ready).length, all: F.attachments.length }))), bySteps(F.attachments, paper)),
      h('section', { class: 'checks', id: 'checks' }, h('header', {}, h('h2', {}, t('ui.files.checks')), h('span', { class: 'sub num' }, t('ui.files.left', { n: F.counts.checks }))), bySteps([...F.checks].sort((a, b) => a.ok - b.ok), checkLine))),
    handIn(), revisions(),
  ]
}
/** Under the name of each step. What has none comes last. */
function bySteps(list, draw) {
  const steps = [...new Set(list.map((x) => x.step ?? 5))].sort()
  return steps.map((s) => h('div', { class: 'by-step' }, h('h3', {}, s >= 1 && s <= 4 ? [h('b', { class: 'num' }, s), t(`ui.items.step${s}`)] : t('ui.files.last')), h('ul', {}, list.filter((x) => (x.step ?? 5) === s).map(draw))))
}
function careOf(a) {
  if (a.key === 'closing_report') return t(isGeneral() ? 'attach_care.closing_report' : 'attach_care.closing_report_social')
  if (a.key === 'evidence') { const live = F.tables.filter((x) => x.live); return live.length ? live.map((x) => t(`attach_care.evidence_${x.type}`)).join(' ') : t('attach_care.evidence') }
  return t(`attach_care.${a.key}`)
}
function paper(a) {
  const name = t(`attach.${a.key}`), id = F.id
  const put = (change, ver) => { const now = F.attachments.find((x) => x.key === a.key); return store('attachment.put', (v) => ({ id, key: a.key, ready: now.on, file: now.file, cleaned: now.cleaned, note: now.note, ...change, ver: v }), { ver, mine: String(Object.values(change)[0] ?? ''), now: (x) => [x.file, x.note].filter(Boolean).join(' · ') }) }
  const set = (change) => act(`paper ${a.key} ${JSON.stringify(change)}`, async () => { const from = latest(`paper-${a.key}`, a.ver ?? 0); saved(`paper-${a.key}`, from, verOf(await put(change, from))) })
  const part = (key, max) => field({ id: `paper-${a.key}-${key}`, scope: `paper-${a.key}`, label: `${name}, ${t(`ui.files.${key}`)}`, ph: t(`ui.files.${key}`), value: a[key], ver: a.ver ?? 0, max, save: (v, ver) => put({ [key]: v }, ver) })
  return h('li', { class: `paper${a.ready ? ' ready' : ''}`, 'data-id': `paper-${a.key}` },
    bareBox({ id: `paper-${a.key}-on`, checked: a.on, disabled: F.locked, onchange: (e) => set({ ready: e.target.checked }) }),
    h('div', { class: 'paper-main' },
      h('div', { class: 'paper-name' }, h('label', { for: `paper-${a.key}-on` }, name), F.fixed.includes(`attach.${a.key}`) && tag(t('ui.fixed')), tag(t(`ui.files.need_${a.need}`), a.need === 'must' ? 'strong' : ''), tag(t(`ui.files.open_${a.open}`), a.open === 'public' ? 'teal' : 'plain')),
      h('p', { class: 'sub' }, careOf(a)),
      F.locked ? (a.file || a.note) && h('p', {}, [a.file, a.note].filter(Boolean).join(' · ')) : h('div', { class: 'paper-fields' }, part('file', 120), part('note', 200)),
      a.open === 'public' && h('div', { class: a.on && !a.cleaned ? 'cleaned due' : 'cleaned' }, check(`paper-${a.key}-cleaned`, t('ui.files.cleaned'), a.cleaned, (on) => set({ cleaned: on }), { disabled: F.locked }))))
}
function checkLine(c) {
  const name = t(c.key === 'organs' && F.no_board ? 'check.organs_no_board' : `check.${c.key}`)
  // What stands on this screen already has nowhere to go.
  const go = !c.ok && c.go && c.go !== 'files' && goBtn(t('ui.files.see'), c.go)
  if (c.auto) return h('li', { class: `check auto${c.ok ? ' ok' : ''}`, 'data-id': `check-${c.key}` }, h('span', { class: 'check-mark' }, svg(c.ok ? 'check' : 'empty', 15)), h('span', { class: 'check-name' }, name, h('small', {}, t(c.ok ? 'ui.files.auto_ok' : 'ui.files.auto_not'))), go)
  return h('li', { class: `check${c.ok ? ' ok' : ''}`, 'data-id': `check-${c.key}` }, bareBox({ id: `check-${c.key}`, checked: c.ok, disabled: F.locked, onchange: (e) => { const on = e.target.checked; act(`check ${c.key} ${on}`, () => call('check.put', { id: F.id, key: c.key, on })) } }), h('label', { class: 'check-name', for: `check-${c.key}` }, name), go)
}

// ---------- handed in ----------
const dayField = () => h('input', { type: 'date', class: 'field short', id: 'submit-day', value: U.day ?? S.today, max: S.today, 'aria-label': t('ui.files.day'), oninput: (e) => { U.day = e.target.value } })
const submitButton = () => [h('label', { class: 'inline', for: 'submit-day' }, h('span', { class: 'sub' }, t('ui.files.day')), dayField()), btn([svg('check', 15), t('ui.files.submitted')], submit, 'fill-line', { id: 'submitted' })]
/** The names of what is left, at most `n`. */
const leftNames = (n) => [...F.steps.flatMap((s) => s.missing.map(needName)), ...Object.keys(F.items).filter((k) => isUndecided(F.items[k])).map(itemName), ...F.attachments.filter((a) => !a.ready && a.need === 'must').map((a) => t(`attach.${a.key}`)), ...F.checks.filter((c) => c.left).map((c) => t(`check.${c.key}`))].slice(0, n)
async function submit() {
  const c = F.counts, left = c.decide + c.write + c.check + c.files + c.checks, day = U.day ?? S.today, id = F.id
  if (left && !await confirmAsk(t('ui.files.left_ask', { n: left }), leftNames(5).join('\n'), t('ui.files.submit_anyway'))) return
  await act('submit', async () => { await call('filing.submit', { id, day }); U.day = null; say(t('ui.files.submitted_says')) })
}
function handIn() {
  if (F.status === 'draft' || F.status === 'revising') return h('section', { class: 'hand-in' }, h('p', {}, svg('ask', 16), h('span', {}, t('ui.files.not_done'))), h('div', { class: 'row-actions' }, submitButton()))
  return h('section', { class: 'hand-in done' }, h('p', {}, svg('check', 16), h('span', {}, h('b', {}, t(`status.${F.status}`)), ' ', dated(F.submitted_on), F.late > 0 && ` · ${t('ui.due.late', { n: F.late })}`)), h('div', { class: 'row-actions' }, btn(t('ui.files.unsubmit'), () => act('unsubmit', () => call('filing.unsubmit', { id: F.id })), 'quiet', { id: 'unsubmit' }), btn(t('ui.files.revise'), revise, '', { id: 'revise' })))
}
function revise() {
  const id = F.id, m = modal('revise-box', { title: t('ui.files.revise') })
  const why = h('p', { class: 'bad', role: 'alert' })
  const text = h('textarea', { id: 'revise-reason', class: 'field', rows: 4, maxlength: 1000, 'aria-label': t('ui.files.revise_reason'), placeholder: t('ui.files.revise_reason'), oninput: () => { why.textContent = '' } })
  m.body.append(text, why)
  m.foot.append(h('span', { class: 'gap' }), btn(t('ui.files.revise'), async () => {
    if (!text.value.trim()) { why.textContent = t('error.reason'); return text.focus() }
    await act('revise', async () => { try { await call('filing.revise', { id, reason: text.value.trim() }); m.close() } catch (e) { why.textContent = errorText(e) } })
  }, 'fill', { id: 'revise-go' }))
  text.focus()
}
function changedName(key) {
  const [head, tail] = key.split(/\.(.*)/s)
  if (head === 'text' || head === 'record' || head === 'meeting' || head === 'attach') return t(key)
  if (head === 'filing') return t('ui.files.changed_filing')
  if (head === 'officer') return t('ui.items.officers')
  if (head === 'biz') return typeof raw(`type.${tail}`) === 'string' ? t(`type.${tail}`) : itemName(key)
  return itemName(key)
}
const revisions = () => F.revisions.length > 0 && h('section', { class: 'revisions' }, h('h2', {}, t('ui.files.revisions')), h('ol', {}, F.revisions.map((r) => h('li', {}, h('span', { class: 'num' }, dated(r.day)), h('span', {}, r.reason, r.changed.length > 0 && h('small', { class: 'sub' }, r.changed.map(changedName).join(', ')))))))
