// Every test runs against one disposable --demo server. No real account, photo or profile service.
const assert = require('node:assert/strict')
const os = require('node:os')
const fs = require('node:fs')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const { chromium } = require('playwright-core')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const output = process.env.AXXT_UI_CAPTURE

async function test(browser, width, readonly = false) {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-profile-demo-'))
  const context = await browser.newContext({
    locale: 'zh-CN',
    viewport: { width, height: width > 720 ? 950 : 847 },
  })
  const page = await context.newPage()
  const proc = spawn(binary, ['ui', '--demo', '--print-url', ...(readonly ? ['--read-only'] : [])], {
    env: { ...process.env, AXXT_HOME: temp, AXXT_DOWNLOADS: path.join(temp, 'files'), TMPDIR: temp },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: proc.stdout })
  const tag = width + (readonly ? '-readonly' : '')
  const errors = []
  const calls = []
  const dialog = page.locator('dialog[open]')
  const click = (name, scope = page) => scope.getByRole('button', { name, exact: true }).click()
  const wait = (name, scope = page) =>
    scope.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
  const snap = async (label) => {
    if (output) await page.locator('#toast').waitFor({ state: 'hidden' })
    assert.ok(
      await page.evaluate(() => {
        const rows = [
          ...document.querySelectorAll('.pf-center,.pf-center .panel,.pf-heading,dialog[open],.pf-row'),
        ]
        return (
          document.documentElement.scrollWidth <= innerWidth + 1 &&
          rows.every((e) => e.scrollWidth <= e.clientWidth + 1)
        )
      }),
      'layout: ' + label + ' ' + tag,
    )
    if (output) await page.screenshot({ path: path.join(output, 'profile-' + label + '-' + tag + '.png') })
  }
  const verify = async (opened = false) => {
    await wait('核对操作', dialog)
    const before = calls.filter((x) => x === 'confirm').length
    await dialog.getByRole('button', { name: '确认执行一次' }).evaluate((b) => {
      b.click()
      b.click()
    })
    await wait(opened ? '模拟窗口已打开' : '平台已核实', dialog)
    assert.equal(calls.filter((x) => x === 'confirm').length, before + 1)
    await click('完成', dialog)
    await wait('学习通资料')
  }
  try {
    const [privateAddress] = await Promise.race([
      once(lines, 'line'),
      once(proc, 'exit').then(() => {
        throw new Error('demo exited')
      }),
    ])
    const host = new URL(privateAddress)
    assert.equal(host.hostname, '127.0.0.1')
    await context.route('**/*', async (route) => {
      const req = route.request(),
        target = new URL(req.url())
      if (target.origin !== host.origin) {
        errors.push('blocked nonlocal request')
        return route.abort()
      }
      if (target.pathname.startsWith('/api/tool/')) {
        const name = target.pathname.split('/').pop()
        calls.push(name)
        if (name.startsWith('profile') || name.startsWith('prepare_profile_') || name === 'confirm') {
          const payload = req.postDataJSON()
          assert.equal(payload.account_id, 'primary')
          assert.ok(!['uid', 'puid', 'password', 'phone', 'idcard'].some((key) => key in payload))
        }
      }
      return route.continue()
    })
    page.setDefaultTimeout(9000)
    page.on('pageerror', (e) => errors.push(e.message))
    await page.goto(privateAddress)
    await wait('今日课表')
    await page.locator(width <= 720 ? '.ac-mobile' : '.who').click()
    await click('个人资料')
    await wait('平台隐私设置')
    await wait('示例学院')
    await snap('center')
    assert.ok(
      !/IGNORED-DEMO-FIELD|NOT-RETURNED|\buid\b|\bpuid\b|access_token/i.test(
        await page.locator('.pf-center').innerText(),
      ),
    )
    await click('查看头像')
    await dialog.locator('img').waitFor()
    assert.equal(await dialog.locator('img').evaluate((img) => img.naturalWidth), 100)
    await click('完成', dialog)
    if (readonly) {
      for (const label of ['修改简介', '更换头像', '修改别名', '预览开启', '预览关闭', '打开官方账号管理'])
        assert.equal(await page.getByRole('button', { name: label, exact: true }).count(), 0)
      assert.ok(!calls.some((name) => name.startsWith('prepare_profile_')))
    } else {
      await click('修改别名')
      await page.locator('#pf-alias').fill('平板课堂')
      await click('保存本机别名', dialog)
      await wait('平板课堂', page.locator('.pf-center'))
      await wait('林澈', page.locator('.pf-heading'))
      await click('修改简介')
      await page.locator('#pf-bio').fill('note@example.invalid')
      await click('生成预览', dialog)
      await wait('请核对简介长度，移除敏感信息或链接。', dialog)
      assert.equal(calls.filter((name) => name === 'prepare_profile_bio').length, 0)
      await page.locator('#pf-bio').fill('手绘城市的光与影')
      await click('生成预览', dialog)
      await wait('手绘城市的光与影', dialog)
      await click('放弃', dialog)
      await dialog.waitFor({ state: 'hidden' })
      await click('修改简介')
      await page.locator('#pf-bio').fill('手绘城市的光与影')
      await click('生成预览', dialog)
      await verify()
      await wait('手绘城市的光与影')
      const switchRow = page.locator('.pf-row').filter({ hasText: '允许通过搜索找到我' })
      await click('预览关闭', switchRow)
      await snap('privacy')
      await verify()
      await wait('当前关闭', switchRow)
      await click('更换头像')
      const synthetic = await page.evaluate(() => {
        const canvas = document.createElement('canvas')
        canvas.width = 120
        canvas.height = 96
        const ctx = canvas.getContext('2d')
        ctx.fillStyle = '#d2e9ec'
        ctx.fillRect(0, 0, 120, 96)
        ctx.fillStyle = '#d3643c'
        ctx.beginPath()
        ctx.arc(60, 45, 25, 0, Math.PI * 2)
        ctx.fill()
        return canvas.toDataURL('image/png').split(',')[1]
      })
      await page
        .locator('#pf-image')
        .setInputFiles({
          name: 'practice.png',
          mimeType: 'image/png',
          buffer: Buffer.from(synthetic, 'base64'),
        })
      await click('暂存并预览', dialog)
      await wait('头像预览', dialog)
      assert.equal(await dialog.locator('img').evaluate((img) => img.naturalWidth), 72)
      await snap('crop')
      await verify()
      await click('查看头像')
      await dialog.locator('img').waitFor()
      assert.equal(await dialog.locator('img').evaluate((img) => img.naturalWidth), 96)
      await click('完成', dialog)
      await click('打开官方账号管理')
      await verify(true)
      await wait('官方窗口已打开')
      await click('关闭账号窗口')
      await click('确认关闭', dialog)
      await wait('打开官方账号管理')
      await click('返回账户')
      await wait('本机账号')
      await wait('平板课堂')
    }
    assert.deepEqual(errors, [])
    console.log(
      'PASS profile',
      tag,
      readonly ? 'read only' : 'alias, photo, bio, privacy, manual account window',
    )
  } catch (e) {
    if (output) await page.screenshot({ path: path.join(output, 'profile-error-' + tag + '.png') })
    console.error('Last demo UI', (await page.locator('body').innerText()).slice(-420), errors)
    throw e
  } finally {
    lines.close()
    await context.close()
    if (proc.exitCode === null) {
      const end = once(proc, 'exit')
      proc.kill('SIGTERM')
      await end
    }
    fs.rmSync(temp, { recursive: true, force: true })
  }
}
async function main() {
  if (output) fs.mkdirSync(output, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const width of [1280, 390, 320]) await test(browser, width)
    await test(browser, 390, true)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.stack.replace(/#[a-zA-Z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
