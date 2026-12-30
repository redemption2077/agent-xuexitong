// Both the course list and answer receipts come from the local teaching lab.
const assert = require('node:assert/strict')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const { chromium } = require('playwright-core')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function test(browser, width, height) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  let page
  const errors = []
  try {
    const [base] = await once(lines, 'line')
    const origin = new URL(base).origin
    assert.match(origin, /^http:\/\/(127\.0\.0\.1|localhost):/)
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    await page.route('**/*', (r) => (new URL(r.request().url()).origin === origin ? r.continue() : r.abort()))
    page.on('pageerror', (e) => errors.push(e.message))
    page.setDefaultTimeout(5000)
    await page.goto(base)
    const dialog = page.locator('dialog[open]')
    const click = (name, where = page) => where.getByRole('button', { name, exact: true }).first().click()
    const wait = (name, where = page) =>
      where.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
    const check = async (name) => {
      assert.equal(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            [
              ...document.querySelectorAll(
                'dialog[open],.cl-layout,.cl-form,.cl-detail,.cl-question,.cl-scale',
              ),
            ].every((el) => el.scrollWidth <= el.clientWidth + 2),
        ),
        true,
        name + ' overflow',
      )
      if (process.env.AXXT_UI_CAPTURE)
        await page.screenshot({
          path: path.join(process.env.AXXT_UI_CAPTURE, 'forms-' + name + '-' + width + '.png'),
        })
    }
    const activity = async (title) => {
      await page.locator('.cl-item').filter({ hasText: title }).first().click()
      await page.locator('.cl-detail').waitFor()
    }
    const done = async (label) => {
      await click('确认' + label, dialog)
      await wait(label + ' · 已核实', dialog)
      await click('回到课堂', dialog)
      await wait('正在上课')
    }
    await wait('今日课表')
    await click('课堂')
    await wait('正在上课')
    await activity('课堂示范评价')
    await wait('平台标记匿名，仍使用本人账号提交。')
    const scale = page.locator('.cl-scale')
    assert.equal(await scale.getByRole('radio').count(), 5)
    await scale.getByText('非常满意', { exact: true }).click()
    await check('scale')
    await click('检查填写')
    await wait('填写完整，可核对提交', dialog)
    await click('返回答卷', dialog)
    await click('核对提交课堂反馈')
    await wait('E · 非常满意', dialog)
    await wait('平台标记匿名，仍使用本人账号提交。', dialog)
    await done('提交课堂反馈')
    await activity('课堂示范评价')
    assert.equal(await scale.locator('input:checked:disabled').count(), 1)
    await click('课堂活动')
    await activity('画面构图互动练习')
    await page.getByText('视觉重心', { exact: true }).click()
    await click('检查填写')
    await wait('第 2 题 · 未填写必答题。', dialog)
    await check('issues')
    await click('第 2 题 · 未填写必答题。', dialog)
    assert.equal(await page.locator('textarea').evaluate((el) => el === document.activeElement), true)
    await page.locator('textarea').fill('使画面主次分明。')
    await page.getByText('疏密变化', { exact: true }).click()
    await click('核对提交互动练习')
    await wait('使画面主次分明。', dialog)
    await done('提交互动练习')
    await activity('下周学习计划问卷')
    await click('第 2 页')
    await page.locator('textarea').fill('下周练习冷暖对比。')
    await click('第 1 页')
    await scale.getByText('满意', { exact: true }).click()
    await check('pages')
    await click('核对提交问卷')
    await wait('下周练习冷暖对比。', dialog)
    await done('提交问卷')
    await activity('示范节奏快速评价')
    await click('4 分')
    assert.equal(await page.locator('#score-0').inputValue(), '4')
    await click('核对评分')
    await wait('平台标记匿名，仍使用本人账号提交。', dialog)
    await done('评分')
    await activity('怎样用颜色表现黄昏？')
    await click('讨论主题图 1')
    await page.locator('.cl-image').waitFor()
    assert.ok(
      await page
        .locator('.cl-image')
        .evaluate((img) => img.naturalWidth > 0 && img.src.startsWith('data:image/png')),
    )
    await check('discussion-picture')
    assert.deepEqual(errors, [])
    console.log('class forms passed ' + width + 'x' + height)
  } catch (e) {
    if (page) console.error((await page.locator('body').innerText()).slice(-820))
    throw e
  } finally {
    await page?.close()
    lines.close()
    proc.kill()
  }
}
async function main() {
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
    args: ['--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost'],
  })
  try {
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await test(browser, w, h)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
