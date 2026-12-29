import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import vm from 'node:vm'
import { ROOT } from '../lib.mjs'

const code = readFileSync(join(ROOT, 'plugins', 'security_scan', 'ui', 'extras.js'), 'utf8')
/** The setup lines as the screen shows them in a browser that calls itself `userAgent`. */
const lines = (userAgent) => {
  const el = () => ({ setAttribute() {}, append() {} })
  return JSON.parse(vm.runInNewContext(`${code}\nJSON.stringify(COMMANDS)`, { navigator: { userAgent }, h: el, document: {} }))
}

test('security_scan: a Mac gets an install line that can build what PyPI has no Mac file for', () => {
  const [install, parts] = lines('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15')
  assert.match(install, /^brew install pipx openssl@3 /)
  assert.match(install, /OPENSSL_DIR="\$\(brew --prefix openssl@3\)" pipx install bbot$/)
  assert.match(parts, /^bbot .*--dry-run -y$/)
})

test('security_scan: Linux keeps the plain install line', () => {
  assert.equal(lines('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15')[0], 'pipx install bbot')
})
