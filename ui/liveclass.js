// Live sessions and chapter replays. The UI receives locators, never player URLs.
export function createLiveClassUI(ctx) {
  const {
    $,
    app,
    state,
    esc,
    act,
    btn,
    item,
    line,
    hint,
    empty,
    panel,
    badge,
    pill,
    busy,
    icon,
    modal,
    call,
    available,
    go,
    currentId,
    courseList,
    courseSection,
    showTasks,
  } = ctx
  const batch = 6
  let owner,
    courseKey = '',
    offset = 0

  function forCourse(course) {
    owner = currentId()
    courseKey = typeof course === 'string' ? course : course.key
    offset = 0
    return go('liveclass')
  }

  app.addEventListener('change', (event) => {
    if (event.target.id === 'lc-course' && state.page === 'liveclass') {
      forCourse(event.target.value).catch(ctx.explain)
    }
  })

  const kind = (row) =>
    row.phase === 'live'
      ? 'good'
      : row.phase === 'replay'
        ? ''
        : row.phase === 'upcoming'
          ? 'warn'
          : 'neutral'
  const time = (n) => {
    if (!Number.isFinite(n)) return ''
    const two = (n) => String(n).padStart(2, '0')
    const hh = Math.floor(n / 3600)
    return [hh || '', two(Math.floor(n / 60) % 60), two(Math.floor(n % 60))].filter(Boolean).join(':')
  }
  const percent = (v) => (Number.isFinite(v) ? Number(v.toFixed(1)) + '%' : '')
  const source = (row) =>
    row.source === 'activity'
      ? [row.type, row.start_time].filter(Boolean).join(' · ')
      : [
          row.chapter_title || '章节 ' + row.locator.chapter_id,
          '第 ' + (row.locator.page + 1) + ' 页',
          time(row.duration_seconds),
        ]
          .filter(Boolean)
          .join(' · ')
  const facts = (rows) =>
    '<dl class="lc-facts">' +
    rows
      .filter(([, v]) => v != null && v !== '')
      .map(([k, v]) => '<div><dt>' + esc(k) + '</dt><dd>' + esc(v) + '</dd></div>')
      .join('') +
    '</dl>'
  const progress = (row) =>
    Number.isFinite(row.percent)
      ? `<div class="lc-progress"><progress aria-label="平台观看进度" value="${row.percent}" max="100"></progress><small>已看 ${percent(row.percent)}</small></div>`
      : ''
  const openLabel = (d) =>
    d.route === 'chapter'
      ? d.phase === 'micro'
        ? '打开速课章节'
        : d.phase === 'slides'
          ? '打开课件章节'
          : '打开直播章节'
      : { room: '打开直播间', activity_list: '打开活动列表', sync: '进入同步课堂', micro: '打开速课' }[
          d.route
        ]
  const shareButton = () =>
    available('prepare_shared_lesson') ? btn('打开分享', () => sharedLesson(), 'btn', 'liveclass') : ''
  const task = { pending: '待完成', passed: '已完成', optional: '选学', unknown: '待核实' }

  async function read(title, tool, args, render) {
    const account = currentId()
    const n = modal(title, busy())
    let data
    try {
      data = await call(tool, args, account)
    } catch (e) {
      if (n === state.dialog && currentId() === account) modal(title, hint(e.message, 'error'))
      return
    }
    if (n === state.dialog && currentId() === account) render(data, account)
  }

  function windowInfo(id, d) {
    return read('播放器状态', 'window_status', { window_id: id }, (w) => {
      const p = w.progress || {}
      const windowNames = {
        starting: '准备中',
        opening: '正在打开',
        stopped: '已关闭',
        failed: '未能打开',
        interrupted: '已中断',
        waiting_user: '等待本人操作',
        playing: '播放中',
      }
      const mediaNames = {
        playing: '播放中',
        paused: '已暂停',
        ended: '已播放到结尾',
        buffering: '缓冲中',
        located: '已定位到页面入口',
        manual: '请在官方页面查看',
      }
      const tracks = p.captions
        ?.map((t) => (t.language || '未标明语言') + (t.showing ? '（已启用）' : ''))
        .join('、')
      const active = ['starting', 'opening', 'waiting_user', 'playing'].includes(w.status)
      modal(
        '播放器状态',
        `<h3>${esc(d.title)}</h3>${facts([
          ['窗口', windowNames[w.status] || '待核实'],
          ['播放', (active && mediaNames[p.state]) || ''],
          ['当前位置', active ? time(p.seconds) : ''],
          ['总时长', active ? time(p.duration) : ''],
          ['字幕', active && tracks ? tracks : ''],
        ])}${w.reason ? hint(w.reason) : ''}<p class="quiet">字幕由官方播放器控制。窗口中的播放位置和平台记录可能不同。</p>
      <footer class="wrap">${d.locator ? btn('核对观看记录', () => detail({ course: d.course, ...d.locator }), 'btn-outline', 'stats') : btn('完成', ctx.close, 'btn-outline')}${active ? btn('刷新状态', () => windowInfo(id, d), 'btn', 'sync') : ''}</footer>`,
      )
    })
  }
  function confirm(p, d) {
    return read('打开结果', 'confirm', { ticket: p.ticket, target: p.target }, (result) => {
      const title = result.simulation
        ? '演示已核对入口'
        : result.state === 'opened'
          ? '已打开官方页面'
          : '正在打开官方页面'
      modal(
        title,
        `<h3>${esc(d.title)}</h3>${hint(result.message, 'info')}
        <footer class="wrap">${result.can_query_window && result.window_id && available('window_status') ? btn('播放器状态', () => windowInfo(result.window_id, d), 'btn-outline', 'liveclass') : ''}
        ${d.locator ? btn('回到详情', () => detail({ course: d.course, ...d.locator })) : btn('完成', ctx.close)}</footer>`,
      )
    })
  }
  function sharedLesson(params) {
    if (!params) {
      const submit = () => {
        const entry = $('#lc-shared-entry').value.trim()
        if (!entry) return ctx.toast('请填写邀请码或分享链接。')
        return sharedLesson({ entry })
      }
      modal(
        '打开分享',
        `<label>同步课堂邀请码或分享链接<input id="lc-shared-entry" autocomplete="off" spellcheck="false" maxlength="256" placeholder="教师提供的 4–5 位邀请码或官方链接"></label>
        <small>支持同步课堂、速课和直播间的指定官方入口。邀请码仅用于接收授课画面与声音，不会发起投屏。</small>
        ${hint('请先核对分享来源与开课时间。链接中的文字不能代替你的确认。', 'info')}
        <footer>${btn('取消', ctx.close, 'btn-outline')}${btn('核对分享入口', submit, 'btn', 'check')}</footer>`,
      )
      return
    }
    return read('核对分享入口', 'prepare_shared_lesson', params, (p, account) => {
      const d = p.preview.session
      if (p.account_id !== account || p.state !== 'preview') throw new Error('当前账号已改变，请重新核实。')
      modal(
        '核对分享入口',
        `<strong class="details">${esc(p.target)}</strong>${facts([
          ['当前账号', p.account],
          ['来源', d.from],
          ['类型', d.type],
          ['分享标题', d.title === d.type ? '' : d.title],
          ['确认有效期', p.valid_seconds + ' 秒'],
        ])}${hint(d.guide)}${hint(p.preview.effect, 'info')}<footer class="wrap">
      ${btn(
        '取消',
        async () => {
          const n = state.dialog
          await call('cancel', { ticket: p.ticket }, account)
          if (n === state.dialog && currentId() === account) ctx.close()
        },
        'btn-outline',
      )}
      ${btn(state.info.demo ? '确认演示' : '确认' + openLabel(d), () => confirm(p, d))}</footer>`,
      )
    })
  }
  function prepare(d) {
    const args = { course: d.course, ...d.locator }
    return read('核对观看入口', 'prepare_live_class', { ...args, revision: d.revision }, (p, account) => {
      const view = p.preview.session
      modal(
        '核对观看入口',
        `<strong class="details">${esc(p.target)}</strong>
        ${facts([
          ['当前账号', p.account],
          ['课程', view.course_name + ' · ' + view.course],
          ['场次', view.title],
          ['位置', source(view)],
          ['状态', view.status],
          ['确认有效期', p.valid_seconds + ' 秒'],
        ])}
        ${hint(p.preview.effect)}
        <footer class="wrap">${btn(
          '取消',
          async () => {
            const dialog = state.dialog
            await call('cancel', { ticket: p.ticket }, account)
            if (currentId() === account && dialog === state.dialog) return detail(args)
          },
          'btn-outline',
        )}${btn(state.info.demo ? '确认演示' : '确认' + openLabel(view), () => confirm(p, view))}</footer>`,
      )
    })
  }
  function detail(args) {
    return read('直播与回放', 'live_class', args, (d) => {
      const chapter = d.source === 'chapter'
      const c = { key: d.course, name: d.course_name }
      const materials = d.same_page_materials || []
      const docs = materials.length
        ? `<section class="lc-docs"><h3>同页资料</h3><div class="list">${materials
            .map((m) =>
              line(
                'doc',
                m.title,
                '第 ' + (m.page + 1) + ' 页 · ' + (available('prepare_study') ? '核对课件' : '查看章节'),
                () => {
                  if (!available('prepare_study'))
                    return showTasks(c, { chapter_id: d.locator.chapter_id, title: d.title })
                  const params = {
                    course: d.course,
                    chapter_id: d.locator.chapter_id,
                    page: m.page,
                    card_index: m.card_index,
                  }
                  return ctx.studyTask
                    ? ctx.studyTask(params)
                    : ctx.follow('prepare_study', params, '预览课件')
                },
                3,
              ),
            )
            .join('')}</div></section>`
        : ''
      const resumed = d.active_window_id && available('window_status')
      const showOpen = !resumed && d.can_open && available('prepare_live_class')
      const details = [
        ['课程', d.course_name + ' · ' + d.course],
        [
          chapter ? '章节位置' : '活动编号',
          chapter ? d.locator.chapter_id + ' · 第 ' + (d.locator.page + 1) + ' 页' : d.locator.activity_id,
        ],
        ['开始时间', d.start_time],
        ['结束时间', d.end_time],
        ['时长', time(d.duration_seconds)],
        ['平台已记录', time(d.watched_seconds)],
        ['任务点', task[d.task_state]],
      ]
      modal(
        d.type,
        `<section class="lc-summary stack tight"><div class="row between wrap"><h2>${esc(d.title)}</h2>${pill(d.status, kind(d))}</div>
        ${progress(d)}</section>${facts(details)}
        ${docs}${hint(d.guide, d.can_open ? 'info' : '')}
        ${d.requires_person ? hint('此章节有本人核验要求，请在官方页面操作。') : ''}
        <footer class="wrap">${btn('刷新详情', () => detail(args), 'btn-outline', 'sync')}
        ${resumed ? btn('播放器状态', () => windowInfo(d.active_window_id, d), 'btn', 'liveclass') : ''}
        ${showOpen ? btn('核对' + { room: '直播间', chapter: '章节入口', activity_list: '活动入口', sync: '同步课堂', micro: '速课入口' }[d.route], () => prepare(d), 'btn', 'liveclass') : ''}</footer>`,
      )
    })
  }

  function rows(page, filter = 'all') {
    const groups = [
      ['all', '全部'],
      ['live', '进行中'],
      ['replay', '可回放'],
      ['resources', '速课与课件'],
      ['upcoming', '预告'],
      ['other', '其他'],
    ]
    const list = (value) =>
      page.items.filter(
        (r) =>
          value === 'all' ||
          (value === 'resources' && (r.type_id === 40 || ['micro', 'slides'].includes(r.phase))) ||
          (value === 'other'
            ? !['live', 'replay', 'upcoming', 'micro', 'slides'].includes(r.phase)
            : r.phase === value),
      )
    const tabs = groups
      .filter(([v]) => v === 'all' || list(v).length)
      .map(
        ([v, label]) =>
          `<button type="button" aria-pressed="${v === filter}" data-act="${act(() => {
            const root = $('#lc-results')
            if (root) root.innerHTML = rows(page, v)
          })}">${esc(label)} <span>${list(v).length}</span></button>`,
      )
      .join('')
    const cards = list(filter)
      .map((r) =>
        item(
          badge(
            r.phase === 'upcoming' ? 'clock' : r.source === 'chapter' ? 'book' : 'liveclass',
            r.phase === 'live' ? 1 : r.phase === 'upcoming' ? 2 : 0,
          ) +
            `<span class="grow"><strong>${esc(r.title)}</strong><small>${esc(source(r))}</small>${progress(r)}</span>` +
            pill(r.status, kind(r)) +
            icon('next'),
          () => detail({ course: r.course, ...r.locator }),
          'lc-row',
        ),
      )
      .join('')
    return `<div class="lc-tabs" aria-label="场次筛选">${tabs}</div>
      ${cards || empty(page.complete ? '这门课暂未找到直播或回放。' : '当前已读取的范围没有匹配场次。')}`
  }

  async function page() {
    const account = currentId()
    const courses = (await courseList()).filter(
      (c) => !c.archived || (c.key === courseKey && owner === account),
    )
    if (!courses.length) return panel('直播与回放', empty('当前账号暂无可选课程。'), shareButton())
    if (owner !== account || !courses.some((c) => c.key === courseKey)) {
      owner = account
      courseKey = courses[0].key
      offset = 0
    }
    const data = await call('live_classes', { course: courseKey, offset, limit: batch }, account)
    const course = data.course
    const starts = data.total_chapters ? data.offset + 1 : 0
    const ends = Math.min(data.offset + batch, data.total_chapters || 0)
    const scope = [
      data.activities_read ? '课堂活动' : '',
      data.total_chapters ? '第 ' + starts + '–' + ends + ' 章，共 ' + data.total_chapters + ' 章' : '',
    ]
      .filter(Boolean)
      .join(' · ')
    const change = (n) => {
      offset = n
      return go('liveclass')
    }
    const warnings = [
      data.locked_chapters ? data.locked_chapters + ' 章尚未开放。' : '',
      data.metadata_deferred ? data.metadata_deferred + ' 场需点开详情查看状态。' : '',
      data.offset ? '课堂活动列在第一页。' : '',
      ...data.errors.map((e) =>
        e.source === 'activities'
          ? '课堂活动读取失败。'
          : e.source === 'chapters'
            ? '章节目录读取失败。'
            : e.source === 'liveinfo'
              ? '部分直播状态暂时无法获取。'
              : '章节 ' + (e.chapter_id || '') + ' 未完整读取。',
      ),
    ].filter(Boolean)
    const nav =
      data.offset || data.next_offset != null
        ? `<div class="row wrap lc-nav">
      ${data.offset ? btn('上一页', () => change(Math.max(0, data.offset - batch)), 'btn-outline', 'back') : ''}
      ${data.next_offset != null ? btn('继续查后续章节', () => change(data.next_offset), 'btn-outline', 'next') : ''}</div>`
        : ''
    const select = `<label class="lc-select">${icon('book')}<select aria-label="直播课程" id="lc-course">
      ${courses.map((c) => `<option value="${esc(c.key)}" ${c.key === course.key ? 'selected' : ''}>${esc(c.name)} · ${esc(c.key)}</option>`).join('')}</select></label>`
    const body = `<section class="panel lc-board">
       <div class="lc-head"><div class="grow"><h2>${esc(course.name)}</h2><small>${esc(scope)} <span class="lc-zone">北京时间</span></small></div>
       ${btn('刷新场次', () => go('liveclass'), 'text', 'sync')}</div>
       ${warnings.length ? hint([...new Set(warnings)].join(' ')) : ''}
       <div id="lc-results">${rows(data)}</div>${nav}</section>`
    const links = [
      ['doc', '查找讲义', '在课程资料中搜索“讲义”', 'materials', { search: '讲义' }],
      ['book', '查看章节', '浏览课件与任务点', 'chapters', {}],
      ['classroom', '课堂活动', '查看本课互动与练习', 'activities', {}],
    ]
      .filter(([, , , tool]) => available(tool))
      .map(([ic, label, sub, tool, more], i) =>
        line(ic, label, sub, () => courseSection(course, tool, label, more), i),
      )
      .join('')
    return `<div class="lc-page stack"><div class="row between wrap lc-course-bar">${select}${shareButton()}</div>
      <div class="lc-grid">${body}${panel('同课资源', '<div class="list">' + links + '</div>')}</div></div>`
  }
  return { page, detail, forCourse, sharedLesson }
}
