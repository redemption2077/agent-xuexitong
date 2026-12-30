// End-to-end search scopes and drilldowns. Only the local synthetic service.
const assert = require('node:assert/strict')
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const fs = require('node:fs'),
  path = require('node:path')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const bin = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function check(browser, width, height, readOnly = false) {
  const proc = spawn(bin, ['ui', '--print-url', '--demo', ...(readOnly ? ['--read-only'] : [])])
  const lines = createInterface({ input: proc.stdout })
  const ready=Promise.race([once(lines, "line"),once(proc,"exit").then(()=>{throw new Error("demo exited before serving")})])
  const page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
  page.setDefaultTimeout(7000)
  const invocations = [],
    errors = []
  try {
    const [local] = await ready
    const origin = new URL(local).origin
    assert.equal(new URL(origin).hostname, '127.0.0.1')
    await page.route('**/*', async (r) => {
      const req = r.request()
      const u = new URL(req.url())
      if (u.origin !== origin) return r.abort()
      if (u.pathname.startsWith('/api/tool/')) invocations.push([u.pathname.slice(10), req.postDataJSON()])
      return r.continue()
    })
    page.on('pageerror', (e) => errors.push(e.message))
    await page.goto(local)
    const dialog = page.locator('dialog[open]')
    const result = page.locator('#ax-matches')
    const query = page.locator('#ax-query')
    const button = (root, name) => root.getByRole('button', { name, exact: true })
    const shot = async (name) => {
      assert.ok(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            [...document.querySelectorAll('dialog[open],.app-search')].every(
              (v) => v.scrollWidth <= v.clientWidth + 1,
            ),
        ),
        name,
      )
      if (process.env.AXXT_UI_CAPTURE && !readOnly) {
        fs.mkdirSync(process.env.AXXT_UI_CAPTURE, { recursive: true })
        await page.screenshot({ path: path.join(process.env.AXXT_UI_CAPTURE, name + '-' + width + '.png') })
      }
    }
    await page.getByText('今日课表', { exact: true }).waitFor()
    const find = async (q, sources) => {
      if (!(await query.isVisible())) await button(page, '全局搜索').click()
      await query.waitFor()
      for (const name of sources) await page.locator('.source-grid input[value="' + name + '"]').check()
      for (const el of await page.locator('.source-grid input').all())
        if (!sources.includes(await el.getAttribute('value'))) await el.uncheck()
      await query.fill(q)
      const incoming = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/tool/search')
      await query.press('Enter')
      await incoming
      await result.locator('.stack').waitFor()
      const body = invocations.filter((v) => v[0] === 'search').at(-1)[1]
      assert.equal(body.account_id, 'primary')
      assert.deepEqual(body.sources.sort(), sources.slice().sort())
      assert.equal(await result.locator('.error').count(), 0)
    }
    await page.keyboard.press('Control+k')
    await query.waitFor()
    await find('色彩', ['courses', 'chapters', 'activities', 'homework'])
    await result.getByText('色彩与构成', { exact: true }).first().waitFor()
    await result.getByText('色彩基础', { exact: true }).first().waitFor()
    await shot('search')
    await button(result, '下一批课程').click()
    await button(result, '上一批课程').waitFor()
    await find('写生', ['notices'])
    await result.getByText('写生课地点调整', { exact: true }).click()
    await page.locator('#title').filter({ hasText: '写生' }).waitFor()
    await button(dialog, '关闭').click()
    await find('色彩', ['exams'])
    await result.locator('button.lineitem').first().click()
    await page.locator('#title').filter({ hasText: '色彩' }).waitFor()
    await button(dialog, '关闭').click()
    await find('色彩', ['chats'])
    assert.ok(await result.getByText('色彩与构成 · 课堂群', { exact: true }).isVisible())
    assert.equal(invocations.filter((v) => v[0] === 'messages').length, 0)
    await find('色彩', ['drive'])
    await result.getByText('色彩练习.txt', { exact: true }).waitFor()
    await find('冷暖', ['homework'])
    await result.getByText('冷暖色对比练习', { exact: true }).click()
    await page.locator('#title').filter({ hasText: '冷暖色对比练习' }).waitFor()
    await button(dialog, '关闭').click()
    await find('签到', ['activities'])
    await result.getByText('课堂签到', { exact: true }).click()
    await page.locator('.cl-detail').waitFor()
    await shot('search-activity')
    assert.equal(
      invocations.filter(
        ([key]) =>
          key.startsWith('prepare_') ||
          ['confirm', 'batch_confirm', 'assignment', 'download', 'quiz'].includes(key),
      ).length,
      0,
    )
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      readOnly ? 'read-only' : 'demo',
      'scoped search, paging, notices, exam list, chats, drive, work, check-in',
    )
  } finally {
    await page.close()
    lines.close()
    proc.kill()
  }
}
;(async () => {
  const browser = await chromium.launch({ channel: process.env.AXXT_TEST_CHANNEL || 'chrome' })
  try {
    for (const [w, h, r] of [
      [1280, 900],
      [390, 844],
      [320, 700],
      [390, 844, true],
    ])
      await check(browser, w, h, r)
  } finally {
    await browser.close()
  }
})().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
