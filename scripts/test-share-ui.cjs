// Desktop and phone regression. The child process always uses the synthetic Wire.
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

async function test(browser, width, height, readonly = false) {
  const page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-share-'))
  const child = spawn(binary, ['ui', '--demo', '--print-url', ...(readonly ? ['--read-only'] : [])], {
    env: { ...process.env, AXXT_HOME: home, AXXT_KEY_FILE: '' },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: child.stdout })
  const errors = [],
    calls = []
  const tag = width + (readonly ? '-readonly' : '')
  const check = async (name) => {
    assert.ok(
      await page.evaluate(
        () =>
          document.documentElement.scrollWidth <= innerWidth + 1 &&
          [...document.querySelectorAll('dialog[open], .sh-editor, .sh-quote')].every(
            (n) => n.scrollWidth <= n.clientWidth + 1,
          ),
      ),
      name + ' overflow',
    )
    if (shots) await page.screenshot({ path: path.join(shots, 'share-' + name + '-' + tag + '.png') })
  }
  try {
    const [url] = await Promise.race([
      once(lines, 'line'),
      once(child, 'exit').then(() => {
        throw new Error('Demo failed to start')
      }),
    ])
    const host = new URL(url)
    assert.equal(host.hostname, '127.0.0.1')
    page.setDefaultTimeout(10000)
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('dialog', async (d) => {
      errors.push('unexpected dialog')
      await d.dismiss()
    })
    await page.route('**/*', async (r) => {
      const u = new URL(r.request().url())
      if (u.origin !== host.origin) {
        errors.push('unexpected network request')
        return r.abort()
      }
      if (u.pathname.startsWith('/api/tool/'))
        calls.push({ tool: u.pathname.split('/').at(-1), args: r.request().postDataJSON() })
      return r.continue()
    })
    await page.goto(url)
    const dialog = page.locator('dialog[open]')
    const button = (s, scope = page) => scope.getByRole('button', { name: s, exact: true })
    const click = (s, scope) => button(s, scope).click()
    const confirm = (s) => click(s, dialog)
    const wait = (s) => page.getByText(s, { exact: true }).filter({ visible: true }).first().waitFor()
    const close = () => confirm('关闭')
    const last = (name) => calls.filter((r) => r.tool === name).at(-1)?.args
    const open = async (label) => {
      if (width <= 720) await click('更多')
      await click(label)
    }
    const course = async () => {
      await click('我的课程')
      await page.locator('button.course').filter({ hasText: '色彩与构成' }).first().click()
      await dialog.getByText('课程资料', { exact: true }).waitFor()
    }
    const source = async (label, kind) => {
      await click(label)
      await page.locator('#sh-excerpt').waitFor()
      assert.equal(last('share_preview').source.kind, kind)
      assert.ok((await page.locator('#sh-excerpt').inputValue()).trim())
      assert.equal(await dialog.locator('a, img, iframe').count(), 0)
    }
    await wait('今日课表')
    await course()
    if (readonly) {
      assert.equal(await button('摘录与引用', dialog).count(), 0)
      await close()
      await open('笔记与收藏')
      await button('本机笔记').waitFor()
      assert.equal(await button('合并待交').count(), 0)
    } else {
      await source('摘录与引用', 'course')
      await page.locator('#sh-excerpt').evaluate((el) => el.setSelectionRange(0, 5))
      await confirm('仅保留选中段落')
      assert.equal(await page.locator('#sh-excerpt').inputValue(), '色彩与构成')
      await page.locator('#sh-title').fill('读书摘编')
      await page.locator('#sh-comment').fill('原文旁注 <em>只是文字</em>')
      await page.locator('#sh-tags').fill('学习，复习')
      await page.locator('#sh-fav').check()
      await check('editor')
      await confirm('核对引用')
      await wait('核对本机引用')
      assert.equal(await dialog.locator('em').count(), 0)
      await confirm('返回修改')
      assert.equal(await page.locator('#sh-title').inputValue(), '读书摘编')
      await confirm('核对引用')
      await confirm('确认保存')
      await wait('已保存本机摘录')
      await close()
      await click('今天')
      await wait('今日课表')
      await click('全局搜索')
      await dialog.locator('.source-grid input[value="notes"]').check()
      await dialog.locator('.source-grid input[value="courses"]').uncheck()
      await page.locator('#ax-query').fill('读书摘编')
      await confirm('搜索')
      await dialog.locator('#ax-matches .lineitem').filter({ hasText: '读书摘编' }).click()
      await wait('编辑笔记')
      assert.deepEqual(last('search').sources, ['notes'])
      assert.equal(await dialog.locator('em').count(), 0)
      await check('lookup')
      await close()
      await course()
      await dialog.getByText('课程作业', { exact: true }).click()
      await dialog.getByText('冷暖色对比练习', { exact: true }).first().click()
      await source('引用任务到笔记', 'homework')
      assert.ok(!calls.some((v) => v.tool === 'assignment'))
      await close()
      const materials = async () => {
        await course()
        await dialog.getByText('课程资料', { exact: true }).click()
        await dialog.getByText('课程讲义.txt', { exact: true }).first().click()
      }
      await materials()
      await source('摘录与引用', 'material')
      assert.ok(!calls.some((v) => v.tool === 'download'))
      await close()
      await materials()
      await confirm('下载到离线资料')
      await wait('已保存到离线资料。')
      await confirm('阅读')
      await source('摘录与引用', 'offline')
      assert.equal(await page.locator('#sh-excerpt').inputValue(), 'hello')
      await close()
      await open('图书馆')
      await wait('超星读书推荐')
      await page.locator('#lib-query').fill('色彩')
      await page.locator('#lib-query').press('Enter')
      await page.getByText('色彩与光影', { exact: true }).click()
      await source('引用书目到笔记', 'book')
      await page.locator('#sh-mode').selectOption('append')
      await page.locator('#sh-target').selectOption({ index: 1 })
      await confirm('核对引用')
      await wait('核对本机引用')
      await check('append')
      await confirm('确认追加')
      await wait('已追加到本机笔记')
      await close()
      await click('讲座')
      await page.getByText('从光影看色彩的冷暖', { exact: true }).click()
      await source('引用介绍到笔记', 'lecture')
      await page.locator('#sh-title').fill('讲座摘录')
      await confirm('核对引用')
      await confirm('确认保存')
      await wait('已保存本机摘录')
      await close()
      await open('学习小组')
      await click('进入小组', page.locator('.cm-group').filter({ hasText: '校园共读会' }))
      await page.locator('.cm-post').filter({ hasText: '城市里最想记下的声音' }).click()
      await source('引用话题到笔记', 'group_topic')
      await close()
      await open('消息')
      await page.getByText('色彩与构成 · 课堂群', { exact: true }).first().click()
      await click('更多操作', page.locator('.im-post').filter({ hasText: '明天的课请带上彩铅。' }))
      await source('摘录到笔记', 'message')
      assert.equal(await page.locator('#sh-excerpt').inputValue(), '明天的课请带上彩铅。')
      await check('message')
      await close()
      await open('笔记与收藏')
      await click('学习通笔记')
      await page.locator('.nt-folder').filter({ hasText: '课程笔记' }).click()
      await page.locator('.nt-card').filter({ hasText: '配色观察' }).click()
      await source('摘录并添加批注', 'cloud_note')
      await close()
      await click('本机笔记')
      await click('合并待交')
      await wait('选择本机笔记')
      assert.equal(await dialog.locator('[data-sh-pick]:checked').count(), 0)
      for (const name of ['讲座摘录', '读书摘编']) {
        await dialog.locator('.sh-choice').filter({ hasText: name }).locator('input').check()
      }
      await confirm('核对顺序')
      await confirm('上移')
      await page.locator('#sh-filename').fill('摘录汇编.md')
      await check('order')
      await confirm('预览待交文件')
      const md = await dialog.locator('.sh-markdown').innerText()
      assert.ok(md.indexOf('读书摘编') < md.indexOf('讲座摘录'))
      assert.match(md, /色彩与光影/)
      assert.ok(!md.includes('https:') && !md.includes('chat_id'))
      assert.equal(last('stage_notes').confirmation, undefined)
      await check('preview')
      await confirm('确认创建')
      await wait('已创建待交文件')
      assert.ok(last('stage_notes').confirmation)
      await confirm('查看待交文件')
      await wait('摘录汇编.md')
      assert.equal(
        new Set(calls.filter((v) => v.tool === 'share_preview').map((v) => v.args.source.kind)).size,
        9,
      )
      assert.ok(!calls.some((r) => r.tool.startsWith('prepare_') || r.tool === 'confirm'))
      assert.equal(calls.filter((r) => r.tool === 'save_share').length, 3)
    }
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      tag,
      readonly
        ? 'read-only sharing'
        : '9 verified sources, selected text, append, ordered Markdown staging, no publish',
    )
  } catch (e) {
    if (shots) await page.screenshot({ path: path.join(shots, 'share-failure-' + tag + '.png') })
    throw e
  } finally {
    await page.close()
    lines.close()
    child.kill('SIGINT')
    fs.rmSync(home, { recursive: true, force: true })
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const b = await chromium.launch({ channel: process.env.AXXT_TEST_CHANNEL || 'chrome', headless: true })
  try {
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [320, 700],
    ])
      await test(b, w, h)
    await test(b, 390, 844, true)
  } finally {
    await b.close()
  }
}
main().catch((e) => {
  console.error(e.stack.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
