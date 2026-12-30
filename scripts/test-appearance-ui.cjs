// Only a disposable, offline demo host. No real account, OS appearance changes,
// permission prompts or remote sites. Browser media queries are emulated per context.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE

function inspect() {
  const issues = []
  const body = document.querySelector('dialog[open]') || document.body
  const visible = (el) =>
    el.getClientRects().length &&
    getComputedStyle(el).visibility === 'visible' &&
    !el.closest('.ac-sr,[hidden],.ap-skip')
  const tag = (el) =>
    el.tagName + '.' + String(el.className).slice(0, 40) + ' ' + (el.textContent || '').trim().slice(0, 14)
  if (document.documentElement.scrollWidth > innerWidth + 1)
    issues.push('document overflow ' + document.documentElement.scrollWidth)
  for (const node of body.querySelectorAll(
    'header,footer,.panel,.row,.navbtn,.im-shell,.hint,.ap-options,.ap-caption,button,legend,h1,h2,h3,label,dialog[open],.cl-tabs,.ac-controls,fieldset,.pl-menu,.nt-board',
  )) {
    if (!visible(node) || node.closest('.trunc,.of-reader')) continue
    if (
      node.clientWidth > 0 &&
      node.scrollWidth > node.clientWidth + 2 &&
      !['auto', 'scroll'].includes(getComputedStyle(node).overflowX)
    ) {
      issues.push('overflow ' + tag(node) + ' ' + node.scrollWidth + '/' + node.clientWidth)
    }
  }
  const rgb = (str) => str.match(/[\d.]+/g)?.map(Number)
  const luminance = ([r, g, b]) =>
    [r, g, b]
      .map((n) => n / 255)
      .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
      .reduce((acc, c, i) => acc + c * [0.2126, 0.7152, 0.0722][i], 0)
  const behind = (el) => {
    let surface = [0, 0, 0],
      weight = 1
    for (let node = el; node; node = node.parentElement) {
      const css = getComputedStyle(node)
      if (css.backgroundImage !== 'none' || Number(css.opacity) !== 1) return null
      const color = rgb(css.backgroundColor)
      if (!color || color.length < 3) return null
      const a = color[3] ?? 1
      surface = surface.map((c, i) => c + weight * a * color[i])
      weight *= 1 - a
      if (!weight) return surface
    }
    return null
  }
  const seen = new Set()
  for (const el of body.querySelectorAll(
    'h1,h2,h3,p,small,strong,span,button,label,summary,legend,dd,dt,code,pre,a,input,textarea,select',
  )) {
    if (
      !visible(el) ||
      el.matches(':disabled,input[type=radio],input[type=checkbox]') ||
      el.closest('button[disabled],.ac-sr,.hero,.ap-mini')
    )
      continue
    if (
      !el.matches('input,textarea,select') &&
      ![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())
    )
      continue
    const bg = behind(el),
      css = getComputedStyle(el)
    if (!bg) continue
    const dark = luminance(bg),
      ink = luminance(rgb(css.color))
    const ratio = (Math.max(dark, ink) + 0.05) / (Math.min(dark, ink) + 0.05)
    const large =
      parseFloat(css.fontSize) >= 24 || (parseFloat(css.fontSize) >= 18.66 && parseInt(css.fontWeight) >= 700)
    const id = [css.color, bg.join()].join(' / ')
    if (ratio < (large ? 3 : 4.5) - 0.01 && !seen.has(id)) {
      issues.push('contrast ' + tag(el) + ' ' + ratio.toFixed(2) + ' ' + id)
      seen.add(id)
    }
  }
  return issues
}

