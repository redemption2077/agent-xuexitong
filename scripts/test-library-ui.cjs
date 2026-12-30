// Launch a new offline demo per case. Never use a real account or let a page navigate to the book site.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const fs = require('node:fs')
const path = require('node:path')
const os = require('node:os')
const assert = require('node:assert/strict')

const binary = path.resolve(
  process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt'),
)
const shots = process.env.AXXT_UI_CAPTURE
// Inspect inert markup for the production reader. Never connect to its destination.
async function readerPolicy(page) {
  const result = await page.evaluate(async () => {
    const { readerControls, lectureLink } = await import('/library.js')
    const book_id = '8'.repeat(41)
    const url = 'https://book.chaoxing.com/ebook/read_' + book_id + '.html'
    const data = { book_id, reader_link: url, demo: false }
    const render = (native) => {
      const { link, frame } = readerControls({ book_id }, data, native)
      const html = document.createElement('template')
      html.innerHTML = link + frame
      const a = html.content.querySelector('a')
      const f = html.content.querySelector('iframe')
      return [
        a.getAttribute('href') === url,
        a.target,
        a.rel,
        a.referrerPolicy,
        f ? [f.getAttribute('src') === url, f.getAttribute('sandbox'), f.referrerPolicy] : null,
      ]
    }
    const rejects = [
      { reader_link: url + '?ticket=wrong' },
      { reader_link: 'https://other.invalid' },
      { book_id: '9'.repeat(41) },
      { demo: true },
    ].every((change) => {
      try {
        readerControls({ book_id }, { ...data, ...change }, false)
        return false
      } catch {
        return true
      }
    })
    const lecture = { id: '3000000001', can_check_entry: true, title: '虚拟讲座' }
    const info = { sid: lecture.id, title: lecture.title, scard: 'b'.repeat(32), demo: false }
    const fragment = document.createElement('template')
    fragment.innerHTML = lectureLink(lecture, info, true)
    const a = fragment.content.querySelector('a')
    const link =
      a.getAttribute('href') ===
        'https://ssvideo.superlib.com/pc/video/play?sid=3000000001&d=' + info.scard && a.target === '_self'
    const blocks = [
      { scard: 'x&d=private' },
      { sid: '3000000002' },
      { demo: true },
      { title: '另一版' },
    ].every((change) => {
      try {
        lectureLink(lecture, { ...info, ...change }, false)
        return false
      } catch {
        return true
      }
    })
    return { web: render(false), native: render(true), rejects, link, blocks }
  })
  assert.deepEqual(result.web, [
    true,
    '_blank',
    'noopener noreferrer',
    'no-referrer',
    [true, 'allow-scripts', 'no-referrer'],
  ])
  assert.deepEqual(result.native, [true, '_self', 'noopener noreferrer', 'no-referrer', null])
  assert.equal(result.rejects, true)
  assert.ok(result.link && result.blocks)
}

