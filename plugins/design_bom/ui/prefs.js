// Settings: my name, notices and the sample.
async function savePrefs(x) { if (await act(async () => { const r = await call('prefs.set', x); Object.assign(S, x); TYPED.field = null; return r })) { say(t('common.saved')); redraw() } }
/** The name that was there when the person began to write another. */
let nameWas = null
function saveName(me) {
  const was = nameWas ?? S.me
  nameWas = null
  if (S.me === was || S.me === me) return savePrefs({ me })
  conflict({ by: 'ai', diffs: [{ field: 'name', old: was, new: S.me }] }, () => savePrefs({ me }), redraw)
}
screen('settings', {
  load: async () => ({}),
  draw() {
    const row = (title, body, field) => h('div', { class: 'pref' }, h('div', {}, h('h3', {}, title), h('p', { class: 'dim' }, body)), field)
    put('main', h('div', { class: 'page prefs' }, h('div', { class: 'head' }, h('h1', {}, t('nav.settings'))),
      h('div', { class: 'box' },
        row(t('prefs.me'), t('prefs.me_body'), h('input', { type: 'text', id: 'my-name', 'aria-label': t('prefs.me'), maxlength: 60, placeholder: t('common.me'), oninput: () => { nameWas ??= S.me }, ...onLeave(S.me, (e) => saveName(e.target.value.trim())) })),
        row(t('prefs.notify'), t('prefs.notify_body'), check(t(S.notify ? 'prefs.on' : 'prefs.off'), S.notify, (on) => savePrefs({ notify: on }), { id: 'notify', 'aria-label': t('prefs.notify') })),
        row(t('prefs.sample'), t(S.sample ? 'prefs.sample_on' : 'prefs.sample_off'), S.sample ? btn(t('sample.clear'), clearSample, { cls: 'danger', icon: 'bin' }) : btn(t('prefs.sample_load'), loadSample, { id: 'sample-load' }))),
      h('p', { class: 'dim small under-box' }, t('prefs.model'))))
  },
})
