// Chromium with a brand new profile and the isolated demo only. Fixture files are created
// exclusively in this process's temporary directory, never in a real download directory.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const os = require('node:os')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE

// A tiny publication with a deliberately reversed manifest and an external image.
// No media, script or resource in the archive should cause any network request.
function book() {
  const { crc32 } = require('node:zlib')
  let offset = 0
  const data = [],
    directory = []
  const entries = {
    mimetype: 'application/epub+zip',
    'META-INF/container.xml': '<container><rootfile full-path="book.opf"/></container>',
    'book.opf':
      '<package><manifest><item id="b" media-type="application/xhtml+xml" href="second.xhtml"/><item id="a" media-type="application/xhtml+xml" href="first.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>',
    'first.xhtml':
      '<html><body><h1>山色</h1><p>雨后的山林。</p><img src="https://example.invalid/never"/><script>badScript()</script></body></html>',
    'second.xhtml': '<html><body><h1>近景</h1><p>溪流映着天空。</p></body></html>',
  }
  for (const [entry, text] of Object.entries(entries)) {
    const name = Buffer.from(entry),
      bytes = Buffer.from(text)
    const header = Buffer.alloc(30)
    header.writeUInt32LE(0x04034b50)
    header.writeUInt16LE(20, 4)
    header.writeUInt32LE(crc32(bytes), 14)
    header.writeUInt32LE(bytes.length, 18)
    header.writeUInt32LE(bytes.length, 22)
    header.writeUInt16LE(name.length, 26)
    const reference = Buffer.alloc(46)
    reference.writeUInt32LE(0x02014b50)
    reference.writeUInt16LE(20, 4)
    header.copy(reference, 6, 4, 30)
    reference.writeUInt32LE(offset, 42)
    data.push(header, name, bytes)
    directory.push(reference, name)
    offset += header.length + name.length + bytes.length
  }
  const end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(directory.length / 2, 8)
  end.writeUInt16LE(directory.length / 2, 10)
  end.writeUInt32LE(Buffer.concat(directory).length, 12)
  end.writeUInt32LE(offset, 16)
  return Buffer.concat([...data, ...directory, end])
}

