// Real stdio and CLI operations against disposable, explicitly isolated local accounts.
const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const { createHash } = require('node:crypto')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { demo, report, approval, count } = require('./test-classroom-mcp.cjs')
const binary = path.resolve(
  process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt'),
)
const selected = ({ name, revision }) => ({ name, revision })
const sha = (text) => createHash('sha256').update(text, 'utf8').digest('hex')
const local = ['inbox_create_text', 'inbox_rename', 'inbox_to_offline', 'inbox_remove']
const writableDrive = [
  'drive_download',
  'drive_stage',
  'prepare_drive_mkdir',
  'prepare_drive_upload',
  'prepare_drive_rename',
  'prepare_drive_move',
  'prepare_drive_trash',
  'prepare_drive_restore',
  'prepare_drive_purge',
  'prepare_drive_pin',
  'prepare_drive_share',
]
const read = ['inbox', 'inbox_file', 'inbox_image', 'drive', 'drive_search', 'drive_trash', 'drive_quota']

function cli() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'axxt-inbox-cli-'))
  let n = 0
  const invoke = (...args) => {
    const out = spawnSync(binary, [...args, '--json'], {
      cwd: home,
      env: {
        HOME: home,
        TMPDIR: home,
        AXXT_HOME: path.join(home, 'profiles'),
        AXXT_DOWNLOADS: path.join(home, 'downloads'),
      },
      encoding: 'utf8',
      timeout: 10000,
    })
    assert.equal(out.status, 0, args[0])
    n++
    const r = JSON.parse(out.stdout)
    assert.equal(r.ok, true)
    return r.data
  }
  try {
    const profile = invoke('account-create', '--name', '合成测试')
    const file = '草稿.md'
    const actor = ['--account-id', profile.id]
    const text = '学习札记\n\n第二段'
    const created = invoke('inbox-create-text', '--name', file, '--text', text, ...actor)
    assert.equal(created.sha256, sha(text))
    assert.equal(invoke('inbox').total, 0)
    assert.equal(invoke('inbox-file', '--name', file, '--preview', ...actor).text, text)
    const args = ['inbox-remove', '--name', file, '--revision', created.revision, ...actor]
    const waiting = invoke(...args)
    assert.equal(waiting.state, 'awaiting_confirmation')
    assert.equal(invoke(...args, '--confirmation', waiting.confirmation).removed, true)
    assert.equal(invoke('account-remove', '--account-id', profile.id, '--name', '合成测试').removed, true)
    console.log('PASS', n, 'fresh CLI processes, local files without signing in')
  } finally {
    fs.rmSync(home, { recursive: true, force: true })
  }
}

