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
      if (shots && name !== 'activity') {
        await page.locator('#toast').waitFor({ state: 'hidden', timeout: 8500 })
        await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
      }
    }
    await wait('今日课表')
    await click('课堂')
    await wait('正在上课')
    const row = async (title) => {
      await page
        .locator('.cl-item')
        .filter({ has: page.getByText(title, { exact: true }) })
        .first()
        .click()
      await page.locator('.cl-detail').waitFor()
      await check('activity')
    }
    const done = async (verb) => {
      await confirm('确认' + verb)
      await wait(verb + ' · 已核实')
      await confirm('回到课堂')
      await wait('正在上课')
    }
    const back = async () => {
      await click('课堂活动')
      await wait('正在上课')
    }
    await check('class')
    await row('课堂签到')
    await check('attend')
    await click('核对签到')
    await check('confirm')
    await done('签到')
    await row('课堂签到')
    await wait('已签到')
    assert.equal(await button('核对签到').count(), 0)
    await back()
    await row('手势签到')
    for (const n of '12589') await click(n)
    assert.equal(await page.locator('#check-code').inputValue(), '12589')
    await click('重画')
    for (const [i, digit] of [...'12589'].entries()) {
      const key = await button(digit).boundingBox()
      await page.mouse.move(key.x + key.width / 2, key.y + key.height / 2, { steps: i === 0 ? 1 : 6 })
      if (i === 0) await page.mouse.down()
    }
    await page.mouse.up()
    assert.equal(await page.locator('#check-code').inputValue(), '12589')
    assert.equal((await page.locator('.cl-pad polyline').getAttribute('points')).split(' ').length, 5)
    await check('gesture')
    await click('核对签到')
    await confirm('返回修改')
    assert.equal(await page.locator('#check-code').inputValue(), '12589')
    await click('核对签到')
    await done('签到')
    await row('二维码签到')
    await click('填入演示二维码内容')
    await click('核对签到')
    await done('签到')
    await row('现场拍照签到')
    await click('本人云盘')
    await page.getByText('现场.jpg', { exact: true }).click()
    await click('核对签到')
    await done('签到')
    await row('课堂签退')
    await click('核对签退')
    await done('签退')
    await row('下周讨论主题')
    await page.locator('.cl-opt input[value=B]').check()
    await click('核对投票')
    await done('投票')
    await row('色彩的三要素')
    await click('左右两块色样')
    await page.locator('.cl-image').waitFor()
    assert.equal(await page.locator('.cl-image').evaluate((el) => el.naturalWidth), 400)
    await page.locator('[data-q="0"] input[value=B]').check()
    await page.locator('[data-q="1"] input[value=A]').check()
    await page.locator('[data-q="1"] input[value=B]').check()
    await page.locator('[data-q="2"] input[value=F]').check()
    await page.locator('[data-q="3"] input').nth(0).fill('纯度')
    await page.locator('[data-q="3"] input').nth(1).fill('明度')
    await page.locator('[data-q="4"] textarea').fill('拉开文字与背景的明度差。')
    await click('课堂活动')
    await confirm('留在本页')
    await page.evaluate(() => scrollTo(0, 0))
    await check('classquiz')
    await click('核对提交练习')
    await check('quizpreview')
    await done('提交练习')
    await row('小组海报互评')
    await page.locator('#score-0').fill('53')
    await page.locator('#score-1').fill('39')
    await page.locator('#rating-comment').fill('对比鲜明。')
    await check('rating')
    await click('核对评分')
    await done('评分')
    await row('怎样用颜色表现黄昏？')
    await click('查看同学回复')
    await click('回复')
    await page.locator('#discussion').fill('浅橙和灰蓝能衬出夕阳的暖色。')
    await check('discussion')
    await click('核对公开发言')
    await done('公开发言')
    await row('谁能说出一对互补色？')
    await click('参与抢答')
    await done('抢答')
    await row('分享你的配色思路')
    await wait('你被选中了')
    await back()
    await row('本周学习反馈')
    await page.locator('[data-q="0"] input[value=C]').check()
    await page.locator('[data-q="2"] input[value=T]').check()
    await click('核对提交问卷')
    await done('提交问卷')
    await row('校园一角 · 合作海报')
    await wait('蓝调组')
    await wait('仅组长')
    const work = '日落时分的图书馆\n用橙色的窗光衬托蓝灰色的墙面。'
    await page.getByLabel('任务正文', { exact: true }).fill(work)
    await check('group')
    await click('核对提交小组任务')
    const groupReview = await page.locator('dialog[open]').innerText()
    assert.ok(groupReview.includes('蓝调组') && groupReview.includes(work))
    await check('group-review')
    await confirm('返回修改')
    assert.equal(await page.locator('#group-text').inputValue(), work)
    await click('核对提交小组任务')
    await done('提交小组任务')
    await row('校园一角 · 合作海报')
    await wait('小组已有提交记录，修改前请先与组员核对。')
    for (const field of ['本人提交', '小组提交']) {
      const row = page.locator('.cl-detail .cl-info div').filter({ hasText: field })
      assert.equal(await row.locator('dd').innerText(), '已提交')
    }
    assert.equal(await button('核对提交小组任务').count(), 0)
    await back()
    await click('考勤记录')
    await page.locator('dialog').getByText('色彩与构成', { exact: true }).click()
    await wait('已签退')
    await check('history')
    await page.getByRole('button', { name: '关闭', exact: true }).click()
    await click('全部时段')
    await page.locator('.cl-switch .active').filter({ hasText: '全部时段' }).waitFor()
    if (
      !(await page.getByText('下次课签到', { exact: true }).count()) &&
      (await button('展开更多活动').isVisible())
    ) {
      await click('展开更多活动')
    }
    await wait('下次课签到')
    await click('考勤')
    assert.equal(await page.getByText('色彩的三要素', { exact: true }).count(), 0)
    await page.locator('#class-course').selectOption('12:22')
    await wait('当前筛选下没有活动')
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      'attendance, gesture, QR, photo, signout, poll, practice, rating, public reply, buzz, selection, survey, group, history, filters',
    )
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
