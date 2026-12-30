// The harness starts an isolated demo only. No command accepts credentials or a remote URL.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')

const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE
async function run(browser, width, height, readonly = false) {
  const child = spawn(binary, ['ui', '--demo', '--print-url', ...(readonly ? ['--read-only'] : [])], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: child.stdout })
  let page
  try {
    const [addr] = await once(lines, 'line')
    const origin = new URL(addr).origin
    assert.equal(new URL(addr).hostname, '127.0.0.1')
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    const errors = [],
      outside = [],
      calls = []
    page.on('pageerror', (e) => errors.push(e.message))
    await page.route('**/*', (r) => {
      const u = new URL(r.request().url())
      if (u.origin !== origin) {
        outside.push(u.hostname)
        return r.abort()
      }
      if (u.pathname.startsWith('/api/tool/')) calls.push(u.pathname.split('/').at(-1))
      return r.continue()
    })
    page.setDefaultTimeout(6500)
    const button = (name, root = page) =>
      root.getByRole('button', { name, exact: true }).filter({ visible: true }).first()
    const click = (name) => button(name).click()
    const sheet = page.locator('dialog[open]')
    const confirm = (name) => button(name, sheet).click()
    const files = page.locator('.cloud-list')
    const row = (name) => files.locator('.cloud-filename').filter({ hasText: name }).first()
    const choose = (name) => row(name).click()
    const wait = async (name) =>
      page.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
    const nameField = page.locator('#cloud-name')
    const check = async (name) => {
      assert.ok(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            [...document.querySelectorAll('dialog[open],.cloud-view')].every(
              (c) => c.scrollWidth <= c.clientWidth + 1,
            ),
        ),
        name + ' overflow',
      )
      if (shots && !readonly)
        await page.screenshot({ path: path.join(shots, 'cloud-' + name + '-' + width + '.png') })
    }
    async function finish(op) {
      await confirm('确认' + op)
      await sheet.waitFor({ state: 'hidden' })
      await files.waitFor()
    }
    await page.goto(addr)
    await page.locator('#content').waitFor()
    if (await button('更多').isVisible()) await click('更多')
    else await click('文件')
    await click('个人云盘')
    await row('练习.txt').waitFor()
    await check('drive')
    await click('查看容量')
    await sheet.getByText(/共 1 GB/).waitFor()
    assert.ok((await sheet.innerText()).includes('共 1 GB'))
    await confirm('完成')
    await page.getByRole('searchbox', { name: '搜索云盘' }).fill('练习')
    await page.getByRole('searchbox', { name: '搜索云盘' }).press('Enter')
    await row('色彩练习.txt').waitFor()
    assert.equal(await files.locator('.cloud-entry').count(), 2)
    await click('清除搜索')
    await choose('课程笔记')
    await row('复习提纲').waitFor()
    await check('folder')
    await page.locator('.cloud-trail').getByRole('button', { name: '个人云盘' }).click()
    await row('现场.jpg').waitFor()
    if (readonly) {
      assert.equal(await button('上传文件').count(), 0)
      assert.equal(await button('新建文件夹').count(), 0)
      await choose('练习.txt')
      assert.equal(await sheet.locator('.cloud-actions button').count(), 0)
      assert.ok(!calls.some((s) => s.startsWith('prepare_') || s === 'confirm'))
    } else {
      await choose('练习.txt')
      await confirm('下载到离线资料')
      await sheet.getByText('已保存到离线资料。', { exact: true }).waitFor()
      await confirm('关闭')
      await click('新建文件夹')
      await nameField.fill('设计项目')
      await confirm('预览新建文件夹')
      await check('preview')
      await finish('新建文件夹')
      await row('设计项目').waitFor()
      await click('上传文件')
      const selecting = page.waitForEvent('filechooser')
      await confirm('从设备选择')
      const choice = await selecting
      await choice.setFiles({
        name: '色彩方案.txt',
        mimeType: 'text/plain',
        buffer: Buffer.from('offline file by synthetic learner'),
      })
      await button('确认上传到云盘', sheet).waitFor()
      await check('upload')
      await finish('上传到云盘')
      await choose('色彩方案.txt')
      await confirm('重命名')
      await nameField.fill('蓝调方案.txt')
      await confirm('预览重命名')
      await finish('重命名')
      await choose('蓝调方案.txt')
      await confirm('置顶')
      await finish('置顶')
      await wait('置顶')
      await choose('蓝调方案.txt')
      await check('tools')
      await confirm('移动到')
      await sheet.getByText('设计项目', { exact: true }).click()
      await button('移到这里', sheet).waitFor()
      await check('move')
      await confirm('移到这里')
      await finish('移动')
      await choose('蓝调方案.txt')
      await confirm('公开分享一天')
      await nameField.fill('错误名称')
      await confirm('预览公开分享一天')
      await wait('请输入完整文件名及扩展名。')
      assert.ok(!calls.includes('prepare_drive_share'))
      await nameField.fill('蓝调方案.txt')
      await confirm('预览公开分享一天')
      await confirm('确认公开分享一天')
      await wait('已生成一天期公开链接')
      assert.ok((await page.locator('.cloud-url').inputValue()).includes('/share/info/offline-demo-'))
      assert.equal(await sheet.locator('a').count(), 0)
      await confirm('完成')
      await choose('蓝调方案.txt')
      await confirm('存为待交文件')
      await wait('已存为待交文件')
      await confirm('完成')
      await choose('蓝调方案.txt')
      await confirm('移入回收站')
      await confirm('取消预览')
      await sheet.waitFor({ state: 'hidden' })
      await choose('蓝调方案.txt')
      await confirm('移入回收站')
      await finish('移入回收站')
      await wait('这个文件夹还没有内容')
      await click('回收站')
      await row('蓝调方案.txt').waitFor()
      await check('trash')
      await choose('蓝调方案.txt')
      await confirm('还原到原目录')
      await finish('还原')
      await choose('蓝调方案.txt')
      await confirm('移入回收站')
      await finish('移入回收站')
      await click('回收站')
      await choose('蓝调方案.txt')
      await confirm('永久删除')
      await nameField.fill('蓝调方案.txt')
      await confirm('预览永久删除')
      await finish('永久删除')
      await wait('回收站为空')
      assert.equal(calls.filter((s) => s === 'confirm').length, 10)
      assert.equal(calls.filter((s) => s === 'cancel').length, 1)
    }
    assert.deepEqual(outside, [])
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      readonly
        ? 'read-only'
        : 'quota, download, new folder, search, upload, rename, pin, move, share, stage, cancel, trash, restore, purge',
    )
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'fail-' + width + '.png') })
    throw e
  } finally {
    if (page) await page.close()
    lines.close()
    child.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
    args: ['--use-mock-keychain', '--password-store=basic', '--disable-background-networking'],
  })
  try {
    for (const [width, height] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await run(browser, width, height)
    await run(browser, 390, 844, true)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
