// Local integration tests only. This command always starts an isolated, offline --demo.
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
async function test(browser, width, height, readOnly = false) {
  const context = await browser.newContext({ viewport: { width, height }, locale: 'zh-CN' })
  const page = await context.newPage()
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-accounts-'))
  const args = ['ui', '--demo', '--print-url', ...(readOnly ? ['--read-only'] : [])]
  const proc = spawn(binary, args, {
    env: { ...process.env, AXXT_HOME: home, AXXT_KEY_FILE: '' },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: proc.stdout })
  const notes = [],
    errors = []
  let loseReceipt = false,
    partial = false,
    simulateQr = false,
    qrAccount,
    simulateExpiry = false,
    missingAccount = false
  const tag = width + (readOnly ? '-readonly' : '')
  const check = async (name) => {
    const fits = await page.evaluate(
      () =>
        document.documentElement.scrollWidth <= innerWidth + 1 &&
        [...document.querySelectorAll('dialog[open], .ac-result, .ac-layout .panel')].every(
          (el) => el.scrollWidth <= el.clientWidth + 1,
        ),
    )
    assert.ok(fits, name + ' overflow')
    if (shots) await page.screenshot({ path: path.join(shots, 'accounts-' + name + '-' + tag + '.png') })
  }
  try {
    const [url] = await Promise.race([
      once(lines, 'line'),
      once(proc, 'exit').then(() => {
        throw new Error('Demo failed to start')
      }),
    ])
    const host = new URL(url)
    assert.equal(host.hostname, '127.0.0.1')
    const calls = (tool) => notes.filter((r) => r.tool === tool)
    const last = (tool) => calls(tool).at(-1)?.body
    await context.route('**/*', async (r) => {
      const req = r.request()
      const u = new URL(req.url())
      if (u.origin !== host.origin) {
        errors.push('unexpected external request')
        return r.abort()
      }
      if (missingAccount && u.pathname === '/api/info') {
        missingAccount = false
        return r.fulfill({
          json: { ok: false, error: { code: 'ACCOUNT_NOT_FOUND', message: '模拟账号已被移除' } },
        })
      }
      if (simulateQr && u.pathname === '/api/qr') {
        qrAccount = req.headers()['x-axxt-account']
        return r.fulfill({
          contentType: 'image/svg+xml',
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" /></svg>',
        })
      }
      if (u.pathname.startsWith('/api/tool/')) {
        const tool = u.pathname.split('/').at(-1)
        notes.push({ tool, body: req.postDataJSON() })
        if (simulateQr && ['login_qr', 'login_poll'].includes(tool)) {
          return r.fulfill({
            json: { ok: true, data: { status: tool === 'login_qr' ? 'waiting' : 'confirm_on_phone' } },
          })
        }
        if (simulateExpiry && tool === 'batch_prepare') {
          simulateExpiry = false
          const response = await r.fetch()
          const json = await response.json()
          json.data.expires_at = Math.floor(Date.now() / 1000) - 1
          json.data.items[0].preview.preview.form.questions[0].title = '测试 <b>文字</b>'
          return r.fulfill({ response, json })
        }
        if (tool === 'batch_confirm' && loseReceipt) {
          loseReceipt = false
          await r.fetch()
          return r.abort()
        }
        if (tool === 'batch_read' && partial) {
          partial = false
          const response = await r.fetch()
          const json = await response.json()
          const row = json.data.items[1]
          row.status = 'failed'
          row.error = { message: '模拟网络错误 <em>不可执行</em>' }
          delete row.result
          json.data.status = 'partial'
          return r.fulfill({ response, json })
        }
      }
      return r.continue()
    })
    context.setDefaultTimeout(7500)
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('dialog', async (d) => {
      errors.push('unexpected dialog')
      await d.dismiss()
    })
    await page.goto(url)
    const button = (s, scope = page) => scope.getByRole('button', { name: s, exact: true })
    const wait = (s) => page.getByText(s, { exact: true }).filter({ visible: true }).first().waitFor()
    const click = (s, scope) => button(s, scope).click()
    const dialog = page.locator('dialog[open]')
    const accounts = page.locator('.ac-rows')
    const row = (name) => accounts.locator('.ac-row').filter({ has: page.getByText(name, { exact: true }) })
    const open = async () => {
      await page.locator(width <= 720 ? '.ac-mobile' : '.who').click()
      await wait('本机账号')
    }
    const lands = async (action) => {
      await Promise.all([page.waitForEvent('load', { timeout: 6000 }), action()])
      await wait('本机账号')
    }
    const here = async (name) => assert.equal(await page.locator('.ac-here h3').innerText(), name)
    const start = async (mode) => {
      await wait('选择账号')
      assert.equal(await page.locator('[data-participant]:checked').count(), 0)
      assert.ok(await page.locator('#ac-begin').isDisabled())
      await page.locator(`input[value="${mode}"]`).check()
      for (const el of await page.locator('[data-participant]').all()) await el.check()
      await page.locator('#ac-begin').click()
    }
    const targets = async (...texts) => {
      for (const [i, text] of texts.entries()) {
        const el = page.locator(`[data-target="${i}"]`)
        await el.waitFor()
        assert.equal(await el.inputValue(), '')
        const label = (await el.locator('option').allTextContents()).find((v) => v.includes(text))
        assert.ok(label, 'missing target ' + text)
        await el.selectOption({ label })
      }
    }
    const consent = async () => {
      const submit = page.locator('#ac-confirm')
      await wait('逐项核对')
      assert.ok(await submit.isDisabled())
      await page.locator('[data-ack]').first().check()
      assert.ok(await submit.isDisabled())
      await page.locator('[data-ack]').last().check()
      assert.ok(await submit.isEnabled())
      await submit.click()
    }
    await wait('今日课表')
    await open()
    await here('林澈')
    await check('list')
    if (readOnly) {
      await wait('只读演示')
      assert.equal(await button('新增账号').count(), 0)
      assert.equal(await accounts.locator('.ac-manage').count(), 0)
      await lands(() => click('仅本页查看', row('沈遥')))
      await here('沈遥')
      assert.equal(calls('account_switch').length, 0)
    } else {
      await click('在线核对')
      await wait('在线核对通过')
      await click('完成', dialog)
      const alias = '试用"><b>安全</b>'
      await click('新增账号')
      await page.locator('#ac-name').fill('林澈')
      await click('添加账号')
      await dialog.locator('.error').waitFor()
      await page.locator('#ac-name').fill(alias)
      await click('添加账号')
      await wait('账号已添加')
      await row(alias).waitFor()
      assert.equal(await accounts.locator('b').count(), 0)
      assert.equal(last('account_create').activate, false)
      if (width === 1280) {
        // Exercise the real QR display and poll loop with synthetic, local responses.
        simulateQr = true
        await click('模拟登录', dialog)
        await wait('请在学习通上确认登录。')
        assert.match(qrAccount, /^a_/)
        assert.equal(last('login_qr').account_id, qrAccount)
        assert.equal(last('login_poll').account_id, qrAccount)
        await click('关闭', dialog)
        simulateQr = false
        await lands(() => click('模拟登录', row(alias)))
      } else await lands(() => click('模拟登录', dialog))
      const added = last('login_qr').account_id
      assert.match(added, /^a_/)
      await here('林澈')
      await row(alias).getByText('已登录').waitFor()
      await row(alias).locator('.ac-manage').click()
      await click('重命名', dialog)
      await page.locator('#ac-name').fill('新账号')
      await lands(() => click('保存名称', dialog))
      await row('新账号').waitFor()
      assert.equal(last('account_rename').account_id, added)
      await check('added')
      await click('我的课程')
      await page.locator('.course').first().waitFor()
      assert.equal(last('courses').account_id, 'primary')
      await open()
      await lands(() =>
        button('切换', row('新账号')).evaluate((b) => {
          b.click()
          b.click()
        }),
      )
      assert.equal(calls('account_switch').length, 1)
      await here('新账号')
      await click('我的课程')
      await page.locator('.course').first().waitFor()
      assert.equal(last('courses').account_id, added)
      await open()
      // A second tab changes the host default. The first tab keeps its own identity.
      const other = await context.newPage()
      await other.goto(url)
      await other.locator(width <= 720 ? '.ac-mobile' : '.who').click()
      const switchBack = other.locator('.ac-row').filter({ has: other.getByText('林澈', { exact: true }) })
      await Promise.all([other.waitForEvent('load', { timeout: 6000 }), click('切换', switchBack)])
      await other.locator('.ac-here h3').filter({ hasText: '林澈' }).waitFor()
      await other.close()
      await click('今天')
      await wait('今日课表')
      assert.equal(last('brief').account_id, added)
      await open()
      await here('新账号')
      await row('新账号').locator('.ac-manage').click()
      await click('退出登录', dialog)
      await lands(() => click('确认退出', dialog))
      assert.equal(last('logout').account_id, added)
      await click('今天')
      await wait('连接你的学习通')
      await click('管理与切换账号')
      await lands(() => click('切换', row('林澈')))
      await here('林澈')
      await row('新账号').locator('.ac-manage').click()
      await click('移除账号', dialog)
      await lands(() => click('确认移除', dialog))
      assert.equal(last('account_remove').account_id, added)
      assert.equal(await accounts.locator('.ac-row').count(), 2)
    }
    await page.locator('.ac-batch-link').click()
    await wait('选择操作')
    await check('choose')
    assert.equal(calls('batch_read').length, 0)
    if (readOnly) {
      assert.equal(await page.locator('[value^="prepare_"]').count(), 0)
      await start('classroom')
      await wait('查询结果')
      assert.equal(await page.locator('.ac-result').count(), 2)
      assert.ok(notes.every((r) => ['brief', 'planner_reminders', 'accounts', 'batch_read'].includes(r.tool)))
      await check('result')
    } else {
      partial = true
      await start('courses')
      await wait('模拟网络错误 <em>不可执行</em>')
      assert.equal(await page.locator('#ac-batch em').count(), 0)
      await click('重新查询此账号')
      await page.locator('.ac-result .ac-data').nth(1).waitFor()
      assert.deepEqual(
        last('batch_read').items.map((i) => i.account_id),
        ['demo2'],
      )
      await click('新建批次')
      await start('attendance')
      await targets('11:21', '12:22')
      await click('查询考勤')
      await wait('查询结果')
      assert.deepEqual(
        last('batch_read').items.map((i) => i.args.course),
        ['11:21', '12:22'],
      )
      await check('attendance')
      await click('新建批次')
      await start('prepare_checkin')
      await targets('编号 50', '编号 51')
      await click('读取活动要求')
      await page.locator('[data-field="code"]').fill('2468')
      await check('parameters')
      await click('生成批量预览')
      await wait('逐项核对')
      assert.deepEqual(
        last('batch_prepare').items.map((i) => [i.account_id, i.args.activity_id]),
        [
          ['primary', '50'],
          ['demo2', '51'],
        ],
      )
      assert.ok(!(await page.locator('#ac-batch').innerText()).includes('2468'))
      await check('preview')
      await click('取消批次')
      await wait('批次结果')
      assert.equal(calls('batch_confirm').length, 0)
      assert.equal(calls('batch_cancel').length, 1)
      await click('新建批次')
      await start('prepare_checkin')
      await targets('编号 50', '编号 51')
      await click('读取活动要求')
      await page.locator('[data-field="code"]').fill('2468')
      await click('生成批量预览')
      await consent()
      await wait('批次结果')
      assert.equal(await page.locator('.ac-receipt').getByText('已核实', { exact: true }).count(), 2)
      await check('receipts')
      await click('新建批次')
      await start('prepare_poll')
      await targets('编号 60', '编号 60')
      await click('读取活动要求')
      await page.locator('[data-entry="0"] [value=A]').check()
      await page.locator('[data-entry="1"] [value=B]').check()
      await click('生成批量预览')
      await wait('逐项核对')
      assert.deepEqual(
        last('batch_prepare').items.map((i) => i.args.answers['12']),
        ['A', 'B'],
      )
      loseReceipt = true
      await consent()
      await wait('请核对批次状态')
      assert.equal(await page.locator('#ac-confirm').count(), 0)
      await click('核对批次状态')
      await wait('批次结果')
      assert.equal(await page.locator('.ac-receipt').getByText('已核实', { exact: true }).count(), 2)
      assert.equal(calls('batch_confirm').length, 2)
      await click('新建批次')
      await start('prepare_checkin')
      await targets('编号 52', '编号 52')
      await click('读取活动要求')
      await wait('填写各账号的内容')
      for (const input of await page.locator('[data-field="code"]').all()) await input.fill('12589')
      await click('生成批量预览')
      await wait('逐项核对')
      await page.reload()
      await wait('今日课表')
      await open()
      await page.locator('.ac-batch-link').click()
      await click('批次记录')
      await dialog.locator('summary').filter({ hasText: '待确认' }).first().click()
      await click('取消此批次', dialog)
      await click('确认取消', dialog)
      await dialog.getByText('批次记录', { exact: true }).waitFor()
      assert.equal(await dialog.getByText('待确认', { exact: true }).count(), 0)
      assert.equal(calls('batch_cancel').length, 2)
      assert.equal(calls('batch_confirm').length, 2)
      await click('关闭', dialog)
      if (width === 1280) {
        // Only the isolated demo receives these synthetic saved points.
        const ids = []
        for (const [i, account_id] of ['primary', 'demo2'].entries()) {
          const setup = await context.request.post(host.origin + '/api/tool/save_place', {
            headers: { Authorization: 'Bearer ' + host.hash.slice(1) },
            data: {
              account_id,
              name: '示例地点' + i,
              point: { system: 'wgs84', longitude: 8 + i, latitude: 6 + i },
            },
          })
          const record = await setup.json()
          assert.ok(record.ok)
          ids.push(record.data.id)
        }
        await start('prepare_checkin')
        await targets('编号 55', '编号 55')
        await click('读取活动要求')
        await wait('填写各账号的内容')
        for (const [i, select] of (await page.locator('[data-field="place_id"]').all()).entries()) {
          assert.equal(await select.inputValue(), '')
          assert.deepEqual(await select.locator('option').allInnerTexts(), ['请选择', '示例地点' + i])
          await select.selectOption(ids[i])
        }
        await click('生成批量预览')
        await wait('逐项核对')
        assert.deepEqual(
          last('batch_prepare').items.map((e) => e.args.place_id),
          ids,
        )
        await check('places')
        await click('今天')
        await click('取消并离开', dialog)
        await wait('今日课表')
        await open()
        await page.locator('.ac-batch-link').click()
        await start('prepare_checkin')
        await targets('编号 70', '编号 53')
        await click('读取活动要求')
        await wait('填写各账号的内容')
        assert.match(await page.locator('.ac-fields').first().innerText(), /人脸核验/)
        assert.equal(await button('生成批量预览').count(), 0)
        await click('返回选目标')
        const first = page.locator('[data-target]').first()
        await first.selectOption({
          label: (await first.locator('option').allTextContents()).find((v) => v.includes('编号 57')),
        })
        await click('读取活动要求')
        await page.locator('[data-field="qr_link"]').fill('invalid-qr')
        await click('生成批量预览')
        await wait('预览失败')
        assert.equal(await page.locator('#ac-confirm').count(), 0)
        assert.equal(await page.locator('.ac-receipt').getByText('已取消', { exact: true }).count(), 1)
        await click('新建批次')
        await start('prepare_poll')
        await targets('编号 61', '编号 61')
        for (const i of [0, 1]) {
          if (i === 0) await click('读取活动要求')
          const section = page.locator(`[data-entry="${i}"]`)
          await section.locator('[value=A]').check()
          await section.locator('[value=C]').check()
          await section.locator('[value=T]').check()
          if (i === 0) await section.locator('textarea').fill('更多课堂讨论')
        }
        simulateExpiry = true
        await click('生成批量预览')
        await wait('预览已过期，请核对状态')
        assert.ok(await page.locator('#ac-confirm').isDisabled())
        assert.equal(await page.locator('.ac-summary b').count(), 0)
        assert.match(await page.locator('.ac-summary').first().innerText(), /测试 <b>文字<\/b>/)
        assert.deepEqual(last('batch_prepare').items[0].args.answers['21'], ['A', 'C'])
        await click('核对批次状态')
        await wait('批次结果')
        await click('取消批次')
        await click('确认取消', dialog)
        await page.locator('.ac-receipt').first().getByText('已取消', { exact: true }).waitFor()
        assert.equal(calls('batch_confirm').length, 2)
        assert.equal(calls('login_poll').length, 1)
        missingAccount = true
        await lands(() => click('刷新'))
        await here('林澈')
      }
    }
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      tag,
      readOnly
        ? 'read-only account and classroom queries'
        : 'accounts, scoped switching, partial reads, attendance, preview, cancel, check-in, polls, recovery',
    )
  } catch (e) {
    if (shots) await page.screenshot({ path: path.join(shots, 'accounts-failure-' + tag + '.png') })
    throw e
  } finally {
    await context.close()
    lines.close()
    proc.kill('SIGINT')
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
