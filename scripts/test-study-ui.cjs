// No platform login. A fresh loopback-only demo per viewport exercises the
// actual embedded client, typed tools, preview journal and course readback.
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
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    const errors = []
    const operations = []
    await page.route('**/*', (route) => {
      const target = new URL(route.request().url())
      if (target.origin !== new URL(url).origin) return route.abort()
      if (target.pathname.startsWith('/api/tool/')) operations.push(target.pathname.split('/').pop())
      return route.continue()
    })
    page.on('pageerror', (e) => errors.push(e.message))
    page.setDefaultTimeout(5500)
    await page.goto(url)
    const dialog = page.locator('dialog[open]')
    const click = async (name, scope = page) =>
      scope.getByRole('button', { name, exact: true }).filter({ visible: true }).first().click()
    const row = async (label, scope = dialog) =>
      scope
        .locator('button')
        .filter({ has: scope.page().getByText(label, { exact: true }) })
        .filter({ visible: true })
        .first()
        .click()
    const wait = async (s, scope = dialog) =>
      scope.getByText(s, { exact: true }).filter({ visible: true }).first().waitFor()
    const check = async (name) => {
      assert(
        await page.evaluate(() => {
          const nodes = [
            document.documentElement,
            ...document.querySelectorAll('dialog[open], dialog[open] .body'),
          ]
          return nodes.every((n) => n.scrollWidth <= n.clientWidth + 2)
        }),
        name + ' overflow',
      )
      if (shots) await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
    }
    await wait('今日课表', page)
    await click('我的课程')
    await click('学习窗口')
    await wait('选择课程', page)
    await check('study-center')
    await row('色彩与构成', page.locator('main'))
    await row('水彩与声音')
    await wait('水彩练习讲义.pdf')
    await check('study-pages')
    await row('校园环境声')
    await wait('核对学习窗口')
    assert.equal(await dialog.getByText('水彩入门图鉴', { exact: true }).count(), 0)
    await click('取消', dialog)
    assert.equal(operations.filter((op) => op === 'confirm').length, 0)
    await row('色彩与构成', page.locator('main'))
    await row('水彩与声音')
    await click('按顺序学习', dialog)
    await wait('水彩入门图鉴')
    assert.equal(await dialog.getByText('水彩写生示范', { exact: true }).count(), 0)
    await check('study-preview')
    await click('确认打开窗口', dialog)
    await wait('学习清单')
    await check('study-window')
    await click('核对任务进度', dialog)
    await wait('本次待做任务已核实 0 项')
    await click('返回窗口', dialog)
    await click('关闭窗口', dialog)
    await click('确认关闭窗口', dialog)
    await wait('已关闭')
    await click('核对任务进度', dialog)
    await wait('本次待做任务已核实 0 项')
    await click('返回窗口', dialog)
    await click('全部学习窗口', dialog)
    await wait('已关闭')
    await click('关闭', dialog)
    await row('色彩与构成', page.locator('main'))
    await row('水彩与声音')
    await row('水彩练习讲义.pdf')
    await wait('核对学习窗口')
    await wait('选学')
    await click('取消', dialog)
    await row('色彩与构成', page.locator('main'))
    await row('水彩与声音')
    await row('水彩入门图鉴')
    await click('确认打开窗口', dialog)
    await wait('等待读完')
    await check('study-reader')
    await click('读完，继续', dialog)
    await wait('平台已确认')
    await click('关闭', dialog)
    await click('查看课程进度')
    await wait('任务点进度')
    await row('色彩与构成')
    await row('色彩基础')
    await row('单元练习')
    await wait('打开测验')
    assert.equal(operations.filter((op) => op === 'confirm').length, 2)
    assert.equal(operations.filter((op) => op === 'study_next').length, 1)
    assert.equal(operations.filter((op) => op === 'study_check').length, 2)
    assert.equal(operations.filter((op) => op === 'stop_window').length, 1)
    assert.deepEqual(errors, [])
    console.log(
      width,
      'study, pages, optional materials, one-time confirmation, readback, stop, quiz handoff',
    )
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'study-fail-' + width + '.png') })
    throw e
  } finally {
    if (page) await page.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
    args: ['--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1'],
  })
  try {
    for (const [width, height] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await test(browser, width, height)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
