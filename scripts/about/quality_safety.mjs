import { frameCover, take } from './shots.mjs'

/** One case in the words of each language: the form a person has, and what they saw when they used it. */
const FORM = {
  ko: '축 가공 점검표\n1. 작업 표준이 자리에 있나\n2. 축 지름 10mm, 9.8에서 10.2 사이\n3. 긁힘이나 찍힘이 없나\n4. 모서리가 깨끗한가\n5. 점검자 서명',
  en: 'Shaft check\n1. Work standard at the station?\n2. Shaft diameter 10 mm, between 9.8 and 10.2\n3. No scratches or dents?\n4. Edges clean?\n5. Inspector signature',
  ja: '軸加工の点検表\n1. 作業標準が手元にあるか\n2. 軸径 10mm、9.8 から 10.2 の間\n3. 傷や打痕がないか\n4. エッジがきれいか\n5. 点検者の署名',
  'zh-Hans': '轴加工检查表\n1. 作业标准是否在现场\n2. 轴径 10mm，9.8 到 10.2 之间\n3. 有无划伤或磕碰\n4. 边缘是否整洁\n5. 检查人签名',
  es: 'Control de ejes\n1. ¿Está la norma de trabajo en el puesto?\n2. Diámetro del eje 10 mm, entre 9,8 y 10,2\n3. ¿Sin arañazos ni golpes?\n4. ¿Cantos limpios?\n5. Firma del inspector',
  fr: 'Contrôle des arbres\n1. Mode opératoire présent au poste ?\n2. Diamètre de l’arbre 10 mm, entre 9,8 et 10,2\n3. Sans rayure ni choc ?\n4. Arêtes nettes ?\n5. Signature de l’inspecteur',
  'pt-BR': 'Inspeção de eixos\n1. Padrão de trabalho no posto?\n2. Diâmetro do eixo 10 mm, entre 9,8 e 10,2\n3. Sem riscos nem batidas?\n4. Bordas limpas?\n5. Assinatura do inspetor',
}
const SEEN = {
  ko: ['모서리에 거스러미가 있어요', '첫 제품은 확인했어요'], en: ['There are burrs on the edges', 'the first piece was checked'], ja: ['エッジにバリがあります', '初品は確認しました'],
  'zh-Hans': ['边缘有毛刺', '首件已经确认'], es: ['Hay rebabas en los cantos', 'la primera pieza ya está validada'], fr: ['Il y a des bavures sur les arêtes', 'la première pièce a été validée'],
  'pt-BR': ['Há rebarbas nas bordas', 'a primeira peça já foi validada'],
}

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const first = async (kind, f) => (await p.call('list', { kind, f })).rows[0].id
  const id = await first('inspection', { status: 'open' }), working = await first('permit', { tile: 'working' })
  const answer = (item, set) => p.call('inspection.answer', { id, item, set })
  await answer('edge', { value: null, note: '' })
  await answer('first', { value: null })

  const inspection = async (f) => { await f.locator('#nav-inspections').click(); await f.locator(`[data-id="inspection-${id}"] .link`).first().click(); await f.locator('#finish').waitFor() }
  const permit = async (f) => { await f.locator('#nav-permits').click(); await f.locator(`[data-id="permit-${working}"] .link`).first().click(); await f.locator('#permit-pause').waitFor() }
  const risks = async (f) => { await f.locator('#nav-risks').click(); await f.locator('#grid-left').waitFor() }
  // The titles of these steps name the last button, and the video goes to it. In the picture it is pressed, so that the result is seen.
  const form = async (f) => { await f.locator('#nav-checklists').click(); await f.locator('#checklist-ai').click(); await f.locator('#checklist-text').fill(FORM[lang]); await f.locator('#modal-go').click(); await f.locator('#checklist-save').waitFor({ timeout: 120_000 }) }
  const words = async (f) => { await inspection(f); await f.locator('#by-words').click(); await f.locator('#words-text').fill(`${SEEN[lang].join(', ')}.`); await f.locator('#words-read').click(); await f.locator('#words-save').waitFor({ timeout: 120_000 }) }
  await take(b, p.base, lang, out, [
    { name: 'today', w: 1040, h: 650 },
    { name: 'answer', w: 1100, h: 688, go: inspection },
    { name: 'risks', w: 1100, h: 688, go: risks },
    { name: 'permit', w: 1100, h: 688, go: permit },
    { name: 'step-form', w: 1100, h: 688, go: form },
    { name: 'step-answer', w: 1100, h: 688, go: words },
  ])

  await answer('edge', { value: 'n', note: SEEN[lang][0] })
  await answer('first', { value: 'y' })
  const record = await p.call('get', { kind: 'inspection', id })
  const drafts = await p.call('ai.actions', { id })
  // Finishing for real would leave nothing to finish for the next picture, so its answer is given from the same record.
  const items = record.form.pages.flatMap((x) => x.sections.flatMap((y) => y.items))
  const flags = record.flagged.map((item) => { const q = items.find((i) => i.id === item), { value, note } = record.answers[item]; return { item, ask: q.ask, answer: q.options.find((o) => o.id === value)?.text ?? '', note, verdict: null, title: note || q.ask, type: 'nonconformity', priority: 'medium', due: null, actions: [], older: [] } })
  const finish = async (f, page) => {
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      if (method === 'inspection.finish') return route.fulfill({ json: { ok: true, value: { record: { ...record, status: 'done' }, flags } } })
      if (method === 'ai.actions') return route.fulfill({ json: { ok: true, value: drafts } })
      return route.continue()
    })
    await inspection(f)
    await f.locator('#finish').click()
    await f.locator('#make-all').waitFor()
    await page.waitForTimeout(500)
  }
  await take(b, p.base, lang, out, [{ name: 'step-finish', w: 1100, h: 688, go: finish }])
  await frameCover(b, out, 'today', 1000)
}
