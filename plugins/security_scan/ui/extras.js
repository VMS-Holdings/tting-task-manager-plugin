// The scanner's setup, the access log and where everything comes from.
const MAC = /Macintosh|Mac OS X/.test(navigator.userAgent)
// blasthttp, a part of BBOT, has no build for macOS on PyPI: pip compiles it, with Rust and against Homebrew's OpenSSL.
const COMMANDS = [
  MAC ? 'brew install pipx openssl@3 && (command -v cargo || brew install rust) && OPENSSL_DIR="$(brew --prefix openssl@3)" pipx install bbot' : 'pipx install bbot',
  'bbot -t localhost -p web subdomain-enum --dry-run -y',
]
const BBOT = 'https://github.com/blacklanternsecurity/bbot'
const IDEAS = [
  ['reverse-skill', 'reverse', 'https://github.com/zhaoxuya520/reverse-skill'], ['PentestGPT', 'pentestgpt', 'https://github.com/GreyDGL/PentestGPT'],
  ['HexStrike AI', 'hexstrike', 'https://github.com/0x4m4/hexstrike-ai'], ['Nebula', 'nebula', null], ['ARTEX', 'artex', null],
]
async function copy(text) {
  const box = h('textarea', { value: text, style: 'position:fixed;opacity:0' })
  document.body.append(box)
  box.select()
  document.execCommand('copy')
  box.remove()
  say(t('setup.copied'))
}
const commands = () => [COMMANDS.map((c) => h('div', { class: 'code' }, h('code', {}, c), btn(t('setup.copy'), () => copy(c), 'small'))), MAC && h('p', { class: 'sub' }, t('setup.mac'))]
async function checkEngine() {
  if (U.checking) return
  U.checking = true
  draw()
  try { await call('engine.check') } catch (e) { sayError(e) }
  U.checking = false
  await load()
}
const recheck = () => btn([U.checking && spin(), t('setup.recheck')], checkEngine, '', { id: 'recheck', disabled: U.checking })
function drawSetup() {
  if (!S.engine || S.engine.version) return null
  return h('section', { class: 'card', id: 'install' }, h('header', {}, h('h2', {}, t('setup.title'))), h('p', { class: 'sub' }, t('setup.body')), commands(), h('div', { class: 'bar' }, recheck()))
}

// A log holds the addresses of visitors: `data-tting-private` keeps it from the assistant.
const log = h('textarea', { id: 'log', rows: 6, 'data-tting-private': true, spellcheck: 'false', placeholder: '203.0.113.7 - - [29/Dec/2026:10:00:00 +0900] "GET / HTTP/1.1" 200 512 "-" "Mozilla/5.0"', oninput: () => { U.log = null } })
const file = h('input', { type: 'file', accept: '.log,.txt', hidden: true, onchange: async () => { if (file.files[0]) { log.value = await file.files[0].text(); file.value = ''; checkLog() } } })
async function checkLog() {
  try { U.log = await call('logs.check', { text: log.value }) } catch (e) { U.log = null; sayError(e) }
  draw()
}
function drawLogs() {
  log.setAttribute('aria-label', t('logs.label'))
  return [
    h('section', { class: 'card' }, h('p', { class: 'sub' }, t('logs.lead')), h('div', { class: 'bar' }, log), file,
      h('div', { class: 'bar' }, btn(t('logs.open'), () => file.click()), h('span', { class: 'gap' }), btn(t('logs.check'), checkLog, 'accent', { id: 'check-log' }))),
    U.log && h('section', { class: 'card', id: 'log-result' },
      h('h2', {}, t('logs.result', U.log)),
      U.log.rows.length ? U.log.rows.map((r) => h('div', { class: 'part', 'data-tting-private': true }, h('b', {}, r.ip), h('span', { class: 'sub' }, ` · ${t('logs.requests', { n: r.requests })}`),
        r.signs.map((s) => h('p', { class: 'sub' }, t('sign.' + s.kind, { n: s.n, name: r.scanner }))))) : h('p', { class: 'empty' }, t('logs.clean'))),
  ]
}

function drawSources() {
  return [
    h('section', { class: 'card' }, h('p', { class: 'sub' }, t('source.used')),
      h('header', {}, h('h2', {}, 'BBOT'), link('github.com/blacklanternsecurity/bbot', () => openUrl(BBOT))),
      h('p', {}, t('source.bbot')), S.engine?.version && h('p', { class: 'sub' }, t('setup.ready', { version: S.engine.version })), commands(), h('div', { class: 'bar' }, recheck())),
    h('section', { class: 'card' }, h('p', { class: 'sub' }, t('source.ideas')),
      IDEAS.map(([name, key, url]) => h('div', { class: 'part' }, url ? link(name, () => openUrl(url)) : h('b', {}, name), h('p', { class: 'sub' }, t('source.' + key))))),
    h('p', { class: 'card' }, t('source.left_out')),
  ]
}
