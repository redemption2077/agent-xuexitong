// Real schemas + stdio against an isolated in-memory campus. No login, real
// browser or user artifact. The tiny text file lives in the demo inbox only.
const assert = require('node:assert/strict')
const test = require('./student-stdio.cjs')
test(async ({ catalog, schemas, readOnly, call }) => {
  const read = ['tasks', 'window_list', 'window_status', 'study_check', 'group_task']
  const write = [
    'prepare_window',
    'prepare_study',
    'study_next',
    'stop_window',
    'prepare_group_join',
    'prepare_group_create',
    'prepare_group_draft',
    'prepare_group_fill',
    'prepare_group_submit',
  ]
  for (const name of [...read, ...write]) {
    const tool = catalog.find((t) => t.name === 'ax_' + name)
    if (readOnly && write.includes(name)) {
      assert.equal(tool, undefined)
      continue
    }
    assert(tool, name)
    assert.equal(tool.annotations.readOnlyHint, read.includes(name))
    assert.deepEqual(tool.inputSchema.required, schemas[name].required)
    assert.equal(tool.inputSchema.additionalProperties, false)
  }
  const base = { course: '11:21', account_id: 'primary' }
  const chapter = { ...base, chapter_id: '102' }
  const tasks = await call('tasks', chapter)
  assert.equal(tasks.pages, 2)
  const live = tasks.items.find((t) => t.kind === 'live')
  assert.deepEqual([live.page, live.card_index, live.job_id], [1, 0, ''])
  assert.equal((await call('window_list')).total, 0)
  const team = { ...base, activity_id: '72' }
  const first = await call('group_task', team)
  assert(first.can_join && first.can_create && first.unassigned)
  if (readOnly) {
    console.log('PASS study and group editor read-only CLI schemas + MCP')
    return
  }
  async function confirm(plan, phase) {
    const args = { account_id: 'primary', ticket: plan.ticket, target: plan.target }
    const reply = await call('confirm', args)
    if (phase) assert.equal(reply.phase, phase)
    await call('confirm', args, 'NOT_PENDING')
    return reply
  }
  await call('prepare_study', { ...chapter, page: 1 }, 'INVALID_INPUT')
  const book = await call('prepare_study', { ...chapter, job_id: 'book' })
  const opened = await confirm(book)
  const ref = { window_id: opened.window_id }
  assert.equal((await call('window_status', ref)).status, 'awaiting_reader')
  await call('window_status', { ...ref, account_id: 'demo2' }, 'NO_WINDOW')
  await call('study_next', { ...ref, job_id: 'notes' }, 'NOT_READING')
  const next = { ...ref, job_id: 'book' }
  await call('study_next', next)
  await call('study_next', next, 'NOT_READING')
  assert.deepEqual((await call('study_check', ref)).verified, ['book'])
  const material = await call('prepare_study', { ...chapter, page: 1, card_index: 1 })
  assert.equal(material.preview.sequence[0].initial, 'optional')
  const win = await confirm(material)
  await call('stop_window', { window_id: win.window_id })
  const ai = await call('prepare_window', { ...base, activity_id: '771' })
  assert.equal(ai.preview.practice, true)
  assert(!JSON.stringify(ai).includes('publishRelationUuid'))
  await call('cancel', { ticket: ai.ticket })
  const choose = { ...team, revision: first.revision }
  await call('prepare_group_join', { ...choose, group_name: '素描组' }, 'GROUP_FULL')
  await confirm(await call('prepare_group_join', { ...choose, group_name: '水彩组' }), 'joined')
  const draft = { ...team, revision: (await call('group_task', team)).revision, text: '蓝灰色的墙面' }
  await confirm(await call('prepare_group_draft', draft), 'draft_saved')
  const after = await call('group_task', team)
  assert.equal(after.my_draft, draft.text)
  const file = '颜色说明.txt'
  const staged = await call('inbox_create_text', { name: file, text: 'blue' })
  const plan = await call('prepare_group_submit', {
    ...team,
    revision: after.revision,
    text: draft.text,
    file,
  })
  assert.equal(plan.preview.file.sha256, staged.sha256)
  assert(!JSON.stringify(plan).includes('Ymx1ZQ=='))
  const result = await confirm(plan, 'submitted')
  assert.equal(result.verified, true)
  console.log('PASS study and group editor, authorization + independent receipt CLI schemas + MCP')
}).catch((e) => {
  console.error(e)
  process.exitCode = 1
})
