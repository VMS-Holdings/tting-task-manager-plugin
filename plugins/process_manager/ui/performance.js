// The last minutes of the whole computer.
const BLUE = 'var(--blue)', ORANGE = 'var(--accent)'
function liveChart(k, lines, text, max) {
  const step = S.meta.refresh * 1000
  return chart(t('perf.' + k), {
    lines, text, height: 150, when: (at) => new Intl.DateTimeFormat(lang, { timeStyle: 'medium' }).format(at),
    read: () => { const to = S.live.at; return { from: to - (KEPT - 1) * step, to, gap: step * 4, points: S.past.filter((p) => p.at >= to - (KEPT - 1) * step), max: max() } },
  })
}
const bar = (part, label) => h('div', { class: 'meter', role: 'meter', 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': Math.round(part * 100), 'aria-label': label }, h('i', { class: part > 0.9 ? 'full' : '', style: `width:${Math.min(part, 1) * 100}%` }))
function uptime(booted) {
  const m = Math.max(0, Math.floor((S.live.at / 1000 - booted) / 60)), d = Math.floor(m / 1440)
  return d ? t('perf.up_days', { d, h: Math.floor(m / 60) % 24 }) : t('perf.up_hours', { h: Math.floor(m / 60), m: m % 60 })
}
function viewPerformance() {
  const now = {}
  const card = (k, ...body) => h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('perf.' + k)), now[k] = h('b', { class: 'grow' })), body)
  const cores = h('div', { class: 'cores', role: 'img' }), swap = h('p', { class: 'soft' }), volumes = h('div', { class: 'volumes' }), about = h('p', { class: 'soft' })
  const top = (a, b) => byteRoof(Math.max(102400, ...S.past.flatMap((p) => [p[a], p[b]])))
  const rate = (v) => `${size(v)}/s`
  const page = h('div', { class: 'page' }, about, h('div', { class: 'cards' },
    card('cpu', liveChart('cpu', [['cpu', BLUE, t('perf.cpu')]], percent, () => 100), cores),
    card('memory', liveChart('memory', [['mem', BLUE, t('perf.memory')]], size, () => S.live.machine.mem_total), swap),
    card('disk', liveChart('disk', [['disk_read', BLUE, t('perf.read')], ['disk_written', ORANGE, t('perf.written')]], rate, () => top('disk_read', 'disk_written')), volumes),
    card('network', liveChart('network', [['net_in', BLUE, t('perf.in')], ['net_out', ORANGE, t('perf.out')]], rate, () => top('net_in', 'net_out')))))
  PAINT.add(() => {
    const m = S.live.machine
    about.textContent = [m.cpu_name, m.os, uptime(m.booted)].filter(Boolean).join(' · ')
    now.cpu.textContent = percent(m.cpu)
    now.memory.textContent = t('perf.of', { used: size(m.mem_used), total: size(m.mem_total) })
    now.disk.textContent = t('perf.disk_now', { read: size(m.flow.disk_read), written: size(m.flow.disk_written) })
    now.network.textContent = t('perf.net_now', { in: size(m.flow.net_in), out: size(m.flow.net_out) })
    cores.setAttribute('aria-label', t('perf.each_core', { list: m.cores.map((c) => percent(c)).join(', ') }))
    cores.replaceChildren(...m.cores.map((c, i) => h('span', { title: `${t('perf.core', { n: i + 1 })} ${percent(c)}` }, h('i', { style: `height:${Math.max(c, 2)}%` }))))
    swap.textContent = m.swap_total ? t('perf.swap', { used: size(m.swap_used), total: size(m.swap_total) }) : ''
    const step = /windows/i.test(m.os) ? 1024 : 1000
    volumes.replaceChildren(...(m.volumes ?? []).map((v) => { const used = 1 - v.free / v.total, name = v.name || v.mount; return h('div', {}, h('div', { class: 'line' }, h('span', { class: 'grow cut', title: v.mount }, name), h('span', { class: 'soft' }, t('perf.free', { free: size(v.free, step), total: size(v.total, step) }))), bar(used, name)) }))
  })
  return page
}
