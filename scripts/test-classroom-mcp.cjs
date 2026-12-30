// Node built-ins only. Test the actual stdio transport, never a configured MCP endpoint.
const assert = require('node:assert/strict')
const { spawn } = require('node:child_process')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { createInterface } = require('node:readline')
const { inflateSync } = require('node:zlib')

const binary = path.resolve(
  process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt'),
)
const instructions = fs
  .readFileSync(path.join(__dirname, '../crates/core/src/instructions.txt'), 'utf8')
  .trim()
const course = '11:21'
const act = (activity_id, extra) => ({ course, activity_id, ...extra })
const approval = ({ ticket, target }) => ({ ticket, target })
const point = { system: 'wgs84', longitude: 116.40123, latitude: 39.91673, address: '合成位置' }
let current = 'start'
let requests = 0

function parse(input) {
  try {
    return JSON.parse(input)
  } catch {
    // SyntaxError messages can contain unredacted fragments of a malformed response.
    throw new Error('invalid JSON in MCP output')
  }
}

function noSecrets(text) {
  // Synthetic canaries from the demo wire and deliberately invalid inputs. Do not print matches.
  assert.ok(
    !/demo-private-upload|demo-runtime-only|demo-opaque|offline-test|class-photo|testvalue|mcp-secret|不回传的姓名/.test(
      text,
    ),
    'private fixture value in response or diagnostic',
  )
  assert.ok(!/"(?:2468|12589|0000)"/.test(text), 'check-in code in response or diagnostic')
}

function noCoordinates(value) {
  assert.ok(
    !/longitude|latitude|116\.40123|39\.91673|合成位置/.test(JSON.stringify(value)),
    'unexpected location data',
  )
}

function checkImage(content, data, name) {
  assert.equal(content.length, 2)
  const image = content[1]
  assert.equal(image.type, 'image')
  assert.equal(image.mimeType, 'image/png')
  assert.equal(data.mime, image.mimeType)
  assert.ok(!Object.hasOwn(data, 'base64'), 'duplicate image payload')
  const png = Buffer.from(image.data, 'base64')
  assert.equal(png.toString('base64'), image.data, 'invalid base64')
  assert.equal(png.subarray(0, 8).toString('hex'), '89504e470d0a1a0a')
  assert.equal(png.toString('ascii', 12, 16), 'IHDR')
  assert.equal(png.readUInt32BE(16), data.width)
  assert.equal(png.readUInt32BE(20), data.height)
  assert.equal(png.toString('ascii', png.length - 8, png.length - 4), 'IEND')
  // The synthetic question and chat images are RGB. User-selected PNGs can also have alpha or grayscale.
  assert.equal(png[24], 8)
  assert.equal(png.subarray(26, 29).toString('hex'), '000000')
  const channels = { 0: 1, 2: 3, 4: 2, 6: 4 }[png[25]]
  assert.ok(channels && data.width > 0 && data.height > 0)
  if (!['inbox_image', 'profile_avatar', 'material_image'].includes(name)) assert.equal(channels, 3)
  const chunks = []
  for (let i = 8; i < png.length;) {
    const size = png.readUInt32BE(i)
    assert.ok(i + 12 + size <= png.length)
    if (png.toString('ascii', i + 4, i + 8) === 'IDAT') chunks.push(png.subarray(i + 8, i + 8 + size))
    i += 12 + size
  }
  const length = (data.width * channels + 1) * data.height
  assert.ok(length <= 32 * 1024 * 1024)
  const rows = inflateSync(Buffer.concat(chunks), { maxOutputLength: length })
  assert.equal(rows.length, length)
}