async function test(browser, width, height, readOnly = false) {
  const page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-lib-'))
  const args = ['ui', '--demo', '--print-url']
  if (readOnly) args.push('--read-only')
  const proc = spawn(binary, args, {
    cwd: home,
    env: { HOME: home, TMPDIR: home, AXXT_HOME: home },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const done = new Promise((resolve) => proc.once('close', resolve))
  const failure = new Promise((_, reject) => proc.once('error', reject))
  const lines = createInterface({ input: proc.stdout })
  const problems = []
  const capture = async (name) => {
    if (shots && !readOnly)
      await page.screenshot({ path: path.join(shots, 'library-' + name + '-' + width + '.png') })
    assert.ok(
      await page.evaluate(
        () =>
          document.documentElement.scrollWidth <= innerWidth + 1 &&
          [...document.querySelectorAll('dialog[open]')].every((x) => x.scrollWidth <= x.clientWidth + 1),
      ),
      name + ' horizontal overflow',
    )
  }
  try {
    const [url] = await Promise.race([
      once(lines, 'line'),
      failure,
      done.then(() => {
        throw new Error('demo exited before providing a local URL')
      }),
    ])
    const origin = new URL(url).origin
    page.setDefaultTimeout(6000)
    page.on('pageerror', (e) => problems.push(e.name))
    await page.route('**/*', (r) => {
      if (new URL(r.request().url()).origin === origin) return r.continue()
      problems.push('external request')
      return r.abort()
    })
    await page.goto(url)
    const button = (name, root = page) => root.getByRole('button', { name, exact: true })
    const click = (name) => button(name).click()
    const dialog = page.locator('dialog[open]')
    const read = (text) => page.getByText(text, { exact: true }).filter({ visible: true }).first().waitFor()
    const close = () => button('关闭', dialog).click()
    if (width <= 720) await click('更多')
    await click('图书馆')
    await read('超星读书推荐')
    await capture('catalog')
    if (width === 1280) await readerPolicy(page)
    await page.getByText('按分类查找', { exact: true }).click()
    await click('文学')
    await read('湖畔短篇集')
    const search = async (query) => {
      await page.locator('#lib-query').fill(query)
      await page.locator('#lib-query').press('Enter')
    }
    await click('讲座')
    await read('超星名师讲坛')
    await capture('lectures')
    await search('周宁')
    await read('仅筛选当前栏目推荐的 2 条内容，匹配 1 条。')
    await page.getByText('从光影看色彩的冷暖', { exact: true }).click()
    await click('查看官方播放入口')
    await read('关键词 · 写生、色彩')
    assert.equal(await dialog.locator('iframe,a[href^="https:"]').count(), 0)
    await close()
    await click('微专题')
    await read('走进建筑与艺术')
    await page.getByText('走进建筑与艺术', { exact: true }).click()
    await read('专题介绍')
    assert.equal(await button('查看官方播放入口', dialog).count(), 0)
    await close()
    await click('搜书')
    await search('无关的书')
    await read('找到 0 条结果')
    await page.locator('#lib-field').selectOption('author')
    await search('周宁')
    await read('找到 2 条结果')
    await page.locator('#lib-field').selectOption('all')
    await search('色彩')
    await read('找到 12 条结果')
    await click('下一页')
    await read('第 2 页')
    await click('上一页')
    await read('第 1 页')
    await page.getByText('海报的色彩语言', { exact: true }).click()
    await read('暂无公开试读')
    assert.equal(await button('在超星试读', dialog).count(), 0)
    await close()
    await page.getByText('色彩与光影', { exact: true }).click()
    await read('试读8页')
    await capture('details')
    await click('在超星试读')
    await read('演示试读')
    assert.equal(await dialog.locator('iframe,a[href^="https:"]').count(), 0)
    await click('返回详情')
    await read('试读8页')
    if (readOnly) {
      assert.equal(await button('加入本机书架', dialog).count(), 0)
      await close()
      await click('还书清单')
      await read('暂无还书记录')
      assert.equal(await button('登记日期').count(), 0)
    } else {
      await click('加入本机书架')
      await dialog.locator('#lib-page').fill('181')
      await click('记录进度')
      await read('请填写本书范围内的页码。')
      await dialog.locator('#lib-page').fill('16')
      await click('记录进度')
      await read('读到第 16 页')
      await click('编辑书签')
      await dialog.locator('#lib-note').fill('封面 & 侧光')
      await click('保存书签')
      await read('封面 & 侧光')
      await capture('bookmark')
      await click('查看详情与试读')
      await read('返回书架记录')
      assert.equal(await button('加入本机书架', dialog).count(), 0)
      await click('返回书架记录')
      await read('封面 & 侧光')
      await close()
      await click('阅读记录')
      await page.locator('.lib-page .lineitem').filter({ hasText: '第 16 页' }).click()
      await read('封面 & 侧光')
      await click('编辑书签')
      await click('删除书签')
      await click('确认移除')
      await read('暂无书签')
      await click('移出书架')
      await click('确认移除')
      await read('暂无阅读记录')
      await click('还书清单')
      await click('登记日期')
      await dialog.locator('#lib-title').fill('合成纸本')
      await dialog.locator('#lib-branch').fill('校区分馆')
      await click('保存到清单')
      await read('今天应还')
      await capture('loans')
      await page.locator('.lib-page').getByText('合成纸本', { exact: true }).click()
      await click('标记已归还')
      await read('已标记归还')
      await page.locator('.lib-page').getByText('合成纸本', { exact: true }).click()
      await click('删除记录')
      await click('确认移除')
      await read('暂无还书记录')
    }
    assert.deepEqual(problems, [])
    console.log(
      'PASS',
      width,
      readOnly ? 'read-only library' : 'anonymous catalog, editions, bookmarks, history and due dates',
    )
  } catch (e) {
    if (shots) await page.screenshot({ path: path.join(shots, 'library-fail-' + width + '.png') })
    throw e
  } finally {
    await page.close()
    lines.close()
    proc.kill('SIGINT')
    await done
    fs.rmSync(home, { recursive: true, force: true })
  }
}

async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const args of [
      [1280, 900],
      [390, 844],
      [340, 720],
      [390, 844, true],
    ])
      await test(browser, ...args)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
