// Only starts axxt's isolated demo. Playwright is an optional development dependency.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE
async function test(browser, width, height) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  let page
  try {
    const [url] = await once(lines, 'line')
    const errors = []
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    await page.route('**/*', (r) =>
      new URL(r.request().url()).origin === new URL(url).origin ? r.continue() : r.abort(),
    )
    page.on('pageerror', (e) => errors.push(e.message))
    page.setDefaultTimeout(5000)
    await page.goto(url)
    const button = (s) => page.getByRole('button', { name: s, exact: true })
    const click = (s) => button(s).click()
    const wait = (s) => page.getByText(s, { exact: true }).filter({ visible: true }).first().waitFor()
    const confirm = async (s) => {
      await page.locator('dialog[open]').getByRole('button', { name: s, exact: true }).click()
    }
    const check = async (name) => {
      assert.ok(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
        name + ' overflow',
      )
      if (shots) {
        await page.locator('#toast').waitFor({ state: 'hidden', timeout: 8500 })
        await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
      }
    }
    await wait('今日课表')
    await check('home')
    await click('考试安排')
    await wait('我的考试')
    await page.getByText('色彩基础 · 单元练习', { exact: true }).click()
    await confirm('预览进入考试')
    await confirm('确认进入')
    await click('预览开考')
    await confirm('确认开考')
    await wait('作答中')
    await check('paper')
    await click('核对交卷')
    await confirm('继续作答')
    await click('整卷预览')
    await confirm('确认切页')
    await wait('返回单题')
    await page.locator('[data-question="0"] input[value="B"]').check()
    await page.locator('[data-question="1"] input[value="A"]').check()
    await page.locator('[data-question="1"] input[value="B"]').check()
    await page.locator('[data-question="1"] input[value="C"]').check()
    await page.locator('[data-question="2"] input[value="true"]').check()
    await page.locator('[data-question="3"] input').nth(0).fill('明度')
    await page.locator('[data-question="3"] input').nth(1).fill('纯度')
    await page.locator('[data-question="4"] textarea').fill('<b>海报采用红色标题和绿色背景。</b>')
    await click('核对交卷')
    await wait('当前有新答案，请先暂存再继续。')
    await click('预览暂存')
    await confirm('确认暂存')
    await wait('答题卡显示所有题目均已作答')
    await check('saved')
    assert.equal(
      await page.locator('[data-question="4"] textarea').inputValue(),
      '<b>海报采用红色标题和绿色背景。</b>',
    )
    await click('核对交卷')
    await wait('确认交卷')
    await check('submit')
    await confirm('确认交卷')
    await wait('交卷已核实')
    await confirm('返回考试列表')
    await wait('已交卷')
    assert.deepEqual(errors, [])
    console.log('PASS', width, 'open, start, review, fill, preview, save, submit and read back')
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'fail-' + width + '.png') })
    throw e
  } finally {
    if (page) await page.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const b = await chromium.launch({ channel: process.env.AXXT_TEST_CHANNEL || 'chrome', headless: true })
  try {
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await test(b, w, h)
  } finally {
    await b.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
