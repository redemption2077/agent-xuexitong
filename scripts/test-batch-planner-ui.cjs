// Offline only. The browser and server both use disposable synthetic profiles.
const assert = require('node:assert/strict')
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const path = require('node:path')
const fs = require('node:fs')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE

async function test(browser, width, height, readonly = false) {
  const child = spawn(binary, ['ui', '--demo', '--print-url', ...(readonly ? ['--read-only'] : [])], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const lines = createInterface({ input: child.stdout })
  const ready = Promise.race([
    once(lines, 'line'),
    once(child, 'exit').then(() => {
      throw new Error('Offline demo exited before launch')
    }),
  ])
  const page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
  const tools = [],
    errors = []
  let partial = false,
    interrupted = false
  try {
    const [url] = await ready
    assert.equal(new URL(url).hostname, '127.0.0.1')
    await page.route('**/*', async (route) => {
      const request = route.request(),
        u = new URL(request.url())
      if (u.origin !== new URL(url).origin) {
        errors.push('non-local request')
        return route.abort()
      }
      if (u.pathname.startsWith('/api/tool/')) {
        const tool = u.pathname.split('/').at(-1)
        const args = request.postDataJSON()
        tools.push({ tool, args })
        if (partial && tool === 'batch_read') {
          partial = false
          const response = await route.fetch()
          const data = await response.json()
          data.data.items[1] = {
            ...args.items[1],
            index: 1,
            status: 'failed',
            error: { message: '模拟异常 <b>请核实</b>' },
          }
          data.data.status = 'partial'
          return route.fulfill({ response, json: data })
        }
        if (interrupted && tool === 'batch_confirm') {
          interrupted = false
          await route.fetch()
          return route.abort()
        }
      }
      return route.continue()
    })
    page.on('pageerror', (e) => errors.push(e.message))
    page.setDefaultTimeout(6000)
    const btn = (name, root = page) => root.getByRole('button', { name, exact: true })
    const click = (name, root) => btn(name, root).click()
    const wait = (name) => page.getByText(name, { exact: true }).filter({ visible: true }).first().waitFor()
    const card = (name) => page.locator('.bp-card').filter({ hasText: name }).click()
    const calls = (tool) => tools.filter((row) => row.tool === tool)
    const last = (tool) => calls(tool).at(-1)?.args
    const dialog = page.locator('dialog[open]')
    const task = (i) => page.locator('[data-bp-row="' + i + '"]')
    const shot = async (tag) => {
      assert.ok(
        await page.evaluate(
          () =>
            document.documentElement.scrollWidth <= innerWidth + 1 &&
            [...document.querySelectorAll('dialog[open],.bp-task')].every(
              (el) => el.scrollWidth <= el.clientWidth + 1,
            ),
        ),
        tag + ' overflow',
      )
      if (shots)
        await page.screenshot({ path: path.join(shots, 'batch-planner-' + tag + '-' + width + '.png') })
    }
    const open = async () => {
      await wait('今日课表')
      if (await btn('更多').isVisible()) await click('更多')
      await click('批量操作')
      await wait('选择操作')
    }
    const select = async (tool, id = 'primary') => {
      await click(tool.startsWith('prepare_') ? '添加提交任务' : '添加查询任务')
      assert.equal(await dialog.locator('#bp-account').inputValue(), '')
      assert.equal(await dialog.locator('#bp-tool').inputValue(), '')
      const options = await dialog
        .locator('#bp-tool option')
        .evaluateAll((els) => els.map((el) => el.value).filter(Boolean))
      if (!tool.startsWith('prepare_')) {
        assert.ok(options.length >= 55)
        assert.ok(!options.some((k) => k.startsWith('prepare_') || k.startsWith('batch_') || k === 'confirm'))
      }
      await dialog.locator('#bp-account').selectOption(id)
      await dialog.locator('#bp-tool').selectOption(tool)
      await dialog.locator('#bp-fields').waitFor()
    }
    const add = async () => {
      await click('加入清单', dialog)
      await dialog.waitFor({ state: 'hidden' })
    }
    const copy = async (i) => {
      await click('复制到其他账号', task(i))
      assert.equal(await dialog.locator('[data-bp-copy]:checked').count(), 0)
      await dialog.locator('[data-bp-copy]').first().check()
      await click('复制所选', dialog)
      await dialog.waitFor({ state: 'hidden' })
    }
    const field = (name) => dialog.locator('#bp-field-' + name)
    const target = async (tool, id) => {
      await select(tool)
      await field('course').fill('11:21')
      await field('activity_id').fill(id)
      await click('读取本项要求', dialog)
      await btn('加入清单', dialog).waitFor()
    }
    const consent = async (n) => {
      await wait('逐项核对')
      const submit = page.locator('#ac-confirm')
      assert.ok(await submit.isDisabled())
      assert.equal(await page.locator('[data-ack]').count(), n)
      for (let i = 0; i < n; i++) {
        assert.ok(await submit.isDisabled())
        await page.locator('[data-ack]').nth(i).check()
      }
      assert.ok(await submit.isEnabled())
      await submit.click()
    }
    const [info] = await Promise.all([
      page.waitForResponse((r) => new URL(r.url()).pathname === '/api/info'),
      page.goto(url),
    ])
    const catalog = (await info.json()).data.tools
    const readNames = catalog.find((t) => t.name === 'batch_read').schema.properties.items.items.properties
      .tool.enum
    await open()
    await shot('entry')
    await card('自定义查询')
    await select('schedule')
    const rendered = await dialog.locator('#bp-tool').evaluate((select) => {
      const names = [...select.options].map((o) => o.value).filter(Boolean)
      const fields = {}
      for (const name of names) {
        select.value = name
        select.dispatchEvent(new Event('change', { bubbles: true }))
        fields[name] = [
          ...new Set(
            [...document.querySelectorAll('#bp-fields [data-bp-field],#bp-fields [data-bp-many]')].map(
              (input) => input.dataset.bpField || input.dataset.bpMany,
            ),
          ),
        ]
      }
      return fields
    })
    assert.deepEqual(Object.keys(rendered).sort(), [...readNames].sort())
    for (const tool of readNames) {
      const props = catalog.find((t) => t.name === tool).schema.properties
      assert.deepEqual(
        rendered[tool].sort(),
        Object.keys(props)
          .filter((k) => k !== 'account_id')
          .sort(),
        tool,
      )
    }
    await dialog.locator('#bp-tool').selectOption('schedule')
    assert.equal(calls('batch_read').length, 0)
    await field('view').selectOption('today')
    await add()
    await copy(0)
    await select('grades')
    await click('选择课程', dialog)
    await dialog.locator('#bp-options-course select').selectOption('11:21')
    assert.equal(await field('course').inputValue(), '11:21')
    await shot('read-input')
    await add()
    assert.equal(last('batch_read').items[0].account_id, 'primary')
    partial = true
    await click('查询全部')
    await wait('模拟异常 <b>请核实</b>')
    assert.equal(await task(1).locator('.error b').count(), 0)
    assert.deepEqual(
      last('batch_read').items.map((i) => [i.account_id, i.tool]),
      [
        ['primary', 'schedule'],
        ['demo2', 'schedule'],
        ['primary', 'grades'],
      ],
    )
    await click('只重查失败项')
    await task(1).getByText('查询成功').waitFor()
    assert.deepEqual(last('batch_read').items, [
      { account_id: 'demo2', tool: 'schedule', args: { view: 'today' } },
    ])
    await click('查看结果', task(0))
    await dialog.locator('.bp-data').first().waitFor()
    await click('关闭', dialog)
    await shot('read')
    if (readonly) {
      assert.equal(await btn('保存常用查询').count(), 0)
      await click('返回快捷模式')
      await click('放弃并离开', dialog)
      await wait('选择操作')
      assert.equal(await page.getByText('自定义提交', { exact: true }).count(), 0)
      assert.ok(tools.every((t) => ['brief', 'planner_reminders', 'accounts', 'batch_read'].includes(t.tool)))
      assert.deepEqual(errors, [])
      console.log('PASS', width, 'read-only builder')
      return
    }
    await click('编辑', task(1))
    await field('view').selectOption('next')
    await click('保存任务', dialog)
    await click('上移', task(1))
    await click('保存常用查询')
    await dialog.locator('#bp-template-name').fill('上课前查看')
    await click('确认保存', dialog)
    await wait('上课前查看')
    const saved = last('batch_template_save')
    assert.equal(saved.items[0].account_id, 'demo2')
    assert.equal(saved.items[0].args.view, 'next')
    assert.ok(!JSON.stringify(saved).includes('result'))
    const before = calls('batch_read').length
    await page.reload()
    await open()
    await card('常用查询')
    await dialog.getByText('上课前查看').click()
    await dialog.waitFor({ state: 'hidden' })
    await task(2).waitFor()
    await wait('上课前查看')
    assert.equal(calls('batch_read').length, before)
    assert.equal(await page.locator('[data-bp-row]').count(), 3)
    await click('移除', task(2))
    await click('保存常用查询')
    await dialog.locator('#bp-template-name').fill('课表二人组')
    await click('更新原模板', dialog)
    await wait('课表二人组')
    assert.equal(last('batch_template_save').items.length, 2)
    assert.ok(last('batch_template_save').revision)
    await click('返回快捷模式')
    await card('常用查询')
    await click('移除', dialog)
    await click('确认移除', dialog)
    await wait('还没有保存的查询。')
    await click('关闭', dialog)
    if (width === 1280) {
      await page.locator('input[value=classroom]').check()
      await page.locator('[data-participant]').first().check()
      await page.locator('#ac-begin').click()
      await click('编辑查询清单')
      await click('编辑', task(0))
      await field('limit').fill('1')
      await click('保存任务', dialog)
      await click('查询此项', task(0))
      await click('追加下一页', task(0))
      await click('查询此项', task(1))
      await btn('查看结果', task(1)).waitFor()
      assert.equal(last('batch_read').items.length, 1)
      assert.equal(last('batch_read').items[0].args.offset, 1)
      assert.equal(last('batch_read').items[0].account_id, 'primary')
      await click('返回快捷模式')
      await click('放弃并离开', dialog)
    }
    await card('自定义提交')
    await target('prepare_rating', '64')
    const scores = dialog.locator('[data-bp-score]')
    await scores.nth(0).fill('55')
    await scores.nth(1).fill('36')
    await dialog.locator('#bp-comment').fill('层次分明。')
    await add()
    await copy(0)
    assert.equal(await btn('生成批量预览').count(), 0)
    await click('核对并填写', task(1))
    await click('读取本项要求', dialog)
    assert.equal(await scores.nth(0).inputValue(), '')
    assert.equal(await dialog.locator('#bp-comment').inputValue(), '')
    await scores.nth(0).fill('48')
    await scores.nth(1).fill('30')
    await add()
    await target('prepare_discussion', '66')
    await dialog.locator('#bp-text').fill('用蓝色表现暮色，橙色点亮远处的窗。')
    await add()
    await target('prepare_checkin', '53')
    await dialog.locator('[data-field=qr_link]').fill('invalid-demo')
    await add()
    await click('生成批量预览')
    await wait('未能生成完整预览，整批没有提交。修改失败项后可重新预览。')
    assert.equal(await page.locator('#ac-confirm').count(), 0)
    assert.equal(calls('batch_confirm').length, 0)
    await shot('correction')
    await click('编辑', task(3))
    await click('读取本项要求', dialog)
    await dialog.locator('[data-field=qr_link]').fill('SIGNIN:aid=53&enc=testvalue')
    await add()
    await click('生成批量预览')
    await wait('逐项核对')
    assert.ok(!(await page.locator('#ac-batch').innerText()).includes('testvalue'))
    await click('取消并修改')
    await task(3).waitFor()
    assert.equal(calls('batch_cancel').length, 1)
    await click('生成批量预览')
    await wait('逐项核对')
    await shot('review')
    interrupted = true
    await consent(4)
    await wait('请核对批次状态')
    assert.equal(await page.locator('#ac-confirm').count(), 0)
    await click('核对批次状态')
    await wait('批次结果')
    assert.equal(await page.locator('.ac-receipt').getByText('已核实', { exact: true }).count(), 4)
    assert.equal(calls('batch_confirm').length, 1)
    assert.equal(calls('batch_template_save').length, 2)
    assert.equal(last('batch_prepare').items[2].tool, 'prepare_discussion')
    if (width === 1280) {
      await click('新建批次')
      await card('自定义提交')
      await target('prepare_poll', '60')
      await dialog.locator('[value=B]').check()
      await add()
      await target('prepare_class_form', '745')
      await dialog.locator('[value=E]').check()
      await add()
      await target('prepare_class_quiz', '62')
      await click('左右两块色样', dialog)
      await dialog.locator('img.bp-image').waitFor()
      for (const [i, key] of [
        [0, 'B'],
        [1, 'A'],
        [1, 'B'],
        [2, 'F'],
      ])
        await dialog.locator('[data-bp-q="' + i + '"] [value="' + key + '"]').check()
      await dialog.locator('[data-part]').nth(0).fill('明度')
      await dialog.locator('[data-part]').nth(1).fill('纯度')
      await dialog.locator('textarea').fill('突出海报标题的亮度对比。')
      await add()
      await target('prepare_group_submit', '68')
      await dialog.locator('#bp-text').fill('蓝色对比橙色，共同描绘校园。')
      await add()
      await target('prepare_buzz', '65')
      await add()
      for (const tool of ['prepare_homework', 'prepare_quiz']) {
        await select(tool)
        await field('course').fill('11:21')
        if (tool === 'prepare_homework') await field('work_id').fill('81')
        else {
          await field('chapter_id').fill('101')
          await field('job_id').fill('task2')
        }
        await click('打开作答页并读取题目', dialog)
        await dialog.locator('[value=B]').check()
        await dialog.locator('textarea').fill('以冷色作为背景，突出暖色的光。')
        await dialog.locator('#bp-mode').selectOption('submit')
        await add()
      }
      await click('生成批量预览')
      await wait('逐项核对')
      await consent(7)
      await wait('批次结果')
      assert.equal(await page.locator('.ac-receipt').getByText('已核实', { exact: true }).count(), 7)
    }
    assert.deepEqual(errors, [])
    console.log(
      'PASS',
      width,
      'mixed reads, reload, template CRUD, copy, correction, cancel/edit, consent and lost receipt',
    )
  } catch (error) {
    if (shots) await page.screenshot({ path: path.join(shots, 'batch-planner-failure-' + width + '.png') })
    console.error(errors, (await page.locator('body').innerText()).slice(-750))
    throw error
  } finally {
    await page.close()
    lines.close()
    child.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const [w, h, readonly] of [
      [1280, 900, false],
      [390, 844, false],
      [320, 700, false],
      [390, 844, true],
    ])
      await test(browser, w, h, readonly)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.stack.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
