// The direction: the one thing to be followed for, the formats that are tried, and the account.
/** `written`: what the person was writing on the first screen when an assistant filled the plugin. */
function openAim(written) {
  const from = () => ({ aim: S.aim })
  const state = { aim: written || S.aim }
  const b = boxes(state)
  openPanel({
    title: t('aim.title'), state, from, first: '#f-aim',
    make: () => [b.line('aim', t('aim.ask'), { maxlength: '120', placeholder: t('aim.example') }), hint(t('aim.hint'))],
    submit: submitWith(() => call('aim.set', { aim: state.aim })),
  })
}

const F = {}
function drawAim() { put('at-aim', formatPart(), accountPart()) }

function formatPart() {
  const listed = S.formats.filter((f) => f.listed).map((f) => f.name), top = Math.max(...S.formats.map((f) => f.views ?? 0), 1)
  const add = (name) => name.trim() && run(() => call('formats.set', { add: name }))
  const addTyped = () => {
    const text = box.value
    if (text.trim()) run(async () => { await call('formats.set', { add: text }); TYPED.saved(box, text); if (F.text === text) F.text = '' })
  }
  const box = h('input', { type: 'text', id: 'new-format', maxlength: '40', autocomplete: 'off', placeholder: t('formats.add_hint'), 'aria-label': t('formats.add_hint'), value: F.text ?? '', oninput: (e) => { F.text = e.target.value } })
  const ready = ['face', 'words', 'ai', 'skit'].map((k) => t('sample.format.' + k)).filter((n) => !listed.some((x) => x.toLowerCase() === n.toLowerCase()))
  return h('section', { class: 'part' }, h('h2', {}, t('formats.title')), h('p', { class: 'sub2' }, t('formats.hint')),
    S.formats.length > 0 && h('div', { class: 'table formats', role: 'table', 'aria-label': t('formats.title') },
      h('div', { class: 'tr heads', role: 'row' }, ['formats.name', 'formats.n', 'formats.views', 'num.rate', null].map((k) => h('span', { role: 'columnheader' }, k && t(k)))),
      S.formats.map((f) => h('div', { class: 'tr', role: 'row', 'data-id': f.name },
        h('span', { role: 'cell', class: 'who' }, f.name),
        h('span', { role: 'cell', class: 'fig' }, comma(f.n)),
        h('span', { role: 'cell', class: 'fig meter' }, f.enough ? [h('i', { style: `width:${Math.max(2, f.views / top * 100)}%` }), h('b', {}, count(f.views))] : h('small', {}, t(f.n ? 'formats.one_more' : 'formats.none'))),
        h('span', { role: 'cell', class: 'fig' }, f.enough && f.rate != null ? one(f.rate) : t('num.none')),
        h('span', { role: 'cell' }, f.listed && icoBtn('x', t('formats.remove', { name: f.name }), () => run(() => call('formats.set', { remove: f.name })), { id: 'format-' + f.name }))))),
    listed.length < 5 && h('form', { class: 'acts', onsubmit: (e) => { e.preventDefault(); addTyped() } }, box, h('button', { class: 'btn', type: 'submit', id: 'add-format' }, t('formats.add'))),
    listed.length < 5 && ready.length > 0 && h('div', { class: 'acts' }, ready.map((n, i) => h('button', { class: 'seg', type: 'button', id: 'ready-' + i, onclick: () => add(n) }, svg('plus', 12), n))))
}

