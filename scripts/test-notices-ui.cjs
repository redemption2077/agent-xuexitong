// Local demo only. The separate official-page driver tests run on about:blank
// with synthetic markup and a plain origin object. No platform URL is visited.
const assert = require('node:assert/strict')
const { chromium } = require('playwright-core')
const { once } = require('node:events')
const { spawn } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const { createInterface } = require('node:readline')
const root = path.resolve(__dirname, '..')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const source = fs.readFileSync(path.join(root, 'crates/core/src/notice/driver.js'), 'utf8')
async function driver(browser) {
  const page = await browser.newPage()
  await page.route('**/*', (route) => route.abort())
  try {
    await page.setContent(`
       <ul class="notice-list"><li data-notice-id="88"><span class="title">测试通知</span></li></ul>
       <main class="notice-detail" data-notice-id="88">
         <h1>测试通知</h1>
         <div class="notice-content"><button>确认收到</button><div class="comment-box"><textarea></textarea></div></div>
         <div class="notice-actions"><button>确认收到</button></div>
         <div class="comment-box"><textarea></textarea><button>发送</button></div>
         <div class="comment-list"></div>
       </main>`)
    await page.evaluate(() => {
      window.clicked = []
      document.addEventListener('click', (e) => window.clicked.push(e.target.parentElement.className))
    })
    const run = (op, action = 'reply', extra = {}, origin = 'https://notice.chaoxing.com') =>
      page.evaluate(
        ({ src, op, action, extra, origin }) => {
          const invoke = new Function('location', 'input', 'return (' + src + ')(input)')
          return invoke(
            { origin, pathname: '/pc/notice/myNotice' },
            {
              op,
              action,
              title: '测试通知',
              uid: '111',
              id: '88',
              deadline: Date.now() / 1000 + 120,
              message: '收到，谢谢老师。',
              ...extra,
            },
          ).result
        },
        { src: source, op, action, extra, origin },
      )
    assert.equal(await run('list'), 'ready')
    assert.equal(await run('open', 'read', { id: '99' }), 'loading')
    assert.equal(await run('open', 'read', {}, 'https://example.invalid'), 'wrong_page')
    await page.evaluate(() =>
      document.querySelector('ul').append(document.querySelector('li').cloneNode(true)),
    )
    assert.equal(await run('open', 'read'), 'ambiguous')
    await page.evaluate(() => document.querySelector('li').remove())
    assert.equal(await run('open'), 'opened')
    assert.equal(await run('inspect'), 'ready')
    assert.equal(await run('fill'), 'filled')
    assert.equal(await run('fill'), 'occupied')
    assert.equal(await run('send', 'reply', { message: '修改后' }), 'changed')
    assert.equal(await run('send'), 'sent')
    assert.equal(await run('observe'), 'loading')
    await page.evaluate(() => {
      document.querySelector('.comment-list').innerHTML =
        '<div class="comment-item" data-uid="888" data-reply-id="456"><p class="comment-content">收到，谢谢老师。</p></div>'
    })
    assert.equal(await run('observe'), 'loading')
    await page.evaluate(() => {
      document.querySelector('.comment-item').dataset.uid = '111'
    })
    assert.equal(await run('observe'), 'replied')
    assert.equal(await run('inspect'), 'duplicate')
    assert.equal(await run('send', 'receipt'), 'sent')
    assert.equal(await run('observe', 'receipt'), 'loading')
    await page.evaluate(
      () =>
        (document.querySelector('.notice-actions').innerHTML = '<p class="receipt-status">已确认收到</p>'),
    )
    assert.equal(await run('observe', 'receipt'), 'acknowledged')
    assert.deepEqual(await page.evaluate(() => window.clicked), ['', 'comment-box', 'notice-actions'])
    await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<input type="password">'))
    assert.equal(await run('open'), 'blocked')
    console.log('notice driver HTML fixtures passed')
  } finally {
    await page.close()
  }
}
async function demo(browser, width, height) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  let page
  const errors = []
  try {
    const [url] = await once(lines, 'line')
    assert.match(url, /^http:\/\/(localhost|127\.0\.0\.1):/)
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    await page.route('**/*', (r) =>
      new URL(r.request().url()).origin === new URL(url).origin ? r.continue() : r.abort(),
    )
    page.on('pageerror', (err) => errors.push(err.message))
    page.setDefaultTimeout(4500)
    await page.goto(url)
    const button = (title, where = page) => where.getByRole('button', { name: title, exact: true }).first()
    const click = (title, where = page) => button(title, where).click()
    const wait = (text, where = page) =>
      where.getByText(text, { exact: true }).filter({ visible: true }).first().waitFor()
    const dialog = page.locator('dialog[open]')
    const inDialog = (title) => click(title, dialog)
    const entry = (title) => page.locator('.nt-entry').filter({ hasText: title }).first().click()
    const check = async (name) => {
      assert.equal(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            [...document.querySelectorAll('dialog[open], .panel, dialog[open] .body')].every(
              (el) => el.scrollWidth <= el.clientWidth + 2,
            ),
        ),
        true,
        name,
      )
      if (process.env.AXXT_UI_CAPTURE)
        await page.screenshot({
          path: path.join(process.env.AXXT_UI_CAPTURE, 'notices-' + name + '-' + width + '.png'),
        })
    }
    await wait('写生课地点调整')
    if (await button('更多').isVisible()) await click('更多')
    await click('通知')
    await wait('搜索与筛选')
    await check('inbox')
    await click('平台未读')
    await wait('本页 2 条 · 其中 2 条未读')
    await click('搜索与筛选')
    await dialog.locator('#nt-keyword').fill('材料清单')
    await check('filter')
    await inDialog('应用筛选')
    await wait('本页 1 条 · 其中 1 条未读')
    await entry('写生课地点调整')
    await wait('写生材料清单.txt', dialog)
    await check('detail')
    await dialog.getByText('写生材料清单.txt', { exact: true }).click()
    await wait('已保存到离线资料。', dialog)
    await inDialog('关闭')
    await entry('写生课地点调整')
    await inDialog('加星标')
    await wait('星标', page.locator('.nt-entry'))
    await click('清除筛选')
    await wait('期末复习提纲')
    await click('星标')
    await wait('本页 1 条 · 其中 1 条未读')
    await entry('写生课地点调整')
    await inDialog('稍后提醒')
    await inDialog('保存提醒')
    await wait('搜索与筛选')
    await click('本机提醒')
    await wait('未到期')
    await page.locator('.lineitem').filter({ hasText: '打开时从收件箱核对通知' }).click()
    await inDialog('取消提醒')
    await wait('在通知详情中设置稍后提醒')
    await click('收件箱')
    await entry('写生课地点调整')
    await inDialog('回复通知')
    await dialog.locator('#nt-reply').fill('已确认材料清单。')
    await inDialog('核对回复')
    await wait('核对发布回复', dialog)
    await check('reply')
    await inDialog('返回修改')
    assert.equal(await dialog.locator('#nt-reply').inputValue(), '已确认材料清单。')
    await inDialog('核对回复')
    await inDialog('确认执行一次')
    await wait('操作已核实', dialog)
    await inDialog('查看最新通知')
    await wait('已确认材料清单。', dialog)
    await inDialog('确认收到')
    await inDialog('确认执行一次')
    await wait('操作已核实', dialog)
    await inDialog('查看最新通知')
    await wait('已回执', dialog)
    await wait('平台已读', dialog)
    await inDialog('关闭')
    await click('检查更新')
    await wait('已建立本机对比基线，下次检查时显示变动。')
    await click('开启本页提醒')
    await wait('停止本页提醒')
    await click('停止本页提醒')
    await wait('开启本页提醒')
    await click('课程公告')
    await page.locator('#nt-course-search').fill('现代文学')
    await click('搜索')
    await wait('现代文学选读 · 课程公告')
    await check('bulletins')
    assert.deepEqual(errors, [])
    console.log('notice UI passed ' + width + 'x' + height)
  } catch (e) {
    console.error('UI ' + width + 'px ' + errors.join(' '))
    if (page) console.error((await page.locator('body').innerText()).slice(-900))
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
    await driver(browser)
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await demo(browser, w, h)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
