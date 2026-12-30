const assert = require('node:assert/strict')
const test = require('./student-stdio.cjs')
test(async ({ catalog, schemas, readOnly, call }) => {
  for (const name of ['live_classes', 'live_class', 'prepare_live_class', 'prepare_shared_lesson']) {
    const tool = catalog.find((t) => t.name === 'ax_' + name)
    if (name.startsWith('prepare_') && readOnly) {
      assert.equal(tool, undefined)
      continue
    }
    assert.equal(tool.annotations.readOnlyHint, !name.startsWith('prepare_'))
    assert.deepEqual(tool.inputSchema.required, schemas[name].required)
    assert.equal(tool.inputSchema.additionalProperties, false)
  }
  const request = { course: '11:21', account_id: 'primary' }
  const list = await call('live_classes', request)
  assert.equal(list.complete, true)
  const replay = list.items.find((x) => x.phase === 'replay')
  assert(replay)
  const args = { ...request, ...replay.locator }
  const row = await call('live_class', args)
  assert.equal(row.percent, 30)
  assert.equal(row.replay_allowed, true)
  assert.equal(row.same_page_materials.length, 2)
  await call('live_class', { ...request, url: 'https://invalid.example/' }, 'INVALID_INPUT')
  if (!readOnly) {
    await call('prepare_shared_lesson', { entry: 'https://invalid.example/page' }, 'INVALID_LESSON')
    const share = await call('prepare_shared_lesson', { entry: 'AXLQZ' })
    assert.equal(share.preview.session.route, 'sync')
    assert(!JSON.stringify(share).includes('AXLQZ'))
    assert.equal((await call('confirm', { ticket: share.ticket, target: share.target })).simulation, true)
    await call('prepare_live_class', { ...args, revision: row.revision, account_id: 'demo2' }, 'STALE')
    const p = await call('prepare_live_class', { ...args, revision: row.revision })
    const confirm = { ticket: p.ticket, target: p.target, account_id: p.account_id }
    const receipt = await call('confirm', confirm)
    assert.equal(receipt.simulation, true)
    assert.equal(receipt.verified, false)
    await call('confirm', confirm, 'NOT_PENDING')
  }
  console.log(
    'PASS liveclass CLI schemas and stdio MCP',
    readOnly ? 'read-only' : 'preview and one-use confirmation',
  )
}).catch((e) => {
  console.error(e)
  process.exitCode = 1
})