async function check(browser, width, height, readOnly = false) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url', ...(readOnly ? ['--read-only'] : [])], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: proc.stdout })
  const address = once(lines, 'line')
  const context = await browser.newContext({
    viewport: { width, height },
    hasTouch: width <= 720,
    colorScheme: 'light',
    locale: 'zh-CN',
    reducedMotion: 'no-preference',
  })
  const page = await context.newPage()
  const errors = []
  const calls = []
  const report = []
  let failSave = false
  const mobile = width <= 720
  const tag = width + (readOnly ? '-browser' : '')
  const click = (text, scope = page) => scope.getByRole('button', { name: text, exact: true }).click()
  const wait = (text) => page.getByText(text, { exact: true }).filter({ visible: true }).first().waitFor()
  const sheet = page.locator('dialog[open]')
  const settings = page.locator('#ap-settings')
  const verify = async (name) => {
    if (name.startsWith('settings')) await page.evaluate(() => window.scrollTo(0, 0))
    await page.evaluate(() =>
      Promise.allSettled(
        document
          .getAnimations()
          .filter((v) => v instanceof CSSTransition)
          .map((v) => v.finished),
      ),
    )
    const faults = await page.evaluate(inspect)
    if (faults.length) report.push([name, faults])
    if (shots)
      await page.screenshot({
        path: path.join(shots, name + '-' + tag + '.png'),
        fullPage: !mobile && name.startsWith('settings'),
      })
  }
  const route = async (name) => {
    if (mobile && !['今天', '课堂', '作业', '我的课程'].includes(name)) {
      await click('更多')
      await click(name, sheet)
    } else await click(name, mobile ? page.locator('.mobile-nav') : page.locator('.nav-sections'))
    await page.locator('#content:not(:has(.loading))').waitFor()
    await page.locator('.bar h1').filter({ hasText: name }).waitFor()
  }
  const option = (text) => settings.getByRole('radio', { name: text, exact: true })
  const toggle = (text) => settings.getByRole('checkbox', { name: text, exact: true })
  const on = async (k, v) =>
    page.waitForFunction(([key, wanted]) => document.documentElement.dataset[key] === wanted, [k, v])
  try {
    const [url] = await address
    const server = new URL(url)
    assert.equal(server.hostname, '127.0.0.1')
    page.setDefaultTimeout(7500)
    page.on('pageerror', (e) => errors.push(e.message))
    await page.route('**/*', (r) => {
      const u = new URL(r.request().url())
      if (u.origin !== server.origin) {
        errors.push('external request')
        return r.abort()
      }
      if (u.pathname === '/api/appearance') calls.push(r.request().method())
      if (failSave && u.pathname === '/api/appearance' && r.request().method() === 'POST') {
        failSave = false
        return r.fulfill({
          json: { ok: false, error: { code: 'IO_ERROR', message: '模拟本地偏好保存失败' } },
        })
      }
      return r.continue()
    })
    await page.goto(url)
    page.on('dialog', async (d) => {
      errors.push('Unexpected native dialog')
      await d.dismiss()
    })
    await wait('今日课表')
    await on('axTheme', 'light')
    await page.evaluate(() => localStorage.setItem('test-sentinel', 'keep'))
    await page.keyboard.press('Tab')
    assert.equal(await page.evaluate(() => document.activeElement.textContent.trim()), '跳到主要内容')
    await page.keyboard.press('Enter')
    assert.equal(await page.evaluate(() => document.activeElement.id), 'content')
    await verify('light-home')
    if (!readOnly && (width === 1280 || width === 340)) {
      for (const [label, key] of [
        ['课堂', 'classroom'],
        ['我的课程', 'courses'],
        ['日程与课表', 'schedule'],
        ['消息', 'messages'],
        ['笔记与收藏', 'notes'],
      ]) {
        await route(label)
        await verify('light-' + key)
      }
    }
    await route('外观与阅读')
    await settings.waitFor()
    await verify('settings-default')
    await page.emulateMedia({ colorScheme: 'dark' })
    await on('axTheme', 'dark')
    await option('跟随系统').focus()
    await page.keyboard.press('ArrowRight')
    await on('axTheme', 'light')
    await page.keyboard.press('ArrowRight')
    await on('axTheme', 'dark')
    await page.emulateMedia({ colorScheme: 'light' })
    assert.equal(await option('深色').isChecked(), true)
    await option('较大').check()
    await option('舒展').check()
    await verify('settings-large')
    if (mobile) await settings.locator('.ap-size label').filter({ hasText: '特大' }).tap()
    else await option('特大').check()
    await option('宽松').check()
    if (mobile) await settings.locator('.ap-toggle').first().tap()
    else await toggle('放大点击区域').check()
    await toggle('减少动效').focus()
    await page.keyboard.press('Space')
    await on('axMotion', 'reduced')
    assert.equal(
      await page.evaluate(() => {
        const el = document.createElement('div')
        el.className = 'loading'
        document.body.append(el)
        const animation = getComputedStyle(el, '::before').animationName
        el.remove()
        return animation
      }),
      'none',
    )
    await wait(readOnly ? '已保存到此浏览器。' : '已保存到此设备。')
    const reading = await page
      .locator('.ap-paper p')
      .evaluate((el) => [
        parseFloat(getComputedStyle(el).fontSize),
        parseFloat(getComputedStyle(el).lineHeight),
      ])
    assert.ok(reading[0] >= 18 && reading[1] / reading[0] >= 2.1, 'sample typography')
    assert.equal(
      await page
        .locator('.btn-outline')
        .first()
        .evaluate((el) => getComputedStyle(el).transitionDuration),
      '0s',
    )
    await verify('settings-expanded')
    const surfaces = await page.evaluate(() => {
      const colors = []
      for (const style of ['hint', 'hint info', 'hint error', 'pill neutral', 'pill good', 'pill warn']) {
        const node = document.createElement('span')
        node.className = style
        document.body.append(node)
        colors.push(getComputedStyle(node).backgroundColor)
        node.remove()
      }
      return colors
    })
    assert.equal(new Set(surfaces.slice(0, 3)).size, 3, 'all hint states must remain distinct')
    assert.equal(new Set(surfaces.slice(3)).size, 3, 'all badge states must remain distinct')
    await page.locator('.ap-storage').scrollIntoViewIfNeeded()
    await verify('preferences')
    for (const selector of ['.ap-toggle', '.ap-choice', '.ap-reset .btn-outline', '.bar button:visible']) {
      const sizes = await page
        .locator(selector)
        .evaluateAll((els) => els.map((el) => el.getBoundingClientRect().height))
      assert.ok(
        sizes.every((n) => n >= 44),
        selector + ' too small',
      )
    }
    await page.reload()
    await wait('今日课表')
    await on('axTheme', 'dark')
    await on('axSize', 'xlarge')
    await on('axMotion', 'reduced')
    await on('axTouch', 'large')
    await verify('home')
    await route('我的课程')
    await verify('courses')
    await route('课堂')
    await wait('正在上课')
    await verify('classroom')
    await page.locator('.cl-item').filter({ hasText: '校园一角 · 合作海报' }).first().click()
    await wait('蓝调组')
    await verify('group')
    if (!readOnly) {
      await page.locator('#group-text').fill('深色阅读测试。')
      await click('核对提交小组任务')
      await sheet.getByRole('button', { name: '确认提交小组任务' }).waitFor()
      await verify('review')
      await click('返回修改', sheet)
      await click('课堂活动')
      await click('放弃修改', sheet)
      await wait('正在上课')
    }
    await route('日程与课表')
    await verify('schedule')
    await route('作业')
    await verify('work')
    await route('消息')
    await wait('色彩与构成 · 课堂群')
    await verify('messages')
    await page.locator('.im-line').filter({ hasText: '色彩与构成 · 课堂群' }).first().click()
    await wait('参考色板.png')
    await verify('chat')
    await route('笔记与收藏')
    await verify('notes')
    for (const [label, key] of [
      ['考试', 'exam'],
      ['通知', 'notices'],
      ['我的学情', 'insights'],
      ['文件', 'files'],
      ['图书馆', 'library'],
      ['直播与回放', 'live'],
      ['课程讨论区', 'forum'],
      ['学习小组', 'community'],
      ['错题本', 'review-book'],
      ['批量操作', 'batch'],
      ['工具箱', 'tools'],
    ]) {
      await route(label)
      await verify(key)
    }
    await page.locator('.bar .search').click()
    await sheet.locator('.app-search').waitFor()
    await verify('search-dialog')
    await page.keyboard.press('Escape')
    if (mobile) {
      await click('更多')
      await verify('more')
      await page.keyboard.press('Escape')
    }
    await page.locator(mobile ? '.ac-mobile' : '.who').click()
    await wait('本机账号')
    await verify('account')
    await click('个人资料')
    await wait('学习通资料')
    await verify('profile')
    await click('返回账户')
    await wait('本机账号')
    const user = page.locator('.ac-row').filter({ hasText: '沈遥' })
    await Promise.all([page.waitForEvent('load'), click(readOnly ? '仅本页查看' : '切换', user)])
    await wait('本机账号')
    assert.equal(await page.locator('.ac-here h3').innerText(), '沈遥')
    await on('axTheme', 'dark')
    await route('外观与阅读')
    await settings.waitFor()
    assert.equal(await option('特大').isChecked(), true)
    await click('恢复默认')
    await wait('已恢复默认并清除外观偏好。')
    await on('axTheme', 'light')
    await on('axMotion', 'normal')
    await on('axSize', 'standard')
    await on('axTouch', 'standard')
    await on('axSpacing', 'standard')
    if (readOnly) {
      await page.evaluate(() =>
        localStorage.setItem('axxt.appearance.v1', '{"size":"unexpected","extra":true}'),
      )
      await page.reload()
      await wait('今日课表')
      await route('外观与阅读')
      await on('axSize', 'standard')
      await click('恢复默认')
      await wait('已恢复默认并清除外观偏好。')
    } else if (width === 1280) {
      failSave = true
      await option('较大').check()
      await wait('当前显示已调整，但偏好未保存，请重试。')
      await on('axSize', 'large')
      await click('恢复默认')
      await wait('已恢复默认并清除外观偏好。')
    }
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' })
    await on('axTheme', 'dark')
    await on('axMotion', 'reduced')
    await verify('settings-system')
    assert.equal(await page.evaluate(() => localStorage.getItem('test-sentinel')), 'keep')
    assert.equal(await page.evaluate(() => localStorage.getItem('axxt.appearance.v1')), null)
    assert.equal(await page.evaluate(() => Boolean(sessionStorage.getItem('axxt_key'))), true)
    assert.equal(calls.length === 0, readOnly)
    assert.deepEqual(errors, [])
    assert.deepEqual(report, [], 'Unexpected contrast or clipping at ' + tag)
    console.log(
      'PASS',
      tag,
      'keyboard, system preference updates, type size, spacing, motion, navigation, switch, clear',
    )
  } catch (e) {
    if (report.length) console.log('ISSUES', tag, JSON.stringify(report))
    if (shots) await page.screenshot({ path: path.join(shots, 'fail-' + tag + '.png') })
    throw e
  } finally {
    await context.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const [w, h, ro] of [
      [1280, 900],
      [390, 844],
      [340, 720],
      [768, 960],
      [390, 844, true],
    ])
      await check(browser, w, h, ro)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.stack.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