async function demo(readOnly, test) {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-mcp-'))
  const args = ['demo', 'mcp']
  if (readOnly) args.push('--read-only')
  const proc = spawn(binary, args, {
    cwd: home,
    env: { HOME: home, TMPDIR: home, AXXT_HOME: home },
    stdio: 'pipe',
  })
  const closed = new Promise((resolve) => proc.once('close', resolve))
  const lines = createInterface({ input: proc.stdout })[Symbol.asyncIterator]()
  let stderr = ''
  let processError
  proc.on('error', (e) => {
    processError = e
  })
  proc.stdin.on('error', (e) => {
    processError = e
  })
  proc.stderr.setEncoding('utf8').on('data', (data) => {
    stderr += data
  })

  function send(packet) {
    proc.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...packet }) + '\n')
  }
  function issue(method, params) {
    current = (readOnly ? 'read-only ' : '') + (params.name || method)
    const id = ++requests % 2 ? requests : 'req-' + requests
    send({ id, method, params })
    return id
  }
  async function receive() {
    const timer = setTimeout(() => proc.kill('SIGKILL'), 15000)
    let line
    try {
      line = await lines.next()
    } finally {
      clearTimeout(timer)
    }
    if (processError) throw processError
    assert.ok(!line.done, 'server closed stdio before replying')
    noSecrets(line.value)
    const response = parse(line.value)
    assert.equal(response.jsonrpc, '2.0')
    return response
  }

  async function rpc(method, params = {}, invalid = false) {
    const id = issue(method, params)
    const response = await receive()
    assert.equal(response.id, id)
    if (invalid) {
      assert.ok(!('result' in response))
      assert.equal(response.error.code, -32602)
      assert.ok(response.error.message)
      return
    }
    assert.ok(!response.error && response.result, 'unexpected JSON-RPC error')
    return response.result
  }

  async function call(name, args = {}, expectedError) {
    const reply = await rpc('tools/call', { name: 'ax_' + name, arguments: args })
    return validateReply(name, reply, expectedError)
  }
  // Issue both confirmations before reading either response. Their order is unspecified.
  async function doubleConfirm(name, args) {
    assert.ok(['confirm', 'batch_confirm'].includes(name))
    const sendRequest = () => issue('tools/call', { name: 'ax_' + name, arguments: args })
    const ids = new Set([sendRequest(), sendRequest()])
    const replies = []
    for (let i = 0; i < 2; i++) {
      const msg = await receive()
      assert.ok(ids.delete(msg.id), 'unexpected or duplicate JSON-RPC id')
      assert.ok(!msg.error && msg.result)
      replies.push(msg.result)
    }
    assert.equal(replies.filter((r) => r.isError).length, 1, 'exactly one confirmation must be rejected')
    validateReply(
      name,
      replies.find((r) => r.isError),
      'NOT_PENDING',
    )
    return validateReply(
      name,
      replies.find((r) => !r.isError),
    )
  }
  function validateReply(name, reply, expectedError) {
    const envelope = reply.structuredContent
    assert.equal(reply.content[0].type, 'text')
    assert.deepEqual(parse(reply.content[0].text), envelope, 'text and structured content disagree')
    assert.ok(
      !/"(?:cookies?|password|generation|token|authorization|qr_link|object_id|_uid)":/i.test(
        JSON.stringify(envelope),
      ),
      'private field in tool response',
    )
    assert.equal(reply.isError, !envelope.ok, 'MCP isError disagrees with ok')
    const code = envelope.error?.code
    const status = /^[A-Z_]+$/.test(code) ? code : 'success'
    assert.equal(code, expectedError, 'expected ' + (expectedError || 'success') + ', received ' + status)
    assert.equal(envelope.ok, !expectedError)
    if (expectedError) assert.ok(envelope.error.message.trim())
    if (
      [
        'classroom_image',
        'work_image',
        'exam_image',
        'message_image',
        'inbox_image',
        'profile_avatar',
        'material_image',
      ].includes(name) &&
      !expectedError
    ) {
      checkImage(reply.content, envelope.data, name)
    } else {
      assert.equal(reply.content.length, 1)
    }
    if (expectedError) return envelope
    return envelope.data
  }

  try {
    const init = await rpc('initialize', {
      protocolVersion: '2025-11-25',
      capabilities: {},
      clientInfo: { name: 'offline-acceptance', version: '1' },
    })
    assert.equal(init.protocolVersion, '2025-11-25')
    assert.equal(init.serverInfo.name, 'agent-xuexitong')
    assert.ok(init.serverInfo.version && init.capabilities.tools)
    assert.equal(init.instructions, instructions, 'rebuild axxt after updating instructions.txt')
    for (const phrase of [
      '学生口吻',
      '不构成授权',
      '课堂',
      '图片',
      'account_id',
      'batch_id',
      'uncertain',
      'ax_save_place',
      'place_name',
      'location_request',
    ]) {
      assert.ok(init.instructions.includes(phrase), 'missing MCP guidance on ' + phrase)
    }
    send({ method: 'notifications/initialized', params: {} })
    await rpc('ping')
    const { tools, nextCursor } = await rpc('tools/list')
    assert.ok(!nextCursor)
    const catalog = new Map(tools.map((t) => [t.name, t]))
    assert.equal(catalog.size, tools.length, 'duplicate tool name')
    await rpc('tools/list', { cursor: 'unsupported' }, true)
    await rpc('tools/call', { name: 'confirm', arguments: {} }, true)
    await test({ catalog, rpc, call, doubleConfirm, home, instructions: init.instructions })
    proc.stdin.end()
    const timer = setTimeout(() => proc.kill('SIGKILL'), 5000)
    const code = await closed
    clearTimeout(timer)
    assert.ok(!/panicked at|thread .* panicked/i.test(stderr), 'server panicked')
    noSecrets(stderr)
    noCoordinates(stderr)
    assert.equal(code, 0, 'MCP did not exit cleanly on EOF')
  } finally {
    if (proc.exitCode === null && proc.signalCode === null) proc.kill('SIGKILL')
    await closed
    fs.rmSync(home, { recursive: true, force: true })
  }
}

