// Exercise the real local stdio transport and its independent read-only catalog.
const assert = require('node:assert/strict')
const { demo, report, item, count } = require('./test-classroom-mcp.cjs')

async function main() {
  await demo(false, async ({ call, catalog }) => {
    const spec = (name) => catalog.get('ax_' + name)
    const fields = (name) => spec(name).inputSchema.properties
    assert.equal(spec('batch_templates').annotations.readOnlyHint, true)
    for (const tool of ['batch_template_save', 'batch_template_remove']) {
      assert.equal(spec(tool).annotations.readOnlyHint, false)
      assert.equal(spec(tool).annotations.openWorldHint, false)
      assert.equal(fields(tool).account_id, undefined)
    }
    assert.equal(spec('batch_template_remove').annotations.destructiveHint, true)
    const allowed = (name) => fields(name).items.items.properties.tool.enum
    assert.deepEqual(allowed('batch_template_save'), allowed('batch_read'))
    for (const tool of allowed('batch_template_save')) {
      assert.equal(spec(tool).annotations.readOnlyHint, true)
      assert.ok(!tool.startsWith('batch_'))
    }
    const items = [
      item('courses'),
      item('schedule', { view: 'today' }, 'demo2'),
      item('grades', { course: '11:21' }),
    ]
    const request = { name: '课前查看', items }
    for (const [candidate, code] of [
      [item('prepare_buzz', { course: '11:21', activity_id: '65' }), 'BATCH_TOOL'],
      [item('batch_templates'), 'BATCH_TOOL'],
      [item('confirm'), 'BATCH_TOOL'],
      [item('profile', { account_id: 'demo2' }), 'INVALID_INPUT'],
      [item('notices', { keyword: 'Bearer test-fixture' }), 'TEMPLATE_PRIVATE'],
      [item('places', { include_coordinates: true }), 'TEMPLATE_PRIVATE'],
      [item('notice_inbox', { cursor: 'not-persistent' }), 'TEMPLATE_PRIVATE'],
    ])
      await call('batch_template_save', { name: '不应保存', items: [candidate] }, code)
    const saved = await call('batch_template_save', request)
    assert.equal(saved.local_only, true)
    assert.equal(saved.accounts, 2)
    assert.equal(saved.count, 3)
    await call('batch_template_save', request, 'DUPLICATE_NAME')
    const list = await call('batch_templates')
    assert.equal(list.items.length, 1)
    assert.ok(!Object.hasOwn(list.items[0], 'items'))
    await call('account_switch', { account_id: 'demo2' })
    const lookup = { template_id: saved.template_id }
    const plan = await call('batch_templates', lookup)
    assert.deepEqual(plan.items, items)
    assert.deepEqual((await call('batch_status')).items, [])
    const result = await call('batch_read', { items: plan.items })
    assert.deepEqual(
      result.items.map((r) => r.account_id),
      ['primary', 'demo2', 'primary'],
    )
    assert.equal((await call('accounts')).active_id, 'demo2')
    const next = { ...lookup, revision: saved.revision, name: '更新后的查询', items: items.slice(0, 2) }
    const replacement = await call('batch_template_save', next)
    assert.notEqual(replacement.revision, saved.revision)
    await call('batch_template_save', next, 'STALE')
    const remove = { ...lookup, revision: replacement.revision, name: replacement.name }
    await call('batch_template_remove', { ...remove, name: '其他名称' }, 'TARGET_CHANGED')
    await call('batch_template_remove', remove)
    assert.deepEqual((await call('batch_templates')).items, [])
    assert.deepEqual(await call('actions'), [])
  })
  await demo(true, async ({ call, rpc, catalog }) => {
    assert.ok(catalog.has('ax_batch_templates'))
    for (const name of ['ax_batch_template_remove', 'ax_batch_template_save']) {
      assert.ok(!catalog.has(name))
      await rpc('tools/call', { name, arguments: {} }, true)
    }
    await call('batch_read', { items: [item('batch_template_save')] }, 'BATCH_TOOL')
    assert.deepEqual((await call('batch_templates')).items, [])
  })
  console.log(
    'PASS templates over stdio MCP: scoped read plans, stale edits, removal, read-only isolation · ' +
      count() +
      ' requests',
  )
}
main().catch(report)
