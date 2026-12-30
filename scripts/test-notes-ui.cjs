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
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-notes-'))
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
          [...document.querySelectorAll('dialog[open], .nt-board .panel, .nt-tabs')].every(
            (n) => n.scrollWidth <= n.clientWidth + 1,
          ),
      ),
      name + ' overflow',
    )
    if (shots) await page.screenshot({ path: path.join(shots, 'notes-' + name + '-' + tag + '.png') })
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
    const open = async () => {
      if (width <= 720) await click('更多')
      await click('笔记与收藏')
      await page.locator('.nt-tabs').waitFor()
    }
    const card = (title) => page.locator('.nt-card').filter({ hasText: title }).first()
    const cloud = async () => {
      await click('学习通笔记')
      await page.locator('.nt-folder').filter({ hasText: '课程笔记' }).click()
      await card('配色观察').waitFor()
    }
    const send = async () => {
      await click('生成平台预览')
      await wait('核对平台操作')
      await confirm('确认新建')
      await wait('平台已核实')
      await confirm('查看平台列表')
      await card('配色观察').waitFor()
    }
    await wait('今日课表')
    await open()
    await wait('记录第一条笔记')
    assert.ok(!calls.some((r) => r.tool.startsWith('cloud_') || r.tool === 'courses'))
    if (readonly) {
      assert.equal(await button('写笔记').count(), 0)
      await cloud()
      assert.equal(await button('新建平台笔记').count(), 0)
      await card('配色观察').click()
      await wait('暖色更容易吸引注意。 试着用蓝灰色衬托橙色。')
      assert.equal(await button('保存本机副本').count(), 0)
      assert.ok(!calls.some((r) => r.tool.startsWith('save_') || r.tool === 'confirm'))
    } else {
      await click('笔记本')
      await confirm('新建笔记本')
      await page.locator('#nt-book-name').fill('设计观察')
      await confirm('保存笔记本')
      await click('写笔记')
      await page.locator('#nt-title').fill('色相搭配')
      await page.locator('#nt-body').fill('橙色与蓝色形成对比。\n测试 <em>保留文字</em>')
      await page.locator('#nt-tags').fill('配色，练习')
      await page.locator('#nt-favorite').check()
      await page.locator('#nt-pin').check()
      await click('选择我的课程')
      await dialog.getByText('色彩与构成', { exact: true }).click()
      await check('editor')
      await click('今天')
      await confirm('继续编辑')
      assert.match(await page.locator('#nt-body').inputValue(), /橙色/)
      await click('保存到本机')
      await card('色相搭配').waitFor()
      assert.equal(await page.locator('.nt-card em').count(), 0)
      const first = calls.find((r) => r.tool === 'save_note').args
      assert.equal(first.course, '11:21')
      assert.deepEqual(first.tags, ['配色', '练习'])
      await card('色相搭配').click()
      await confirm('编辑笔记')
      await page.locator('#nt-body').fill('用小面积橙色强调蓝灰色画面。')
      await click('保存到本机')
      await card('用小面积橙色').waitFor()
      await page.locator('#nt-query').fill('不匹配')
      await click('搜索')
      await wait('没有匹配的本机笔记')
      await click('清空筛选')
      await card('色相搭配').waitFor()
      await page.locator('#nt-tag').selectOption('配色')
      await card('色相搭配').waitFor()
      await click('导出')
      await confirm('导出 Markdown')
      await wait('已保存到运行主机')
      await confirm('关闭')
      await click('收藏链接')
      await page.locator('#nt-title').fill('参考图集')
      await page.locator('#nt-reference').fill('https://example.invalid/art')
      await click('保存到本机')
      await card('参考图集').waitFor()
      await click('本机收藏')
      await card('色相搭配').waitFor()
      await check('favorites')
      await card('参考图集').click()
      await confirm('移至回收站')
      await confirm('确认移入回收站')
      await click('回收站')
      await card('参考图集').click()
      await confirm('恢复笔记')
      await wait('回收站为空')
      await click('本机笔记')
      await card('参考图集').waitFor()
      await cloud()
      await check('cloud')
      await click('全部笔记本')
      await page.locator('.nt-folder').filter({ hasText: '资料收藏' }).click()
      await card('画册摘录').waitFor()
      assert.equal(await button('新建平台笔记').count(), 0)
      await cloud()
      await card('配色观察').click()
      await confirm('保存本机副本')
      await page.locator('#nt-collect').check()
      await confirm('保存副本')
      await dialog.waitFor({ state: 'hidden' })
      await page.locator('.nt-tab.selected').filter({ hasText: '本机收藏' }).waitFor()
      await card('配色观察').waitFor()
      await check('saved')
      await cloud()
      await click('新建平台笔记')
      await page.locator('#nt-title').fill('课堂习作')
      await page.locator('#nt-body').fill('不要忽略画面中最亮的颜色。')
      await click('生成平台预览')
      await wait('核对平台操作')
      await check('preview')
      assert.equal(calls.filter((r) => r.tool === 'confirm').length, 0)
      await confirm('返回修改')
      assert.match(await page.locator('#nt-body').inputValue(), /最亮/)
      await send()
      assert.equal(calls.filter((r) => r.tool === 'confirm').length, 1)
      await card('课堂习作').click()
      await wait('不要忽略画面中最亮的颜色。')
      await confirm('关闭')
      await click('新建子笔记本')
      await page.locator('#nt-title').fill('第二周')
      await send()
      await page.locator('.nt-folder').filter({ hasText: '第二周' }).waitFor()
      await page.locator(width <= 720 ? '.ac-mobile' : '.who').click()
      await Promise.all([page.waitForEvent('load', { timeout: 10000 }), click('切换')])
      await wait('本机账号')
      await open()
      await wait('记录第一条笔记')
      assert.equal(await page.locator('.nt-card').count(), 0)
      assert.equal(calls.filter((r) => r.tool === 'notes').at(-1).args.account_id, 'demo2')
    }
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      tag,
      readonly
        ? 'read-only local/platform notes'
        : 'notebooks, courses, private notes, favorites, export, restore, platform read/copy/preview/confirm, isolation',
    )
  } catch (e) {
    if (shots) await page.screenshot({ path: path.join(shots, 'notes-failure-' + tag + '.png') })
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