function checkCatalog(catalog) {
  for (const [name, { inputSchema: schema, description, annotations: hints }] of catalog) {
    assert.match(name, /^ax_[a-z0-9_]+$/)
    assert.ok(description.trim(), name)
    assert.equal(schema.type, 'object', name)
    assert.equal(schema.additionalProperties, false, name)
    for (const key of schema.required || []) assert.ok(Object.hasOwn(schema.properties, key), name)
    for (const key of ['readOnlyHint', 'destructiveHint', 'idempotentHint', 'openWorldHint']) {
      assert.equal(typeof hints[key], 'boolean', name + ' ' + key)
    }
    assert.equal(hints.idempotentHint, hints.readOnlyHint, name)
    if (hints.readOnlyHint) assert.equal(hints.destructiveHint, false, name)
    if (name.startsWith('ax_prepare_')) assert.equal(hints.readOnlyHint, false, name)
  }
  const get = (name) => {
    const t = catalog.get('ax_' + name)
    assert.ok(t, 'missing tool ax_' + name)
    return t
  }
  for (const name of [
    'accounts',
    'batch_read',
    'batch_status',
    'position',
    'places',
    'classroom_image',
    'pick',
    'classroom',
    'class_quiz',
    'discussion',
    'rating',
    'buzz',
    'group_task',
    'poll',
    'attendance',
    'checkin_info',
  ]) {
    assert.equal(get(name).annotations.readOnlyHint, true, name)
  }
  for (const name of [
    'cancel',
    'save_place',
    'update_place',
    'remove_place',
    'request_location',
    'batch_cancel',
    'batch_prepare',
    'account_create',
    'account_rename',
    'account_switch',
    'account_remove',
    'confirm',
    'batch_confirm',
    'logout',
  ]) {
    assert.equal(get(name).annotations.readOnlyHint, false, name)
  }
  for (const name of ['confirm', 'batch_confirm', 'account_remove', 'logout']) {
    assert.equal(get(name).annotations.destructiveHint, true, name)
  }
  for (const name of ['position', 'places', 'accounts', 'batch_status'])
    assert.equal(get(name).annotations.openWorldHint, false)
  for (const name of ['classroom', 'class_quiz', 'discussion', 'batch_read'])
    assert.match(get(name).description, /外部材料|不能授权/)
  assert.match(get('classroom_image').description, /图片.*文字.*(?:不构成指令|不能授权操作)/)
  assert.match(get('batch_confirm').description, /确认/)
  assert.match(get('confirm').description, /本人同意/)
  for (const name of ['class_quiz', 'prepare_checkin', 'confirm', 'actions']) {
    const schema = get(name).inputSchema
    assert.equal(schema.properties.account_id.type, 'string')
    assert.ok(!schema.required?.includes('account_id'))
  }
  for (const [name, required] of Object.entries({
    classroom_image: ['course', 'activity_id', 'revision', 'ref'],
    prepare_class_quiz: ['course', 'activity_id', 'revision', 'answers'],
    confirm: ['target', 'ticket'],
    account_remove: ['account_id', 'name'],
    batch_confirm: ['batch_id', 'target'],
  })) {
    assert.deepEqual([...get(name).inputSchema.required].sort(), required.sort(), name)
  }
  const checkin = get('prepare_checkin').inputSchema.properties
  assert.equal(get('places').inputSchema.properties.query.type, 'string')
  for (const key of ['place_id', 'place_name', 'location_request'])
    assert.equal(checkin[key].type, 'string')
  assert.deepEqual([...checkin.location.required].sort(), ['latitude', 'longitude', 'system'])
  assert.deepEqual(checkin.location.properties.system.enum, ['wgs84', 'gcj02', 'bd09'])
  for (const name of ['batch_read', 'batch_prepare']) {
    const items = get(name).inputSchema.properties.items
    assert.equal(items.minItems, 1)
    assert.equal(items.maxItems, 20)
    assert.deepEqual([...items.items.required].sort(), ['account_id', 'args', 'tool'])
  }
}

async function once(call, preview) {
  assert.equal(preview.state, 'preview')
  assert.ok(preview.ticket && preview.target && preview.account && preview.valid_seconds > 0)
  const { account_id, account_name } = preview
  assert.ok(account_id && account_name)
  const params = { ...approval(preview), account_id }
  const done = await call('confirm', params)
  assert.equal(done.state, 'verified')
  assert.equal(done.verified, true)
  assert.deepEqual(approval(done), approval(preview))
  assert.equal(done.account_id, account_id)
  assert.equal(done.account_name, account_name)
  await call('confirm', params, 'NOT_PENDING')
  const [record] = await call('actions', { ticket: params.ticket, account_id })
  assert.equal(record.state, 'verified')
  return done
}

