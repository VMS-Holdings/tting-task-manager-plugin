// A letter to a supplier: written here, sent by the person from their own mail.
/** True when it is copied. */
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    // The frame of the app can refuse the clipboard; a marked field is still copied.
    const area = h('textarea', { style: 'position:fixed;opacity:0' }, text), from = document.activeElement
    ;(WINS.at(-1)?.box ?? document.body).append(area)
    area.select()
    const ok = document.execCommand('copy')
    area.remove(); from?.focus()
    if (!ok) { say(t('error.failed'), { error: true }); return false }
  }
  say(t('common.copied'))
  return true
}
/** `kind`: ask, remind, decline (`id` of the asked supplier), order, progress (`id` of the order). */
function letterWin({ kind, id, title }) {
  let l = lang === 'ko' ? 'ko' : 'en', shown = l, busy = null, by = null, failed = null, turn = 0, typedIn = false
  const subject = input('', () => { typedIn = true }, { id: 'letter-subject', maxlength: 300 })
  const body = h('textarea', { rows: 13, id: 'letter-body', oninput: () => { typedIn = true } })
  async function write(ai, to = l) {
    if (typedIn && !(await confirmAsk(t('letters.over_title'), t('letters.over_body'), t('letters.over')))) return
    const mine = ++turn
    l = to; failed = null; busy = ai ? 'ai' : 'form'
    win.draw()
    try {
      const r = await call('letter', { kind, id, lang: l, ai })
      if (mine !== turn) return
      subject.value = r.subject; body.value = r.body
      by = ai ? r.by : null; typedIn = false; shown = to
    } catch (e) { if (mine !== turn) return; failed = { text: errText(e), to }; l = shown }
    busy = null
    win.draw()
  }
  const win = openWin({
    title: () => title ?? t(`letters.title_${kind}`), tags: () => by && (by === 'model' ? state(t('letters.by_model'), 'sea') : state(t('letters.by_rules'), 'wait')), w: 640, dirty: () => typedIn, onclose: () => { turn++ },
    body: () => {
      subject.readOnly = body.readOnly = busy === 'ai'
      return h('div', { class: 'letter' }, h('div', { class: 'langs' }, segments(t('letters.lang'), l, [['ko', t('letters.ko')], ['en', t('letters.en')]], (v) => { if (v !== l && !busy) write(by === 'model', v) }), h('span', { class: 'gap' }), h('span', { class: 'sub' }, t('letters.sends')), btn([svg('spark'), t('letters.ai')], () => write(true), '', { id: 'letter-ai', disabled: !!busy })),
        busy === 'ai' && h('div', { class: 'waitbox', role: 'status' }, spin(), h('b', {}, t('letters.busy')), h('span', { class: 'gap' }), btn(t('common.stop'), () => { turn++; busy = null; l = shown; win.draw() })),
        failed && h('div', { class: 'trouble', role: 'alert' }, h('span', {}, failed.text), h('span', { class: 'gap' }), btn(t('error.retry'), () => write(false, failed.to))),
        by === 'rules' && h('p', { class: 'hint wait' }, t('letters.rules_note')), field(t('letters.subject'), subject), field(t('letters.body'), body))
    },
    foot: () => [h('span', { class: 'sub' }, t('letters.by_hand')), h('span', { class: 'gap' }), btn(t('letters.copy_subject'), () => copyText(subject.value), 'quiet'), btn([svg('copy'), t('letters.copy_body')], async () => { const text = body.value; if (await copyText(text) && body.value === text) typedIn = false }, 'main', { id: 'letter-copy', disabled: !!busy })],
  })
  write(false)
}
