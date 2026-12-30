// Optional Playwright regression. The demo transport is synthetic; all off-origin requests abort.
const { chromium } = require('playwright-core')
const assert = require('node:assert/strict')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const fs = require('node:fs')
const bin = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE

async function observer(browser) {
  const page = await browser.newPage()
  await page.route('**/*', (r) => r.abort())
  const script = fs.readFileSync(path.join(__dirname, '../crates/core/src/liveclass/observe.js'), 'utf8')
  const read = (route, focus = {}, expected = 'about:blank') =>
    page.evaluate('(' + script + ')(' + JSON.stringify({ route, expected, focus, scroll: true }) + ')')
  try {
    await page.setContent('<video controls></video><button data-active-id="8702">加入</button>')
    await page.evaluate(() => {
      const v = document.querySelector('video')
      const t = v.addTextTrack('captions', 'private example', 'zh-Hans')
      t.mode = 'showing'
      t.addCue(new VTTCue(0, 5, 'private caption'))
      document.querySelector('button').onclick = () => {
        window.clicked = true
      }
    })
    const paused = await read('room')
    assert.equal(paused.state, 'paused')
    assert.deepEqual(paused.captions, [{ language: 'zh-Hans', showing: true }])
    assert.equal(JSON.stringify(paused).includes('private'), false)
    assert.equal((await read('room', {}, 'about:blank#different')).state, 'manual')
    assert.equal((await read('activity_list', { activity: '8702' })).state, 'located')
    assert.equal(await page.evaluate(() => Boolean(window.clicked)), false)
    await page.setContent(
      `<iframe data='{"liveId":"101","jobid":"live-101"}' srcdoc="<video controls></video>"></iframe>`,
    )
    assert.equal((await read('chapter', { live: '101', job: 'live-101' })).state, 'paused')
    assert.equal((await read('chapter', { live: '102', job: 'live-101' })).state, 'manual')
    await page.setContent(`<iframe sandbox="" data='{"liveId":"101"}' srcdoc="<video></video>"></iframe>`)
    assert.equal((await read('chapter', { live: '101' })).state, 'located')
    const slide = `<iframe data='{"module":"insertppt","name":"课堂课件"}' srcdoc="<h1>合成课件</h1>"></iframe>`
    await page.setContent(slide)
    assert.equal((await read('chapter', { module: 'insertppt', title: '课堂课件' })).state, 'located')
    await page.setContent(slide + slide)
    assert.equal((await read('chapter', { module: 'insertppt', title: '课堂课件' })).state, 'manual')
    console.log('PASS local observer, caption metadata, manual entry, restricted frames and ambiguous slides')
  } finally {
    await page.close()
  }
}