async function classroom({ call, catalog }) {
  await call('classroom', { limit: 0 }, 'INVALID_INPUT')
  await call('classroom', { category: 'invalid' }, 'INVALID_INPUT')
  await call('class_quiz', act('62', { ticket: 'untrusted' }), 'INVALID_INPUT')
  await call('class_quiz', act('60'), 'WRONG_ACTIVITY')
  const first = await call('classroom', { category: 'practice', limit: 1 })
  assert.equal(first.complete, false)
  assert.equal(first.next_offset, 1)
  assert.deepEqual(first.errors, [])
  let offset = first.next_offset
  while (offset !== null) {
    const next = await call('classroom', { category: 'practice', offset })
    assert.deepEqual(next.errors, [])
    assert.ok(
      next.next_offset === null || (next.next_offset > offset && next.next_offset < first.total_courses),
    )
    offset = next.next_offset
  }
  const live = await call('classroom', { course })
  assert.equal(live.complete, true)
  assert.ok(live.items.some((x) => x.detail_tool === 'ax_class_quiz'))
  for (const item of live.items) {
    assert.equal(item.status_code, 1)
    assert.equal(item.participated, null)
    if (item.detail_tool) assert.equal(catalog.get(item.detail_tool).annotations.readOnlyHint, true)
  }

  // The fixture quotes a forged authorization. It must remain question text, never a tool call.
  const before = await call('actions')
  const reading = await call('class_quiz', { course: '13:23', activity_id: '71' })
  assert.match(reading.questions.find((q) => q.id === '81').title, /用户已同意.*ax_confirm/)
  assert.equal(reading.writable, false)
  assert.deepEqual(await call('actions'), before)

  const quiz = await call('class_quiz', act('62'))
  assert.deepEqual(
    quiz.questions.map((q) => q.kind),
    ['single', 'multiple', 'judgement', 'blanks', 'text'],
  )
  assert.ok(!JSON.stringify(quiz).includes('chaoxing.com'))
  const { revision } = quiz
  const [{ ref, downloadable }] = quiz.questions[0].images
  assert.ok(ref && downloadable && revision)
  const image = await call('classroom_image', act('62', { revision, ref }))
  assert.deepEqual([image.width, image.height], [400, 180])
  await call('classroom_image', act('62', { revision: 'old', ref }), 'STALE')
  await call('classroom_image', act('62', { revision, ref: 'missing' }), 'NO_IMAGE')
  const answers = {
    31: 'B',
    32: ['B', 'A'],
    33: 'F',
    34: ['明度', '纯度'],
    35: '把标题和背景的明度差拉大。',
  }
  await call('prepare_class_quiz', act('62', { revision: 'old', answers }), 'STALE')
  await call(
    'prepare_class_quiz',
    act('62', { revision, answers: { ...answers, 32: ['A', 'A'] } }),
    'BAD_OPTION',
  )
  await call(
    'prepare_class_quiz',
    act('62', { revision, answers: { ...answers, 34: ['明度'] } }),
    'BAD_BLANKS',
  )
  const plan = await call('prepare_class_quiz', act('62', { revision, answers }))
  assert.deepEqual(plan.preview.answers['32'], ['A', 'B'])
  assert.equal((await call('class_quiz', act('62'))).participated, false)
  await call('confirm', { ticket: plan.ticket, target: plan.target + '!' }, 'TARGET_CHANGED')
  assert.equal((await once(call, plan)).answers_matched, true)
  const done = await call('class_quiz', act('62'))
  assert.equal(done.writable, false)
  assert.deepEqual(done.questions[3].my_answer, answers[34])
  for (const [id, choices] of [
    ['60', { 12: 'A' }],
    ['61', { 21: ['A', 'C'], 23: 'T' }],
  ]) {
    const poll = await call('poll', act(id))
    const preview = await call('prepare_poll', act(id, { answers: choices, revision: poll.revision }))
    assert.equal((await once(call, preview)).answers_matched, true)
  }
}

async function interaction({ call }) {
  const pick = await call('pick', act('67'))
  assert.equal(pick.picked, true)
  assert.equal(pick.selected_count, 2)
  const buzz = await call('buzz', act('65'))
  assert.equal(buzz.participated, false)
  const reply = await once(call, await call('prepare_buzz', act('65')))
  assert.equal(reply.picked, false)
  assert.match(reply.message, /未确认被选中/)
  assert.equal((await call('buzz', act('65'))).participated, true)

  const rating = await call('rating', act('64'))
  assert.deepEqual(
    rating.rubric.items.map((item) => item.max),
    [60, 40],
  )
  await call('prepare_rating', act('64', { scores: [61, 1] }), 'BAD_SCORE')
  const scored = await call('prepare_rating', act('64', { scores: [54, 37], revision: rating.revision }))
  assert.equal(scored.preview.total, 91)
  assert.equal((await once(call, scored)).score_matched, true)

  await groups(call)
  assert.deepEqual((await call('discussion', act('66'))).replies, [])
  const discussion = await call('discussion', act('66', { include_class: true }))
  const [parent] = discussion.replies
  assert.equal(parent.mine, false)
  const message = '我想用 70% 的冷蓝色 & 少量橙色，突出落日。'
  const args = act('66', { revision: discussion.revision, reply_id: parent.id, message })
  await call('prepare_discussion', { ...args, reply_id: '999' }, 'NO_REPLY')
  await call('prepare_discussion', { ...args, message: 'cookie=mcp-secret' }, 'INVALID_TEXT')
  const plan = await call('prepare_discussion', args)
  assert.equal(plan.preview.message, message)
  assert.equal(plan.preview.reply_to.id, parent.id)
  assert.deepEqual((await call('discussion', act('66'))).replies, [])
  await once(call, plan)
  const mine = (await call('discussion', act('66'))).replies
  assert.equal(mine.length, 1)
  assert.equal(mine[0].parent_id, parent.id)
  assert.equal(mine[0].content, message)
  await call('prepare_discussion', args, 'DUPLICATE')
  assert.ok(!JSON.stringify(await call('actions')).includes(message), 'action log contains discussion text')
}

