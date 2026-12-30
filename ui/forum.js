// Course discussion. Reading a list and opening a topic are separate operations.
export function createForumUI(ctx) {
  const {
    $,
    app,
    sheet,
    state,
    esc,
    act,
    btn,
    item,
    line,
    hint,
    empty,
    panel,
    pill,
    busy,
    icon,
    modal,
    close,
    toast,
    call,
    available,
    go,
    currentId,
    courseList,
  } = ctx
  const limit = 12
  let owner,
    courseKey = '',
    query = '',
    filter = 'all',
    offset = 0,
    trail = []

  function reset() {
    query = ''
    filter = 'all'
    offset = 0
  }
  function forCourse(course) {
    owner = currentId()
    courseKey = typeof course === 'string' ? course : course.key
    trail = []
    reset()
    return go('forum')
  }
  const reload = () => go('forum')
  const back = () => {
    trail.pop()
    reset()
    return reload()
  }
  const search = () => {
    query = $('#fm-search').value.trim()
    offset = 0
    return reload()
  }
  app.addEventListener('keydown', (e) => {
    if (e.target.id === 'fm-search' && e.key === 'Enter' && !e.isComposing) {
      e.preventDefault()
      search().catch(ctx.explain)
    }
  })
  app.addEventListener('change', (e) => {
    if (e.target.id === 'fm-course') forCourse(e.target.value).catch(ctx.explain)
  })
  const active = (dialog, id) => state.dialog === dialog && sheet.open && currentId() === id
  const excerpt = (t) =>
    `<div class="fm-excerpt stack tight"><h3>${esc(t.title)}</h3><p class="details">${esc(t.summary || '')}</p><small>${esc([t.scope, t.time, t.mine ? '我发布的' : ''].filter(Boolean).join(' · '))}</small></div>`
  const locate = (t) => ({ course: courseKey, folder: t.folder || '', topic_key: t.topic_key })
  const args = (t) => ({ ...locate(t), revision: t.revision })
  const original = (r) =>
    r
      ? `<div class="fm-quote"><small>回复发言 #${esc(r.id)}</small><p class="details">${esc(r.content || '附件发言')}</p></div>`
      : ''
  const inner = (s) => `<p class="fm-text">${esc(s || '')}</p>`
  const verbs = {
    open: '阅读',
    post: '发帖',
    reply: '回复',
    delete: '删除话题',
    like: '点赞',
    unlike: '取消点赞',
  }

  async function prepare(action, params, restore) {
    const n = state.dialog,
      id = currentId()
    if (id !== owner) return toast('账号已切换，请重新打开讨论区。')
    const p = await call('prepare_forum_' + (action === 'unlike' ? 'like' : action), params, id)
    if (!active(n, id)) return
    if (p.account_id !== id || p.state !== 'preview') throw new Error('请重新核对当前账号。')
    const v = p.preview,
      title = verbs[action],
      deleting = action === 'delete'
    const cancel = async () => {
      const m = state.dialog
      await call('cancel', { ticket: p.ticket }, id)
      if (active(m, id)) return restore()
    }
    const send = async () => {
      if (id !== currentId()) return toast('请在原账号操作。')
      const m = modal('正在' + title, busy('正在核对平台记录…'))
      let r
      try {
        r = await call('confirm', { ticket: p.ticket, target: p.target }, id)
      } catch (e) {
        if (active(m, id))
          modal('请核实操作', hint(e.message, 'error') + btn('返回列表', reload, 'btn-outline'))
        return
      }
      if (!active(m, id)) return
      if (action === 'open' && r.state === 'opened' && r.topic) return thread(r.topic)
      const checked = r.verified === true && r.state === 'verified'
      modal(
        checked ? '已核实' + title : '请核实操作',
        hint(r.message, checked ? 'info' : '') +
          `<footer>${btn(
            '刷新列表',
            () => {
              if (action === 'post') {
                reset()
                trail = []
              }
              return reload()
            },
            'btn',
            'sync',
          )}</footer>`,
      )
    }
    const notice =
      action === 'open'
        ? v.include_class
          ? '此次同时读取平台允许查看的同学回复。'
          : '此次只展示本人回复。'
        : ''
    modal(
      '核对' + title,
      `<div class="stack tight"><strong class="details">${esc(p.target)}</strong>
      <small>当前账号 · ${esc(p.account)}　${esc(p.valid_seconds)} 秒内有效</small></div>
      ${v.topic ? excerpt(v.topic) : ''}${original(v.reply_to)}
      ${v.title ? `<h3 class="details">${esc(v.title)}</h3>` : ''}${v.message ? inner(v.message) : ''}
      ${deleting ? `<strong>当前显示 ${esc(v.topic.reply_count)} 条回复</strong>` : ''}
      ${hint([v.effect || v.visibility, notice].filter(Boolean).join(''), deleting ? 'error' : action === 'open' ? '' : 'info')}
      <footer class="wrap">${btn(action === 'post' || action === 'reply' ? '返回修改' : '取消', cancel, 'btn-outline')}${btn('确认' + title, send, deleting ? 'btn danger' : 'btn')}</footer>`,
    )
  }

  function editor(board, t = null, parent = null, title = '', body = '') {
    const reply = Boolean(t)
    const submit = () => {
      const subject = reply ? '' : $('#fm-subject').value
      const text = $('#fm-message').value
      if (!text.trim() || (!reply && !subject.trim()))
        return toast(reply ? '请输入回复正文。' : '请填写标题与正文。')
      if (reply && (text.trim().length < t.minimum || text.length > t.maximum))
        return toast('请按页面字数要求填写。')
      const params = reply
        ? { ...locate(t), reply_revision: t.reply_revision, reply_id: parent?.id || '', message: text }
        : { course: courseKey, revision: board.revision, title: subject, message: text }
      return prepare(reply ? 'reply' : 'post', params, () => editor(board, t, parent, subject, text))
    }
    modal(
      reply ? '回复话题' : '新话题',
      `<div class="stack tight"><strong class="details">${esc(reply ? t.title : board.course.name)}</strong>
      <small>${esc(reply ? '实名回复 · ' + t.scope + '可见' : '以本人身份发布到本班 · ' + board.course.key)}</small></div>
      ${original(parent)}
      ${reply ? '' : `<label>话题标题<input id="fm-subject" maxlength="200" autocomplete="off" value="${esc(title)}"></label>`}
      <label>${reply ? '回复正文' : '话题正文'}<textarea id="fm-message" maxlength="${reply ? t.maximum : 3000}" rows="6" placeholder="请输入纯文本">${esc(body)}</textarea></label>
      <small>${reply ? `本话题要求 ${esc(t.minimum)}–${esc(t.maximum)} 字。` : '标题最多 200 字，正文最多 3000 字。'}只填写准备公开发表的内容。</small>
      <footer class="wrap">${btn('返回', () => (reply ? thread(t) : close()), 'btn-outline')}${btn(reply ? '核对回复' : '核对发帖', submit, 'btn', 'forum')}</footer>`,
    )
  }
  function thread(t) {
    const respond = t.writable && available('prepare_forum_reply')
    const rows = t.replies
      .map(
        (r) => `<article class="fm-reply">
      <div class="row wrap between"><strong>${r.mine ? '我' : '课程成员'} · #${esc(r.id)}</strong><small>${esc(r.time)}</small></div>
      ${r.parent_id ? `<small>回复 #${esc(r.parent_id)}</small>` : ''}${inner(r.content)}
      ${r.has_attachment ? '<small>含附件，请在官方页面查看。</small>' : ''}
      ${respond && !r.mine && !r.parent_id ? btn('回复这条发言', () => editor(null, t, r), 'text', 'forum') : ''}</article>`,
      )
      .join('')
    const peers =
      !t.include_class && t.class_visible && available('prepare_forum_open')
        ? btn(
            '查看同学回复',
            () => prepare('open', { ...args(t), include_class: true }, () => thread(t)),
            'text',
          )
        : ''
    modal(
      '课程话题',
      `<section class="stack tight"><h2 class="details">${esc(t.title)}</h2><small>${esc([t.course.name, t.scope, t.time].filter(Boolean).join(' · '))}</small>${inner(t.content)}</section>
      ${t.content_truncated ? hint('正文过长，当前仅展示前 60000 字。') : ''}
      ${t.has_attachment ? hint('本话题还有附件，请在官方页面内查看。') : ''}
      <div class="row wrap between"><h3>${t.include_class && t.class_visible ? '可见回复' : '我的回复'}</h3>${peers}</div>
      <div class="fm-replies">${rows || empty('暂无可显示的回复')}</div>
      ${!t.class_visible ? hint('平台尚未确认可查看同学的发言。') : ''}
      ${!t.replies_complete ? hint('回复未能全部读取，请在官方页面核实。') : ''}
      ${!t.writable ? hint('目前无法核实回复权限、输入限制或开放时段。') : ''}
      <footer class="wrap">${btn('回到列表', reload, 'btn-outline')}${respond ? btn('回复话题', () => editor(null, t), 'btn', 'forum') : ''}</footer>`,
    )
  }
  async function summary(row) {
    const id = currentId(),
      n = modal('话题摘要', busy())
    const t = await call('forum_topic', locate(row), id)
    if (!active(n, id)) return
    const restore = () => summary(t)
    const watch = async () => {
      const dialog = state.dialog
      const r = await call('forum_follow', { ...args(t), following: !t.following_local }, id)
      if (active(dialog, id)) {
        await reload()
        toast(r.message)
      }
    }
    const controls = [
      available('forum_follow')
        ? btn(t.following_local ? '取消本机关注' : '本机关注', watch, 'btn-outline', 'star')
        : '',
      t.can_like && available('prepare_forum_like')
        ? btn(
            t.liked ? '取消点赞' : '点赞',
            () => prepare(t.liked ? 'unlike' : 'like', { ...args(t), liked: !t.liked }, restore),
            'btn-outline',
          )
        : '',
      t.can_delete && available('prepare_forum_delete')
        ? btn('删除本人话题', () => prepare('delete', args(t), restore), 'text fm-remove')
        : '',
    ].join('')
    const allowed = available('prepare_forum_open')
    modal(
      '话题摘要',
      `<small>${esc(t.course.name)} · ${esc(t.course.key)}</small>${excerpt(t)}
      <small>${esc(stats(t))}</small>${controls ? `<div class="row wrap fm-controls">${controls}</div>` : ''}
      ${
        allowed
          ? `<label class="fm-check"><input type="checkbox" id="fm-peers">同时显示本班获准查看的回复</label>
        ${hint('打开全文可能产生平台阅读记录。')}
        <footer class="wrap">${btn('返回列表', close, 'btn-outline')}${btn('核对阅读', () => prepare('open', { ...args(t), include_class: $('#fm-peers').checked }, restore), 'btn', 'book')}</footer>`
          : hint('只读模式仅展示列表摘要，不打开可能产生阅读记录的全文。')
      }`,
    )
  }
  function stats(t) {
    return [
      t.reply_count != null ? t.reply_count + ' 条回复' : '',
      t.praise_count != null ? t.praise_count + ' 个赞' : '',
      t.replied ? '已回复' : '',
      t.following_local ? '本机关注' : '',
      t.read === false ? '未读' : t.read === true ? '已读' : '',
      t.unread_replies > 0 ? t.unread_replies + ' 条未读回复' : '',
    ]
      .filter(Boolean)
      .join(' · ')
  }
  function card(t) {
    return item(
      `<span class="fm-topic-head">${t.pinned ? pill('置顶') : ''}${t.featured ? pill('精华', 'warn') : ''}${t.mine ? pill('我的', 'good') : ''}
      <strong>${esc(t.title)}</strong></span>
      <span class="fm-preview">${esc(t.summary || (t.has_attachment ? '含附件' : '打开摘要了解详情'))}</span>
      <small>${esc([t.scope, t.time, stats(t)].filter(Boolean).join(' · '))}</small>`,
      () => summary(t),
      'fm-topic',
    )
  }
  async function page() {
    const id = currentId()
    const courses = (await courseList()).filter((c) => !c.archived || (owner === id && courseKey === c.key))
    if (!courses.length) return panel('课程讨论区', empty('当前账号暂无可选课程。'))
    if (owner !== id || !courses.some((c) => c.key === courseKey)) {
      owner = id
      courseKey = courses[0].key
      trail = []
      reset()
    }
    const folder = trail.at(-1)?.folder || ''
    const data = await call(
      'course_forum',
      {
        course: courseKey,
        folder,
        query,
        offset,
        limit,
        mine: filter === 'mine',
        following: filter === 'following',
      },
      id,
    )
    const choose = (value) => {
      filter = value
      offset = 0
      return reload()
    }
    const move = (value) => {
      offset = value
      return reload()
    }
    const nav = [
      ['all', '全部话题'],
      ['mine', '我发布的'],
      ['following', '本机关注'],
    ]
      .map(
        ([value, label]) =>
          `<button type="button" aria-pressed="${value === filter}" data-act="${act(() => choose(value))}">${label}</button>`,
      )
      .join('')
    const directories = data.folders
      .map((f) =>
        line(
          'file',
          f.name,
          f.scope,
          () => {
            trail.push(f)
            reset()
            return reload()
          },
          2,
        ),
      )
      .join('')
    const title = trail.at(-1)?.name || data.course.name
    const pages =
      data.next_offset != null || offset
        ? `<div class="row wrap fm-pages">
      ${offset ? btn('上一页', () => move(Math.max(0, offset - limit)), 'btn-outline') : ''}
      ${data.next_offset != null ? btn('下一页', () => move(data.next_offset), 'btn-outline') : ''}</div>`
        : ''
    return `<div class="fm-page stack"><div class="fm-top">
      <label class="fm-course">${icon('book')}<select id="fm-course" aria-label="讨论课程">
      ${courses.map((c) => `<option value="${esc(c.key)}" ${c.key === courseKey ? 'selected' : ''}>${esc(c.name)} · ${esc(c.key)}</option>`).join('')}</select></label>
      ${data.can_post && available('prepare_forum_post') ? btn('新话题', () => editor(data), 'btn', 'add') : ''}</div>
      <div class="fm-layout">
      <section class="panel fm-board">
        ${trail.length ? btn('上级目录', back, 'text', 'back') : ''}
        <div class="fm-title"><h2>${esc(title)}</h2>${btn('刷新', reload, 'text', 'sync')}</div>
        <div class="fm-search"><input type="search" id="fm-search" aria-label="按话题标题搜索" maxlength="120" placeholder="按话题标题搜索" value="${esc(query)}">${btn('搜索', search, 'btn-outline', 'search')}</div>
        <div class="fm-tabs">${nav}</div>
        ${!data.complete ? hint('当前目录未查完，搜索和筛选只覆盖已读取的话题。') : ''}
        ${data.post_reason ? hint(data.post_reason, 'info') : ''}
        ${filter === 'following' ? '<small>只保存在本机当前账号，退出账号时清除。</small>' : ''}
        ${data.items.map(card).join('') || empty('当前目录和筛选下没有可见话题。')}${pages}
      </section>
      <div class="stack fm-rail">${directories ? panel('讨论目录', '<div class="list">' + directories + '</div>') : ''}
        ${panel('阅读范围', `<div class="stack tight"><p>显示本班和全课的普通话题。查看全文前会请你确认阅读。</p><small>本机关注只在此账号保存，不会向平台发出订阅请求。</small></div>`)}
      </div>
      </div>
    </div>`
  }
  return { page, forCourse }
}
