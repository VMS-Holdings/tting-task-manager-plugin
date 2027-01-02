// Ending processes and slowing them down. Both go from here to the app itself, which lets them through only from the screen.
const ref = (p) => ({ pid: p.pid, started: p.started })
const names = (list) => { const all = [...new Set(list.map((x) => x.name))]; return all.length > 4 ? t('end.and_more', { names: all.slice(0, 4).join(', '), n: all.length - 4 }) : all.join(', ') }

const runs = (p) => S.live.rows.some((x) => x.pid === p.pid && x.started === p.started)
/** The processes of a group that something outside it started. Ending those lets an app close its helpers itself. */
const mains = (items) => { const own = new Set(items.map((p) => p.pid)); return items.filter((p) => !own.has(p.parent)) }
function below(items) {
  const own = new Set(items.map((p) => p.pid)), all = new Set(own)
  for (let grew = true; grew;) {
    grew = false
    for (const p of S.live.rows) if (all.has(p.parent) && !all.has(p.pid) && !p.guarded) { all.add(p.pid); grew = true }
  }
  return all.size - own.size
}

function endAsk(name, items) {
  const able = items.filter((p) => !p.guarded), more = below(able)
  const st = { children: false, busy: '', left: null, told: [] }
  const run = async (force) => {
    st.busy = force ? 'force' : 'end'
    win.again()
    const targets = (st.left ?? (force ? able : mains(able))).map(ref)
    try {
      const { items: done } = await hostCall('process.end', { targets, children: st.children, force })
      const of = (...outcomes) => done.filter((x) => outcomes.includes(x.outcome))
      const left = of('running'), no = of('denied', 'guarded')
      tick(true)
      if (!left.length && !no.length) {
        win.shut()
        S.picked.clear()
        // The search that led to it would leave an empty list.
        if (S.q === S.found) S.q = ''
        redraw()
        return toast(t('end.done', { name: name() }))
      }
      st.left = left.length ? left.map((x) => S.live.rows.find((p) => p.pid === x.pid)).filter(Boolean) : null
      st.told = [left.length && (() => t('end.running', { names: names(left) })), no.length && (() => t('end.denied', { names: names(no) }))].filter(Boolean)
    } catch (e) { st.told = [() => failText(e)] }
    st.busy = ''
    win.again()
  }
  const win = popup(() => t('end.title', { name: name() }), () => [
    ...st.told.map((x) => h('p', { class: 'told' }, x())),
    st.told.length ? null : h('p', {}, t('end.text')),
    more && !st.told.length ? h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: st.children, onchange: (e) => { st.children = e.target.checked } }), t('end.children', { n: more })) : null,
    h('p', { class: 'soft' }, t('end.force_text')),
  ], () => [
    btn(t('common.cancel'), () => win.shut()),
    st.told.length ? null : btn([st.busy === 'end' ? spin() : null, t('end.end')], () => run(false), 'primary', { disabled: !!st.busy }),
    btn([st.busy === 'force' ? spin() : null, t('end.force')], () => run(true), 'danger', { disabled: !!st.busy }),
  ].filter(Boolean), () => {
    if (st.busy || able.some(runs)) return
    win.shut()
    st.told.length ? toast(t('end.done', { name: name() })) : toast(t('error.gone'), 'info')
  })
}

async function slowSet(items, on) {
  const go = async () => {
    try {
      await hostCall('process.slow', { targets: items.filter((p) => !p.guarded).map(ref), on })
      toast(t(on ? 'slow.on' : 'slow.off'))
    } catch (e) { toast(failText(e), 'error') }
    S.more = null
    readMore()
  }
  if (!on || !S.more?.slow_sticks) return go()
  const win = popup(() => t('slow.title'), () => h('p', {}, t('slow.sticks')), () => [btn(t('common.cancel'), () => win.shut()), btn(t('slow.do'), () => { win.shut(); go() }, 'primary')],
    () => { if (!items.some(runs)) { win.shut(); toast(t('error.gone'), 'info') } })
}