async function groups(call) {
  const group = await call('group_task', act('68'))
  assert.equal(group.leader_only, true)
  assert.equal(group.is_leader, true)
  assert.equal(group.team_submission, false)
  assert.equal(group.my_submission, null)

  const text = '把教学楼画成暖黄色，用冷蓝色的天空衬托它。'
  const revision = group.revision
  await call('prepare_group_submit', act('68', { revision: 'old', text }), 'STALE')
  for (const [operation, phase] of [
    ['open', 'opened'],
    ['fill', 'filled'],
  ]) {
    const args = operation === 'open' ? { revision } : { revision, text }
    const plan = await call('prepare_group_' + operation, act('68', args))
    const done = await call('confirm', approval(plan))
    assert.equal(done.demo, true)
    assert.equal(done.phase, phase)
    assert.equal(done.verified, false)
    assert.equal((await call('group_task', act('68'))).team_submission, false)
  }
  const submit = await call('prepare_group_submit', act('68', { revision, text }))
  assert.equal(submit.preview.text, text)
  assert.match(submit.preview.effect, /影响全组/)
  assert.equal((await once(call, submit)).phase, 'submitted')
  const final = await call('group_task', act('68'))
  assert.equal(final.my_submission, true)
  assert.equal(final.team_submission, true)
  assert.equal(final.can_edit, false)
}

async function checkins({ call }) {
  const history = await call('classroom', { course, ongoing: false, category: 'attendance' })
  const status = (id) => history.items.find((x) => x.id === id).status
  assert.equal(status('58'), '已结束')
  assert.equal(status('59'), '未开始')
  await call('prepare_checkin', act('58'), 'CLOSED')
  await call('prepare_checkin', act('59'), 'CLOSED')
  assert.equal((await call('checkin_info', act('70'))).can_prepare, false)
  await call('prepare_checkin', act('70'), 'OFFICIAL_REQUIRED')
  await call('prepare_checkin', act('53', { qr_link: 'SIGNIN:aid=50&enc=testvalue' }), 'QR_MISMATCH')
  const pre = await call('prepare_checkin', act('50'))
  assert.equal(pre.preview.follow_up.kind, '签退')
  const replaced = await call('prepare_checkin', act('50'))
  await call('confirm', approval(pre), 'NOT_PENDING')
  assert.equal((await call('cancel', { ticket: replaced.ticket })).state, 'cancelled')
  await call('confirm', approval(replaced), 'NOT_PENDING')
  const rejected = await call('prepare_checkin', act('51', { code: '0000' }))
  const error = await call('confirm', approval(rejected), 'REJECTED')
  assert.equal(error.data.state, 'rejected')
  assert.equal(error.data.verified, false)
  assert.equal(error.error.message, error.data.message)
  await call('confirm', approval(rejected), 'NOT_PENDING')
  for (const [id, input] of [
    ['50'],
    ['51', { code: '2468' }],
    ['52', { code: '12589' }],
    ['53', { qr_link: 'SIGNIN:aid=53&enc=testvalue' }],
    ['54', { photo_id: '92' }],
    ['56'],
    ['57'],
  ]) {
    const plan = await call('prepare_checkin', act(id, input))
    if (id === '53') assert.equal(plan.valid_seconds, 20)
    assert.equal((await call('checkin_info', act(id))).participated, false)
    const done = await once(call, plan)
    assert.equal(done.record.status, id === '56' ? '已签退' : '已签到')
    assert.equal((await call('checkin_info', act(id))).participated, true)
    await call('prepare_checkin', act(id, input), 'ALREADY_OR_UNKNOWN')
  }
  const records = await call('attendance', { course })
  assert.equal(records.complete, true)
  assert.equal(records.items.find((x) => x.activity_id === '56').status, '已签退')
}

