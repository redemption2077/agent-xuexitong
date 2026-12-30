// Strictly local, disposable host. No real account or external message requests.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const shots = process.env.AXXT_UI_CAPTURE
async function run(browser, width, height) {
  const processHost = spawn(binary, ['ui', '--demo', '--print-url'], { stdio: ['ignore', 'pipe', 'inherit'] })
  const lines = createInterface({ input: processHost.stdout })
  let page
  try {
    const [url] = await once(lines, 'line')
    const errors = []
    page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN' })
    page.setDefaultTimeout(6500)
    await page.route('**/*', (r) =>
      new URL(r.request().url()).origin === new URL(url).origin ? r.continue() : r.abort(),
    )
    page.on('pageerror', (e) => errors.push(e.message))
    // Never call the real system voice service, even on the mobile-sized cases.
    await page.addInitScript((local) => {
      const speech = { calls: [], stops: 0 }
      Object.defineProperty(window, 'SpeechSynthesisUtterance', {
        value: class {
          constructor(text) {
            this.text = text
          }
        },
      })
      Object.defineProperty(window, 'speechSynthesis', {
        value: {
          getVoices: () => [
            { localService: false, lang: 'zh-CN' },
            { localService: true, lang: 'en-US' },
            ...(local ? [{ localService: true, lang: 'zh-CN' }] : []),
          ],
          speak: (u) => speech.calls.push([u.text, u.voice.localService, u.voice.lang]),
          cancel: () => {
            speech.stops++
          },
        },
      })
      window.__imVoiceStub = speech
    }, width !== 340)
    await page.goto(url)
    const click = (name, root = page) => root.getByRole('button', { name, exact: true }).click()
    const wait = (text) => page.getByText(text, { exact: true }).filter({ visible: true }).first().waitFor()
    const sheet = page.locator('dialog[open]')
    const shot = async (name) => {
      assert.ok(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
        name + ' overflow',
      )
      if (shots) await page.screenshot({ path: path.join(shots, name + '-' + width + '.png') })
    }
    const done = async (verb) => {
      await click('确认' + verb, sheet)
      await wait('已核实')
      await click('查看最新记录', sheet)
    }
    await wait('今日课表')
    if (width < 850) await click('更多')
    await click('消息')
    await wait('色彩与构成 · 课堂群')
    await shot('chats')
    await click('通讯录')
    await wait('姜宁')
    await click('单位通讯录', sheet)
    await page.locator('#im-contact').fill('夏')
    await page.locator('#im-contact').press('Enter')
    await wait('夏禾')
    await shot('contacts')
    await click('关注', sheet)
    await done('关注联系人')
    await page.locator('#im-wide').fill('色彩的三要素')
    await page.locator('#im-wide').press('Enter')
    await page.locator('.im-snippet').filter({ hasText: '色彩的三要素' }).click()
    await wait('色彩的三要素')
    await wait('参考色板.png')
    await shot('history')
    await wait('水彩方法速课')
    await click('核对速课入口')
    await wait('核对分享入口')
    await sheet.getByText('水彩方法速课', { exact: true }).waitFor()
    assert.ok(!(await sheet.innerText()).includes('appswh.chaoxing.com'))
    await click('取消', sheet)
    await click('核对速课入口')
    await click('确认演示', sheet)
    await wait('演示已核对入口')
    await click('完成', sheet)
    await click('查看图片')
    const img = page.locator('img.im-image')
    await img.waitFor()
    assert.equal(await img.evaluate((img) => img.naturalWidth), 420)
    await click('关闭', sheet)
    await click('下载', page.locator('.im-resource').filter({ hasText: '海报配色.txt' }))
    await wait('已保存到离线资料。')
    await click('关闭', sheet)
    await click('群资料')
    await wait('林老师')
    assert.equal(await sheet.getByRole('button', { name: '修改群名' }).count(), 0)
    await click('关闭', sheet)
    await click('标为已读')
    await done('标为已读')
    await wait('参考色板.png')
    assert.equal(await page.getByRole('button', { name: '标为已读' }).count(), 0)
    await click('会话设置')
    await click('置顶会话', sheet)
    await done('置顶会话')
    await click('会话设置')
    await click('开启免打扰', sheet)
    await done('开启免打扰')
    await click('会话设置')
    await wait('取消置顶')
    await wait('关闭免打扰')
    await click('关闭', sheet)
    const origin = page.locator('.im-post').filter({ hasText: '明天的课请带上彩铅。' })
    await click('更多操作', origin)
    await wait('收藏位置')
    assert.ok(await page.evaluate(() => !!window.__imVoiceStub))
    if (width === 340) {
      assert.equal(await sheet.getByRole('button', { name: '本机朗读' }).count(), 0)
    } else {
      await click('本机朗读', sheet)
      assert.deepEqual(await page.evaluate(() => window.__imVoiceStub.calls), [
        ['明天的课请带上彩铅。', true, 'zh-CN'],
      ])
      await click('关闭', sheet)
      await page.waitForFunction(() => window.__imVoiceStub.stops === 1)
      await click('更多操作', origin)
    }
    await click('收藏位置', sheet)
    await click('全部会话')
    await click('本机收藏')
    await sheet.locator('.im-member button.grow').first().click()
    await wait('明天的课请带上彩铅。')
    await click('更多操作', origin)
    await click('引用回复', sheet)
    await page.locator('#im-reply').fill('铅笔已准备好了。')
    await click('核对回复', sheet)
    await wait('核对引用回复')
    await shot('reply')
    await done('引用回复')
    const own = page.locator('.im-mine').filter({ hasText: '铅笔已准备好了。' })
    await own.waitFor()
    await click('更多操作', own)
    await click('撤回消息', sheet)
    await done('撤回消息')
    await wait('参考色板.png')
    assert.equal(await own.count(), 0)
    const text = '画面用暖色点缀。\n明天带上色卡。'
    const editor = page.locator('#im-compose')
    await editor.fill(text)
    await click('全部会话')
    await click('继续编辑', sheet)
    await click('核对发送')
    await wait('核对发送消息')
    assert.ok((await sheet.innerText()).includes(text))
    await shot('send')
    await click('取消', sheet)
    assert.equal(await editor.inputValue(), text)
    await click('核对发送')
    await done('发送消息')
    await page.locator('.im-mine').filter({ hasText: '画面用暖色点缀' }).waitFor()
    await click('回执')
    await wait('平台有记录')
    await click('关闭', sheet)
    await click('发送文件')
    const picked = page.waitForEvent('filechooser')
    await click('选择本机文件', sheet)
    const file = await picked
    await file.setFiles({
      name: '草图说明.txt',
      mimeType: 'text/plain',
      buffer: Buffer.from('橙蓝色彩碰撞'.repeat(35000)),
    })
    await wait('核对发送附件')
    await done('发送附件')
    await wait('草图说明.txt')
    await page.locator('#im-filter').selectOption('file')
    await click('筛选')
    await wait('草图说明.txt')
    assert.equal(await page.locator('.im-thread').getByText('参考色板.png').count(), 0)
    await click('全部会话')
    await page.locator('.im-inbox .im-line').filter({ hasText: '校园海报协作组' }).click()
    await click('群资料')
    await click('修改群名', sheet)
    await page.locator('#im-group-name').fill('周三讨论小组')
    await click('核对修改群名', sheet)
    await done('修改群名')
    await wait('周三讨论小组')
    await click('全部会话')
    await click('新建群聊')
    await page.locator('#im-group-name').fill('周末采风')
    await click('核对创建群聊', sheet)
    await done('创建群聊')
    await wait('周末采风')
    await click('群资料')
    await wait('我 · 群主')
    assert.equal(await sheet.locator('.im-member').count(), 1)
    await click('邀请成员', sheet)
    await click('邀请', sheet.locator('.im-member').filter({ hasText: '姜宁' }))
    await done('邀请成员')
    await click('群资料')
    await wait('姜宁')
    await shot('members')
    await click('移除', sheet.locator('.im-member').filter({ hasText: '姜宁' }))
    await done('移除成员')
    await click('群资料')
    await wait('我 · 群主')
    assert.equal(await sheet.locator('.im-member').count(), 1)
    await click('关闭', sheet)
    await click('全部会话')
    await click('未读')
    await wait('赵一')
    assert.equal(await page.locator('.im-inbox .im-line').count(), 1)
    assert.deepEqual(errors, [])
    console.log(
      'PASS messages',
      width,
      'list, search, context, image, file, mark read, send, receipts, create, rename, contact, invite, remove, bookmark, reply, recall, pin, mute',
    )
  } catch (error) {
    if (page && shots) await page.screenshot({ path: path.join(shots, 'fail-' + width + '.png') })
    throw error
  } finally {
    if (page) await page.close()
    lines.close()
    processHost.kill('SIGINT')
  }
}
async function main() {
  if (shots) fs.mkdirSync(shots, { recursive: true })
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    for (const [w, h] of [
      [1280, 900],
      [390, 844],
      [340, 720],
    ])
      await run(browser, w, h)
  } finally {
    await browser.close()
  }
}
main().catch((e) => {
  console.error(e.stack.replace(/#[A-Za-z0-9_-]{32}/g, '#…'))
  process.exitCode = 1
})
