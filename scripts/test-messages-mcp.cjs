// Exercise only a newly spawned, entirely local demo, including its real stdio framing.
const assert = require('node:assert/strict')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const bin = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function test(readOnly) {
  const server = spawn(bin, ['demo', 'mcp', ...(readOnly ? ['--read-only'] : [])], {
    stdio: ['pipe', 'pipe', 'inherit'],
  })
  const ended = once(server, 'exit')
  const reader = createInterface({ input: server.stdout })[Symbol.asyncIterator]()
  const timer = setTimeout(() => server.kill(), 40000)
  let seq = 0
  const send = (packet) => server.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...packet }) + '\n')
  async function rpc(method, params = {}) {
    send({ method, params, id: ++seq })
    const answer = await reader.next()
    assert.ok(!answer.done)
    assert.ok(
      !/demo-chat-ticket|demo-file-key|chatfiles\/|"_person"|"authorization"|"hxToken"/.test(answer.value),
    )
    const obj = JSON.parse(answer.value)
    assert.equal(obj.id, seq)
    assert.ok(!obj.error)
    return obj.result
  }
  async function call(tool, args = {}, failure) {
    const res = await rpc('tools/call', { name: 'ax_' + tool, arguments: args })
    const body = res.structuredContent
    assert.equal(body.ok, !failure, tool)
    assert.equal(body.error?.code, failure, tool)
    assert.deepEqual(JSON.parse(res.content[0].text), body)
    if (tool === 'message_image' && !failure) {
      assert.equal(res.content[1].mimeType, 'image/png')
      assert.equal(res.content[1].type, 'image')
      assert.equal(
        Buffer.from(res.content[1].data, 'base64').subarray(0, 8).toString('hex'),
        '89504e470d0a1a0a',
      )
      assert.ok(!Object.hasOwn(body.data, 'base64'))
    }
    return body.data
  }
  async function apply(tool, args) {
    const p = await call(tool, args)
    const input = { account_id: p.account_id, ticket: p.ticket, target: p.target }
    assert.equal(p.state, 'preview')
    await call('confirm', { ...input, account_id: 'demo2' }, 'UNKNOWN_TICKET')
    const receipt = await call('confirm', input)
    assert.equal(receipt.verified, true, tool)
    await call('confirm', input, 'NOT_PENDING')
    return receipt
  }
  try {
    await rpc('initialize', {
      protocolVersion: '2025-11-25',
      clientInfo: { name: 'local-message-check', version: '1' },
      capabilities: {},
    })
    send({ method: 'notifications/initialized', params: {} })
    const tools = (await rpc('tools/list')).tools
    const reads = [
      'chats',
      'messages',
      'message_search',
      'message_image',
      'message_receipt',
      'chat_contacts',
      'chat_group',
      'chat_settings',
      'message_bookmarks',
    ]
    const effects = [
      'prepare_shared_lesson',
      'prepare_message',
      'prepare_message_file',
      'prepare_chat_read',
      'prepare_chat_follow',
      'prepare_message_reply',
      'prepare_message_recall',
      'prepare_chat_invite',
      'prepare_chat_remove',
      'prepare_chat_pin',
      'prepare_chat_mute',
      'prepare_chat_create',
      'prepare_chat_rename',
      'message_download',
      'message_bookmark',
    ]
    for (const name of [...reads, ...effects]) {
      const tool = tools.find((t) => t.name === 'ax_' + name)
      if (readOnly && effects.includes(name)) {
        assert.ok(!tool, name)
        continue
      }
      assert.ok(tool, name)
      assert.equal(tool.inputSchema.additionalProperties, false, name)
      assert.equal(tool.annotations.readOnlyHint, reads.includes(name), name)
    }
    const chat_id = '701'
    assert.ok((await call('chats', { unread: true })).items.some((v) => v.id === chat_id))
    const page = await call('messages', { chat_id })
    const original = page.items.find((m) => m.id === '1002')
    const card = original.cards[1]
    assert.equal(card.lesson_type, '速课')
    assert.match(card.lesson_ref, /^[a-f0-9]{64}$/)
    assert(!/demo-micro-1|_lesson_entry|appswh\.chaoxing/.test(JSON.stringify(page)))
    const fromSearch = await call('message_search', { query: '水彩方法速课' })
    assert.equal(fromSearch.items[0].message.cards[1].lesson_ref, card.lesson_ref)
    assert(!/demo-micro-1|_lesson_entry|appswh\.chaoxing/.test(JSON.stringify(fromSearch)))
    if (!readOnly) {
      const lesson = { chat_id, message_id: original.id, ref: card.lesson_ref, before: page.before }
      await call('prepare_shared_lesson', { ...lesson, account_id: 'demo2' }, 'STALE')
      await call('prepare_shared_lesson', { ...lesson, ref: '0'.repeat(64) }, 'STALE')
      await call('prepare_shared_lesson', { ...lesson, message_id: '1001' }, 'STALE')
      await call('prepare_shared_lesson', { ...lesson, entry: 'ABCD' }, 'INVALID_INPUT')
      const plan = await call('prepare_shared_lesson', lesson)
      assert.equal(plan.preview.session.source, 'message')
      assert.equal(plan.preview.session.title, '水彩方法速课')
      assert.equal(plan.preview.session.route, 'micro')
      assert(!/demo-micro-1|_lesson_entry|appswh\.chaoxing/.test(JSON.stringify(plan)))
      const proof = { ticket: plan.ticket, target: plan.target }
      const result = await call('confirm', proof)
      assert.equal(result.simulation, true)
      assert.equal(result.verified, false)
      await call('confirm', proof, 'NOT_PENDING')
    }
    const m = page.items.find((m) => m.kind === 'image')
    const image = { chat_id, message_id: m.id, ref: m.media[0].ref }
    await call('message_image', image)
    await call('message_image', { ...image, account_id: 'demo2' }, 'STALE')
    assert.equal((await call('message_search', { query: '色彩的三要素' })).items.length, 1)
    const group = await call('chat_group', { chat_id: '702' })
    assert.ok(group.chat.is_owner)
    const contacts = await call('chat_contacts')
    const person = contacts.items.find((v) => v.name === '姜宁')
    assert.ok(person.mutual)
    await call('chat_contacts', { directory: true }, 'INVALID_INPUT')
    const roster = await call('chat_contacts', { directory: true, query: '夏' })
    if (!readOnly) {
      await apply('prepare_chat_follow', {
        directory: true,
        query: '夏',
        contact_ref: roster.items[0].contact_ref,
        followed: true,
      })
      await apply('prepare_chat_invite', { chat_id: '702', contact_ref: person.contact_ref })
      await apply('prepare_chat_remove', { chat_id: '702', member_id: person.im_id })
      await apply('prepare_chat_read', { chat_id })
      await apply('prepare_chat_mute', { chat_id, enabled: true })
      await apply('prepare_chat_pin', { chat_id, enabled: true })
      const settings = await call('chat_settings', { chat_id })
      assert.equal(settings.muted, true)
      assert.equal(settings.pinned, true)
      await call('message_bookmark', { chat_id, message_id: m.id, enabled: true })
      assert.equal((await call('message_bookmarks')).items.length, 1)
      const file = await call('message_download', image)
      assert.ok(file.offline_id)
      const staged = await call('offline_stage', { offline_id: file.offline_id })
      await apply('prepare_message_file', { chat_id, file: staged.name })
      const sent = await apply('prepare_message', { chat_id, message: '只有合成消息。' })
      const receipt = await call('message_receipt', { chat_id, message_id: sent.message_id })
      assert.equal(receipt.recorded, true)
      assert.equal(receipt.recipient_read, null)
      const reply = await apply('prepare_message_reply', {
        chat_id,
        message_id: page.items[0].id,
        message: '模拟引用回复。',
      })
      await apply('prepare_message_recall', { chat_id, message_id: reply.message_id })
      await call('message_receipt', { chat_id, message_id: reply.message_id }, 'NOT_FOUND')
      await apply('prepare_chat_rename', {
        chat_id: '702',
        name: '校园海报编辑组',
        revision: group.chat.revision,
      })
      await apply('prepare_chat_create', { name: '户外写生' })
    }
    console.log('PASS messages MCP', readOnly ? 'read only' : 'confirmed demo', seq, 'requests')
  } finally {
    server.stdin.end()
    const [status] = await ended
    clearTimeout(timer)
    assert.equal(status, 0)
  }
}
test(true)
  .then(() => test(false))
  .catch((e) => {
    console.error(e)
    process.exitCode = 1
  })