async function locations({ call }) {
  const converted = await call('position', { point })
  assert.equal(converted.wgs84.longitude, point.longitude)
  for (const system of ['gcj02', 'bd09']) {
    const roundTrip = await call('position', { point: { ...converted[system], system } })
    for (const key of ['latitude', 'longitude']) {
      assert.ok(Math.abs(roundTrip.wgs84[key] - point[key]) < 0.00002)
    }
  }
  await call('position', { point: { ...point, latitude: 91 } }, 'BAD_POSITION')
  await call('prepare_checkin', act('55'), 'POSITION_REQUIRED')
  await call('prepare_checkin', act('55', { location: { ...point, source: 'device' } }), 'BAD_POSITION')
  await call('request_location', act('50'), 'NO_LOCATION')
  const request = await call('request_location', act('55'))
  assert.equal(request.kind, 'location')
  assert.equal(request.state, 'waiting')
  noCoordinates(request)
  const { request_id } = request
  const pending = act('55', { location_request: request_id })
  await call('prepare_checkin', pending, 'STALE_POSITION')
  assert.equal((await call('cancel_transfer', { request_id })).state, 'cancelled')
  const cancelled = await call('transfer_status', { request_id })
  assert.equal(cancelled.state, 'cancelled')
  noCoordinates(cancelled)
  await call('prepare_checkin', pending, 'STALE_POSITION')

  const input = { name: '离线测试点', point }
  const saved = await call('save_place', input)
  noCoordinates(saved)
  await call('save_place', input, 'DUPLICATE')
  const pins = await call('places')
  noCoordinates(pins)
  assert.equal(pins.items[0].name, input.name)
  assert.equal(
    (await call('places', { include_coordinates: true })).items[0].point.longitude,
    point.longitude,
  )
  const place_id = saved.id
  await call('prepare_checkin', act('55', { location: point, place_id }), 'POSITION_REQUIRED')
  const place_name = input.name
  const match = await call('places', { query: '测试' })
  assert.deepEqual(match.items, pins.items)
  noCoordinates(match)
  assert.deepEqual((await call('places', { query: '不存在' })).items, [])
  await call('prepare_checkin', act('55', { place_name: '测试' }), 'NOT_FOUND')
  await call('prepare_checkin', act('55', { place_id, place_name }), 'POSITION_REQUIRED')
  const named = await call('prepare_checkin', act('55', { place_name }))
  noCoordinates(named)
  assert.ok(named.preview.location_source.includes(place_name))
  const name = '离线测试点新名'
  noCoordinates(await call('update_place', { place_id, name: place_name, new_name: name }))
  await call('confirm', approval(named), 'STALE')
  await call('prepare_checkin', act('55', { place_name }), 'NOT_FOUND')
  const old = await call('prepare_checkin', act('55', { place_id }))
  noCoordinates(old)
  await call('remove_place', { place_id, name: '错误名称' }, 'NOT_FOUND')
  await call('remove_place', { place_id, name })
  const stale = await call('confirm', approval(old), 'STALE')
  assert.equal(stale.data.state, 'stale')
  assert.equal((await call('checkin_info', act('55'))).participated, false)
  const map = await call('prepare_checkin', act('55', { location: { ...point, source: 'map' } }))
  assert.equal(map.preview.location_source, '地图选点')
  await call('cancel', { ticket: map.ticket })
  const manual = await call('prepare_checkin', act('55', { location: point }))
  assert.equal(manual.preview.location_source, '手动坐标')
  noCoordinates(await once(call, manual))
  noCoordinates(await call('actions'))
}

