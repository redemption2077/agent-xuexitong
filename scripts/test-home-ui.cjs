// Intercept only the homework pages of the real offline UI. No platform cookies or network.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const assert = require('node:assert/strict')
const bin = process.env.AXXT_BIN || path.resolve(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const pending = (title, id, stamp) => ({
  title,
  work_id: id,
  course: { key: id + ':22', name: '模拟课程' },
  deadline: stamp,
  deadline_status: stamp ? 'known' : 'none',
})
function batch(total, offset, items = [], errors = []) {
  const next_offset = offset + 10 < total ? offset + 10 : null
  return {
    items,
    group_tasks: [],
    offset,
    errors,
    total_courses: total,
    next_offset,
    complete: !offset && !next_offset && !errors.length,
    page_complete: !errors.length,
    course_scope: 'test',
  }
}
async function verify(browser, url, first, pages, check, width = 1060) {
  const page = await browser.newPage({ viewport: { width, height: 800 } })
  const offsets = []
  const exceptions = []
  let active = 0
  page.on('pageerror', (e) => exceptions.push(e.message))
  page.setDefaultTimeout(4500)
  await page.route('**/*', async (r) => {
    const target = new URL(r.request().url())
    if (target.origin !== new URL(url).origin) return r.abort()
    if (target.pathname === '/api/tool/brief') {
      const data = {
        today: { lessons: [] },
        notices: [],
        homework: first,
        errors: {},
        complete: first.complete,
      }
      return r.fulfill({ json: { ok: true, data } })
    }
    if (target.pathname !== '/api/tool/deadlines') return r.continue()
    const { offset, limit } = r.request().postDataJSON()
    if (active || limit !== 10 || offsets.includes(offset)) exceptions.push('invalid pagination')
    offsets.push(offset)
    active++
    await new Promise((resolve) => setTimeout(resolve, 120))
    active--
    const data = pages[offset]
    return r.fulfill({
      json: data ? { ok: true, data } : { ok: false, error: { code: 'NETWORK', message: '暂时无法访问' } },
    })
  })
  try {
    await page.goto(url)
    await page.getByText('今日课表', { exact: true }).first().waitFor()
    const logo = page.locator('.logo img').first()
    await logo.evaluate((img) => img.decode())
    assert.deepEqual(await logo.evaluate((img) => [img.naturalWidth, img.naturalHeight]), [180, 180])
    for (const rel of ['icon', 'apple-touch-icon']) {
      assert.equal(await page.locator(`link[rel="${rel}"]`).getAttribute('href'), await logo.getAttribute('src'))
    }
    const hero = () => page.locator('.hero').innerText()
    if (!first.complete) assert.doesNotMatch(await hero(), /0 份作业待处理|暂无待交作业/)
    await check(page, hero, offsets)
    assert.deepEqual(exceptions, [])
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1))
  } finally {
    await page.close()
  }
}
async function main() {
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  const proc = spawn(bin, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  try {
    const [url] = await once(lines, 'line')
    const one = pending('较晚的作业', '11', '2026-12-31T20:00:00')
    const two = pending('最早的作业', '12', '2026-12-29T10:00:55')
    const three = pending('无期限作业', '13', null)
    const partial = async (page, hero) => {
      assert.match(await hero(), /作业尚未查全/)
      assert.doesNotMatch(await page.locator('#content').innerText(), /暂无待交作业|0 份作业待处理/)
    }
    await verify(
      browser,
      url,
      batch(12, 0),
      { 10: batch(12, 10, [one, two, three]) },
      async (page, hero, offsets) => {
        await page.getByText('最早的作业').first().waitFor()
        assert.match(await hero(), /3 份作业待处理/)
        const text = await page.locator('#content').innerText()
        assert.ok(text.indexOf(two.title) < text.indexOf(one.title))
        assert.match(text, /10:00:55/)
        assert.match(text, /无截止时间/)
        assert.deepEqual(offsets, [10])
      },
      340,
    )
    await verify(browser, url, batch(4, 0), {}, async (page, hero) => {
      assert.match(await hero(), /0 份作业待处理/)
      assert.match(await page.locator('#content').innerText(), /暂无待交作业/)
    })
    await verify(browser, url, batch(10, 0, [], [{ course: '11:21', reason: 'NETWORK' }]), {}, partial)
    await verify(browser, url, { ...batch(3, 0), complete: false, page_complete: false }, {}, partial)
    await verify(
      browser,
      url,
      batch(21, 0, [one]),
      { 10: batch(21, 10, [], [{ course: '12:22', reason: 'NETWORK' }]), 20: batch(21, 20, [two]) },
      async (page, hero, offsets) => {
        await page.getByText(two.title).first().waitFor()
        assert.match(await hero(), /已查到 2 份/)
        assert.deepEqual(offsets, [10, 20])
        assert.match(await page.locator('#content').innerText(), /未核实/)
      },
    )
    await verify(browser, url, batch(17, 0), {}, async (page, hero, offsets) => {
      await page
        .getByText(/读取中断/)
        .first()
        .waitFor()
      await partial(page, hero)
      assert.deepEqual(offsets, [10])
    })
    await verify(
      browser,
      url,
      batch(15, 0),
      { 10: { ...batch(15, 10), course_scope: 'different' } },
      async (page, hero) => {
        await page
          .getByText(/课程范围已变化/)
          .first()
          .waitFor()
        await partial(page, hero)
      },
    )
    await verify(
      browser,
      url,
      batch(35, 0),
      { 10: batch(35, 10), 20: batch(35, 20), 30: batch(35, 30, [two]) },
      async (page, hero, offsets) => {
        await page.getByRole('button', { name: '继续查作业' }).waitFor()
        await partial(page, hero)
        assert.deepEqual(offsets, [10, 20])
        await page.getByRole('button', { name: '继续查作业' }).click()
        await page.getByText(two.title).first().waitFor()
        assert.deepEqual(offsets, [10, 20, 30])
        assert.match(await hero(), /1 份作业待处理/)
      },
    )
    await verify(browser, url, { ...batch(18, 0), next_offset: 0 }, {}, async (page, hero, offsets) => {
      await partial(page, hero)
      assert.match(await page.locator('#content').innerText(), /分页信息不完整/)
      assert.deepEqual(offsets, [])
    })
    console.log('Home pagination, failure states, scope changes and bounded requests passed.')
  } finally {
    lines.close()
    proc.kill()
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
