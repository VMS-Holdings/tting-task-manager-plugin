// The sites: adding one with a promise, its checks and what the last ones said.
const scanning = () => S.targets.some((x) => x.scans.some((s) => s.status === 'running'))
const place = h('input', { id: 'target', maxlength: 300, placeholder: 'example.com', autocomplete: 'off', spellcheck: 'false', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) addTarget() } })
const promise = h('input', { id: 'promise', type: 'checkbox', onchange: () => { byId('add').disabled = !promise.checked } })

async function startScan(id, level) {
  await run(async () => { await call('scan.start', { id, level }); U.tab = 'targets' })
}
async function addTarget(value = place.value) {
  await run(async () => {
    await call('target.add', { value, confirmed: promise.checked })
    place.value = ''
    promise.checked = false
  })
}
async function removeTarget(x) {
  if (await confirmAsk(t('target.delete', { name: x.value }), t('target.delete_body'), t('target.delete_yes'), true)) await run(() => call('target.delete', { id: x.id }))
}

function drawTargets() {
  return [
    h('section', { class: 'card' },
      h('label', { class: 'field', for: 'target' }, t('target.label')), place,
      h('label', { class: 'tick' }, promise, h('span', {}, t('target.confirm'))),
      btn(t('target.add'), () => addTarget(), 'accent', { id: 'add', disabled: !promise.checked })),
    S.targets.length ? S.targets.map(site) : h('p', { class: 'empty card' }, t('target.none')),
  ]
}
function site(x) {
  const names = x.scans.find((s) => s.status === 'done' && s.level === 'passive')?.seen?.names
  return h('section', { class: 'card', 'data-target': x.id },
    h('header', {}, h('h2', {}, x.value), h('span', { class: 'gap' }), x.open > 0 && h('span', { class: 'hint' }, t('target.open', { n: x.open })), icoBtn('x', t('target.delete', { name: x.value }), () => removeTarget(x), { disabled: scanning() })),
    ['web', ...(x.public ? ['passive'] : [])].map((level) => check(x, level)),
    names && (names.length < 2 ? h('p', { class: 'part sub' }, t('target.names_none')) : h('div', { class: 'part' }, h('b', {}, `${t('target.names')} ${comma(names.length)}`), h('div', { class: 'names sub' }, names.map((n) => h('span', {}, n))))))
}
function check(x, level) {
  const last = x.scans.find((s) => s.level === level)
  const now = last?.status === 'running'
  return h('div', { class: 'part', 'data-level': level },
    h('div', { class: 'bar' }, h('b', {}, t('level.' + level)), h('span', { class: 'gap' }),
      !x.sample && btn([now && spin(), t('worry.start')], () => startScan(x.id, level), 'small', { disabled: scanning() })),
    h('p', { class: 'sub' }, t(`level.${level}_desc`)),
    h('p', { class: last?.status === 'failed' ? 'bad' : 'sub' },
      !last ? t('target.never') : now ? t('target.running') : `${t('target.' + last.status)} · ${when(last.ended_at)}`),
    last?.status === 'failed' && h('p', { class: 'bad' }, errorText(last.error)))
}
