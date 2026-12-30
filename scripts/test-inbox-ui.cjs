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

    const list = page.locator('#ib-result')
    const row = (name) => list.getByText(name, { exact: true })
    const wait = async (name) =>
      page.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
    const inspect = async (name) => {
      assert.ok(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            [...document.querySelectorAll('dialog[open],.ib-panel')].every(
              (c) => c.scrollWidth <= c.clientWidth + 1,
            ),
        ),
        name + ' overflow',
      )
      if (shots && name === 'list') await page.locator('#toast').waitFor({ state: 'hidden', timeout: 7500 })
      if (shots && !readonly)
        await page.screenshot({ path: path.join(shots, 'inbox-' + name + '-' + width + '.png') })
    }
    const inbox = async () => {
      if (await button('更多').isVisible()) await click('更多')
      await click('文件')
      await list.waitFor()
    }
    const create = async (name, text) => {
      await click('新建文本')
      await sheet.locator('#ib-create-name').fill(name)
      await sheet.locator('#ib-create-body').fill(text)
      await confirm('保存到待交文件')
      await sheet.waitFor({ state: 'hidden' })
      await row(name).waitFor()
    }
    const remove = async (name) => {
      await row(name).click()
      await confirm('删除副本')
      await button('确认删除副本', sheet).waitFor()
      await confirm('确认删除副本')
      await sheet.waitFor({ state: 'hidden' })
      await list.waitFor()
      assert.equal(await row(name).count(), 0)
    }
    await page.goto(addr)
    await page.locator('#content').waitFor()
    await inbox()
    await wait('待交文件')
    if (readonly) {
      for (const name of ['添加文件', '新建文本', '拍照或选图']) assert.equal(await button(name).count(), 0)
    } else {
      const file = '第二周作业.md'
      const raw =
        '# 第二周作业\n\n**本地预览**\n<img src="https://example.invalid/x" onerror="window.injected=1">'
      await create(file, raw)
      await row(file).click()
      await sheet.locator('.ib-text').waitFor()
      assert.equal(await sheet.locator('.ib-text').textContent(), raw)
      assert.equal(await sheet.locator('.ib-text img').count(), 0)
      assert.equal(await page.evaluate(() => window.injected), undefined)
      await inspect('text')
      await confirm('重命名')
      await sheet.locator('#ib-new-name').fill('新作业.md')
      await confirm('确认改名')
      await row('新作业.md').waitFor()
      assert.equal(await row(file).count(), 0)
      await row('新作业.md').click()
      await confirm('复制到离线资料')
      await wait('已复制到离线资料')
      await confirm('完成')
      const choosing = page.waitForEvent('filechooser')
      await click('添加文件')
      const mainChoice = await choosing
      assert.equal(mainChoice.isMultiple(), false)
      await mainChoice.setFiles({
        name: '清单.csv',
        mimeType: 'text/csv',
        buffer: Buffer.from('名称,数量\n文档,2'),
      })
      await row('清单.csv').waitFor()
      const chooseImage = page.waitForEvent('filechooser')
      await click('拍照或选图')
      const imagePicker = await chooseImage
      assert.equal(await imagePicker.element().getAttribute('accept'), 'image/png,image/jpeg')
      const png = await page.evaluate(() => {
        const canvas = document.createElement('canvas')
        canvas.width = 168
        canvas.height = 96
        const g = canvas.getContext('2d')
        g.fillStyle = '#4579d0'
        g.fillRect(0, 0, 84, 96)
        g.fillStyle = '#fbd37a'
        g.fillRect(84, 0, 84, 96)
        return canvas.toDataURL('image/png').split(',')[1]
      })
      await imagePicker.setFiles({
        name: '色卡.png',
        mimeType: 'image/png',
        buffer: Buffer.from(png, 'base64'),
      })
      const preview = sheet.locator('img.ib-image')
      await preview.waitFor()
      assert.equal(
        await preview.evaluate(async (e) => {
          await e.decode()
          return e.naturalWidth
        }),
        168,
      )
      assert.ok((await preview.getAttribute('src')).startsWith('data:image/png;base64,'))
      await inspect('image')
      await confirm('关闭')
      await inspect('list')
      const search = page.locator('#ib-query')
      await search.fill('清单')
      await search.press('Enter')
      await list.getByText('1 项', { exact: true }).waitFor()
      assert.equal(await row('新作业.md').count(), 0)
      await search.fill('')
      await search.press('Enter')
      await row('新作业.md').waitFor()
      await row('新作业.md').click()
      await confirm('上传到云盘')
      await confirm('预览上传到这里')
      await button('确认执行一次', sheet).waitFor()
      assert.ok((await sheet.innerText()).includes('新作业.md'))
      await confirm('放弃')
      assert.ok(!calls.includes('confirm'))
      await row('新作业.md').click()
      await confirm('删除副本')
      await button('确认删除副本', sheet).waitFor()
      await inspect('delete')
      await confirm('取消')
      await sheet.waitFor({ state: 'hidden' })
      await remove('新作业.md')
      await remove('色卡.png')
      await remove('清单.csv')
      await wait('暂时没有文件')
      const big = '作答'.repeat(4200)
      await create('分页.txt', big)
      await row('分页.txt').click()
      await confirm('下一页')
      await wait('第 2 页')
      await confirm('上一页')
      await wait('第 1 页')
      await confirm('关闭')
      await remove('分页.txt')
      assert.ok(calls.includes('inbox_image'))
      assert.ok(calls.includes('inbox_rename'))
      assert.ok(calls.includes('inbox_to_offline'))
      if (width === 390) {
        const account = () =>
          page
            .getByRole('button', { name: /管理账户/ })
            .filter({ visible: true })
            .first()
            .click()
        const entry = (name) => page.locator('.ac-row').filter({ hasText: name })
        const active = (name) => page.locator('.ac-row.ac-here').filter({ hasText: name })
        await account()
        await button('切换', entry('沈遥')).click()
        await active('沈遥').waitFor()
        await inbox()
        await create('退出后可清理.txt', '仅本机示例')
        await account()
        await active('沈遥').locator('.ac-manage').click()
        await confirm('退出登录')
        await confirm('确认退出')
        await button('模拟登录', active('沈遥')).waitFor()
        await inbox()
        await row('退出后可清理.txt').click()
        await sheet.locator('.ib-text').waitFor()
        assert.equal(await button('复制到离线资料', sheet).count(), 0)
        assert.equal(await button('上传到云盘', sheet).count(), 0)
        await inspect('signed-out')
        await confirm('关闭')
        await remove('退出后可清理.txt')
        await account()
        await button('切换', entry('林澈')).click()
        await active('林澈').waitFor()
        await entry('沈遥').locator('.ac-manage').click()
        await confirm('移除账号')
        await confirm('确认移除')
        await entry('沈遥').waitFor({ state: 'hidden' })
        await active('林澈').waitFor()
        assert.equal(await page.locator('.ac-row').count(), 1)
        assert.ok(calls.includes('account_remove'))
        console.log('PASS signed-out profile cleanup and account removal')
      }
    }
    assert.deepEqual(outside, [])
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      readonly
        ? 'read-only'
        : 'create, safe Markdown, rename, copy, file and photo, image, search, cloud cancel, protected removal, UTF-8 pages',
    )
  } catch (e) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'inbox-fail-' + width + '.png') })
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
