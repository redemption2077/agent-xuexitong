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
    const check = async (label) => {
      assert.ok(
        await page.evaluate(() =>
          [
            document.documentElement,
            ...document.querySelectorAll('dialog[open],.fm-page,.fm-board,.fm-topic'),
          ].every((el) => el.scrollWidth <= el.clientWidth + 1),
        ),
        label + ' overflow',
      )
      if (shots) await page.screenshot({ path: path.join(shots, 'forum-' + label + '-' + width + '.png') })
    }
    await page.goto(url)
    await page.locator('#content').waitFor()
    if (!(await button('课程讨论区').isVisible())) await click('更多')
    await click('课程讨论区')
    const row = (t) => page.locator('.fm-topic').filter({ hasText: t })
    const title = '画面里怎样确定主色？'
    const first = row(title)
    const pick = async (r) => {
      await r.click()
      await button('核对阅读', modal).waitFor()
    }
    await first.waitFor()
    assert.equal(await page.locator('.fm-topic').count(), 3)
    assert((await first.innerText()).includes('未读'))
    await check('board')
    await page.getByRole('button', { name: /画材交流/ }).click()
    await row('水彩纸怎么选？').waitFor()
    await click('上级目录')
    await first.waitFor()
    await page.locator('#fm-search').fill('阴影')
    await page.locator('#fm-search').press('Enter')
    await first.waitFor({ state: 'detached' })
    await row('怎样画出透明的阴影？').waitFor()
    assert.equal(await page.locator('.fm-topic').count(), 1)
    await page.locator('#fm-search').fill('')
    await click('搜索')
    await pick(first)
    await check('summary')
    assert.equal(await button('删除本人话题', modal).count(), 0)
    await click('本机关注', modal)
    await first.filter({ hasText: '本机关注' }).waitFor()
    await click('本机关注', page.locator('.fm-tabs'))
    await first.waitFor()
    assert.equal(await page.locator('.fm-topic').count(), 1)
    await pick(first)
    await click('核对阅读', modal)
    await click('取消', modal)
    await button('核对阅读', modal).waitFor()
    assert((await modal.textContent()).includes('未读'))
    await click('核对阅读', modal)
    await click('确认阅读', modal)
    await wait('我的回复')
    assert(!(await modal.textContent()).includes('天空和建筑'))
    await click('查看同学回复', modal)
    await click('确认阅读', modal)
    await wait('可见回复')
    await check('topic')
    await click('回复这条发言', modal)
    const message = '我先确定暖黄色的主光源，再调整环境色。'
    await modal.locator('#fm-message').fill(message)
    await click('核对回复', modal)
    await button('确认回复', modal).waitFor()
    await check('reply')
    await click('返回修改', modal)
    assert.equal(await modal.locator('#fm-message').inputValue(), message)
    await click('核对回复', modal)
    await click('确认回复', modal)
    await wait('已核实回复')
    await click('刷新列表', modal)
    await first.filter({ hasText: '已读' }).waitFor()
    await pick(first)
    await click('点赞', modal)
    await click('确认点赞', modal)
    await wait('已核实点赞')
    await click('刷新列表', modal)
    await first.filter({ hasText: '1 个赞' }).waitFor()
    await click('全部话题', page.locator('.fm-tabs'))
    await row('线稿与留白').waitFor()
    await click('新话题')
    const subject = '静物写生的配色'
    await modal.locator('#fm-subject').fill(subject)
    await modal.locator('#fm-message').fill('请分享一组冷色 & 暖色的搭配。')
    await click('核对发帖', modal)
    await button('确认发帖', modal).waitFor()
    await check('publish')
    await click('确认发帖', modal)
    await wait('已核实发帖')
    await click('刷新列表', modal)
    await row(subject).waitFor()
    await click('我发布的', page.locator('.fm-tabs'))
    await pick(row(subject))
    await click('删除本人话题', modal)
    await button('确认删除话题', modal).waitFor()
    await check('delete')
    await click('确认删除话题', modal)
    await wait('已核实删除话题')
    await click('刷新列表', modal)
    await row('线稿与留白').waitFor()
    assert.equal(await row(subject).count(), 0)
    await page.locator('#fm-course').selectOption('12:22')
    await wait('当前目录和筛选下没有可见话题。', page)
    await click('我的课程')
    await page.locator('.course').filter({ hasText: '色彩与构成' }).first().click()
    await modal.getByRole('button', { name: /课程讨论区/ }).click()
    await first.waitFor()
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      'forum folders, search, local follow, recorded read, quoted reply, like, author posting and removal',
    )
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'forum-fail-' + width + '.png') })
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
