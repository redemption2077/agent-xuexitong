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
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-community-'))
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
          [...document.querySelectorAll('dialog[open], .cm-board .panel, .cm-tabs')].every(
            (n) => n.scrollWidth <= n.clientWidth + 1,
          ),
      ),
      name + ' overflow',
    )
    if (shots) await page.screenshot({ path: path.join(shots, 'community-' + name + '-' + tag + '.png') })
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
    const joined = page.locator('.cm-group').filter({ hasText: '校园共读会' })
    const count = (t) => calls.filter((c) => c.tool === t).length
    const send = async (verb) => {
      await wait('核对' + verb)
      await confirm('确认' + verb)
      await wait('平台已核实')
      await confirm('查看最新记录')
    }
    const open = async () => {
      if (width <= 720) await click('更多')
      await click('学习小组')
      await page.locator('.cm-board').waitFor()
    }
    await wait('今日课表')
    await open()
    await joined.waitFor()
    assert.equal(await page.getByText('课程内部讨论').count(), 0)
    await check('joined')
    await click('查找小组')
    await wait('查找平台小组')
    assert.equal(count('study_groups'), 1)
    await page.locator('#cm-search').fill('摄影')
    await click('搜索')
    await wait('校园摄影社')
    assert.equal(await button('进入小组').count(), 0)
    await click('我的小组')
    await joined.waitFor()
    if (readonly) {
      assert.equal(await button('关注小组').count(), 0)
      assert.equal(await button('存到本机收藏').count(), 0)
    } else {
      await click('关注小组', joined)
      await wait('核对关注')
      await confirm('取消')
      await dialog.waitFor({ state: 'hidden' })
      assert.equal(count('confirm'), 0)
      await click('关注小组', joined)
      await send('关注')
      await joined.getByText('已关注', { exact: true }).waitFor()
      await click('取消关注', joined)
      await send('取消关注')
      await button('关注小组', joined).waitFor()
      await click('进入小组', page.locator('.cm-group').filter({ hasText: '书画展讯' }))
      await wait('当前主话题区没有可见条目。')
      assert.equal(await button('发布话题').count(), 0)
      await click('返回小组')
    }
    await click('进入小组', joined)
    await wait('城市里最想记下的声音')
    await check('topics')
    if (readonly) {
      assert.equal(await button('发布话题').count(), 0)
    } else {
      await click('发布话题')
      await page.locator('#cm-title').fill('下周阅读计划')
      await page.locator('#cm-message').fill('用三句话说明最打动你的段落。')
      await confirm('预览发布话题')
      await wait('核对公开发布')
      await check('preview')
      await confirm('返回修改')
      assert.equal(await page.locator('#cm-title').inputValue(), '下周阅读计划')
      assert.equal(count('confirm'), 2)
      await confirm('预览发布话题')
      await send('公开发布')
      await wait('下周阅读计划')
      await page.locator('#cm-search').fill('城市')
      await click('搜索')
      await page.locator('.cm-post').filter({ hasText: '城市里最想记下的声音' }).waitFor()
    }
    await page.locator('.cm-post').filter({ hasText: '城市里最想记下的声音' }).click()
    await wait('早晨图书馆门口的脚步声。')
    await check('thread')
    if (readonly) assert.equal(await button('回复主话题').count(), 0)
    else {
      await click('回复主话题')
      await page.locator('#cm-message').fill('操场边传来短促的哨声。')
      await confirm('预览回复主话题')
      await send('公开回复')
      await wait('操场边传来短促的哨声。')
      assert.equal(count('confirm'), 4)
      assert.equal(count('cancel'), 2)
    }
    await click('笔记动态')
    await wait('水彩日记')
    await check('feed')
    await click('我的动态')
    await wait('我的读书清单')
    await click('全部动态')
    await wait('纸上风景')
    if (readonly)
      assert.ok(
        !calls.some((r) => r.tool.startsWith('prepare_') || r.tool === 'save_note' || r.tool === 'confirm'),
      )
    else {
      await click('存到本机收藏', page.locator('.cm-entry').filter({ hasText: '纸上风景' }))
      await confirm('确认保存')
      await wait('已加入本机收藏')
      await confirm('查看笔记与收藏')
      await click('本机收藏')
      await page.locator('.nt-card').filter({ hasText: '纸上风景' }).waitFor()
      assert.equal(count('save_note'), 1)
      assert.equal(count('confirm'), 4)
    }
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      tag,
      readonly
        ? 'read-only interest groups and note feed'
        : 'groups, discovery, follow, cancel, topic, reply, activity feed, local favorite',
    )
  } catch (e) {
    if (shots) await page.screenshot({ path: path.join(shots, 'community-failure-' + tag + '.png') })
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
