// Local demo only. No external route, live upload, sign-in or recipient.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE
async function test(browser, width, height, create) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  let page
  try {
    const [url] = await once(lines, 'line')
    const errors = [],
      actions = []
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    page.setDefaultTimeout(6000)
    await page.route('**/*', (route) => {
      const requested = new URL(route.request().url())
      if (requested.origin !== new URL(url).origin) return route.abort()
      if (requested.pathname.startsWith('/api/tool/')) actions.push(requested.pathname.split('/').pop())
      return route.continue()
    })
    page.on('pageerror', (e) => errors.push(e.message))
    await page.goto(url)
    const dialog = page.locator('dialog[open]')
    const click = (s, scope = page) =>
      scope.getByRole('button', { name: s, exact: true }).filter({ visible: true }).first().click()
    const wait = (s, scope = page) =>
      scope.getByText(s, { exact: true }).filter({ visible: true }).first().waitFor()
    const check = async (name) => {
      assert(
        await page.evaluate(() =>
          [
            document.documentElement,
            ...document.querySelectorAll('dialog[open], dialog[open] .body, .cl-detail'),
          ].every((e) => e.scrollWidth <= e.clientWidth + 2),
        ),
        name + ' overflow',
      )
      if (shots) await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
    }
    const review = async (action) => {
      await click('确认' + action, dialog)
      await wait(action + ' · 已核实', dialog)
      await click('查看最新记录', dialog)
    }
    await wait('今日课表')
    await click('课堂')
    await wait('正在上课')
    await click('分组')
    await page.locator('.cl-item').filter({ hasText: '写生练习 · 自选分组' }).first().click()
    await wait('暂不可加入')
    await check('group-choices')
    if (create) {
      await page.locator('#group-create').fill('晨曦组')
      await click('核对新建分组')
      await review('新建分组')
      await wait('晨曦组')
      await wait('组长')
    } else {
      await click('加入')
      await review('加入小组')
      await wait('水彩组')
      await wait('组员')
    }
    const editor = page.locator('#group-text')
    await editor.fill('蓝色块')
    await click('保存本人草稿')
    await review('保存本人草稿')
    await wait('已载入本人未提交的草稿。修改前请核对内容。')
    assert.equal(await editor.inputValue(), '蓝色块')
    await editor.fill('蓝色块和橙色圆点')
    await click('保存本人草稿')
    assert.match(await dialog.innerText(), /本人原草稿/)
    await review('保存本人草稿')
    await wait('已载入本人未提交的草稿。修改前请核对内容。')
    assert.equal(await editor.inputValue(), '蓝色块和橙色圆点')
    const chooser = page.waitForEvent('filechooser')
    await click('选择文件')
    await (
      await chooser
    ).setFiles({
      name: '讲义.txt',
      mimeType: 'text/plain',
      buffer: width === 390 ? Buffer.alloc(8 * 1024 * 1024, 0x41) : Buffer.from('blue'),
    })
    await wait(width === 390 ? '讲义.txt · 8 MiB' : '讲义.txt · 1 KiB')
    await check('group-editor')
    await click('核对提交小组任务')
    assert.match(await dialog.innerText(), /讲义.txt/)
    await check('group-with-file')
    await click('返回修改', dialog)
    assert.equal(await editor.inputValue(), '蓝色块和橙色圆点')
    await click('核对提交小组任务')
    await review('提交小组任务')
    await wait('小组已有提交记录，修改前请先与组员核对。')
    assert.equal(actions.filter((x) => x === 'confirm').length, 4)
    assert.equal(actions.filter((x) => x === 'prepare_group_draft').length, 2)
    assert.equal(actions.filter((x) => x === 'prepare_group_submit').length, 2)
    assert.deepEqual(errors, [])
    console.log(
      width,
      create ? 'create' : 'join',
      'own draft twice, stage, review, return, verified file receipt',
    )
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'group-fail-' + width + '.png') })
    throw e
  } finally {
    if (page) await page.close()
    lines.close()
    proc.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
    args: ['--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1'],
  })
  try {
    for (const args of [
      [1280, 900, false],
      [390, 844, true],
      [340, 720, false],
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
