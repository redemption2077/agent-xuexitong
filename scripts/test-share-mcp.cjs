// The helper always starts a new local "demo mcp" process.
const assert = require('node:assert/strict')
const test = require('./student-stdio.cjs')
test(async ({ catalog, schemas, readOnly, call }) => {
  const find = (name) => catalog.find((v) => v.name === 'ax_' + name)
  for (const name of ['share_preview', 'save_share', 'stage_notes']) {
    const tool = find(name)
    if (readOnly && name !== 'share_preview') {
      assert.equal(tool, undefined)
      continue
    }
    assert.equal(tool.annotations.readOnlyHint, name === 'share_preview')
    assert.equal(tool.annotations.openWorldHint, name !== 'stage_notes')
    assert.deepEqual(tool.inputSchema, schemas[name])
  }
  const course = '11:21'
  const source = { kind: 'course', course }
  const preview = await call('share_preview', { source })
  assert.ok(preview.text.includes('色彩与构成'))
  assert.equal(preview.account_id, 'primary')
  assert.equal(preview.scope, 'local')
  await call('share_preview', { source: { ...source, url: 'https://example.invalid' } }, 'INVALID_INPUT')
  if (readOnly) {
    console.log('PASS read-only citation preview schema and routing')
    return
  }
  const args = {
    source,
    revision: preview.revision,
    excerpt: '色彩与构成',
    title: '导读',
    tags: ['复习'],
    favorite: true,
  }
  await call('save_share', { ...args, account_id: 'demo2' }, 'STALE')
  await call('save_share', { ...args, excerpt: '内容被篡改' }, 'BAD_EXCERPT')
  const saved = await call('save_share', args)
  assert.equal(saved.uploaded, false)
  const {
    items: [book],
  } = await call('book_search', { query: '色彩' })
  const bookSource = { kind: 'book', book_id: book.book_id }
  const data = await call('share_preview', { source: bookSource })
  const append = {
    source: bookSource,
    revision: data.revision,
    excerpt: data.text,
    append_to: saved.id,
    append_revision: saved.revision,
  }
  const mixed = await call('save_share', append)
  assert.ok(mixed.body.startsWith(saved.body))
  assert.ok(mixed.body.includes('图书书目'))
  assert.equal(mixed.favorite, true)
  assert.equal(mixed.appended, true)
  await call('save_share', append, 'STALE')
  const selected = { name: '混合摘录.md', items: [{ note_id: saved.id, revision: mixed.revision }] }
  const file = await call('stage_notes', selected)
  assert.equal(file.state, 'awaiting_confirmation')
  assert.equal(file.uploaded, false)
  assert.equal((await call('inbox')).total, 0)
  const checked = { ...selected, confirmation: file.confirmation }
  await call('stage_notes', { ...checked, name: '错名.md' }, 'STALE')
  const staged = await call('stage_notes', checked)
  assert.equal(staged.uploaded, false)
  assert.equal(staged.created, true)
  assert.equal((await call('inbox_file', { name: staged.name, preview: true })).text, file.markdown)
  await call('stage_notes', checked, 'FILE_EXISTS')
  assert.deepEqual(await call('actions'), [])
  assert.equal((await call('notes', { tag: '复习' })).total, 1)
  assert.equal((await call('inbox', { account_id: 'demo2' })).total, 0)
  console.log('PASS cross-domain MCP: source revisions, partial text, append and no-clobber staging')
}).catch((e) => {
  console.error(e.message)
  process.exitCode = 1
})