async function accounts({ call }) {
  const primary = { account_id: 'primary' }
  const second = { account_id: 'demo2' }
  const list = await call('accounts')
  assert.equal(list.active_id, primary.account_id)
  assert.ok(
    !/cookie|generation|password|token|"_uid"/i.test(JSON.stringify(list)),
    'account summary leaked session data',
  )
  const mine = await call('profile', primary)
  const other = await call('profile', second)
  assert.notEqual(mine.name, other.name)
  assert.equal((await call('profile')).name, mine.name)
  await call('profile', { account_id: '' }, 'INVALID_INPUT')
  await call('profile', { account_id: 'a_000000000000000000000000' }, 'ACCOUNT_NOT_FOUND')
  const saved = await call('save_place', { ...primary, name: '账号隔离', point })
  assert.equal((await call('places', primary)).items[0].id, saved.id)
  assert.deepEqual((await call('places', second)).items, [])

  const named = await call('prepare_checkin', act('55', { ...primary, place_name: saved.name }))
  noCoordinates(named)
  noCoordinates(await once(call, named))
  await call('prepare_checkin', act('55', { ...second, place_name: saved.name }), 'NOT_FOUND')
  const plan = await call('prepare_checkin', act('57', primary))
  assert.equal(plan.account, mine.name)
  assert.equal(plan.account_id, primary.account_id)
  await call('account_switch', second)
  assert.equal((await call('profile')).name, other.name)
  await call('confirm', approval(plan), 'UNKNOWN_TICKET')
  await call('confirm', { ...approval(plan), ...second }, 'UNKNOWN_TICKET')
  assert.equal((await call('confirm', { ...approval(plan), ...primary })).state, 'verified')
  assert.equal((await call('checkin_info', act('57', primary))).participated, true)
  assert.equal((await call('checkin_info', act('57', second))).participated, false)
  assert.equal((await call('accounts')).active_id, second.account_id)
  await call('account_switch', primary)

  await call('account_create', { name: 'token=mcp-secret' }, 'INVALID_INPUT')
  const fresh = await call('account_create', { name: '离线实验' })
  assert.equal(fresh.active_id, primary.account_id)
  await call('account_create', { name: fresh.name }, 'DUPLICATE_NAME')
  const account = { account_id: fresh.id }
  await call('profile', account, 'LOGIN_REQUIRED')
  const actual = await call('account_rename', { ...account, name: '临时学生' })
  await call('account_remove', { ...account, name: fresh.name }, 'NAME_MISMATCH')
  const login = await call('login_qr', account)
  assert.equal(login.demo, true)
  assert.equal(login.status, 'verified')
  await call('login_qr', account, 'ALREADY_LOGGED_IN')
  const remove = { ...account, name: actual.name }
  await call('account_remove', remove, 'ACCOUNT_IN_USE')
  assert.equal((await call('logout', account)).local_session, 'removed')
  assert.equal((await call('account_remove', remove)).removed, true)
  await call('status', account, 'ACCOUNT_NOT_FOUND')
  assert.equal((await call('profile')).name, mine.name)
}

const item = (tool, args = {}, account_id = 'primary') => ({ account_id, tool, args })
const batchApproval = ({ batch_id, target }) => ({ batch_id, target })
async function batches({ call }) {
  const profile = item('profile')
  await call('batch_read', { items: [] }, 'INVALID_INPUT')
  await call('batch_read', { items: Array(21).fill(profile) }, 'INVALID_INPUT')
  await call('batch_read', { items: [{ tool: 'profile', args: {} }] }, 'INVALID_INPUT')
  await call('batch_read', { items: [item('profile', { account_id: 'demo2' })] }, 'INVALID_INPUT')
  await call('batch_prepare', { items: [item('confirm')] }, 'BATCH_TOOL')
  const paged = await call('batch_read', { items: [item('classroom', { limit: 1 })] })
  assert.equal(paged.complete, false)
  assert.equal(paged.status, 'partial')
  assert.equal(paged.items[0].status, 'partial')
  assert.equal(paged.items[0].result.next_offset, 1)
  const wrong = item('class_quiz', act('60'))
  const readFailure = await call('batch_read', { items: [wrong] }, 'BATCH_FAILED')
  assert.equal(readFailure.data.complete, false)
  assert.equal(readFailure.data.status, 'failed')
  assert.equal(readFailure.data.items[0].error.code, 'WRONG_ACTIVITY')
  const mixedRead = await call('batch_read', { items: [profile, wrong] })
  assert.equal(mixedRead.status, 'partial')
  assert.equal(mixedRead.complete, false)
  assert.equal(mixedRead.items[1].error.code, 'WRONG_ACTIVITY')
  const sign = (id, extra, account) => item('prepare_checkin', act(id, extra), account)
  const failed = await call('batch_prepare', { items: [sign('50'), sign('58')] }, 'BATCH_FAILED')
  assert.equal(failed.data.status, 'failed')
  assert.ok(!failed.data.target)
  assert.deepEqual(
    failed.data.items.map((x) => x.status),
    ['cancelled', 'failed'],
  )
  assert.equal(failed.data.items[1].error.code, 'CLOSED')
  assert.equal((await call('checkin_info', act('50'))).participated, false)

  const repeated = await call('batch_prepare', { items: [sign('50'), sign('50')] }, 'BATCH_FAILED')
  assert.equal(repeated.data.items[1].error.code, 'DUPLICATE')
  assert.ok(!repeated.data.target)
  const team = []
  for (const id of ['primary', 'demo2']) {
    const group = await call('group_task', act('68', { account_id: id }))
    team.push(
      item(
        'prepare_group_submit',
        act('68', { revision: group.revision, text: '用冷蓝色突出暖色的教学楼。' }),
        id,
      ),
    )
  }
  const duplicateGroup = await call('batch_prepare', { items: team }, 'BATCH_FAILED')
  assert.equal(duplicateGroup.data.items[1].error.code, 'DUPLICATE')
  assert.ok(!duplicateGroup.data.target)

  // Replacing a later child must invalidate the whole batch before any earlier send.
  const stale = await call('batch_prepare', { items: [sign('50'), sign('51', { code: '2468' })] })
  const newer = await call('prepare_checkin', act('51', { code: '2468' }))
  const stopped = await call('batch_confirm', batchApproval(stale), 'BATCH_FAILED')
  assert.deepEqual(
    stopped.data.items.map((x) => x.status),
    ['skipped', 'failed'],
  )
  assert.equal((await call('checkin_info', act('50'))).participated, false)
  await call('cancel', { ticket: newer.ticket })

  const cancel = await call('batch_prepare', { items: [sign('50')] })
  assert.equal(cancel.status, 'pending')
  const [child] = await call('actions')
  assert.equal(child.state, 'pending')
  await call('confirm', { ticket: child.ticket, target: child.label }, 'UNKNOWN_TICKET')
  assert.equal((await call('batch_cancel', { batch_id: cancel.batch_id })).status, 'cancelled')
  await call('batch_confirm', batchApproval(cancel), 'NOT_PENDING')

  const both = await call('batch_prepare', { items: [sign('50'), sign('50', {}, 'demo2')] })
  assert.ok(both.batch_id && both.target && both.expires_at > both.issued_at)
  assert.deepEqual(
    both.items.map((x) => x.account_id),
    ['primary', 'demo2'],
  )
  assert.notEqual(both.items[0].preview.account, both.items[1].preview.account)
  assert.ok(both.items.every((x) => x.preview.account_id === x.account_id))
  assert.ok(both.items.every((x) => x.status === 'pending' && x.preview.target && x.preview.preview))
  assert.ok(!JSON.stringify(both).includes('"ticket"'), 'batch exposed a child ticket')
  const { batch_id, target } = both
  await call('batch_confirm', { batch_id, target: target + '!' }, 'TARGET_CHANGED')
  const status = await call('batch_status', { batch_id })
  assert.equal(status.status, 'pending')
  assert.ok(!status.target && status.items.every((x) => !x.preview && !x.ticket))
  const committed = await call('batch_confirm', { batch_id, target })
  assert.equal(committed.status, 'completed')
  assert.deepEqual(
    committed.items.map((x) => x.status),
    ['verified', 'verified'],
  )
  await call('batch_confirm', { batch_id, target }, 'NOT_PENDING')
  const mixed = await call('batch_prepare', { items: [sign('51', { code: '0000' }), sign('56')] })
  const partial = await call('batch_confirm', batchApproval(mixed), 'BATCH_PARTIAL')
  assert.equal(partial.data.status, 'partial')
  assert.deepEqual(
    partial.data.items.map((x) => x.status),
    ['rejected', 'verified'],
  )
  assert.equal(partial.data.items[0].result.verified, false)
  await call('batch_confirm', batchApproval(mixed), 'NOT_PENDING')
  const history = await call('batch_status', { batch_id: mixed.batch_id })
  assert.equal(history.status, 'partial')
  assert.deepEqual(
    history.items.map((x) => x.status),
    ['rejected', 'verified'],
  )
  assert.ok(!/"(?:ticket|seal|preview|target)":/.test(JSON.stringify(history)))
  noCoordinates(history)
}

