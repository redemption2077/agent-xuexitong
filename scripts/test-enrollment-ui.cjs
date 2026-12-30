// Student course-management smoke tests. Only the synthetic loopback server is reachable.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const os = require('node:os')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const { chromium } = require('playwright-core')

const executable =
  process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const capture = process.env.AXXT_UI_CAPTURE
async function run(browser, width, readonly = false) {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-student-courses-'))
  const args = ['ui', '--demo', '--print-url', ...(readonly ? ['--read-only'] : [])]
  const proc = spawn(executable, args, {
    env: { ...process.env, AXXT_HOME: temp, AXXT_DOWNLOADS: path.join(temp, 'files'), TMPDIR: temp },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const ctx = await browser.newContext({
    viewport: { width, height: width > 720 ? 920 : 812 },
    locale: 'zh-CN',
  })
  const page = await ctx.newPage()
  const faults = []
  const calls = []
  const tag = width + (readonly ? '-read' : '')
  async function snap(step) {
    if (capture) await page.locator('#toast').waitFor({ state: 'hidden' })
    const fits = await page.evaluate(() => {
      const targets = document.querySelectorAll(
        '#en-library, .en-tabs, .en-toolbar, .en-actions, dialog[open], .en-row, .en-footer, #en-square, .en-query, .en-pages, .en-public-list',
      )
      return (
        document.documentElement.scrollWidth <= innerWidth + 1 &&
        [...targets].every((e) => e.scrollWidth <= e.clientWidth + 1)
      )
    })
    assert.ok(fits, 'layout overflow at ' + step + ' ' + tag)
    if (capture)
      await page.screenshot({ path: path.join(capture, 'enrollment-' + step + '-' + tag + '.png') })
  }
  const dialog = page.locator('dialog[open]')
  const button = (text, scope = page) => scope.getByRole('button', { name: text, exact: true })
  const click = (text, scope) => button(text, scope).click()
  const row = (title) =>
    page.locator('.en-row').filter({ has: page.getByRole('heading', { name: title, exact: true }) })
  const wait = (label, scope = page) =>
    scope.getByText(label, { exact: true }).filter({ visible: true }).first().waitFor()
  const confirm = async (leave = false, local = false) => {
    await wait('核对操作', dialog)
    const count = calls.filter((c) => c === 'confirm').length
    const execute = button(leave ? '确认退出课程' : '确认执行一次', dialog)
    await execute.evaluate((b) => {
      b.click()
      b.click()
    })
    await wait(local ? '本机已核实' : '平台已核实', dialog)
    assert.equal(calls.filter((c) => c === 'confirm').length, count + 1)
    await click('完成', dialog)
    await page.locator('#en-library').waitFor()
  }
  const lines = createInterface({ input: proc.stdout })
  try {
    const [url] = await Promise.race([
      once(lines, 'line'),
      once(proc, 'exit').then(() => {
        throw new Error('Demo exited before startup')
      }),
    ])
    const host = new URL(url)
    assert.equal(host.hostname, '127.0.0.1')
    await ctx.route('**/*', (route) => {
      const request = route.request()
      const target = new URL(request.url())
      if (target.origin !== host.origin) {
        faults.push('external request blocked')
        return route.abort()
      }
      if (target.pathname.startsWith('/api/tool/')) {
        const tool = target.pathname.split('/').pop()
        calls.push(tool)
        if (
          tool.startsWith('prepare_course_') ||
          ['course_info', 'course_library', 'course_invitation', 'confirm', 'cancel'].includes(tool)
        ) {
          assert.equal(request.postDataJSON().account_id, 'primary')
        }
      }
      return route.continue()
    })
    page.setDefaultTimeout(7500)
    page.on('pageerror', (err) => faults.push(err.message))
    await page.goto(url)
    await wait('今日课表')
    await click('我的课程')
    // SYNTHETIC timing against the DEMO campus. Input may arrive as soon
    // as the rows are inserted, before the next animation frame.
    await page.evaluate(() => {
      const mounted = new MutationObserver(() => {
        const field = document.querySelector('#en-search')
        if (!field) return
        mounted.disconnect()
        field.value = '张老师'
        field.dispatchEvent(new Event('input', { bubbles: true }))
        window.initialMatches = document.querySelectorAll('#en-library .en-row:not([hidden])').length
        field.value = ''
        field.dispatchEvent(new Event('input', { bubbles: true }))
      })
      mounted.observe(document.body, { childList: true, subtree: true })
    })
    await click('课程管理', page.locator('main'))
    await wait('我的课程 6')
    assert.equal(await page.evaluate(() => window.initialMatches), 1)
    await snap('directory')
    await page.locator('#en-search').fill('张老师')
    assert.equal(await page.locator('.en-row:visible').count(), 1)
    await page.locator('#en-search').clear()
    await page.locator('#en-folder').selectOption('7')
    await row('大学英语').waitFor()
    assert.equal(await page.locator('.en-row:visible').count(), 1)
    await page.locator('#en-folder').selectOption('')
    await row('高等数学').click()
    await wait('教学班 23 · 陈老师 · 13:23', dialog)
    assert.equal(await button('退出课程', dialog).count(), 0)
    await click('关闭', dialog)
    await row('色彩与构成').click()
    await wait('教学班 21 · 林老师 · 11:21', dialog)
    await wait('6 / 10', dialog)
    await snap('detail')
    if (readonly) {
      assert.equal(await button('置顶课程', dialog).count(), 0)
      assert.equal(await button('邀请码加课').count(), 0)
      assert.equal(await button('管理文件夹').count(), 0)
      assert.equal(await button('本机归档', dialog).count(), 0)
      assert.equal(calls.filter((n) => n.startsWith('prepare_') || n === 'confirm').length, 0)
      await click('关闭', dialog)
    } else {
      await click('置顶课程', dialog)
      await confirm()
      await click('已置顶 1')
      assert.equal(await page.locator('.en-row:visible').count(), 1)
      await row('色彩与构成').click()
      await click('取消置顶', dialog)
      await confirm()
      await click('我的课程 6')
      await row('色彩与构成').click()
      await click('本机归档', dialog)
      await confirm(false, true)
      await click('本机归档 1')
      assert.equal(await page.locator('.en-row:visible').count(), 1)
      await click('我的课程')
      await page.locator('main .course').first().waitFor()
      assert.equal(await page.locator('main .course').count(), 5)
      await click('课程管理', page.locator('main'))
      await click('本机归档 1')
      await row('色彩与构成').click()
      await click('从归档恢复', dialog)
      await confirm(false, true)
      await click('管理文件夹')
      await click('新建文件夹', dialog)
      await page.locator('#en-folder-name').fill('设计与人文')
      await click('生成预览', dialog)
      await confirm()
      await row('现代文学选读').click()
      await click('移动到文件夹', dialog)
      await dialog.getByText('设计与人文', { exact: true }).click()
      await confirm()
      await wait('设计与人文', page.locator('.en-rows'))
      await click('管理文件夹')
      await dialog.getByText('设计与人文', { exact: true }).click()
      await page.locator('#en-folder-name').fill('主修课')
      await click('生成预览', dialog)
      await confirm()
      await wait('主修课', page.locator('.en-rows'))
      await click('邀请码加课')
      await snap('join')
      await page.locator('#en-code').fill('00000000')
      await click('核对课程', dialog)
      await wait('暂时无法预览', dialog)
      await click('重新填写', dialog)
      await page.locator('#en-code').fill('24681357')
      await click('核对课程', dialog)
      await wait('核对操作', dialog)
      assert.ok(!(await dialog.innerText()).includes('24681357'))
      await snap('preview')
      await click('放弃', dialog)
      await dialog.waitFor({ state: 'hidden' })
      assert.equal(await row('摄影基础').count(), 0)
      await click('邀请码加课')
      await page.locator('#en-code').fill('24681357')
      await click('核对课程', dialog)
      await confirm()
      await row('摄影基础').click()
      await click('退出课程', dialog)
      await wait('退出课程前请核对', dialog)
      assert.ok(await button('预览退课', dialog).isDisabled())
      await snap('loss')
      await page.locator('#en-loss').check()
      await click('预览退课', dialog)
      await confirm(true)
      await wait('我的课程 6')
      assert.equal(await row('摄影基础').count(), 0)
    }
    await click('课程广场', page.locator('main'))
    await wait('建筑里的几何')
    await snap('square')
    await page.locator('#en-category').selectOption('7261')
    await click('按分类浏览')
    await wait('建筑里的几何')
    await button('下一页').first().click()
    await wait('建筑里的几何 · 第一期')
    await button('上一页').first().click()
    await page.getByText('建筑里的几何', { exact: true }).click()
    await wait('播放介绍短片', dialog)
    await dialog.locator('summary').first().click()
    await wait('1.1 对称与秩序', dialog)
    await snap('public')
    await click('播放介绍短片', dialog)
    await page.waitForFunction(() => {
      const video = document.querySelector('video.en-film')
      return (
        video?.currentTime > 0 &&
        video.duration > 0 &&
        video.currentSrc.startsWith(location.origin + '/api/trailer/watch/')
      )
    })
    await snap('trailer')
    await click('返回课程详情', dialog)
    await page.locator('#en-terms').selectOption('61002')
    await wait('已结束 · 第1期 · 2026-03-01至2026-06-30', dialog)
    assert.equal(await button('播放介绍短片', dialog).count(), 0)
    await click('完成', dialog)
    await page.locator('#en-keyword').fill('建筑')
    await click('搜索', page.locator('#en-square'))
    await wait('建筑里的几何')
    await page.locator('#en-keyword').fill('无匹配结果')
    await click('搜索', page.locator('#en-square'))
    await wait('没有找到匹配的公开课程')
    await page.locator('#en-source').selectOption('english')
    await wait('输入英文单词搜索，例如 art。')
    await page.locator('#en-keyword').fill('art')
    await page.locator('#en-keyword').press('Enter')
    await wait('Geometry in Architecture')
    await page.locator('#en-source').selectOption('elective')
    await wait('艺术与生活')
    await page.locator('.en-public-card').first().click()
    await wait('超星选修课', dialog)
    await click('完成', dialog)
    await click('管理我的课程')
    await wait('我的课程 6')
    if (!readonly && width === 1280) {
      const out = await ctx.request.post(host.origin + '/api/tool/logout', {
        headers: { Authorization: 'Bearer ' + host.hash.slice(1) },
        data: { account_id: 'primary' },
      })
      assert.equal((await out.json()).ok, true)
      await page.reload()
      await click('课程广场')
      await wait('登录我的账号')
      await wait('建筑里的几何')
    }
    assert.deepEqual(faults, [])
    console.log(
      'PASS',
      tag,
      readonly
        ? 'read-only, public discovery and trailer'
        : 'folders, pin, archive, invitation, cancellation, withdrawal, public discovery and trailer',
    )
  } catch (e) {
    if (capture) await page.screenshot({ path: path.join(capture, 'enrollment-failure-' + tag + '.png') })
    console.error('Current page', (await page.locator('body').innerText()).slice(-420), faults)
    throw e
  } finally {
    await ctx.close()
    lines.close()
    if (proc.exitCode === null) {
      const end = once(proc, 'exit')
      proc.kill('SIGINT')
      await end
    }
    fs.rmSync(temp, { recursive: true, force: true })
  }
}
async function main() {
  if (capture) fs.mkdirSync(capture, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const width of [1280, 390, 320]) await run(browser, width)
    await run(browser, 390, true)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.stack.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
