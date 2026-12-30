// Tests only the isolated local demo. The QR matrix is synthetic exercise 53,
// generated with the existing Rust qrcode dev dependency, never a live ticket.
const assert = require('node:assert/strict')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const { chromium } = require('playwright-core')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const matrix = [
  '1111111011111011101111111',
  '1000001011001101101000001',
  '1011101001011111101011101',
  '1011101010101011101011101',
  '1011101001010011001011101',
  '1000001001010010101000001',
  '1111111010101010101111111',
  '0000000011111011100000000',
  '1011011100101110101001011',
  '1011100100111010101100101',
  '1110111010100101010000101',
  '1011010011011111011001010',
  '1111011010100101110100011',
  '0100010110011000100000011',
  '0110101000100010100110111',
  '1001100101110010110100010',
  '0010111110111000111110101',
  '0000000010101100100011000',
  '1111111011000110101011010',
  '1000001011001001100011001',
  '1011101001100010111110100',
  '1011101011100001111101001',
  '1011101011100100000011010',
  '1000001001111101000111101',
  '1111111011000001010101001',
]
async function test(browser, width, height) {
  const proc = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: proc.stdout })
  const errors = [],
    requests = []
  let page
  try {
    const [base] = await once(lines, 'line')
    const origin = new URL(base).origin
    assert.match(origin, /^http:\/\/(127\.0\.0\.1|localhost):/)
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    await page.route('**/*', (r) => {
      const u = new URL(r.request().url())
      if (u.origin !== origin) {
        errors.push('unexpected external origin')
        return r.abort()
      }
      requests.push(u.pathname)
      return r.continue()
    })
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('response', (r) => {
      if (r.status() >= 400) errors.push(new URL(r.url()).pathname + ' ' + r.status())
    })
    page.setDefaultTimeout(5000)
    await page.goto(base)
    const dialog = page.locator('dialog[open]')
    const click = (name, where = dialog) => where.getByRole('button', { name, exact: true }).first().click()
    const wait = (name, where = dialog) =>
      where.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
    const check = async (name) => {
      const out = await page.evaluate(() => [
        document.documentElement.scrollWidth <= innerWidth + 1,
        [...document.querySelectorAll('dialog[open],.scan-result,.scan-pick,dialog[open] .body')].every(
          (el) => el.scrollWidth <= el.clientWidth + 2,
        ),
        document.body.innerText,
      ])
      assert.ok(out[0] && out[1], name + ' overflow')
      for (const secret of ['testvalue', 'private-code', 'private-host', '24681357', '80000001'])
        assert.ok(!out[2].includes(secret))
      if (process.env.AXXT_UI_CAPTURE)
        await page.screenshot({
          path: path.join(process.env.AXXT_UI_CAPTURE, 'scan-' + name + '-' + width + '.png'),
        })
    }
    const start = async () => {
      await click('扫一扫', page)
      await wait('识别内容')
    }
    const scan = async (text) => {
      await dialog.locator('#scan-text').fill(text)
      await click('识别内容')
    }
    await wait('今日课表', page)
    await start()
    await check('entry')
    await scan('https://untrusted.invalid/?enc=private-code')
    await wait('暂时无法识别')
    await check('unknown')
    await click('重新识别')
    await scan(
      'https://mooc1.chaoxing.com/addcourse/pcqrcodemiddleview?inviteCode=24681357&enc=private-code&checkEnc=1',
    )
    await wait('班级邀请需要核验')
    assert.equal(await dialog.getByText('核对课程和班级', { exact: true }).count(), 0)
    await check('protected')
    await click('重新识别')
    await scan('PA19')
    await wait('这是听讲码，核对同步课堂')
    await click('这是听讲码，核对同步课堂')
    await wait('核对操作')
    assert.ok(!(await dialog.innerText()).includes('PA19'))
    await click('放弃')
    await dialog.waitFor({ state: 'hidden' })
    await start()
    await scan('axxt://pair?url=https%3A%2F%2Fprivate-host&key=private-code')
    await wait('设备配对码')
    await check('pair')
    await click('重新识别')
    await scan('https://book.chaoxing.com/ebook/detail_8' + '0'.repeat(39) + '1.html')
    await click('查看公开书目')
    await wait('色彩与光影')
    await click('关闭')
    await start()
    await scan('https://mooc1.chaoxing.com/addcourse/pcqrcodemiddleview?inviteCode=24681357')
    await click('核对课程和班级')
    await wait('摄影基础')
    await click('预览加入班级')
    await wait('核对操作')
    await check('join')
    await click('放弃')
    await dialog.waitFor({ state: 'hidden' })
    await start()
    await scan('https://zhibo.chaoxing.com/80000001')
    await click('匹配我的课程')
    await dialog.getByText('湿画法现场示范', { exact: true }).click()
    await wait('核对直播间')
    await click('关闭')
    await start()
    const png = await page.evaluate((matrix) => {
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = (matrix.length + 8) * 8
      const ctx = canvas.getContext('2d')
      ctx.fillStyle = '#fff'
      ctx.fillRect(0, 0, canvas.width, canvas.height)
      ctx.fillStyle = '#000'
      for (const [y, line] of matrix.entries())
        for (const [x, bit] of [...line].entries())
          if (bit === '1') ctx.fillRect((x + 4) * 8, (y + 4) * 8, 8, 8)
      return canvas.toDataURL().split(',')[1]
    }, matrix)
    const chooser = page.waitForEvent('filechooser')
    await click('选择图片')
    const f = await chooser
    const answer = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/scan/image')
    await f.setFiles({ name: 'demo-code.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') })
    const r = await (await answer).json()
    assert.ok(!JSON.stringify(r).includes('testvalue'))
    assert.equal(r.data.kind, 'checkin')
    await wait('现场签到或签退')
    await click('匹配我的课程')
    await wait('二维码签到')
    await check('match')
    await dialog.getByText('二维码签到', { exact: true }).click()
    await wait('已带入本次扫码内容，尚未提交', page)
    await click('核对签到', page)
    await wait('确认签到')
    await check('preview')
    await click('返回修改')
    assert.ok(!requests.includes('/api/stage'))
    assert.ok(!requests.includes('/api/tool/confirm'))
    assert.ok(!requests.includes('/api/tool/login_qr'))
    assert.ok(!requests.includes('/api/link/join'))
    assert.deepEqual(errors, [])
    console.log('scan UI passed ' + width + 'x' + height)
  } catch (e) {
    console.error(errors)
    if (page) console.error((await page.locator('body').innerText()).slice(-650))
    throw e
  } finally {
    await page?.close()
    lines.close()
    proc.kill()
  }
}
async function main() {
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
    args: ['--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost'],
  })
  try {
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await test(browser, w, h)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.message.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
