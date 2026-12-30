// Run only against the offline demo. Its own miniature swatch PNG doubles as a synthetic staged image.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const path = require('node:path')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function test(browser, width) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  let page
  try {
    const [url] = await once(lines, 'line')
    page = await browser.newPage({ viewport: { width, height: 820 }, locale: 'zh-CN' })
    const faults = [],
      writes = [],
      paperReads = []
    await page.route('**/*', (r) => {
      const dest = new URL(r.request().url())
      if (dest.origin !== new URL(url).origin) return r.abort()
      if (dest.pathname === '/api/tool/confirm') writes.push(1)
      if (dest.pathname === '/api/tool/exam_paper') paperReads.push(r.request().postDataJSON())
      return r.continue()
    })
    page.on('pageerror', (e) => faults.push(e.message))
    page.setDefaultTimeout(6000)
    await page.goto(url)
    const text = (s) => page.getByText(s, { exact: true }).filter({ visible: true }).first()
    const click = (s) => page.getByRole('button', { name: s, exact: true }).click()
    const modal = (s) => page.locator('dialog[open]').getByRole('button', { name: s, exact: true }).click()
    const fits = async () =>
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1))
    await click('考试安排')
    await text('色彩基础 · 单元练习').click()
    await modal('核对成绩')
    await text('暂未确认交卷').waitFor()
    assert.equal(writes.length, 0)
    await modal('关闭')
    await text('色彩基础 · 单元练习').click()
    await modal('预览进入考试')
    await modal('确认进入')
    await click('预览开考')
    await modal('确认开考')
    await click('冷暖色对照')
    const swatch = page.locator('img[alt="冷暖色对照"]')
    await swatch.waitFor()
    const src = await swatch.getAttribute('src')
    assert.match(src, /^data:image\/png;base64,/)
    const file = Buffer.from(src.split(',')[1], 'base64')
    await fits()
    await click('整卷预览')
    await modal('确认切页')
    await click('添加作答图片')
    const picked = page.waitForEvent('filechooser')
    await modal('从设备选择图片')
    await (await picked).setFiles({ name: '作答示例.png', mimeType: 'image/png', buffer: file })
    await text('作答示例.png').waitFor()
    assert.equal(writes.length, 3)
    await modal('放弃')
    await click('添加作答图片')
    await text('作答示例.png').click()
    await modal('确认上传图片')
    await text('本题已有图片或其他附件，请在官方窗口核对。为保护原内容，已停用覆盖编辑。').waitFor()
    assert.equal(writes.length, 4)
    await click('核对交卷')
    await modal('保留空题并预览')
    await modal('确认交卷')
    await modal('返回考试列表')
    await text('色彩基础 · 单元练习').click()
    await modal('核对成绩')
    await text('客观题 0 / 80 分').waitFor()
    assert.equal(writes.length, 5)
    await modal('预览回看试卷')
    await modal('确认回看')
    await text('批阅记录').waitFor()
    await text('蓝色通常给人冷感，红色通常给人暖感。').waitFor()
    const [saved] = await Promise.all([
      page.waitForResponse((r) => new URL(r.url()).pathname === '/api/tool/review_add'),
      page.getByRole('button', { name: '加入本机错题本', exact: true }).first().click(),
    ])
    assert.equal((await saved.json()).data.card.source, 'exam')
    await click('冷暖色对照')
    await swatch.waitFor()
    await fits()
    assert.equal(await page.locator('#exam-form').count(), 0)
    assert.equal(writes.length, 6)
    // DEMO. Resuming a displayed read-only review must not transfer the
    // same full paper twice. An explicit reload still reads the bound window.
    await click('考试列表')
    const before = paperReads.length
    await click('继续当前考试')
    await text('批阅记录').waitFor()
    assert.equal(paperReads.length, before + 1)
    assert.equal(paperReads.at(-1).account_id, 'primary')
    await click('重新读取')
    await text('批阅记录').waitFor()
    assert.equal(paperReads.length, before + 2)
    assert.ok(paperReads.at(-1).window_id)
    assert.equal(writes.length, 6)
    assert.deepEqual(faults, [])
    console.log(
      'PASS',
      width,
      'visible images, staged selection, cancellation, confirmation, score and read-only review',
    )
  } finally {
    await page?.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function run() {
  const b = await chromium.launch({ channel: process.env.AXXT_TEST_CHANNEL || 'chrome', headless: true })
  try {
    for (const width of [1280, 390, 340]) await test(b, width)
  } finally {
    await b.close()
  }
}
run().catch((e) => {
  console.error(e.message.replace(/#[\w-]{32,}/g, '#…'))
  process.exitCode = 1
})
