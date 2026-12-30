// Browser actions are restricted to a private local demo with synthetic coursework.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const assert = require('node:assert/strict')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function exercise(browser, width, readOnly = false) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url', ...(readOnly ? ['--read-only'] : [])], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: proc.stdout })
  let page
  try {
    const [url] = await once(lines, 'line')
    const host = new URL(url)
    assert.equal(host.hostname, '127.0.0.1')
    const faults = [],
      calls = []
    page = await browser.newPage({ viewport: { width, height: 860 }, locale: 'zh-CN' })
    page.on('pageerror', (e) => faults.push(e.message))
    await page.route('**/*', async (route) => {
      const u = new URL(route.request().url())
      if (u.origin !== host.origin) {
        faults.push('external request')
        return route.abort()
      }
      if (u.pathname.startsWith('/api/tool/')) {
        const tool = u.pathname.split('/').at(-1)
        calls.push(tool)
        if (tool.startsWith('prepare_') || tool === 'confirm') faults.push('platform action')
      }
      return route.continue()
    })
    page.setDefaultTimeout(6500)
    await page.goto(url)
    const dialog = page.locator('dialog[open]')
    const exact = (s, scope = page) => scope.getByText(s, { exact: true }).filter({ visible: true }).first()
    const button = (s, scope = page) =>
      scope.getByRole('button', { name: s, exact: true }).filter({ visible: true }).first()
    const click = (s, scope) => button(s, scope).click()
    const request = async (name, action) => {
      const response = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/tool/' + name)
      await action()
      const body = await (await response).json()
      assert.equal(body.ok, true)
      return body.data
    }
    const fits = async (name) => {
      assert(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            (!document.querySelector('dialog[open]') ||
              document.querySelector('dialog[open]').scrollWidth <=
                document.querySelector('dialog[open]').clientWidth + 1),
        ),
        name + ' overflow',
      )
      if (process.env.AXXT_REVIEW_CAPTURE)
        await page.screenshot({
          path: path.join(process.env.AXXT_REVIEW_CAPTURE, name + '-' + width + '.png'),
        })
    }
    const course = async () => {
      await click('我的课程')
      await page.locator('button.course').filter({ hasText: '色彩与构成' }).first().click()
    }
    const home = async () => {
      if (width <= 720) await click('更多')
      await click('错题本')
      await exact('本机复习').waitFor()
    }
    const change = async (action) => {
      await request('review_set', action)
      await exact('本机复习').waitFor()
    }
    if (readOnly) {
      await home()
      assert.equal(await button('新增本人题目').count(), 0)
      assert.equal(await button('复习到期题目').count(), 0)
      assert.deepEqual(faults, [])
      console.log('PASS', width, 'read-only')
      return
    }
    await course()
    await dialog.getByRole('button', { name: /作业成绩/ }).click()
    await dialog
      .getByRole('button', { name: /色彩观察记录/ })
      .first()
      .click()
    const save = () => click('加入本机错题本', dialog)
    const created = await request('review_add', save)
    assert.equal(created.added, true)
    assert.equal((await request('review_add', save)).added, false)
    await click('关闭', dialog)
    await page.locator('button.course').filter({ hasText: '色彩与构成' }).first().click()
    await dialog.getByRole('button', { name: /本机错题本/ }).click()
    await exact('本机复习').waitFor()
    await exact('哪种颜色通常偏暖？').waitFor()
    const start = calls.length
    await click('查看详情')
    await change(() => click('收藏', dialog))
    await click('查看详情')
    await click('分类与备注', dialog)
    await dialog.locator('#rv-edit-category').fill('视觉对比')
    await dialog.locator('#rv-edit-note').fill('<b>仅作笔记</b>')
    await change(() => click('保存分类与备注', dialog))
    await fits('review-set')
    await click('复习到期题目')
    await dialog.locator('#rv-answer').waitFor()
    assert(!(await dialog.innerText()).includes('仅作笔记'))
    assert(!(await dialog.innerText()).includes('温暖的视觉感受'))
    await dialog.locator('input[value=B]').check()
    await click('核对本题', dialog)
    await exact('与参考答案不一致，已安排 10 分钟后复习。').waitFor()
    await exact('<b>仅作笔记</b>', dialog).waitFor()
    assert.equal(await dialog.locator('.rv-field b').count(), 0)
    await fits('review-feedback')
    await click('完成练习', dialog)
    await click('重做不熟悉的题目', dialog)
    await dialog.locator('input[value=A]').check()
    await click('核对本题', dialog)
    await exact('与参考答案一致。').waitFor()
    await click('记住了', dialog)
    await change(() => click('返回错题本', dialog))
    assert.equal(await button('复习到期题目').count(), 0)
    await click('新增本人题目')
    await dialog.locator('#rv-type').selectOption('text')
    await dialog.locator('#rv-stem').fill('描述暮色')
    await change(() => click('保存本人题目', dialog))
    await click('复习到期题目')
    await dialog.locator('#rv-answer textarea').fill('远处的天色逐渐变深。')
    await click('核对本题', dialog)
    await exact('没有明确参考答案，请自行回顾。', dialog).waitFor()
    await click('很熟悉', dialog)
    await change(() => click('返回错题本', dialog))
    await change(() => page.locator('#rv-category-filter').selectOption('视觉对比'))
    await click('查看详情')
    await change(() => click('移到回收站', dialog))
    await change(() => page.locator('#rv-filter').selectOption('trash'))
    await click('查看详情')
    await change(() => click('还原题目', dialog))
    assert(
      calls.slice(start).every((tool) => tool.startsWith('review_')),
      'unexpected remote read',
    )
    await change(() => click('重置'))
    await click('从课程选错题')
    await dialog.getByRole('button', { name: /色彩与构成/ }).click()
    await request('review_add', save)
    await exact('已加入本机错题本').waitFor()
    await change(() => click('关闭', dialog))
    await exact('蓝色通常属于冷色。').waitFor()
    assert.deepEqual(faults, [])
    console.log(
      'PASS',
      width,
      'collection, annotations, local-only practice, retry, self-rating, course filter, trash and restore',
    )
  } finally {
    await page?.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function main() {
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    await exercise(browser, 390, true)
    for (const width of [1280, 390, 340]) await exercise(browser, width)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[\w-]{32,}/g, '#…'))
  process.exitCode = 1
})