async function test(browser, width, height) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-offline-'))
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], {
    stdio: ['ignore', 'pipe', 'inherit'],
    env: {
      ...process.env,
      TMPDIR: tmp,
      TMP: tmp,
      TEMP: tmp,
      AXXT_HOME: path.join(tmp, 'unused'),
      AXXT_DOWNLOADS: path.join(tmp, 'unused-files'),
      AXXT_KEY_FILE: '',
    },
  })
  const lines = createInterface({ input: proc.stdout })
  let page
  try {
    const [raw] = await once(lines, 'line')
    const url = new URL(raw)
    assert.equal(url.hostname, '127.0.0.1')
    const errors = []
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN', acceptDownloads: true })
    page.setDefaultTimeout(7000)
    page.on('pageerror', (e) => errors.push(e.message))
    const external = []
    await page.route('**/*', (route) => {
      const req = new URL(route.request().url())
      if (req.origin === url.origin || ['blob:', 'data:'].includes(req.protocol)) return route.continue()
      external.push(req.origin)
      return route.abort()
    })
    const headers = { Authorization: 'Bearer ' + url.hash.slice(1), 'X-Axxt-Account': 'primary' }
    const info = await (await page.request.get(url.origin + '/api/info', { headers })).json()
    assert.equal(info.data.demo, true)
    const download = await (
      await page.request.post(url.origin + '/api/tool/download', {
        headers,
        data: { course: '11:21', file_id: '87' },
      })
    ).json()
    assert.equal(download.ok, true)
    const folder = fs.realpathSync(path.dirname(download.data.path))
    assert.ok(folder.startsWith(fs.realpathSync(tmp) + path.sep))
    const fixture = async (name, bytes) =>
      fs.writeFileSync(path.join(folder, name), bytes, { mode: 0o600, flag: 'wx' })
    await fixture(
      '导入阅读.md',
      '示例文字\n<img src=x onerror=alert(1)>\n' + '现代文学的阅读方法\n'.repeat(1250) + '末页正文',
    )
    const sample = await browser.newPage({ viewport: { width: 480, height: 320 } })
    await sample.setContent(
      '<style>div{break-after:page;height:200px;background:#154bdf;color:white;font:48px Helvetica}</style><div>OFFLINE 01</div><div>OFFLINE 02</div>',
    )
    await fixture('色彩课件.pdf', await sample.pdf({ printBackground: true }))
    await fixture('图例.png', await sample.screenshot())
    await fixture('写生手记.epub', book())
    await sample.close()
    const button = (s) => page.getByRole('button', { name: s, exact: true }).filter({ visible: true }).first()
    const click = async (s) => button(s).click()
    const confirm = async (s) =>
      page.locator('dialog[open]').getByRole('button', { name: s, exact: true }).click()
    const row = async (s) => page.locator('.of-row').filter({ hasText: s }).first().click()
    const done = async () => confirm('关闭')
    const snapshot = async (key) => {
      assert.ok(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            Array.from(document.querySelectorAll('dialog[open]')).every(
              (d) => d.scrollWidth <= d.clientWidth + 1,
            ),
        ),
        key + ' overflow',
      )
      if (shots) await page.screenshot({ path: path.join(shots, key + '-' + width + '.png') })
    }
    await page.goto(raw)
    await page.getByText('今日课表', { exact: true }).first().waitFor()
    if (width < 780) await click('更多')
    if (!(await button('离线资料').count())) await click('文件')
    await click('离线资料')
    await row('课程讲义.txt')
    await confirm('阅读')
    assert.equal(await page.locator('.of-text').textContent(), 'hello')
    await confirm('文件详情')
    await confirm('收藏')
    await confirm('编辑备注')
    await page.locator('#of-note').fill('颜色复习')
    await confirm('保存备注')
    await confirm('复制到待交')
    await page.getByText('已复制到待交文件', { exact: false }).first().waitFor()
    const [object] = await Promise.all([page.waitForEvent('download'), confirm('导出原件')])
    assert.equal(object.suggestedFilename(), '课程讲义.txt')
    assert.equal(fs.readFileSync(await object.path(), 'utf8'), 'hello')
    await done()
    await page.locator('#of-query').fill('颜色复习')
    await page.locator('#of-query').press('Enter')
    await page.locator('.of-row').filter({ hasText: '颜色复习' }).first().waitFor()
    for (const name of ['导入阅读.md', '图例.png', '色彩课件.pdf', '写生手记.epub']) {
      await click('查找已有下载')
      await page.locator('dialog[open] .lineitem').filter({ hasText: name }).click()
      await confirm('核对并加入')
      await page.locator('dialog[open] h2').filter({ hasText: name }).waitFor()
      if (name.endsWith('.md')) {
        await confirm('阅读')
        await page.locator('.of-text').waitFor()
        assert.equal(await page.locator('.of-text img').count(), 0)
        assert.match(await page.locator('.of-text').textContent(), /<img src=x/)
        await confirm('下一页')
        await page.locator('#of-page').filter({ visible: true }).waitFor()
        await confirm('记住进度')
        await page.getByText('已记到第 2 页', { exact: true }).waitFor()
        await confirm('文件详情')
        await confirm('继续阅读')
        await page.locator('.of-text').waitFor()
        assert.equal(await page.locator('#of-page').inputValue(), '2')
        await snapshot('of-text')
      } else if (name.endsWith('.epub')) {
        await confirm('移至分类')
        await confirm('新建分类')
        await page.locator('#of-group-name').fill('课后阅读')
        await confirm('保存分类')
        await page.locator('dialog[open] .lineitem').filter({ hasText: '课后阅读' }).click()
        await page.getByText('资料分类 · 课后阅读', { exact: true }).waitFor()
        await confirm('阅读')
        await page.locator('#of-outline').waitFor()
        assert.equal(await page.locator('.of-text').textContent(), '山色\n雨后的山林。')
        await page.selectOption('#of-outline', '1')
        await page.locator('.of-text').filter({ hasText: '溪流映着天空' }).waitFor()
        await snapshot('of-epub')
        await confirm('书签与摘录')
        await page.locator('#of-excerpt').fill('溪流映着天空。')
        await confirm('保存书签')
        await page.locator('.of-annotation').filter({ hasText: '溪流映着天空。' }).waitFor()
        await confirm('转为笔记')
        assert.match(await page.locator('#of-note-body').inputValue(), /写生手记.epub/)
        await confirm('保存笔记')
        await page.getByText('笔记已保存', { exact: true }).waitFor()
        await confirm('书签与摘录')
        await confirm('定位到此页')
        await page.locator('.of-text').filter({ hasText: '溪流映着天空。' }).waitFor()
      } else if (name.endsWith('.png')) {
        await confirm('预览图片')
        await page.locator('.of-picture').waitFor()
        assert.equal(await page.locator('.of-picture').evaluate((n) => n.naturalWidth), 480)
        await snapshot('of-image')
      } else {
        await confirm('阅读')
        await page.locator('.of-canvas').waitFor()
        await page.waitForFunction(() => document.querySelector('.of-canvas')?.width > 1000)
        await page.waitForFunction(
          () =>
            document.querySelector('.of-canvas')?.getContext('2d')?.getImageData(200, 200, 1, 1)?.data[2] > 100,
        )
        await snapshot('of-pdf')
        await confirm('下一页')
        await page.waitForFunction(() => document.querySelector('#of-page')?.value === '2')
        await confirm('记住进度')
        await page.getByText('已记到第 2 页', { exact: true }).waitFor()
      }
      await done()
    }
    await click('资料分类')
    await confirm('课后阅读')
    await page.locator('.of-row').filter({ hasText: '写生手记.epub' }).waitFor()
    assert.equal(await page.locator('.of-row').count(), 1)
    await click('课后阅读')
    await confirm('全部资料')
    await page.locator('.of-row').filter({ hasText: '课程讲义.txt' }).waitFor()
    await snapshot('of-library')
    await row('课程讲义.txt')
    await confirm('移除')
    await confirm('取消')
    await confirm('移除')
    await confirm('确认删除副本')
    await page.locator('.of-row').filter({ hasText: '课程讲义.txt' }).waitFor({ state: 'detached' })
    assert.equal(fs.existsSync(download.data.path), false)
    assert.deepEqual(errors, [])
    assert.deepEqual(external, [])
    console.log(
      'PASS',
      width,
      'text, PDF, PNG, EPUB, reading position, folders, excerpts to local notes, adoption, export, two-stage deletion',
    )
  } catch (e) {
    if (page) {
      const diagnostic = await page
        .locator('dialog[open] .body')
        .innerText({ timeout: 250 })
        .catch(() => '')
      if (shots) await page.screenshot({ path: path.join(shots, 'of-fail-' + width + '.png') })
      if (diagnostic) console.error(diagnostic.slice(0, 180))
    }
    throw e
  } finally {
    await page?.close()
    lines.close()
    if (proc.exitCode === null) {
      const exit = once(proc, 'exit')
      proc.kill('SIGINT')
      await exit
    }
    fs.rmSync(tmp, { recursive: true, force: true })
  }
}

async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({ channel: process.env.AXXT_TEST_CHANNEL || 'chrome', headless: true })
  try {
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await test(browser, w, h)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
