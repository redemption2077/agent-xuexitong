// Student interest groups and note updates. Never navigate to links in a post.
export function createCommunityUI({
  $,
  state,
  sheet,
  esc,
  btn,
  item,
  pill,
  badge,
  icon,
  panel,
  hint,
  empty,
  modal,
  close,
  toast,
  busy,
  call,
  available,
  go,
  currentId,
  shareAction,
  explain,
}) {
  const tabs = [
    ['joined', '我的小组'],
    ['discover', '查找小组'],
    ['feed', '笔记动态'],
  ]
  const feeds = [
    ['following', '关注动态'],
    ['mine', '我的动态'],
    ['all', '全部动态'],
  ]
  const initial = () => ({ query: '', page: 1 })
  const can = (tool) => !state.info.read_only && available(tool)
  const writable = (tool) => can(tool) && can('confirm') && can('cancel')
  const caption = (s) => `<small class="details">${esc(s)}</small>`
  const body = (s) => `<p class="details cm-copy">${esc(s)}</p>`
  const actions = (...items) => `<div class="row wrap cm-actions">${items.join('')}</div>`
  const footer = (...items) => `<footer class="cm-actions">${items.join('')}</footer>`
  const date = (v) =>
    v
      ? new Date(v < 1e11 ? v * 1000 : v).toLocaleString('zh-CN', {
          month: '2-digit',
          day: '2-digit',
          hour: '2-digit',
          minute: '2-digit',
          hour12: false,
        })
      : ''
  const join = (...values) => values.filter(Boolean).join(' · ')
  let tab = 'joined',
    scope = 'following',
    list = initial(),
    topics = null,
    thread = null,
    sending = false
  const refresh = () => go('community')
  function switchTab(to, feed = 'following') {
    tab = to
    scope = feed
    list = initial()
    topics = null
    thread = null
    return refresh()
  }
  function groupList() {
    topics = null
    thread = null
    return refresh()
  }
  function enter(g) {
    topics = { ...initial(), group_id: g.id }
    thread = null
    return refresh()
  }
  function openTopic(r) {
    thread = { topic_id: r.id, reply_page: 1 }
    return refresh()
  }
  function backToTopics() {
    thread = null
    return refresh()
  }
  const switcher = (items, selected, fn) =>
    `<div class="cm-tabs">${items.map(([id, title]) => btn(title, () => fn(id), id === selected ? 'active' : '')).join('')}</div>`
  function search() {
    const q = $('#cm-search').value.trim()
    if (tab === 'discover' && !q) throw new Error('请先填写小组关键词。')
    Object.assign(topics || list, { query: q, page: 1 })
    return refresh()
  }
  document.addEventListener('keydown', (e) => {
    if (e.target.id === 'cm-search' && e.key === 'Enter' && !e.isComposing)
      Promise.resolve().then(search).catch(explain)
  })
  const finder = (placeholder) => `<div class="row cm-finder">
    <input type="search" id="cm-search" placeholder="${esc(placeholder)}" aria-label="${esc(placeholder)}" maxlength="100" value="${esc((topics || list).query)}" autocomplete="off">
    ${btn('搜索', search, 'btn-outline', 'search')}</div>`
  function pages(data) {
    const field = thread ? 'reply_page' : 'page'
    const where = thread || topics || list
    const page = where[field]
    const jump = (to) => {
      where[field] = to
      return refresh()
    }
    return page > 1 || data.next_page
      ? actions(
          page > 1 ? btn('上一页', () => jump(page - 1), 'btn-outline', 'back') : '',
          caption(`第 ${page} 页`),
          data.next_page ? btn('下一页', () => jump(data.next_page), 'btn-outline', 'next') : '',
        )
      : ''
  }
  const warning = (data) => (data.partial && !data.next_page ? hint('当前只显示已读取的部分条目。') : '')
  const media = (r) => (r.media ? caption('包含未展示的附件或富文本，请核对原文。') : '')
  const fallback = (r) => r.title || '无标题'
  function saveFavorite(title, content, tag) {
    if (!can('save_note') || !content) return ''
    return btn(
      '存到本机收藏',
      () => {
        const name = Array.from(title || tag)
          .slice(0, 160)
          .join('')
          .trim()
        modal(
          '存到本机收藏',
          `<h3 class="details">${esc(name)}</h3>` +
            body(content) +
            caption('仅保存上方显示的文字，不复制附件，不向平台发送。') +
            footer(
              btn('取消', close, 'btn-outline'),
              btn('确认保存', async () => {
                const n = state.dialog
                await call('save_note', { title: name, body: content, tags: [tag], favorite: true })
                if (n === state.dialog)
                  modal(
                    '已加入本机收藏',
                    caption('可在笔记与收藏里编辑、导出或移除这份文字副本。') +
                      footer(
                        btn('继续浏览', close, 'btn-outline'),
                        btn('查看笔记与收藏', () => go('notes')),
                      ),
                  )
              }),
            ),
        )
      },
      'text',
      'star',
    )
  }
  async function prepare(tool, args, verb, back) {
    if (!writable(tool) || sending) return
    const seq = state.seq
    const n = modal('正在核对', busy('正在核实本人小组和当前权限…'))
    try {
      const p = await call(tool, args)
      if (n !== state.dialog || seq !== state.seq || p.account_id !== currentId()) {
        await call('cancel', { ticket: p.ticket })
        if (n === state.dialog) throw new Error('账号已变化，请刷新后重新选择。')
        return
      }
      let used = false
      const cancel = async () => {
        if (used) return
        used = true
        await call('cancel', { ticket: p.ticket })
      }
      const send = async () => {
        if (used || sending) return
        used = true
        sending = true
        const version = modal('正在执行', busy('正在读取平台回执，请勿重复提交…'))
        let title,
          content,
          done = false
        try {
          const r = await call('confirm', { ticket: p.ticket, target: p.target })
          done = r.state === 'verified'
          title = done ? '平台已核实' : '结果待核实'
          content = done ? pill(verb + '成功', 'good') : hint('请先在平台核对，不要重复提交。')
        } catch (e) {
          const stop = ['STALE', 'REJECTED', 'NOT_PENDING'].includes(e.code)
          title = stop ? '操作未完成' : '结果待核实'
          content = hint(stop ? e.message : '未取得完整回执。请先在学习通中核对，不要重复提交。', 'error')
        } finally {
          sending = false
        }
        if (version !== state.dialog || seq !== state.seq) {
          toast(title)
          return
        }
        if (done && tool === 'prepare_group_topic' && topics) Object.assign(topics, initial())
        if (done && thread) thread.reply_page = 1
        modal(title, body(p.target) + content + btn('查看最新记录', refresh))
      }
      const v = p.preview
      const review = modal(
        '核对' + verb,
        body(p.target) +
          caption(`${p.account_name} · ${p.account} · ${p.valid_seconds} 秒内有效`) +
          (v.visibility ? hint(v.visibility) : '') +
          (v.title ? `<strong class="details">${esc(v.title)}</strong>` : '') +
          body(v.message) +
          footer(
            btn(
              back ? '返回修改' : '取消',
              async () => {
                try {
                  await cancel()
                } finally {
                  if (state.dialog === review) {
                    if (back) back()
                    else close()
                  }
                }
              },
              'btn-outline',
            ),
            btn('确认' + verb, send),
          ),
      )
      sheet.addEventListener(
        'close',
        () => {
          if (review !== state.dialog && !used) cancel().catch(() => {})
        },
        { once: true },
      )
    } catch (e) {
      if (n === state.dialog)
        modal('无法生成预览', hint(e.message, 'error') + btn(back ? '返回修改' : '关闭窗口', back || close))
    }
  }
  function compose(record, reply, draft = {}) {
    const title = reply ? '回复主话题' : '发布话题'
    const name = reply ? fallback(record) : record.name
    const run = () => {
      const message = $('#cm-message').value.trim()
      const subject = $('#cm-title')?.value.trim() || ''
      if (!reply && !subject) throw new Error('请填写话题标题。')
      if (!message || [...message].length < record.minimum) throw new Error('请检查正文字数。')
      const args = reply
        ? { ...topics, topic_id: record.topic_id }
        : { group_id: record.group_id, title: subject }
      return prepare(
        reply ? 'prepare_group_reply' : 'prepare_group_topic',
        { ...args, revision: record.revision, message },
        reply ? '公开回复' : '公开发布',
        () => compose(record, reply, { title: subject, message }),
      )
    }
    modal(
      title,
      caption('目标 · ' + name) +
        hint('使用本人身份公开发言，请注意小组可见范围。') +
        (reply
          ? ''
          : `<label>话题标题<input id="cm-title" maxlength="100" autocomplete="off" value="${esc(draft.title)}"></label>`) +
        `<label>${reply ? '回复内容' : '话题正文'}<textarea id="cm-message" maxlength="3000" placeholder="输入纯文本">${esc(draft.message)}</textarea></label>` +
        caption(`至少 ${Math.max(record.minimum, 1)} 字，最多 3000 字。`) +
        footer(btn('取消', close, 'btn-outline'), btn('预览' + title, run)),
    )
  }
  async function groups() {
    const discover = tab === 'discover'
    const search = finder(discover ? '输入要查找的小组名' : '搜索已加入的小组')
    if (discover && !list.query)
      return (
        search +
        panel('查找平台小组', `<p class="quiet">输入关键词查看小组简介。加入与申请请在学习通完成。</p>`)
      )
    const data = await call('study_groups', { ...list, discover })
    const rows = data.items
      .map((g, i) => {
        const follow =
          typeof g.following === 'boolean' && writable('prepare_group_follow')
            ? btn(
                g.following ? '取消关注' : '关注小组',
                () =>
                  prepare(
                    'prepare_group_follow',
                    { group_id: g.id, revision: g.revision, follow: !g.following },
                    g.following ? '取消关注' : '关注',
                  ),
                'btn-outline',
              )
            : ''
        const counts = join(
          g.member_count != null ? g.member_count + ' 名成员' : '',
          g.topic_count != null ? g.topic_count + ' 条话题' : '',
        )
        return `<section class="cm-group panel"><div class="row">${badge('community', i)}
        <div class="grow"><h2>${esc(g.name)}</h2>${caption(counts || '学习小组')}</div>
        ${g.following ? pill('已关注', 'good') : ''}</div>
        ${body(g.description || '暂无小组简介')}
        ${actions(
          g.can_open ? btn('进入小组', () => enter(g), 'btn', 'next') : '',
          follow,
          saveFavorite(g.name, g.description || g.name, '小组资料'),
        )}</section>`
      })
      .join('')
    return `${search}${caption(discover ? '仅显示查询到的小组简介，加入申请请在官方客户端完成。' : '查看本人已加入的兴趣小组。关注不会改变成员身份。')}
      <div class="cm-grid">${rows || empty('当前范围未找到小组。')}</div>${warning(data)}${pages(data)}`
  }
  async function topicList() {
    const request = { ...topics }
    const data = await call('group_topics', request)
    const create =
      data.can_post && writable('prepare_group_topic')
        ? btn('发布话题', () => compose(data, false), 'btn', 'add')
        : ''
    const rows = data.items
      .map((r) =>
        item(
          `<div class="row between wrap"><h3>${esc(fallback(r))}</h3>
       ${r.pinned ? pill('置顶', 'warn') : r.locked ? pill('已锁定', 'neutral') : ''}</div>
       ${body(r.excerpt)}${caption(join(r.author, date(r.created), r.replies != null ? r.replies + ' 条回复' : ''))}${media(r)}`,
          () => openTopic(r),
          'cm-post',
        ),
      )
      .join('')
    return `<div class="row wrap between">${btn('返回小组', groupList, 'text', 'back')}${create}</div>
      ${finder('在小组内搜索话题')}
      ${!data.can_post && !state.info.read_only ? hint('当前小组未开放可核实的纯文本发布权限。', 'info') : ''}
      ${panel(data.name, `<div class="list">${rows || empty('当前主话题区没有可见条目。')}</div>`)}
      ${warning(data)}${pages(data)}`
  }
  async function topicDetail() {
    const record = await call('group_topic', { ...topics, ...thread })
    const reply =
      record.can_reply && writable('prepare_group_reply')
        ? btn('回复主话题', () => compose(record, true), 'btn', 'message')
        : ''
    const rows = record.replies
      .map(
        (r) => `<div class="cm-reply stack tight"><div class="row between wrap">
      <strong>${esc(r.mine ? '我' : r.author || '小组成员')}</strong>${caption(date(r.created))}</div>
      ${body(r.content)}${media(r)}</div>`,
      )
      .join('')
    return `<div class="row wrap between">${btn('返回话题列表', backToTopics, 'text', 'back')}${caption(record.name)}</div>
      ${panel(
        fallback(record),
        `<div class="stack">${caption(record.author)}${body(record.content)}${media(record)}
        ${actions(
          reply,
          saveFavorite(fallback(record), record.content, '小组话题'),
          record.content
            ? shareAction({ kind: 'group_topic', ...topics, topic_id: record.topic_id }, '引用话题到笔记')
            : '',
        )}</div>`,
      )}
      ${panel('话题回复', `<div class="list">${rows || empty('尚无可见的文字回复。')}</div>`)}
      ${warning(record)}${pages(record)}`
  }
  async function feed() {
    const data = await call('note_feed', { scope, ...list })
    const entries = data.items
      .map(
        (r) => `<article class="cm-entry panel stack">
      <div class="row">${badge('notes', 3)}<div class="grow"><h3>${esc(r.author || '学习通用户')}</h3>${caption(date(r.updated))}</div></div>
      <div class="stack tight">${r.title ? `<h2>${esc(r.title)}</h2>` : ''}${body(r.content)}${media(r)}</div>
      <div class="row wrap between">${caption(join(r.likes != null ? r.likes + ' 个赞' : '', r.replies != null ? r.replies + ' 条回复' : ''))}
        ${saveFavorite(r.title || '笔记摘录', r.content, '笔记动态')}</div></article>`,
      )
      .join('')
    return `${switcher(feeds, scope, (v) => switchTab('feed', v))}${finder('搜索笔记动态')}
      ${caption('显示平台返回的可见笔记文字。收藏后保存在本机。')}
      ${entries || empty('这一页没有可见的笔记文字。')}${data.omitted ? caption('已略去 ' + data.omitted + ' 条其他类型或无可见内容的动态。') : ''}
      ${warning(data)}${pages(data)}`
  }
  async function page() {
    const nav = switcher(tabs, tab, switchTab)
    try {
      const html = thread
        ? await topicDetail()
        : topics
          ? await topicList()
          : tab === 'feed'
            ? await feed()
            : await groups()
      return `<div class="deck cm-board">${nav}${html}</div>`
    } catch (e) {
      return `<div class="deck cm-board">${nav}${panel(
        '暂时无法读取',
        `<div class="stack">${hint(e.message, 'error')}${actions(
          btn('重试', refresh, 'btn-outline', 'sync'),
          btn('我的小组', () => switchTab('joined'), 'text', 'back'),
        )}</div>`,
      )}</div>`
    }
  }
  return { page }
}
