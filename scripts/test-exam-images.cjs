// No network or signed-in page. Fulfill the loopback fixture locally for a secure Web Crypto context.
const { chromium } = require('playwright-core')
const { createHash, randomBytes } = require('node:crypto')
const fs = require('node:fs')
const path = require('node:path')
const assert = require('node:assert/strict')
const driver = fs.readFileSync(path.join(__dirname, '../crates/core/src/exam/page.js'), 'utf8')
const limit = 5 * 1024 * 1024
const block = 256 * 1024
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')
async function run() {
  const browser = await chromium.launch({
    channel: process.env.AXXT_TEST_CHANNEL || 'chrome',
    headless: true,
  })
  try {
    const page = await browser.newPage()
    const local = 'http://127.0.0.1:46177/'
    await page.route('**/*', (r) =>
      r.request().url() === local
        ? r.fulfill({ contentType: 'text/html', body: '<html><body></body></html>' })
        : r.abort(),
    )
    await page.goto(local)
    assert(await page.evaluate(() => !!window.crypto.subtle))
    const count = () => page.evaluate(() => window.calls)
    const evaluate = (arg) =>
      page.evaluate(
        '((location)=>(' +
          driver +
          ')(' +
          JSON.stringify(arg) +
          '))(new URL("https://mooc1-api.chaoxing.com/exam-ans/mooc2/exam/preview?examId=8"))',
      )
    const init = async () => {
      await page.evaluate(() => {
        document.body.innerHTML =
          '<h1 class="examTitle">本机模拟</h1><input type="hidden" name="uid" value="101"><section class="questionLi" data="82" typename="简答题"><h3 class="mark_name">附上手写说明</h3><div class="stem_answer"><textarea></textarea><input id="photo" type=file accept="image/png"></div></section>'
        window.calls = 0
        document.querySelector('#photo').onchange = (e) => {
          window.calls++
          const label = document.createElement('span')
          label.className = 'attachment'
          label.textContent = e.target.files[0].name
          e.target.parentElement.append(label)
        }
      })
      return evaluate({ op: 'inspect', uid: '101', exam: '本机模拟' })
    }
    const build = async (size, blob = null) => {
      const view = await init()
      const data = blob || Buffer.alloc(size, 85)
      const input = {
        question_id: '82',
        mime: 'image/png',
        bytes: data.length,
        sha256: hash(data),
        name: '合成图片.png',
      }
      const base = {
        identity: view.identity,
        exam: '本机模拟',
        uid: '101',
        transfer: randomBytes(24).toString('base64url'),
      }
      const pieces = []
      for (let offset = 0; offset < data.length; offset += block) {
        const tx = {
          ...base,
          input,
          op: 'image_part',
          offset,
          expected: view.page.questions[0],
          content: data.subarray(offset, offset + block).toString('base64'),
        }
        assert(JSON.stringify(tx).length < 360000)
        pieces.push(tx)
      }
      const finish = { ...base, expected: view.page, op: 'perform', operation: { op: 'image', input } }
      assert(!JSON.stringify(finish).includes('encoded'))
      return { pieces, finish, input }
    }
    // An incomplete, replayed, modified, oversized or rebound image must never dispatch change.
    const fail = async (mutate) => {
      const { pieces, finish } = await build(650000)
      await mutate(pieces)
      assert.notEqual((await evaluate(finish)).result, 'image_selected')
      assert.equal(await count(), 0)
    }
    await fail(async (p) => {
      assert.equal((await evaluate(p[1])).result, 'stale')
    })
    await fail(async (p) => {
      await evaluate(p[0])
      assert.equal((await evaluate(p[0])).result, 'stale')
    })
    await fail(async (p) => {
      p[1].content = 'AAAA' + p[1].content.slice(4)
      for (const block of p) await evaluate(block)
    })
    await fail(async (p) => {
      await evaluate(p[0])
      await page.evaluate(() => {
        const n = document.querySelector('#photo')
        n.replaceWith(n.cloneNode())
      })
      assert.equal((await evaluate(p[1])).result, 'stale')
    })
    await fail(async (p) => {
      for (const block of p) await evaluate(block)
      await page.evaluate(() => (document.querySelector('textarea').value = '本人刚修改了文字'))
    })
    const large = await build(limit + 1)
    assert.equal((await evaluate(large.pieces[0])).result, 'blocked')
    assert.equal(await count(), 0)
    const bytes = await page.evaluate(() => {
      const canvas = document.createElement('canvas')
      canvas.width = 1200
      canvas.height = 1200
      const ctx = canvas.getContext('2d'),
        image = ctx.createImageData(canvas.width, canvas.height)
      for (let i = 0; i < image.data.length; i += 65536)
        crypto.getRandomValues(image.data.subarray(i, i + 65536))
      for (let i = 3; i < image.data.length; i += 4) image.data[i] = 255
      ctx.putImageData(image, 0, 0)
      return canvas.toDataURL('image/png').split(',')[1]
    })
    const png = Buffer.from(bytes, 'base64')
    assert(png.length > 4 * 1024 * 1024 && png.length <= limit, 'fixture bytes ' + png.length)
    const { pieces, finish, input } = await build(png.length, png)
    for (const piece of pieces) assert.equal((await evaluate(piece)).result, 'staged')
    assert.equal(await count(), 0)
    assert.equal((await evaluate(finish)).result, 'image_selected')
    assert.notEqual((await evaluate(finish)).result, 'image_selected')
    assert.equal(await count(), 1)
    const digest = await page.evaluate(async () => {
      const file = document.querySelector('#photo').files[0]
      return Array.from(
        new Uint8Array(await crypto.subtle.digest('SHA-256', await file.arrayBuffer())),
        (v) => v.toString(16).padStart(2, '0'),
      ).join('')
    })
    assert.equal(digest, input.sha256)
    console.log(
      'PASS segmented photo',
      png.length,
      'bytes',
      pieces.length,
      'parts, one change event, exact digest, all interlocks',
    )
  } finally {
    await browser.close()
  }
}
run().catch((e) => {
  console.error(e.message.slice(0, 280))
  process.exitCode = 1
})
