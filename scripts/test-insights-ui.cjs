// Synthetic course statistics only, on a loopback server with writes disabled.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const assert = require('node:assert/strict')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function test(browser, width) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url', '--read-only'], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: proc.stdout })
  let page
  const faults = [],
    seen = []
  try {
    const [url] = await once(lines, 'line')
    const host = new URL(url)
    assert.equal(host.hostname, '127.0.0.1')
    page = await browser.newPage({ viewport: { width, height: 850 }, locale: 'zh-CN' })
    page.setDefaultTimeout(6500)
    await page.route('**/*', async (r) => {
      const dest = new URL(r.request().url())
      if (dest.origin !== host.origin) {
        faults.push('external request')
        return r.abort()
      }
      const tool = dest.pathname.split('/').at(-1)
      if (tool.startsWith('prepare_') || tool === 'confirm') faults.push('unexpected write')
      if (
        ['course_insights', 'learning_records', 'class_points', 'score_distribution', 'mistakes'].includes(
          tool,
        )
      ) {
        const args = r.request().postDataJSON()
        seen.push({ tool, args })
        const res = await r.fetch()
        const raw = await res.text()
        if (/demo-stat|demo-job|不应显示的同学|studentList|pEnc/.test(raw))
          faults.push('unexpected private field')
        return r.fulfill({ response: res, body: raw })
      }
      return r.continue()
    })
    page.on('pageerror', (e) => faults.push(e.message))
    await page.goto(url)
    const exact = (t) => page.getByText(t, { exact: true }).filter({ visible: true }).first()
    const click = (t) => page.getByRole('button', { name: t, exact: true }).click()
    const inApp = (t) => page.locator('.ins-page').getByRole('button', { name: t, exact: true }).click()
    const fits = async (label) => {
      assert(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
        'overflow ' + label,
      )
      if (process.env.AXXT_INSIGHTS_CAPTURE)
        await page.screenshot({
          path: path.join(process.env.AXXT_INSIGHTS_CAPTURE, label + '-' + width + '.png'),
        })
    }
    await click('查成绩')
    await exact('色彩与构成').click()
    await exact('86.5').waitFor()
    await exact('6 / 32').waitFor()
    await fits('overview')
    await inApp('学习记录')
    await exact('近期访问次数').waitFor()
    await exact('AI 实践').waitFor()
    await fits('history')
    await inApp('下一页记录')
    await exact('海报构图').waitFor()
    assert.equal(seen.at(-1).args.page, 2)
    await inApp('上一页记录')
    await exact('近期访问次数').waitFor()
    await inApp('课堂积分')
    await exact('35').waitFor()
    await fits('points')
    await inApp('个人分数分布')
    await exact('得分率分布').waitFor()
    assert.equal(await page.locator('.ins-bar').count(), 5)
    await fits('distribution')
    await inApp('考试')
    await exact('配色原理期中考试').waitFor()
    assert.equal(seen.at(-1).args.category, 'exam')
    assert.equal(await page.locator('.ins-row').count(), 1)
    await inApp('错题复习')
    await page.locator('#wk-query').waitFor()
    await page.locator('dialog[open]').getByRole('button', { name: '关闭' }).click()
    await page.locator('#ins-course').selectOption('12:22')
    await page.getByText(/本课程未开放综合成绩/).waitFor()
    assert.equal(await exact('86.5').count(), 0)
    await inApp('课堂积分')
    await exact('35').waitFor()
    await page.locator(width <= 720 ? '.ac-mobile' : '.who').click()
    const other = page.locator('.ac-row').filter({ hasText: '沈遥' })
    await Promise.all([
      page.waitForEvent('load'),
      other.getByRole('button', { name: '仅本页查看', exact: true }).click(),
    ])
    await exact('本机账号').waitFor()
    if (width <= 720) await click('更多')
    await click('我的学情')
    await exact('色彩与构成').click()
    await exact('75').waitFor()
    await exact('21 / 32').waitFor()
    assert.equal(seen.at(-1).args.account_id, 'demo2')
    assert.equal(await exact('86.5').count(), 0)
    assert.deepEqual(faults, [])
    console.log(
      'PASS',
      width,
      'personal grades, rank, task history, pagination, points, score bands, mistakes, two accounts',
    )
  } finally {
    await page?.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function run() {
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const width of [1280, 390, 340]) await test(browser, width)
  } finally {
    await browser.close()
  }
}
run().catch((e) => {
  console.error(e.message.replace(/#[\w-]{32,}/g, '#…'))
  process.exitCode = 1
})
