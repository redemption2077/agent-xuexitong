// Render all course and sender content as plain text. A detail read does not
// click through to the platform. Only the explicit preview flow can do that.
export function createNoticesUI(ctx) {
  const {
    $,
    sheet,
    esc,
    state,
    btn,
    item,
    line,
    empty,
    hint,
    busy,
    panel,
    pill,
    modal,
    close,
    call,
    available,
    toast,
    go,
    currentId,
    courseList,
    courseSection,
    offlineDownload,
  } = ctx
  const defaults = () => ({
    keyword: '',
    sender: '',
    from_day: '',
    through_day: '',
    status: 'all',
    attachment: 'all',
  })
  let account,
    query = defaults(),
    mode = 'inbox',
    history = [],
    courseOffset = 0,
    bulletinQuery = '',
    timer,
    changes = null
  let polling = false,
    shownDue = ''
  const actionNames = { read: '标记已读', receipt: '确认收到', reply: '发布回复' }
  const states = {
    all: '全部通知',
    unread: '平台未读',
    read: '平台已读',
    unknown: '状态未知',
    awaiting_receipt: '待回执',
    starred: '星标',
    reminders: '已设提醒',
    due: '到期提醒',
    local_read: '本机已读',
    local_unread: '本机未读',
  }
  const kinds = {
    all: '不限类型',
    any: '有附件',
    file: '文件',
    work: '作业',
    exam: '考试',
    image: '图片',
    task: '任务',
    web: '网页',
    other: '其他',
  }
  const stamp = (time) => new Date(time * 1000 + 8 * 3600000).toISOString().slice(0, 16).replace('T', ' ')
  const current = (id, n) => currentId() === id && state.dialog === n
  const writeable = (name) => available(name) && !state.info.read_only
  const row = (html) => '<div class="row wrap">' + html + '</div>'
  const stack = (html) => '<div class="stack">' + html + '</div>'
  const section = (html) => '<div class="list">' + html + '</div>'
  const opt = (options, value) =>
    Object.entries(options)
      .map(
        ([k, v]) =>
          '<option value="' + esc(k) + '"' + (k === value ? ' selected' : '') + '>' + esc(v) + '</option>',
      )
      .join('')
  const platform = (n) =>
    n.unread === true
      ? pill('平台未读')
      : n.unread === false
        ? pill('平台已读', 'good')
        : pill('状态未知', 'neutral')
  function localLabels(n) {
    const m = n.local || {}
    return (
      (m.starred ? pill('星标', 'warn') : '') +
      (m.read != null ? pill(m.read ? '本机已读' : '本机未读', 'neutral') : '') +
      (m.remind_at ? pill(m.due ? '提醒已到' : stamp(m.remind_at), m.due ? 'warn' : 'neutral') : '')
    )
  }
  function list(rows) {
    if (!rows?.length) return empty('没有符合条件的通知')
    return section(
      rows
        .map((n) =>
          item(
            '<div class="row">' +
              (n.unread === true ? '<span class="unread"></span>' : '') +
              '<h3 class="grow trunc">' +
              esc(n.title || '无标题通知') +
              '</h3>' +
              (n.change ? pill(n.change === 'updated' ? '内容变动' : '首次发现') : '') +
              (n.receipt_required && n.receipt_confirmed !== true ? pill('待回执', 'warn') : '') +
              '</div><p class="trunc">' +
              esc(n.body || '查看通知') +
              '</p>' +
              '<div class="row wrap"><small>' +
              esc([n.sender, n.time].filter(Boolean).join(' · ')) +
              '</small>' +
              (n.attachments?.length ? '<small>' + esc(n.attachments.length) + ' 个附件</small>' : '') +
              localLabels(n) +
              '</div>',
            () => open(n),
            'notice nt-entry',
          ),
        )
        .join(''),
    )
  }
  function files(n) {
    if (!n.attachments?.length && !n.attachments_incomplete) return ''
    const output = n.attachments
      .map((f, i) => {
        const title = f.title || kinds[f.kind] || '附件'
        const meta = [kinds[f.kind] || '附件', f.bytes ? Math.ceil(f.bytes / 1024) + ' KiB' : ''].filter(
          Boolean,
        )
        if (f.downloadable && writeable('notice_file')) {
          return line(
            'down',
            title,
            meta.concat('保存到离线资料').join(' · '),
            () =>
              offlineDownload('notice_file', {
                notice_key: n.notice_key,
                revision: n.revision,
                ref: f.ref,
                ...(n.course ? { course: n.course } : {}),
              }),
            i,
          )
        }
        if (f.kind === 'work' && f.course_id && f.clazz_id) {
          return line(
            'work',
            title,
            '查找课程作业',
            async () => {
              const id = currentId(),
                d = state.dialog
              const course = (await courseList()).find((c) => c.key === f.course_id + ':' + f.clazz_id)
              if (!current(id, d)) return
              if (!course) return toast('当前账号未找到这门课程')
              await courseSection(course, 'homework', '课程作业')
            },
            i,
          )
        }
        if (f.kind === 'exam') return line('exam', title, '查看考试列表，不会开始考试', () => go('exam'), i)
        return (
          '<div class="notice"><h3 class="details">' +
          esc(title) +
          '</h3><small>' +
          esc(meta.concat(f.downloadable ? '当前为只读' : '没有可直接下载的地址').join(' · ')) +
          '</small></div>'
        )
      })
      .join('')
    return (
      '<h3>附件</h3>' +
      section(output) +
      (n.attachments_incomplete ? hint('部分附件无法解析，请核对原文。') : '')
    )
  }
  function announcement(c, rows) {
    return rows
      .map(
        (n) =>
          '<div class="notice nt-announcement"><h3>' +
          esc(n.course_name || c?.name || '') +
          ' · ' +
          esc(n.label || '课程公告') +
          '</h3><p class="details">' +
          esc(n.content || n.body) +
          '</p>' +
          (n.truncated ? hint('公告内容过长，仅显示前 60,000 字。') : '') +
          files(n) +
          '</div>',
      )
      .join('')
  }
  async function open(n) {
    const id = currentId(),
      d = modal(n.title || '通知详情', busy())
    try {
      const fresh = await call('notice_detail', { notice_key: n.notice_key }, id)
      if (!current(id, d)) return
      detail(fresh, n.revision && fresh.revision !== n.revision)
    } catch (e) {
      if (!current(id, d)) return
      modal(
        '通知详情',
        hint(e.message, 'error') +
          (n.remind_at && writeable('notice_local')
            ? btn('移除本机提醒', () => mark(n, 'dismiss'), 'btn-outline')
            : ''),
      )
    }
  }
  function detail(n, changed = false) {
    const mine = (n.my_replies || [])
      .map(
        (r) =>
          '<div class="notice"><p class="details">' +
          esc(r.body) +
          '</p><small>' +
          esc(r.time) +
          '</small></div>',
      )
      .join('')
    const actions = []
    if (n.platform_actions && writeable('prepare_notice')) {
      if (n.unread === true)
        actions.push(btn('在平台标记已读', () => preview(n, 'read'), 'btn-outline', 'check'))
      if (n.receipt_required !== false && n.receipt_confirmed !== true)
        actions.push(btn('确认收到', () => preview(n, 'receipt'), n.receipt_required ? 'btn' : 'btn-outline'))
      if (n.can_reply !== false) actions.push(btn('回复通知', () => compose(n), 'btn-outline', 'message'))
    }
    const m = n.local || {}
    const local = !writeable('notice_local')
      ? ''
      : '<h3>仅在本机</h3>' +
        row(
          btn(
            m.starred ? '取消星标' : '加星标',
            () => mark(n, m.starred ? 'unstar' : 'star'),
            'subtle',
            'star',
          ) +
            btn(
              m.read ? '标为本机未读' : '标为本机已读',
              () => mark(n, m.read ? 'unread' : 'read'),
              'subtle',
            ) +
            (m.read == null
              ? btn('标为本机未读', () => mark(n, 'unread'), 'subtle')
              : btn('清除阅读标记', () => mark(n, 'clear_read'), 'subtle')) +
            btn(m.remind_at ? '调整提醒' : '稍后提醒', () => remind(n), 'subtle', 'clock') +
            (m.remind_at ? btn('取消提醒', () => mark(n, 'dismiss'), 'subtle') : ''),
        )
    modal(
      n.title || '通知详情',
      '<small>' +
        esc([n.sender, n.time].filter(Boolean).join(' · ')) +
        '</small>' +
        row(
          platform(n) +
            localLabels(n) +
            (n.receipt_confirmed ? pill('已回执', 'good') : n.receipt_required ? pill('待回执', 'warn') : ''),
        ) +
        (changed ? hint('通知已更新，以下显示最新内容。') : '') +
        '<p class="details nt-body">' +
        esc(n.body || '本通知没有文字正文。') +
        '</p>' +
        (n.truncated ? hint('正文过长，仅显示前 60,000 字。') : '') +
        files(n) +
        (mine ? '<h3>我的回复</h3>' + section(mine) : '') +
        '<small>查看此处正文不会主动发送已读或回执。</small>' +
        (actions.length ? row(actions.join('')) : '') +
        local,
    )
  }
  async function mark(n, mark, remind_at) {
    const id = currentId(),
      d = state.dialog
    await call('notice_local', { notice_key: n.notice_key, mark, ...(remind_at ? { remind_at } : {}) }, id)
    if (['remind', 'dismiss', 'clear'].includes(mark)) await ctx.syncAlerts?.()
    if (!current(id, d)) return
    history = []
    close()
    if (state.page === 'bell') await go('bell')
    toast('已更新本机标记，平台状态未变')
  }
  function remind(n) {
    const soon = Math.floor(Date.now() / 1000) + 3600
    const time = stamp(Math.max(soon, n.local?.remind_at || 0)).replace(' ', 'T')
    modal(
      '稍后提醒',
      '<strong class="details">' +
        esc(n.title) +
        '</strong>' +
        '<label>北京时间<input type="datetime-local" id="nt-time" value="' +
        esc(time) +
        '"></label>' +
        '<small>提醒保存在本机。可在「本机提醒」里查看，或主动开启系统提醒。</small>' +
        row(
          btn('返回', () => detail(n), 'btn-outline') +
            btn('保存提醒', () => {
              const at = Math.floor(Date.parse($('#nt-time').value + ':00+08:00') / 1000)
              if (!Number.isFinite(at) || at <= Date.now() / 1000) return toast('请指定将来的时间')
              return mark(n, 'remind', at)
            }),
        ),
    )
  }
  function compose(n, initial = '') {
    modal(
      '回复通知',
      '<strong class="details">' +
        esc(n.title) +
        '</strong>' +
        hint('回复可能对其他收件人可见。') +
        '<label>回复内容<input type="text" id="nt-reply" maxlength="1000" autocomplete="off" value="' +
        esc(initial) +
        '"></label>' +
        row(
          btn('返回', () => detail(n), 'btn-outline') +
            btn('核对回复', () => {
              const text = $('#nt-reply').value.trim()
              if (!text) return toast('请输入回复内容')
              return preview(n, 'reply', text)
            }),
        ),
    )
    $('#nt-reply').focus()
  }
  async function preview(n, action, message = '') {
    const id = currentId(),
      d = state.dialog
    const p = await call(
      'prepare_notice',
      { notice_key: n.notice_key, revision: n.revision, action, message },
      id,
    )
    const cancel = () => call('cancel', { ticket: p.ticket }, id).catch(() => {})
    if (!current(id, d)) {
      await cancel()
      return
    }
    let answered = false
    sheet.addEventListener(
      'close',
      () => {
        if (!answered) void cancel()
      },
      { once: true },
    )
    const approved = modal(
      '核对' + actionNames[action],
      '<small>' +
        esc(p.account) +
        ' · ' +
        esc(p.preview.sender) +
        ' · ' +
        esc(p.preview.time) +
        '</small>' +
        '<strong class="details">' +
        esc(p.preview.title) +
        '</strong>' +
        hint(p.preview.warning) +
        (message ? '<h3>将发布的内容</h3><p class="details">' + esc(p.preview.message) + '</p>' : '') +
        '<small>将进入独立的官方收件箱。只有标题、编号和按钮都能核对时才继续。</small>' +
        row(
          btn(
            '返回修改',
            async () => {
              if (answered) return
              answered = true
              await cancel()
              if (current(id, approved)) action === 'reply' ? compose(n, message) : detail(n)
            },
            'btn-outline',
          ) +
            btn('确认执行一次', async () => {
              if (answered || !current(id, approved)) return
              answered = true
              const waiting = modal(actionNames[action], busy('正在核对通知与平台记录…'))
              let result
              try {
                result = await call('confirm', { ticket: p.ticket, target: p.target }, id)
              } catch (e) {
                result = e.data || { message: e.message, state: 'uncertain' }
              }
              if (!current(id, waiting)) return
              history = []
              const success = result.verified === true
              const seq = state.seq
              sheet.addEventListener(
                'close',
                () => {
                  if (currentId() === id && state.page === 'bell' && state.seq === seq) void go('bell')
                },
                { once: true },
              )
              const title = success ? '操作已核实' : result.state === 'stale' ? '未完成操作' : '结果待核实'
              modal(
                title,
                (success ? pill(actionNames[action], 'good') : '') +
                  '<p class="details">' +
                  esc(result.message) +
                  '</p>' +
                  (!success && result.may_mark_read ? hint('官方页面可能已记录阅读状态，请先核对。') : '') +
                  row(
                    btn('查看最新通知', () => open(n), 'btn-outline') +
                      btn('返回收件箱', () => show('inbox')),
                  ),
              )
            }),
        ),
    )
  }
  function show(nextMode = 'inbox', override = {}) {
    mode = nextMode
    if (nextMode === 'inbox') query = { ...query, ...override }
    courseOffset = 0
    history = []
    return go('bell')
  }
  function search(q) {
    const input = (field, label, type = 'text') =>
      '<label>' +
      label +
      '<input id="nt-' +
      field +
      '" type="' +
      type +
      '" value="' +
      esc(q[field]) +
      '" maxlength="120"></label>'
    modal(
      '筛选通知',
      input('keyword', '标题、正文、发送人或附件', 'search') +
        input('sender', '仅此发送人') +
        '<label>阅读与提醒<select id="nt-status">' +
        opt(states, q.status) +
        '</select></label>' +
        '<label>附件类型<select id="nt-attachment">' +
        opt(kinds, q.attachment) +
        '</select></label>' +
        '<div class="grid">' +
        input('from_day', '开始日期', 'date') +
        input('through_day', '结束日期', 'date') +
        '</div>' +
        row(
          btn('重置', () => show('inbox', defaults()), 'btn-outline') +
            btn('应用筛选', () => {
              const next = Object.fromEntries(Object.keys(q).map((k) => [k, $('#nt-' + k).value.trim()]))
              if (next.from_day && next.through_day && next.from_day > next.through_day)
                return toast('结束日期不能早于开始日期')
              return show('inbox', next)
            }),
        ),
    )
    $('#nt-keyword').focus()
  }
  function watchOff() {
    if (timer) clearInterval(timer)
    timer = null
    shownDue = ''
  }
  async function tick(id) {
    if (currentId() !== id || state.page !== 'bell') {
      watchOff()
      return
    }
    if (document.hidden || sheet.open || polling) return
    polling = true
    try {
      const due = await call('notice_reminders', {}, id)
      if (currentId() !== id || !timer || state.page !== 'bell') return
      const ids = due.items
        .filter((n) => n.due)
        .map((n) => n.notice_key + n.remind_at)
        .join('|')
      if (ids && ids !== shownDue) toast(due.summary.due + ' 条提醒到期，点击「本机提醒」查看')
      shownDue = ids
      const counter = $('#nt-watch')
      if (counter) counter.textContent = '本机提醒' + (due.summary.due ? ' · ' + due.summary.due : '')
      if (Date.now() / 1000 - (changes?.checked_at || 0) < 300) return
      const result = await call('notice_updates', {}, id)
      if (currentId() !== id || !timer || state.page !== 'bell') return
      if (result.items.length) {
        changes = result
        toast('收件箱有 ' + result.items.length + ' 条变动，请查看最近更新')
      } else changes = { ...changes, checked_at: result.checked_at }
    } catch {
      watchOff()
      toast('本页提醒已暂停，请重新检查收件箱')
    } finally {
      polling = false
    }
  }
  async function updates(watch = false) {
    const id = currentId(),
      seq = state.seq
    const result = await call('notice_updates', {}, id)
    if (id !== currentId() || seq !== state.seq) return
    changes = result
    if (watch) {
      watchOff()
      timer = setInterval(() => void tick(id), 30_000)
    }
    return show('updates')
  }
  function tabs(summary) {
    const tab = (m, label) => btn(label, () => show(m), mode === m ? 'btn' : 'subtle')
    return row(
      tab('inbox', '收件箱') +
        tab('bulletins', '课程公告') +
        item(
          '<span id="nt-watch">本机提醒' + (summary?.due ? ' · ' + summary.due : '') + '</span>',
          () => show('reminders'),
          mode === 'reminders' ? 'btn' : 'subtle',
        ) +
        (writeable('notice_updates')
          ? btn(
              '最近更新',
              () => (changes ? show('updates') : updates()),
              mode === 'updates' ? 'btn' : 'subtle',
            )
          : ''),
    )
  }
  function watchControls() {
    if (!writeable('notice_updates')) return ''
    return stack(
      row(
        btn('检查更新', () => updates(), 'btn-outline', 'sync') +
          btn(
            timer ? '停止本页提醒' : '开启本页提醒',
            async () => {
              if (timer) {
                watchOff()
                return go('bell')
              }
              await updates(true)
            },
            'subtle',
            'bell',
          ),
      ) +
        '<small>开启后，仅在通知页可见时每 5 分钟检查收件箱，每 30 秒查看本机到期提醒。不申请系统权限。</small>',
    )
  }
  async function page() {
    if (currentId() !== account) {
      account = currentId()
      query = defaults()
      mode = 'inbox'
      history = []
      changes = null
      courseOffset = 0
      bulletinQuery = ''
      watchOff()
    }
    if (mode === 'reminders') {
      const data = await call('notice_reminders')
      return stack(
        tabs(data.summary) +
          (ctx.alertSettings ? row(btn('系统提醒', ctx.alertSettings, 'btn-outline', 'bell')) : '') +
          panel(
            '本机提醒',
            section(
              data.items
                .map((r, i) =>
                  line(
                    'clock',
                    stamp(r.remind_at) + ' · 北京时间',
                    '打开时从收件箱核对通知',
                    () => open(r),
                    i,
                    pill(r.due ? '已到期' : '未到期', r.due ? 'warn' : 'neutral'),
                  ),
                )
                .join('') || empty('在通知详情中设置稍后提醒'),
            ),
          ) +
          watchControls(),
      )
    }
    if (mode === 'updates' && changes) {
      return stack(
        tabs(changes.local_summary) +
          panel(
            '最近更新',
            stack(
              '<small>本次对比 ' +
                changes.scanned +
                ' 条 · ' +
                stamp(changes.checked_at) +
                ' 北京时间</small>' +
                (changes.baseline
                  ? empty('已建立本机对比基线，下次检查时显示变动。')
                  : changes.items.length
                    ? list(changes.items)
                    : empty('本次未发现变动')) +
                (!changes.complete ? hint('仅对比最近返回的通知，较早内容请通过收件箱查找。') : '') +
                watchControls(),
            ),
          ),
      )
    }
    if (mode === 'bulletins') {
      const data = await call('course_bulletins', { offset: courseOffset, limit: 10, keyword: bulletinQuery })
      return stack(
        tabs() +
          panel(
            '课程公告',
            stack(
              '<div class="row"><input type="search" class="grow" aria-label="搜索课程公告" id="nt-course-search" value="' +
                esc(bulletinQuery) +
                '" placeholder="查找课程或公告内容">' +
                btn(
                  '搜索',
                  () => {
                    bulletinQuery = $('#nt-course-search').value.trim()
                    return show('bulletins')
                  },
                  'btn-outline',
                ) +
                '</div>' +
                (data.errors.length ? hint(data.errors.length + ' 门课程未能读取，结果不完整。') : '') +
                section(announcement(null, data.items) || empty('这批课程里没有匹配的公告')) +
                row(
                  (courseOffset
                    ? btn(
                        '上一批',
                        () => {
                          courseOffset = Math.max(0, courseOffset - 10)
                          return go('bell')
                        },
                        'btn-outline',
                      )
                    : '') +
                    (data.next_offset != null
                      ? btn(
                          '下一批',
                          () => {
                            courseOffset = data.next_offset
                            return go('bell')
                          },
                          'btn-outline',
                        )
                      : ''),
                ),
            ),
            pill('共 ' + data.total_courses + ' 门课', 'neutral'),
          ),
      )
    }
    let data
    try {
      data = await call('notice_inbox', { ...query, limit: 20, cursor: history.at(-1) || '' })
    } catch (e) {
      if (e.code === 'NOTICE_CHANGED') history = []
      return stack(
        tabs() +
          panel(
            '收件箱',
            stack(hint(e.message, 'error') + btn('重新读取', () => show('inbox'), 'btn-outline')),
          ),
      )
    }
    const controls = ['all', 'unread', 'starred', 'awaiting_receipt']
      .map((k) => btn(states[k], () => show('inbox', { status: k }), query.status === k ? 'btn' : 'subtle'))
      .join('')
    const extra = [
      query.keyword,
      query.sender,
      query.from_day,
      query.through_day,
      query.attachment !== 'all' ? kinds[query.attachment] : '',
      !['all', 'unread', 'starred', 'awaiting_receipt'].includes(query.status) ? states[query.status] : '',
    ]
      .filter(Boolean)
      .join(' · ')
    return stack(
      tabs(data.local_summary) +
        panel(
          '收件箱',
          stack(
            row(controls + btn('搜索与筛选', () => search(query), 'btn-outline', 'search')) +
              (extra
                ? row(
                    '<span class="details grow">' +
                      esc(extra) +
                      '</span>' +
                      btn('清除筛选', () => show('inbox', defaults()), 'text'),
                  )
                : '') +
              list(data.items) +
              (data.limit_reached ? hint('已达到本次翻页上限，较早通知未检查。') : '') +
              row(
                (history.length
                  ? btn(
                      '上一页',
                      () => {
                        history.pop()
                        return go('bell')
                      },
                      'btn-outline',
                    )
                  : '') +
                  (data.next_cursor
                    ? btn(
                        '继续查找',
                        () => {
                          history.push(data.next_cursor)
                          return go('bell')
                        },
                        'btn-outline',
                        'next',
                      )
                    : '') +
                  '<small>本页 ' +
                  data.items.length +
                  ' 条 · 其中 ' +
                  data.unread_on_page +
                  ' 条未读</small>',
              ) +
              watchControls(),
          ),
          pill('第 ' + (history.length + 1) + ' 页', 'neutral'),
        ),
    )
  }
  return { page, list, announcement, open }
}
