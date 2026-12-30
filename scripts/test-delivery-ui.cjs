// The host is the synthetic campus. The unlogged companion has its own fresh home
// and download directory. No page or service may contact an external origin.
const { chromium } = require('playwright-core')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { createHash } = require('node:crypto')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const binary = path.resolve(
  process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt'),
)
const shots = process.env.AXXT_UI_CAPTURE
const button = (page, name) => page.getByRole('button', { name, exact: true }).filter({ visible: true }).first()
const press = (page, name) => button(page, name).click()
const dialog = (page, name) => page.locator('dialog[open]').getByRole('button', { name, exact: true }).click()
const handoff = (page, label) => page.locator('.dl-list .lineitem').filter({ hasText: label }).first()

async function test(browser, width) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-deliver-'))
  const services = [],
    pages = [],
    errors = []
  async function setup(demo) {
    const dir = path.join(tmp, demo ? 'host' : 'peer')
    fs.mkdirSync(dir, { mode: 0o700 })
    const env = {
      ...process.env,
      HOME: dir,
      TMPDIR: dir,
      TMP: dir,
      TEMP: dir,
      AXXT_HOME: path.join(dir, 'account'),
      AXXT_DOWNLOADS: path.join(dir, 'downloads'),
    }
    delete env.AXXT_KEY_FILE
    delete env.AXXT_PUBLIC_ORIGIN
    const proc = spawn(binary, ['ui', '--print-url', ...(demo ? ['--demo', '--lan', '127.0.0.1:0'] : [])], {
      cwd: dir,
      env,
      stdio: ['ignore', 'pipe', 'inherit'],
    })
    const lines = createInterface({ input: proc.stdout })
    services.push({ proc, lines })
    const [raw] = await once(lines, 'line')
    const url = new URL(raw)
    assert.equal(url.hostname, '127.0.0.1')
    const headers = { Authorization: 'Bearer ' + url.hash.slice(1), 'X-Axxt-Account': 'primary' }
    const page = await browser.newPage({
      viewport: demo ? { width: 1280, height: 910 } : { width, height: 820 },
      locale: 'zh-CN',
      acceptDownloads: true,
    })
    pages.push(page)
    page.setDefaultTimeout(8000)
    page.on('pageerror', (e) => errors.push(e.message))
    await page.route('**/*', (route) => {
      const u = new URL(route.request().url())
      if (u.origin === url.origin || ['blob:', 'data:'].includes(u.protocol)) return route.continue()
      errors.push('external ' + u.origin)
      return route.abort()
    })
    const info = await (await page.request.get(url.origin + '/api/info', { headers })).json()
    assert.equal(info.data.demo, demo)
    assert.equal(info.data.local, true)
    assert.equal(info.data.status.data.stored_session, demo)
    if (!demo) assert.equal(info.data.remote, null)
    const tool = async (name, data = {}) => {
      assert.ok(demo)
      const out = await (await page.request.post(url.origin + '/api/tool/' + name, { headers, data })).json()
      assert.equal(out.ok, true)
      return out.data
    }
    await page.goto(raw)
    return { page, tool }
  }
  async function check(page, name) {
    const valid = await page.evaluate(
      () =>
        document.documentElement.scrollWidth <= innerWidth + 1 &&
        Array.from(document.querySelectorAll('dialog[open]')).every((d) => d.scrollWidth <= d.clientWidth + 1),
    )
    assert.ok(valid, name + ' overflow')
    if (shots) await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
  }
  try {
    const { page: host, tool } = await setup(true)
    const { page: phone } = await setup(false)
    const source = await tool('download', { course: '11:21', file_id: '87' })
    await press(host, '设备协作')
    await press(host, '添加设备')
    await dialog(host, '生成配对码')
    const ticket = await host.locator('#pairtext').inputValue()
    assert.equal(new URL(new URL(ticket).searchParams.get('url')).hostname, '127.0.0.1')
    await press(phone, '作为辅助设备')
    await press(phone, '扫描或粘贴配对码')
    await phone.locator('#pair-code').fill(ticket)
    await phone.locator('#device-name').fill('演示平板')
    await dialog(phone, '继续')
    await dialog(phone, '确认配对')
    await button(phone, '向主机发送文件').waitFor()
    await dialog(host, '已扫码，刷新设备')
    await press(host, '发送离线资料')
    await host.locator('dialog[open] .lineitem').filter({ hasText: '演示平板' }).click()
    await host.locator('dialog[open] .lineitem').filter({ hasText: '课程讲义.txt' }).click()
    await button(host, '确认发出邀请').waitFor()
    assert.deepEqual((await tool('delivery_status')).items, [])
    await check(host, 'dl-host-review')
    await dialog(host, '确认发出邀请')
    await handoff(host, '等待').or(handoff(host, '待同意')).first().waitFor()
    await press(phone, '刷新交接')
    await handoff(phone, '主机发来').click()
    await check(phone, 'dl-phone-review')
    await dialog(phone, '同意并接收')
    await handoff(phone, '临时接收').click()
    const [result] = await Promise.all([phone.waitForEvent('download'), dialog(phone, '保存到此设备')])
    assert.equal(result.suggestedFilename(), '课程讲义.txt')
    assert.equal(
      createHash('sha256')
        .update(fs.readFileSync(await result.path()))
        .digest('hex'),
      source.sha256,
    )
    await dialog(phone, '清理临时副本')
    await dialog(phone, '确认清理')
    await handoff(phone, '临时接收').waitFor({ state: 'detached' })
    const bytes = Buffer.alloc(2 * 1024 * 1024 + 31, 'k')
    const choose = async () => {
      const [chooser] = await Promise.all([phone.waitForEvent('filechooser'), press(phone, '向主机发送文件')])
      await chooser.setFiles({ name: '课程讲义.txt', mimeType: 'text/plain', buffer: bytes })
      await dialog(phone, '发出邀请')
      await handoff(phone, '发送到主机').waitFor()
    }
    await choose()
    await press(host, '刷新交接')
    await handoff(host, '来自 演示平板').click()
    await dialog(host, '同意接收')
    await dialog(host, '确认同意接收')
    await handoff(host, '来自 演示平板').filter({ hasText: '已同意' }).waitFor()
    await press(phone, '刷新交接')
    await handoff(phone, '发送到主机').filter({ hasText: '已同意' }).click()
    await dialog(phone, '发送原件')
    await check(phone, 'dl-phone-send')
    await dialog(phone, '确认发送')
    await handoff(phone, '发送到主机').filter({ hasText: '已接收' }).waitFor()
    await press(host, '刷新交接')
    await handoff(host, '来自 演示平板').filter({ hasText: '已接收' }).waitFor()
    const received = await tool('offline_files')
    assert.equal(received.total, 2)
    const copy = received.items.find((v) => v.offline_id !== source.offline_id)
    assert.equal(copy.sha256, createHash('sha256').update(bytes).digest('hex'))
    assert.ok(copy.name.endsWith('-课程讲义.txt'))
    await check(host, 'dl-host-received')
    await check(phone, 'dl-phone-received')
    await press(phone, '解除连接')
    await dialog(phone, '解除连接')
    await button(phone, '扫描或粘贴配对码').waitFor()
    assert.deepEqual((await tool('devices')).items, [])
    assert.deepEqual(errors, [])
    console.log(
      'PASS synthetic localhost TLS pair',
      width,
      'host offer, unlogged phone export, explicit mobile upload, dual approval, multi-chunk transfer, no clobber, unpair',
    )
  } catch (e) {
    for (const [index, page] of pages.entries()) {
      if (shots)
        await page
          .screenshot({ path: path.join(shots, 'dl-failure-' + index + '-' + width + '.png') })
          .catch(() => {})
      const text = await page
        .locator('body')
        .innerText({ timeout: 500 })
        .catch(() => '')
      console.error(index, text.replace(/axxt:\/\/pair[^\s]*/g, '[pair]').slice(-370))
    }
    throw e
  } finally {
    for (const page of pages) await page.close()
    for (const { proc, lines } of services) {
      lines.close()
      if (proc.exitCode === null) {
        const exit = once(proc, 'exit')
        proc.kill('SIGINT')
        await exit
      }
    }
    fs.rmSync(tmp, { recursive: true, force: true })
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({ channel: process.env.AXXT_TEST_CHANNEL || 'chrome', headless: true })
  try {
    for (const w of [390, 340]) await test(browser, w)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[a-zA-Z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