/** What the account may do with trial reels, by the rules of Instagram. */
const TRIAL_HELP = 'https://help.instagram.com/1013292530224018'
function trialText() {
  const a = S.account
  if (a.trial == null) return t('account.trial_unknown')
  return t(a.trial ? 'account.trial_yes' : 'account.trial_no', { n: a.trial_from, left: Math.max(0, a.trial_from - (a.followers ?? 0)) })
}
function accountPart() {
  const i = S.insta, a = S.account
  const set = (x, box, text) => run(async () => { const r = await call('account.set', x); if (r.wrong) sayError(r.wrong[0].key); else if (box) TYPED.saved(box, text) })
  const by_hand = () => h('div', { class: 'two' },
    h('div', { class: 'field' }, h('label', { class: 'name', for: 'kind' }, t('account.kind')), select(a.professional == null ? '' : String(a.professional), [['', t('account.kind_none')], ['true', t('account.professional')], ['false', t('account.personal')]], (v) => { TYPED.field = null; set({ professional: v === '' ? null : v === 'true' }) }, { id: 'kind' })),
    h('div', { class: 'field' }, h('label', { class: 'name', for: 'followers' }, t('account.followers')), h('input', { type: 'text', inputmode: 'numeric', class: 'num', id: 'followers', autocomplete: 'off', value: typed(a.followers), onchange: (e) => set({ followers: e.target.value }, e.target, e.target.value) })))
  return h('section', { class: 'part' }, h('h2', {}, t('account.title')),
    i ? h('div', { class: 'item' },
      h('div', { class: 'what' }, h('p', {}, h('b', {}, '@' + i.name), a.followers != null && ` · ${t('account.n_followers', { n: count(a.followers) })}`),
        h('p', { class: i.error ? 'warned' : 'sub2' }, i.syncing ? t('insta.reading') : i.error ? t(i.error) : i.synced_at ? t('insta.read_at', { time: timeText(i.synced_at) }) : t('insta.reading'))),
      h('div', { class: 'choose' },
        i.error === 'error.token' ? btn(t('insta.again'), openConnect, 'small accent', { id: 'reconnect' }) : btn([i.syncing && spin(), t('insta.sync')], syncNow, 'small', { id: 'sync', disabled: i.syncing }),
        btn(t('insta.disconnect'), disconnect, 'small quiet', { id: 'disconnect' })))
      : [h('div', { class: 'item' }, h('div', { class: 'what' }, h('p', {}, t('insta.why')), h('p', { class: 'sub2' }, t('insta.needs'))), btn(t('insta.connect'), openConnect, 'small', { id: 'connect' })), by_hand()],
    h('p', { class: 'sub2 trialtext' }, trialText(), ' ', link(t('trials.help'), () => openUrl(TRIAL_HELP), { id: 'trial-help' })))
}
async function syncNow() {
  try { const wait = call('insta.sync'); setTimeout(load, 150); await wait; say(t('insta.synced')) } catch (e) { sayError(e) }
  await load()
}
async function disconnect() {
  if (!await confirmAsk(t('insta.disconnect_title'), t('insta.disconnect_body'), t('insta.disconnect'), true)) return
  await run(() => call('insta.disconnect'))
}
function openConnect() {
  const state = { token: '' }
  const b = boxes(state)
  openPanel({
    title: t('insta.connect'), state, first: '#f-token', keep: t('insta.connect'),
    make: () => [
      h('p', {}, t('insta.how')),
      h('ol', { class: 'steps' }, [1, 2, 3, 4].map((n) => h('li', {}, t('insta.step' + n)))),
      h('div', {}, btn([t('insta.open'), svg('out', 14)], () => openUrl('https://developers.facebook.com/apps/'), 'small', { id: 'open-meta' }), ' ', link(t('insta.guide'), () => openUrl('https://developers.facebook.com/docs/instagram-platform/instagram-api-with-instagram-login/get-started'), { id: 'open-guide' })),
      b.line('token', t('insta.token'), { type: 'password', spellcheck: 'false', 'data-tting-private': true }, hint(t('insta.token_hint')))],
    // What is wrong with the token belongs under its box.
    submit: submitWith(() => call('insta.connect', { token: state.token }).catch((e) => {
      const key = /error\.token\w*/.exec(e.message)?.[0]
      if (!key) throw e
      return { wrong: [{ field: 'token', key }] }
    }), 'insta.connected'),
  })
}
