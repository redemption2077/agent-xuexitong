// Only the disposable offline demo is started. All other browser origins are blocked.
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
    page = await browser.newPage({
      viewport: { width, height },
      locale: 'zh-CN',
      timezoneId: 'America/Los_Angeles',
      acceptDownloads: true,
    })
    let offline = false
    const errors = []
    page.on('pageerror', (e) => errors.push(e.message))
    await page.route('**/*', (route) => {
      const u = new URL(route.request().url())
      if (u.origin !== new URL(url).origin) return route.abort()
      if (offline && u.pathname === '/api/tool/agenda')
        return route.fulfill({ json: { ok: false, error: { code: 'NETWORK', message: '模拟网络不可用' } } })
      return route.continue()
    })
    page.setDefaultTimeout(6500)
    const button = (name) => page.getByRole('button', { name, exact: true })
    const click = async (name) => button(name).click()
    const text = (name) => page.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
    const row = (name) =>
      page
        .locator('.pl-row')
        .filter({ has: page.getByText(name, { exact: true }) })
        .first()
    const dialog = page.locator('dialog[open]')
    const check = async (name) => {
      assert.ok(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
        name + ' page overflow',
      )
      if (await dialog.count())
        assert.ok(
          await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth + 1),
          name + ' dialog overflow',
        )
      if (shots) await page.screenshot({ path: path.join(shots, 'planner-' + name + '-' + width + '.png') })
    }
    await page.goto(url)
    await text('今日课表')
    if (width <= 720) await click('更多')
    await click('日程与课表')
    await text('综合日程')
    await row('色彩与构成').waitFor()
    await check('overview')
    await click('周课表')
    await text('第 1 周')
    await click('下周')
    await text('第 2 周')
    await click('综合日程')
    await click('筛选')
    await page.locator('#pl-subject').selectOption('11:21')
    await page.locator('#pl-source').selectOption('lesson')
    await click('应用筛选')
    await row('色彩与构成').waitFor()
    assert.equal(await row('高等数学').count(), 0)
    await click('清除筛选')
    await row('高等数学').waitFor()
    await click('新建事项')
    const day = new Date(Date.now() + 8 * 3600000).toISOString().slice(0, 10)
    await page.locator('#pl-title').fill('图书馆小组会')
    await page.locator('#pl-start').fill(day + 'T08:30')
    await page.locator('#pl-end').fill(day + 'T09:00')
    await page.locator('#pl-mins').fill('1440')
    await page.locator('#pl-where').fill('二楼')
    await check('edit')
    await click('保存到本机')
    await row('图书馆小组会').waitFor()
    await click('综合日程')
    await row('图书馆小组会').waitFor()
    await page.locator('.pl-side button').filter({ hasText: '处时间交叠' }).click()
    await dialog.getByText('时间重叠', { exact: true }).first().waitFor()
    await click('关闭')
    await click('提醒')
    await text('已到时间 · 1')
    await page.getByText('图书馆小组会', { exact: true }).first().click()
    await click('延后 10 分钟')
    await text('未来七天 · 1')
    await click('系统提醒')
    await text('离线演示只模拟安排，不申请系统权限，不发真实通知。')
    await click('模拟开启')
    await text('系统提醒已开启')
    await text('已模拟安排 1 个提醒时刻。')
    await click('完成')
    await click('系统提醒')
    await click('关闭系统提醒')
    await dialog.waitFor({ state: 'hidden' })
    await click('本机事项')
    await row('图书馆小组会').click()
    await click('编辑事项')
    await page.locator('#pl-title').fill('图书馆阅读')
    await click('保存到本机')
    await row('图书馆阅读').click()
    await click('标为完成')
    await page.locator('.pl-done').waitFor()
    await click('导入 .ics')
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), click('选择 .ics 文件')])
    const ics =
      'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:demo-001\r\nSUMMARY:导入研讨课\r\nDTSTART:20280229T020000Z\r\nDTEND:20280229T030000Z\r\nRRULE:FREQ=WEEKLY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n'
    await chooser.setFiles({ name: 'demo.ics', mimeType: 'text/calendar', buffer: Buffer.from(ics) })
    await text('核对导入日程')
    await check('import')
    await click('确认导入')
    await row('导入研讨课').waitFor()
    assert.equal(await page.locator('.pl-row').count(), 3)
    await click('导出 .ics')
    const [file] = await Promise.all([page.waitForEvent('download'), click('下载 .ics')])
    assert.ok(file.suggestedFilename().endsWith('.ics'))
    let output = ''
    const stream = await file.createReadStream()
    for await (const part of stream) output += part.toString('utf-8')
    assert.match(output, /BEGIN:VCALENDAR/)
    assert.match(output, /SUMMARY:导入研讨课/)
    assert.equal((output.match(/BEGIN:VEVENT/g) || []).length, 3)
    await click('完成')
    // Model the native picker bridge. Only metadata reaches the double.
    await page.evaluate(() => {
      Object.defineProperty(window, 'webkit', {
        configurable: true,
        value: {
          messageHandlers: {
            axxtOfflineExport: {
              postMessage: async (info) => {
                window.__calendarExport = info
                return true
              },
            },
          },
        },
      })
    })
    await click('导出 .ics')
    await click('保存到离线资料')
    await click('查看离线资料')
    await click('导出原件')
    await page.waitForFunction(() => Boolean(window.__calendarExport))
    const saved = await page.evaluate(() => window.__calendarExport)
    assert.equal(saved.account_id, 'primary')
    assert.ok(saved.name.endsWith('.ics'))
    assert.match(saved.sha256, /^[a-f0-9]{64}$/)
    assert.ok(saved.offline_id && saved.bytes > 0)
    await click('关闭')
    await row('图书馆阅读').click()
    await click('删除事项')
    await click('确认删除')
    await dialog.waitFor({ state: 'hidden' })
    await row('图书馆阅读').waitFor({ state: 'detached' })
    await row('导入研讨课').waitFor()
    assert.equal(await row('图书馆阅读').count(), 0)
    offline = true
    await click('综合日程')
    await page.getByText(/当前仅显示本机事项/).waitFor()
    await row('导入研讨课').waitFor()
    await check('offline')
    offline = false
    if (await button('更多').isVisible()) await click('更多')
    await click('通知')
    await page.locator('.nt-entry').filter({ hasText: '写生课地点调整' }).first().click()
    await dialog.getByRole('button', { name: '稍后提醒', exact: true }).click()
    await dialog.getByRole('button', { name: '保存提醒', exact: true }).click()
    await dialog.waitFor({ state: 'hidden' })
    await click('本机提醒')
    await text('未到期')
    await click('系统提醒')
    await dialog.locator('#al-planner').uncheck()
    await click('模拟开启')
    await text('已模拟安排 1 个提醒时刻。')
    await click('完成')
    await click('系统提醒')
    assert.equal(await dialog.locator('#al-planner').isChecked(), false)
    await click('关闭系统提醒')
    await dialog.waitFor({ state: 'hidden' })
    assert.deepEqual(errors, [])
    console.log('PASS', width, 'agenda, week, filters, conflicts, CRUD, reminders, ICS, offline')
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'planner-fail-' + width + '.png') })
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
