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
        await page.evaluate(() => {
          const dialog = document.querySelector('dialog')
          return !dialog.open || dialog.scrollWidth <= dialog.clientWidth + 1
        }),
        name + ' dialog overflow',
      )
      assert.ok(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
        name + ' overflow',
      )
      if (shots && name !== 'activity') {
        await page.locator('#toast').waitFor({ state: 'hidden', timeout: 8500 })
        await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
      }
    }
    let tiles = 0,
      seen = 0
    await page.route('https://tile.openstreetmap.org/**', async (route) => {
      tiles++
      const headers = route.request().headers()
      assert(!headers.authorization && !headers.cookie && !headers['x-axxt-account'])
      // Tile tests use a synthetic, single pixel PNG only. No third party network.
      await route.fulfill({
        status: 200,
        contentType: 'image/png',
        headers: { 'access-control-allow-origin': '*' },
        body: Buffer.from(
          'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQI12P4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==',
          'base64',
        ),
      })
    })
    page.on('request', (r) => {
      if (r.url().includes('/api/position/')) seen++
    })
    await page.context().setGeolocation({ longitude: 116.40123, latitude: 39.91673, accuracy: 12 })
    await page.context().grantPermissions(['geolocation'], { origin: new URL(url).origin })
    await wait('今日课表')
    await click('课堂')
    await wait('正在上课')
    await click('常用地点')
    await confirm('添加地点')
    await page.fill('#geo-lon', '116.40123')
    await page.fill('#geo-lat', '39.91673')
    await confirm('移到坐标')
    await wait('手动坐标 · WGS 84 · GPS')
    await page.fill('#geo-address', '示例入口')
    await page.fill('#geo-name', '美术楼')
    await check('map')
    assert.equal(tiles, 0)
    await confirm('保存为常用')
    await page.locator('.geo-pin-name').click()
    await wait('修改常用地点')
    await page.fill('#geo-name', '美术楼门口')
    await confirm('保存修改')
    await wait('美术楼门口')
    await page.locator('dialog[open]').getByRole('button', { name: '关闭' }).click()
    await page.locator('.cl-item').filter({ hasText: '写生课位置签到' }).click()
    await click('常用地点')
    await page.locator('.geo-pin-name').click()
    await click('核对签到')
    await wait('已保存地点 · 美术楼门口')
    await confirm('返回修改')
    await click('定位或选点')
    await confirm('选中中心')
    await wait('已选择地图位置 · WGS 84')
    const canvas = page.locator('#geo-map')
    const prev = await page.inputValue('#geo-lat')
    await canvas.click({ position: { x: 90, y: 47 } })
    assert.notEqual(await page.inputValue('#geo-lat'), prev)
    await confirm('＋')
    await confirm('−')
    await Promise.all([
      page.waitForResponse((r) => r.url().startsWith('https://tile.openstreetmap.org/')),
      page.locator('#geo-online').check(),
    ])
    await wait('© OpenStreetMap contributors')
    assert.ok(tiles > 0 && tiles < 30)
    await page.locator('#geo-online').uncheck()
    await page.selectOption('#geo-system', 'gcj02')
    await wait('手动坐标 · GCJ-02 · 高德 / 腾讯，点击“移到坐标”核实。')
    await confirm('移到坐标')
    await wait('手动坐标 · GCJ-02 · 高德 / 腾讯')
    await confirm('使用这个位置')
    await click('核对签到')
    await wait('手动坐标')
    await check('manual-review')
    await confirm('返回修改')
    await click('定位或选点')
    await confirm('用本机定位')
    await wait('本机定位 · 误差约 12 米')
    assert.equal(seen, 0)
    await check('device-map')
    await confirm('使用这个位置')
    await page.locator('#geo-choice').filter({ hasText: '本机定位' }).waitFor()
    assert.equal(seen, 1)
    await click('核对签到')
    await wait('本机一次定位')
    assert(!(await page.locator('dialog').innerText()).includes('116.40123'))
    await confirm('确认签到')
    await wait('签到 · 已核实')
    await confirm('回到课堂')
    await click('常用地点')
    await confirm('删除')
    await confirm('确认删除')
    await wait('还没有常用地点。')
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      'manual, offline selection, consent, tile policy, favorites, native location handoff and one confirmation',
    )
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'pos-fail-' + width + '.png') })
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
