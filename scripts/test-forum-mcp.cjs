const assert = require('node:assert/strict')
const test = require('./student-stdio.cjs')
test(async ({ catalog, schemas, readOnly, call }) => {
  const names = [
    'course_forum',
    'forum_topic',
    'prepare_forum_open',
    'prepare_forum_post',
    'prepare_forum_reply',
    'prepare_forum_like',
    'prepare_forum_delete',
    'forum_follow',
  ]
  for (const [i, name] of names.entries()) {
    const tool = catalog.find((t) => t.name === 'ax_' + name)
    if (readOnly && i > 1) {
      assert(!tool)
      continue
    }
    assert.equal(tool.annotations.readOnlyHint, i < 2)
    assert.deepEqual(tool.inputSchema.required, schemas[name].required)
    assert.equal(tool.inputSchema.additionalProperties, false)
  }
  const base = { course: '11:21', account_id: 'primary' }
  const board = await call('course_forum', base)
  assert.equal(board.count, 3)
  const top = board.items[0]
  const locator = { ...base, topic_key: top.topic_key }
  const summary = await call('forum_topic', locator)
  assert.equal(summary.summary_only, true)
  assert.equal(summary.read, false)
  assert(!Object.hasOwn(summary, 'replies'))
  await call('forum_topic', { ...locator, account_id: 'demo2' }, 'FORUM_TOPIC_MISSING')
  if (!readOnly) {
    const book = { ...locator, revision: summary.revision }
    const commit = async (p, state) => {
      assert.equal(p.state, 'preview')
      const args = { ticket: p.ticket, target: p.target, account_id: p.account_id }
      const result = await call('confirm', args)
      assert.equal(result.state, state)
      await call('confirm', args, 'NOT_PENDING')
      return result
    }
    await call('prepare_forum_delete', book, 'FORUM_DELETE_DENIED')
    await call('forum_follow', { ...book, following: true })
    assert.equal((await call('course_forum', { ...base, following: true })).count, 1)
    const approved = await call('prepare_forum_open', { ...book, include_class: true })
    assert.equal((await call('forum_topic', locator)).read, false)
    const { topic } = await commit(approved, 'opened')
    assert.equal((await call('forum_topic', locator)).read, true)
    assert.equal(topic.replies.length, 1)
    const reply = {
      ...locator,
      reply_revision: topic.reply_revision,
      reply_id: topic.replies[0].id,
      message: '我会比较黄昏和清晨天光的颜色。',
    }
    await commit(await call('prepare_forum_reply', reply), 'verified')
    await call('prepare_forum_reply', reply, 'DUPLICATE')
    await commit(await call('prepare_forum_like', { ...book, liked: true }), 'verified')
    const p = await call('prepare_forum_post', {
      ...base,
      revision: board.revision,
      title: '画材的选择',
      message: '大家常用什么颜料和纸张？',
    })
    const personal = await commit(p, 'verified')
    const mine = await call('forum_topic', { ...base, topic_key: personal.topic_key })
    assert(mine.mine)
    await commit(
      await call('prepare_forum_delete', { ...base, topic_key: personal.topic_key, revision: mine.revision }),
      'verified',
    )
    await call('forum_topic', { ...base, topic_key: personal.topic_key }, 'FORUM_TOPIC_MISSING')
  }
  console.log(
    'PASS course forum schemas and stdio MCP',
    readOnly ? 'read-only' : 'read, reply, like, follow, post and author removal',
  )
}).catch((e) => {
  console.error(e)
  process.exitCode = 1
})
