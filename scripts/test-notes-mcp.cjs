// Sole transport is the repository's local "demo mcp" helper.
const assert = require('node:assert/strict')
const test = require('./student-stdio.cjs')
const reads = [
  'notes',
  'note',
  'cloud_notebooks',
  'cloud_notes',
  'cloud_note',
  'study_groups',
  'group_topics',
  'group_topic',
  'note_feed',
]
const updates = [
  'save_note',
  'save_notebook',
  'remove_notebook',
  'trash_note',
  'restore_note',
  'purge_note',
  'export_notes',
  'import_cloud_note',
  'prepare_cloud_notebook',
  'prepare_cloud_note',
  'prepare_group_follow',
  'prepare_group_topic',
  'prepare_group_reply',
]

test(async ({ catalog, schemas, readOnly, call }) => {
  for (const name of [...reads, ...updates]) {
    const tool = catalog.find((t) => t.name === 'ax_' + name)
    const read = reads.includes(name)
    if (readOnly && !read) {
      assert.equal(tool, undefined)
      continue
    }
    assert.equal(tool.annotations.readOnlyHint, read, name)
    assert.equal(
      tool.annotations.openWorldHint,
      ![
        'notes',
        'note',
        'save_note',
        'save_notebook',
        'remove_notebook',
        'trash_note',
        'restore_note',
        'purge_note',
        'export_notes',
      ].includes(name),
      name,
    )
    assert.deepEqual(tool.inputSchema.required, schemas[name].required)
    assert.equal(tool.inputSchema.additionalProperties, false)
  }
  const first = await call('notes')
  assert.equal(first.total, 0)
  const cloud = await call('cloud_notebooks')
  const parent = cloud.items.find((b) => !b.collection)
  const saved = cloud.items.find((b) => b.collection)
  assert.equal((await call('cloud_notes', { folder_path: saved.folder_path })).items.length, 1)
  const joined = await call('study_groups')
  const g = joined.items.find((b) => b.can_open && !b.following)
  const group_id = g.id
  const discussion = await call('group_topics', { group_id })
  const target = { group_id, topic_id: discussion.items[0].id }
  assert.equal((await call('group_topic', target)).can_reply, true)
  assert.equal((await call('note_feed', { scope: 'mine' })).items.length, 1)
  if (readOnly) {
    console.log('PASS notes and community MCP: read-only tools')
    return
  }
  const execute = async (p) => {
    assert.equal(p.state, 'preview')
    const args = { ticket: p.ticket, target: p.target, account_id: p.account_id }
    await call('confirm', { ...args, account_id: 'demo2' }, 'UNKNOWN_TICKET')
    const r = await call('confirm', args)
    assert.equal(r.state, 'verified')
    await call('confirm', args, 'NOT_PENDING')
    return r
  }
  await call(
    'prepare_cloud_note',
    { folder_path: saved.folder_path, title: '只读', body: '来自收藏本' },
    'COLLECTION_READ_ONLY',
  )
  const book = await execute(
    await call('prepare_cloud_notebook', { folder_path: parent.folder_path, name: '纪要' }),
  )
  const input = { folder_path: book.folder_path, title: '本周小结', body: '课堂记录与周末计划。' }
  const draft = await call('prepare_cloud_note', input)
  assert.equal(draft.preview.body, input.body)
  const result = await execute(draft)
  const ref = { folder_path: book.folder_path, note_id: result.id }
  const original = await call('cloud_note', ref)
  assert.equal(original.body, input.body)
  const local = await call('save_notebook', { name: '阅读' })
  const copy = await call('import_cloud_note', {
    ...ref,
    revision: original.revision,
    notebook_id: local.id,
    favorite: true,
  })
  const exported = await call('export_notes', { note_id: copy.id, format: 'json' })
  const file = await call('offline_read', { offline_id: exported.offline_id })
  assert.equal(JSON.parse(file.text).items[0].title, input.title)
  const trash = await call('trash_note', { note_id: copy.id, revision: copy.revision })
  await call('purge_note', {
    note_id: trash.id,
    revision: trash.revision,
    title: trash.title,
    permanent: true,
  })
  await call('remove_notebook', { notebook_id: local.id, revision: local.revision, name: local.name })
  await execute(await call('prepare_group_follow', { group_id, revision: g.revision, follow: true }))
  const group = await call('group_topics', { group_id })
  const posted = await execute(
    await call('prepare_group_topic', {
      group_id,
      revision: group.revision,
      title: '下次活动',
      message: '分享一本新书。',
    }),
  )
  assert.equal(posted.action, 'community_topic')
  assert.equal((await call('group_topics', { group_id, query: '下次活动' })).items.length, 1)
  console.log(
    'PASS notes and community MCP: 22 schemas, publication, offline export, removal, follow and identity checks',
  )
}).catch((e) => {
  console.error(e.message)
  process.exitCode = 1
})