async function session(browser, width, height) {
  const proc = spawn(bin, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  let page
  const errors = []
  try {
    const [url] = await once(lines, 'line')
    const host = new URL(url).origin
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    await page.route('**/*', (r) => (new URL(r.request().url()).origin === host ? r.continue() : r.abort()))
    page.on('pageerror', (e) => errors.push(e.message))
    page.setDefaultTimeout(7000)
    const button = (name, scope = page) => scope.getByRole('button', { name, exact: true })
    const click = (name, scope) => button(name, scope).click()
    const modal = page.locator('dialog[open]')
    const wait = (text, scope = modal) => scope.getByText(text, { exact: true }).first().waitFor()
    const close = () => click('关闭', modal)
    const check = async (label) => {
      assert.ok(
        await page.evaluate(() =>
          [
            document.documentElement,
            ...document.querySelectorAll('dialog[open],.lc-page,.lc-board,.lc-row'),
          ].every((el) => el.scrollWidth <= el.clientWidth + 1),
        ),
        label + ' overflow',
      )
      if (shots)
        await page.screenshot({ path: path.join(shots, 'liveclass-' + label + '-' + width + '.png') })
    }
    await page.goto(url)
    await page.locator('#content').waitFor()
    if (!(await button('直播与回放').isVisible())) await click('更多')
    await click('直播与回放')
    const row = (t) => page.locator('.lc-row').filter({ hasText: t })
    await row('水彩写生示范').waitFor()
    await check('list')
    assert.equal(await page.locator('.lc-row').count(), 8)
    await page.locator('.lc-tabs button').filter({ hasText: '可回放' }).click()
    assert.equal(await page.locator('.lc-row').count(), 1)
    await row('水彩写生示范').click()
    await wait('水彩练习讲义.pdf')
    await wait('13:30')
    await wait('45:00')
    await wait('待完成')
    await check('replay')
    await click('核对章节入口', modal)
    await button('确认演示', modal).waitFor()
    await check('preview')
    await click('取消', modal)
    await wait('水彩练习讲义.pdf')
    await click('核对章节入口', modal)
    await click('确认演示', modal)
    await wait('演示已核对入口')
    await click('回到详情', modal)
    await wait('水彩练习讲义.pdf')
    await modal.getByRole('button', { name: /水彩练习讲义/ }).click()
    await button('确认打开窗口', modal).waitFor()
    await wait('水彩练习讲义.pdf')
    await click('取消', modal)
    await page.locator('.lc-tabs button').filter({ hasText: '全部' }).click()
    await page.locator('.lc-tabs button').filter({ hasText: '速课与课件' }).click()
    await row('湿画法图文速课').click()
    await wait('05:20')
    await click('核对章节入口', modal)
    await button('确认演示', modal).waitFor()
    assert.ok((await modal.textContent()).includes('打开速课章节'))
    await click('取消', modal)
    await wait('05:20')
    await close()
    await row('水彩课堂课件.pptx').click()
    await wait('PPT 课件')
    await wait('水彩练习讲义.pdf')
    await close()
    await page.locator('.lc-tabs button').filter({ hasText: '全部' }).click()
    await row('色轮同步讲解').click()
    await click('核对同步课堂', modal)
    await click('确认演示', modal)
    await wait('演示已核对入口')
    await close()
    await click('打开分享')
    await modal.locator('#lc-shared-entry').fill('AXLQZ')
    await click('核对分享入口', modal)
    await button('确认演示', modal).waitFor()
    await check('share')
    assert(!(await modal.textContent()).includes('AXLQZ'))
    await click('确认演示', modal)
    await wait('演示已核对入口')
    await click('完成', modal)
    await row('光影关系与色温').click()
    await wait('未开始')
    assert.equal(await modal.getByRole('button', { name: /核对/ }).count(), 0)
    await close()
    await row('作品讲评与答疑').click()
    await wait('超星课堂')
    await click('核对活动入口', modal)
    await button('确认演示', modal).waitFor()
    assert.ok((await modal.textContent()).includes('打开课堂活动列表'))
    await click('取消', modal)
    await wait('超星课堂')
    await close()
    await row('湿画法现场示范').click()
    await click('核对直播间', modal)
    await click('确认演示', modal)
    await wait('演示已核对入口')
    await close()
    await page.locator('#lc-course').selectOption('12:22')
    await wait('这门课暂未找到直播或回放。', page)
    await page.locator('#lc-course').selectOption('11:21')
    await row('水彩写生示范').waitFor()
    await page
      .locator('.lc-grid')
      .getByRole('button', { name: /查找讲义/ })
      .click()
    await wait('课程讲义.txt')
    await close()
    await page
      .locator('.lc-grid')
      .getByRole('button', { name: /查看章节/ })
      .click()
    await modal.getByRole('button', { name: /水彩与声音/ }).click()
    await modal.getByRole('button', { name: /水彩写生示范/ }).click()
    await wait('水彩练习讲义.pdf')
    await close()
    await click('课堂')
    await page.locator('.cl-item').filter({ hasText: '湿画法现场示范' }).click()
    await wait('湿画法现场示范')
    await close()
    await click('我的课程')
    await page.locator('.course').filter({ hasText: '色彩与构成' }).first().click()
    await modal.getByRole('button', { name: /直播与回放/ }).click()
    await row('水彩写生示范').waitFor()
    assert.deepEqual(errors, [])
    console.log('PASS', width, 'live discovery, filtering, handouts, access, confirmation and entry routes')
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'liveclass-fail-' + width + '.png') })
    if (errors.length) console.error(errors)
    throw e
  } finally {
    if (page) await page.close()
    lines.close()
    proc.kill('SIGINT')
  }
}

async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const b = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
    args: [
      '--disable-background-networking',
      '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost',
    ],
  })
  try {
    await observer(b)
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await session(b, w, h)
  } finally {
    await b.close()
  }
}
main().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
