// Isolated end-to-end checks. Readers and removal never consult a live source.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const assert = require('node:assert/strict')
const bin = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function exercise(browser, width, readOnly = false) {
  const page = await browser.newPage({ viewport: { width, height: 840 }, locale: 'zh-CN' })
  const child = spawn(bin, ['ui', '--demo', '--print-url', ...(readOnly ? ['--read-only'] : [])])
  const lines = createInterface({ input: child.stdout })
  const requests = []
  const errors = []
  try {
    const [url] = await Promise.race([
      once(lines, 'line'),
      once(child, 'exit').then(() => {
        throw Error('demo failed')
      }),
    ])
    page.setDefaultTimeout(6500)
    await page.route('**/*', (r) => {
      const uri = new URL(r.request().url())
      if (uri.origin !== new URL(url).origin) return r.abort()
      if (uri.pathname.startsWith('/api/tool/')) requests.push(uri.pathname.split('/').pop())
      return r.continue()
    })
    page.on('pageerror', (e) => errors.push(e.message))
    await page.goto(url)
    const b = (name, root = page) =>
      root.getByRole('button', { name, exact: true }).filter({ visible: true }).first()
    await page.getByText('今日课表', { exact: true }).waitFor()
    if (width < 721) await b('更多').click()
    await b('课程快照').click()
    await page.getByText('已存 0 条历史记录', { exact: true }).waitFor()
    if (readOnly) assert.equal(await b('更新快照').count(), 0)
    else {
      const dialog = page.locator('dialog[open]')
      await b('更新快照').click()
      for (const name of ['courses', 'schedule', 'exams', 'chapters', 'homework'])
        await dialog.locator('input[value="' + name + '"]').check()
      await dialog.locator('input[value="11:21"]').check()
      await b('保存所选', dialog).click()
      await b('完成', dialog).click()
      await page.locator('#sn-query').fill('色彩')
      const mark = requests.length
      await b('搜索', page.locator('#content')).click()
      await dialog.getByText('色彩与构成', { exact: true }).first().waitFor()
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1))
      await b('关闭', dialog).click()
      await b('清空本机快照').click()
      await b('取消', dialog).click()
      await b('清空本机快照').click()
      await b('确认移除', dialog).click()
      await page.getByText('已存 0 条历史记录', { exact: true }).waitFor()
      assert.deepEqual(requests.slice(mark), [
        'snapshot_search',
        'snapshot_remove',
        'snapshot_remove',
        'snapshot_remove',
        'snapshot_status',
      ])
    }
    assert.deepEqual(errors, [])
    console.log('PASS snapshot', width, readOnly ? 'readonly' : 'create/read/cancel/remove')
  } finally {
    lines.close()
    child.kill()
    await page.close()
  }
}
;(async () => {
  const browser = await chromium.launch({ channel: 'chrome' })
  try {
    await exercise(browser, 1280)
    await exercise(browser, 320)
    await exercise(browser, 390, true)
  } finally {
    await browser.close()
  }
})().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
