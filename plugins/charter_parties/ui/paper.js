// Words and papers for others: a notice or what operations have to know, and the report of a charter.
const PAPER_LANGS = ['en', 'ko', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const paperLang = (code) => { try { return new Intl.DisplayNames(lang, { type: 'language' }).of(code) } catch { return code } }
const langPick = (value, onchange, id) => field(t('write.lang'), select(value, PAPER_LANGS.map((code) => [code, paperLang(code)]), onchange, { id }))

/** `what`: `notice` with the id of the row, or `handover`. `onText` gets the words that are to go into the charter. */
async function openWrite({ id, what = 'notice', notice = null, onText = null }) {
  const M = { lang: what === 'notice' || !PAPER_LANGS.includes(lang) ? 'en' : lang, turn: 0, waits: false, kept: new Map(), view: null, sent: false, busy: false, asking: false }
  const area = h('textarea', { id: 'write-text', 'aria-label': t('write.text'), rows: 13, maxlength: 8000, spellcheck: 'false', oninput: () => { const k = M.kept.get(M.lang) ?? { text: '' }; M.kept.set(M.lang, { ...k, now: area.value }); tell() } })
  const wait = h('div', { class: 'waiting', role: 'status', hidden: true }, spin(), t('write.working'))
  const hint = h('div', { class: 'hint', hidden: true }, h('span', {}, t('write.by_rules')), btn(t('write.again'), () => { M.kept.delete(M.lang); write() }, 'small'))
  const note = h('p', { class: 'wrong', role: 'alert' })
  const to = h('div', { class: 'field' })
  const copy = btn(t('act.copy'), async () => { await copyText(area.value) }, what === 'notice' ? 'main' : '', { id: 'write-copy' })
  const mark = what === 'notice' ? btn(t('write.mark'), () => markSent(), '', { id: 'write-sent' }) : onText && btn(t('write.put'), async () => { const text = area.value; await d.close(true); onText(text) }, 'main', { id: 'write-put' })
  const edited = () => [...M.kept.values()].some((k) => k.now !== undefined && k.now !== k.text)
  const d = dialog({
    title: t(`write.${what}`), width: 560, id: dialogs.length ? 'dlg-write' : 'dlg',
    body: [h('div', { class: 'writeset' }, what === 'notice' && to, langPick(M.lang, (v) => { M.lang = v; write() }, 'write-lang')), hint, h('div', { class: 'writeroom' }, area, wait), note, h('p', { class: 'sub' }, t('write.sends'))],
    foot: [h('span', { class: 'gap' }), what === 'notice' ? [mark, copy] : [copy, mark]].flat().filter(Boolean),
    leave: async () => {
      if (M.asking) return false
      if (!edited()) { M.turn++; return true }
      M.asking = true
      const yes = await confirmAsk(t('write.leave'), t('write.leave_body'), t('act.discard'), true)
      M.asking = false
      if (yes) M.turn++
      return yes
    },
  })
  function tell() {
    const none = M.waits || !area.value.trim()
    copy.disabled = none
    area.readOnly = M.waits
    wait.hidden = !M.waits
    hint.hidden = M.waits || M.kept.get(M.lang)?.by !== 'rules'
    if (!mark) return
    if (what !== 'notice') { mark.disabled = none; return }
    mark.disabled = M.sent || M.busy || !M.view
    mark.replaceChildren(...(M.sent ? [svg('task'), t('due_act.sent')] : [t('write.mark')]))
  }
  /** Each language keeps its own words, so that looking at another one loses nothing. */
  async function write() {
    const mine = ++M.turn
    const code = M.lang
    note.textContent = ''
    const kept = M.kept.get(code)
    if (kept) { M.waits = false; area.value = kept.now ?? kept.text; return tell() }
    M.waits = true
    area.value = ''
    tell()
    try {
      const { by, text } = await call('write', { id, what, lang: code, ...(notice ? { notice } : {}) })
      if (mine !== M.turn || !d.box.isConnected) return
      M.kept.set(code, { by, text })
      area.value = text
    } catch (e) {
      if (mine !== M.turn) return
      note.textContent = errorText(e)
    }
    M.waits = false
    tell()
  }
  async function markSent() {
    if (M.busy || M.sent) return
    M.busy = true
    note.textContent = ''
    tell()
    try {
      const { undo } = await call('notice.sent', { id, notice, on: true })
      M.sent = true
      sayUndo(t('write.marked'), undo, async () => { M.sent = false; tell(); await refresh() })
      await refresh()
    } catch (e) { note.textContent = errorText(e) } finally { M.busy = false; tell() }
  }
  write()
  if (what !== 'notice') return
  try {
    M.view = await call('open', { id })
    const row = M.view.doc.notices?.find((n) => n.id === notice)
    M.sent = !!row?.sent
    const n = row?.days
    const name = row?.name || (row ? t(`notice_name.${row.at}${n ? '' : '_day'}`, { days: n }) : '')
    to.replaceChildren(h('span', {}, t('write.to')), h('b', { class: 'cut' }, M.view.doc.party || t('write.no_party')), h('span', { class: 'sub cut' }, [name, dayText(M.view.calc?.notices?.[notice]?.date, true)].filter(Boolean).join(' · ')))
  } catch (e) { note.textContent = errorText(e) }
  tell()
}

/** The report as it will be in the PDF. The other side reads it, so it begins in English. */
async function openPaper({ id }) {
  const Q = { lang: 'en', turns: false, turn: 0, busy: false, ready: false }
  const pages = h('div', { class: 'pages', tabindex: 0, role: 'region', 'aria-label': t('plan.look') })
  const note = h('p', { class: 'wrong', role: 'alert' })
  const turns = h('label', { class: 'check', hidden: true }, h('input', { type: 'checkbox', id: 'paper-turns', onchange: (e) => { Q.turns = e.target.checked; draw() } }), t('paper.turns'))
  const save = btn(t('paper.save'), () => keep(), 'main', { id: 'paper-save' })
  const d = dialog({
    title: t('paper.title'), width: 760, id: dialogs.length ? 'dlg-paper' : 'dlg', body: [h('div', { class: 'paperset' }, langPick(Q.lang, (v) => { Q.lang = v; draw() }, 'paper-lang'), turns), note, pages],
    foot: [h('span', { class: 'gap' }), btn(t('act.close'), () => d.close()), save], leave: () => { Q.turn++; return true },
  })
  d.box.classList.add('papers')
  async function draw() {
    const mine = ++Q.turn
    Q.ready = false
    save.disabled = true
    note.textContent = ''
    pages.replaceChildren(h('div', { class: 'waiting', role: 'status' }, spin(), t('paper.working')))
    try {
      const out = await call('paper', { id, lang: Q.lang, turns: Q.turns })
      if (mine !== Q.turn || !d.box.isConnected) return
      pages.replaceChildren(...out.pages.map((page, n) => {
        const sheet = h('figure', { class: 'page', lang: Q.lang })
        sheet.innerHTML = page
        sheet.append(h('figcaption', { class: 'sub' }, t('paper.page', { n: n + 1, all: out.pages.length })))
        return sheet
      }))
      pages.scrollTop = 0
      Q.ready = true
    } catch (e) {
      if (mine !== Q.turn) return
      pages.replaceChildren(h('div', { class: 'blank' }, btn(t('act.retry'), draw)))
      note.textContent = errorText(e)
    }
    save.disabled = !Q.ready || Q.busy
  }
  async function keep() {
    if (Q.busy) return
    Q.busy = true
    save.disabled = true
    save.replaceChildren(spin(), t('paper.saving'))
    note.textContent = ''
    try {
      const { file, name } = await call('paper.save', { id, lang: Q.lang, turns: Q.turns })
      await saveFile(file)
      say(t('paper.saved', { name }))
    } catch (e) { note.textContent = errorText(e) } finally {
      Q.busy = false
      save.disabled = !Q.ready
      save.replaceChildren(t('paper.save'))
    }
  }
  draw()
  try { const { kind } = await call('open', { id }); turns.hidden = kind !== 'tc' } catch (e) { note.textContent = errorText(e) }
}