async function drive({ call, catalog }) {
  for (const name of [...read, ...writableDrive, ...local]) assert.ok(catalog.has('ax_' + name), name)
  for (const name of read) assert.equal(catalog.get('ax_' + name).annotations.readOnlyHint, true)
  for (const name of local) assert.equal(catalog.get('ax_' + name).annotations.openWorldHint, false)
  for (const name of ['inbox_remove', 'inbox_rename'])
    assert.equal(catalog.get('ax_' + name).annotations.destructiveHint, true)
  async function mutate(op, args) {
    const plan = await call('prepare_drive_' + op, args)
    assert.equal(plan.account_id, 'primary')
    assert.equal(plan.state, 'preview')
    const done = await call('confirm', approval(plan))
    assert.equal(done.verified, true)
    await call('confirm', approval(plan), 'NOT_PENDING')
    return done
  }
  const where = (row, extra = {}) => ({
    file_id: row.id,
    revision: row.revision,
    ...(row.folder ? { folder: row.folder } : {}),
    ...extra,
  })
  const name = '读书札记.md'
  const text = '第一行\r\n**在授权范围内阅读**\n<img src="missing">'
  const initial = await call('inbox_create_text', { name, text })
  assert.equal(initial.sha256, sha(text))
  assert.equal(initial.uploaded, false)
  assert.equal((await call('inbox', { account_id: 'demo2' })).total, 0)
  const entry = await call('inbox_file', { name })
  assert.ok(!Object.hasOwn(entry, 'text'))
  assert.equal(
    (await call('inbox_file', { ...selected(entry), preview: true })).text,
    text.replace('\r\n', '\n'),
  )
  await call('inbox_file', { name: '../accounts.json' }, 'BAD_FILE')
  await call('inbox_create_text', { name, text: 'other' }, 'FILE_EXISTS')
  const newFile = await call('inbox_rename', { ...selected(entry), new_name: '第二版.md' })
  assert.equal(newFile.sha256, entry.sha256)
  const offline = await call('inbox_to_offline', selected(newFile))
  assert.equal(offline.source_kept, true)
  assert.equal(offline.sha256, entry.sha256)
  const quota = await call('drive_quota')
  assert.equal(quota.total, '1 GB')
  const folder = '5/' + (await mutate('mkdir', { name: '习题集' })).file_id
  await mutate('upload', { folder, file: newFile.name })
  const pick = async () => (await call('drive', { folder })).items[0]
  await mutate('rename', where(await pick(), { new_name: '云端副本.md' }))
  await mutate('pin', where(await pick(), { pinned: true }))
  await mutate('move', where(await pick(), { destination: '5' }))
  const match = async () => (await call('drive_search', { query: '云端副本' })).items[0]
  const file = await match()
  await call('prepare_drive_trash', where(file, { account_id: 'demo2' }), 'FILE_MISSING')
  const existing = (await call('drive')).items.find((v) => v.id === '91')
  await call('prepare_drive_trash', where(existing, { account_id: 'demo2' }), 'DRIVE_CHANGED')
  const link = await mutate('share', where(file, { confirm_name: file.name }))
  assert.ok(link.share_link.includes('/share/info/offline-demo-'))
  assert.ok(!JSON.stringify(await call('actions')).includes('/share/info/'))
  await mutate('trash', where(await match()))
  const trash = async () => (await call('drive_trash')).items[0]
  await mutate('restore', where(await trash()))
  await mutate('trash', where(await match()))
  await mutate('purge', where(await trash(), { confirm_name: file.name }))
  assert.equal((await call('drive_trash')).items.length, 0)
  const photo = await call('drive_stage', { file_id: '92' })
  const image = await call('inbox_image', { name: photo.name })
  assert.equal(image.mime, 'image/png')
  assert.ok(image.width > 0 && image.height > 0 && !Object.hasOwn(image, 'base64'))
  const summary = await call('inbox_file', { name: photo.name })
  const p = await call('inbox_remove', selected(summary))
  const decision = { ...selected(summary), confirmation: p.confirmation }
  assert.equal((await call('inbox_remove', { ...decision, cancel: true })).removed, false)
  await call('inbox_remove', decision, 'STALE')
  const next = await call('inbox_remove', selected(summary))
  assert.equal((await call('inbox_remove', { ...decision, confirmation: next.confirmation })).removed, true)
  const other = { account_id: 'demo2' }
  const copy = await call('inbox_create_text', { ...other, name, text })
  await call('logout', other)
  await call('account_remove', { ...other, name: '沈遥' }, 'ACCOUNT_NOT_EMPTY')
  const ready = await call('inbox_remove', { ...other, ...selected(copy) })
  await call('inbox_remove', { ...other, ...selected(copy), confirmation: ready.confirmation })
  assert.equal((await call('account_remove', { ...other, name: '沈遥' })).removed, true)
}

async function main() {
  cli()
  await demo(false, drive)
  await demo(true, async ({ catalog, call, rpc }) => {
    for (const x of read) assert.ok(catalog.has('ax_' + x))
    for (const x of [...local, ...writableDrive]) {
      assert.ok(!catalog.has('ax_' + x))
      await rpc('tools/call', { name: 'ax_' + x, arguments: {} }, true)
    }
    assert.equal((await call('inbox')).total, 0)
    await call('inbox_file', { name: '不存在.txt' }, 'FILE_MISSING')
  })
  console.log(
    'PASS',
    count(),
    'offline MCP requests covering inbox, cloud, offline copies, image blocks and read-only boundaries',
  )
}
main().catch(report)
