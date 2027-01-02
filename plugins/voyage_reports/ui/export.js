// Saving reports or an abstract as files in the person's downloads.
const LANGS = ['en', 'ko', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const FORMATS = { reports: ['pdf', 'xlsx', 'html', 'png', 'txt', 'csv', 'emission'], voyage: ['pdf', 'xlsx', 'html', 'png'] }
let lastFormat = 'pdf'

function openExport({ what, ids = [], ship, first = null, voyage = null }) {
  const m = { what, format: FORMATS[what].includes(lastFormat) ? lastFormat : 'pdf', lang, busy: false, bad: null }
  const words = () => m.what === 'voyage' ? t('export.voyage') : ids.length === 1 ? t('export.this') : t('export.picked', { n: ids.length })
  const both = what === 'reports' && first
  const dlg = openDialog(() => ({
    title: t('export.title'),
    body: [
      both ? h('div', { class: 'line' }, h('label', { for: 'export-what' }, t('export.what')), h('select', { class: 'f', id: 'export-what', onchange: (e) => { m.what = e.target.value; if (!FORMATS[m.what].includes(m.format)) m.format = 'pdf'; dlg.again() } }, ['reports', 'voyage'].map((w) => h('option', { value: w, selected: w === m.what }, w === 'voyage' ? t('export.voyage') : ids.length === 1 ? t('export.this') : t('export.picked', { n: ids.length })))))
        : h('p', { class: 'small-line' }, words(), voyage && ` ${voyage}`),
      h('fieldset', { class: 'formats', disabled: m.busy }, h('legend', {}, t('export.format')), FORMATS[m.what].map((f) => h('label', {}, h('input', { type: 'radio', name: 'format', value: f, checked: f === m.format, onchange: () => { m.format = lastFormat = f; dlg.again() } }), h('span', {}, t(`export.${f}`))))),
      m.format === 'pdf' && h('p', { class: 'small-line' }, t('export.print')),
      h('div', { class: 'line' }, h('label', { for: 'export-lang' }, t('export.lang')), h('select', { class: 'f', id: 'export-lang', disabled: m.busy, onchange: (e) => { m.lang = e.target.value } }, LANGS.map((l) => h('option', { value: l, selected: l === m.lang }, language(l))))),
      m.bad && h('p', { class: 'why stop', role: 'alert' }, m.bad),
    ],
    foot: [m.busy && h('span', { class: 'left' }, wait(t('export.making'))), btn(t('export.save'), save, { icon: 'out', cls: 'main', id: 'export-save', disabled: m.busy })],
  }), { cls: 'small export' })
  async function save() {
    Object.assign(m, { busy: true, bad: null })
    dlg.again()
    try {
      const { files, note } = await call('export', { what: m.what, ids, ship, first, format: m.format, lang: m.lang })
      for (const file of files) await keepFile(file)
      dlg.close()
      const names = files.map((f) => f.split('/').at(-1))
      say([t('c.saved_file', { name: names.length > 2 ? `${names[0]} +${names.length - 1}` : names.join(', ') }), note && t(`export.${note}`)].filter(Boolean).join(' '), { ms: note ? 10000 : 5000 })
    } catch (e) {
      if (DLG !== dlg) return sayError(e)
      Object.assign(m, { busy: false, bad: errorText(e) })
      dlg.again()
    }
  }
}