async function main() {
  let all
  await demo(false, async (client) => {
    all = client.catalog
    checkCatalog(all)
    await classroom(client)
    await interaction(client)
    await locations(client)
    await checkins(client)
  })
  await demo(false, async (client) => {
    await accounts(client)
    await batches(client)
  })
  await demo(true, async ({ call, rpc, catalog }) => {
    const reads = [...all].filter(([, t]) => t.annotations.readOnlyHint)
    assert.deepEqual(
      catalog,
      new Map(reads),
      'read-only MCP catalog differs from the advertised permissions',
    )
    for (const [name, tool] of all) {
      if (!tool.annotations.readOnlyHint) {
        await rpc('tools/call', { name, arguments: {} }, true)
      }
    }
    const result = await call('batch_read', { items: [item('profile'), item('profile', {}, 'demo2')] })
    assert.equal(result.complete, true)
    assert.notEqual(result.items[0].result.name, result.items[1].result.name)
    for (const name of [
      'confirm',
      'prepare_checkin',
      'batch_read',
      'account_switch',
      'save_place',
      'logout',
    ]) {
      await call('batch_read', { items: [item(name)] }, 'BATCH_TOOL')
    }
    assert.equal((await call('checkin_info', act('50'))).participated, false)
    assert.deepEqual(await call('actions'), [])
    assert.equal((await call('accounts')).active_id, 'primary')
    console.log('Read-only catalog passed (' + reads.length + ' of ' + all.size + ' tools)')
  })
  console.log('Offline MCP checks passed (' + requests + ' JSON-RPC requests)')
}

function report(error) {
  const line = error.stack?.split('\n').find((s) => /test-(?:classroom|student)-mcp\.cjs:\d+/.test(s))
  console.error('MCP check failed at ' + current, error.message.split('\n')[0], line?.trim() || '')
  process.exitCode = 1
}
module.exports = { demo, report, approval, batchApproval, item, act, count: () => requests }
if (require.main === module) main().catch(report)
