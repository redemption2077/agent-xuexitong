// Use an isolated offline demo for both MCP catalogs. Never select a real MCP server.
const assert = require('node:assert/strict')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { createInterface } = require('node:readline')
const { once } = require('node:events')
const binary = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
async function suite(readonly) {
  const child = spawn(binary, ['demo', 'mcp', ...(readonly ? ['--read-only'] : [])], {
    stdio: ['pipe', 'pipe', 'inherit'],
  })
  const input = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  let sequence = 0
  const send = (method, params, id) =>
    child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method, params, id }) + '\n')
  async function rpc(method, params = {}) {
    const id = ++sequence
    send(method, params, id)
    const timer = setTimeout(() => child.kill(), 15000)
    try {
      const row = await input.next()
      assert.ok(!row.done)
      assert.ok(
        !/demo-opaque|local-only-plan|publishRelationUuid|example-private|mooc1-api\.chaoxing|同学姓名不应展示|隐藏内容不能展示/.test(
          row.value,
        ),
        'private fixture reached MCP',
      )
      const result = JSON.parse(row.value)
      assert.equal(result.id, id)
      assert.ok(!result.error)
      return result.result
    } finally {
      clearTimeout(timer)
    }
  }
  async function call(name, args, error) {
    const result = await rpc('tools/call', { name: 'ax_' + name, arguments: args })
    const body = result.structuredContent
    assert.equal(body.error?.code, error, name)
    assert.equal(body.ok, !error)
    if (name === 'work_image' && !error) {
      assert.equal(result.content.length, 2)
      const pixels = result.content[1]
      assert.equal(pixels.mimeType, 'image/png')
      assert.equal(Buffer.from(pixels.data, 'base64').subarray(0, 8).toString('hex'), '89504e470d0a1a0a')
      assert.ok(!('base64' in body.data))
    }
    return body.data
  }
  const confirm = async (p) => {
    const key = { ticket: p.ticket, target: p.target }
    const done = await call('confirm', key)
    assert.equal(done.verified, true)
    await call('confirm', key, 'NOT_PENDING')
    return done
  }
  try {
    await rpc('initialize', {
      protocolVersion: '2025-11-25',
      capabilities: {},
      clientInfo: { name: 'coursework-offline', version: '1' },
    })
    send('notifications/initialized', {})
    const { tools } = await rpc('tools/list')
    const catalog = tools.map((t) => t.name)
    for (const name of [
      'course_graph',
      'study_plans',
      'study_plan_chapter',
      'ai_practice',
      'peer_reviews',
      'peer_review',
      'work_review',
    ]) {
      assert.ok(catalog.includes('ax_' + name), name)
    }
    for (const name of [
      'prepare_homework',
      'prepare_quiz',
      'prepare_peer_review',
      'work_image',
      'quiz_file',
    ]) {
      assert.equal(catalog.includes('ax_' + name), !readonly, name)
    }
    const course = '11:21'
    const graph = await call('course_graph', { course, query: '明度' })
    assert.equal(graph.items.length, 1)
    const plans = await call('study_plans', { course, task_id: '71' })
    const chapter = await call('study_plan_chapter', { course, task_id: '71', ref: plans.items[0].ref })
    assert.equal(chapter.chapter.chapter_id, '101')
    assert.equal((await call('ai_practice', { course, activity_id: '771' })).record.meets_score, false)
    assert.equal((await call('work_review', { course, work_id: '95' })).detail.score, '88')
    const work = { course, work_id: '95' }
    const roster = await call('peer_reviews', work)
    const task = { ...work, review_ref: roster.items[0].review_ref }
    const review = await call('peer_review', task)
    assert.equal(review.criteria.length, 1)
    if (!readonly) {
      for (const name of ['prepare_homework', 'prepare_quiz', 'assignment_file', 'quiz_file']) {
        assert.ok(tools.find((t) => t.name === 'ax_' + name).inputSchema.required.includes('revision'))
      }
      const ordinary = { course, work_id: '81' }
      const fields = { ...ordinary, mode: 'submit', answers: { 41: 'B', 42: '课堂作业。' } }
      await call('prepare_homework', fields, 'INVALID_INPUT')
      await call('prepare_homework', { ...fields, revision: '' }, 'STALE')
      const first = await call('assignment', { ...ordinary, open_form: true })
      const file = await call('inbox_create_text', { name: '补充.txt', text: '附件内容' })
      const saved = await call('prepare_homework', {
        ...fields,
        mode: 'draft',
        files: { 42: file.name },
        revision: first.revision,
      })
      const draftReceipt = await call('confirm', { ticket: saved.ticket, target: saved.target })
      assert.equal(draftReceipt.verification, 'accepted')
      assert.equal(draftReceipt.verified, false)
      assert.equal(draftReceipt.submission_recorded, false)
      assert.equal(draftReceipt.answers_matched, null)
      await call('prepare_homework', { ...fields, revision: first.revision }, 'STALE')
      const latest = await call('assignment', { ...ordinary, open_form: true })
      const submission = await call('prepare_homework', { ...fields, revision: latest.revision })
      assert.equal(submission.preview.revision, latest.revision)
      const receipt = await call('confirm', { ticket: submission.ticket, target: submission.target })
      assert.equal(receipt.state, 'recorded')
      assert.equal(receipt.verification, 'recorded')
      assert.equal(receipt.submission_recorded, true)
      assert.equal(receipt.verified, false)
      assert.equal(receipt.answers_matched, null)
      const history = await call('actions', { ticket: submission.ticket })
      assert.equal(history[0].result.verification, 'recorded')
      assert.equal(history[0].result.verified, false)
      assert.ok(!JSON.stringify(history).includes('课堂作业。'))
      const p = await call('prepare_peer_review', {
        ...task,
        revision: review.revision,
        scores: [85],
        comments: ['对比有依据，表达清楚。'],
      })
      assert.equal((await confirm(p)).evaluation_matched, true)
      const q = { course, chapter_id: '101', job_id: 'task2' }
      const chapterQuiz = await call('quiz', q)
      await call('prepare_quiz', { ...q, answers: fields.answers }, 'INVALID_INPUT')
      await call('work_image', { ...q, revision: chapterQuiz.revision, ref: chapterQuiz.resources[0].ref })
      const paper = await call('assignment', { course: '12:22', work_id: '82', open_form: true })
      const draft = await call('prepare_homework', {
        course: '12:22',
        work_id: '82',
        revision: paper.revision,
        mode: 'draft',
        partial: true,
        answers: { 71.1: 'A' },
      })
      const checked = await confirm(draft)
      assert.equal(checked.answers_matched, true)
      assert.equal(checked.verification, 'matched')
      assert.equal(checked.submission_recorded, false)
      const actions = JSON.stringify(await call('actions', {}))
      assert.ok(!actions.includes('表达清楚'))
    }
    const stopped = once(child, 'close')
    child.stdin.end()
    const [code] = await stopped
    assert.equal(code, 0)
    console.log('Coursework MCP passed', readonly ? 'read-only' : 'full', sequence, 'requests')
  } finally {
    if (child.exitCode == null) child.kill()
  }
}
suite(true)
  .then(() => suite(false))
  .catch((e) => {
    console.error(e)
    process.exitCode = 1
  })
