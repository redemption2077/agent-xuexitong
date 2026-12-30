import { createLocalAlerts } from './alerts.js'

export function createPlannerUI(ctx) {
  const alerts = createLocalAlerts(ctx)
  const {
    $,
    state,
    esc,
    item,
    btn,
    icon,
    call,
    available,
    modal,
    close,
    toast,
    pill,
    hint,
    empty,
    panel,
    next,
    beijing,
    calendar,
    go,
    showWork,
    currentId,
  } = ctx
  const names = { lesson: '课表', homework: '作业', exam: '考试', activity: '课堂', local: '本机' }
  const tabs = { agenda: '综合日程', week: '周课表', local: '本机事项', alerts: '提醒' }
  const kinds = { event: '日程', todo: '待办', lesson: '自排课' }
  const today = () => beijing().day
  const add = (date, n) => new Date(Date.parse(date + 'T00:00:00Z') + n * 86400000).toISOString().slice(0, 10)
  const weekday = (date) => new Date(date + 'T00:00:00Z').getUTCDay()
  const short = (date) => date?.slice(5, 10).replace('-', '/') || ''
  const dateLabel = (day) =>
    `${day === today() ? '今天 · ' : day === add(today(), 1) ? '明天 · ' : ''}${day.slice(0, 4) !== today().slice(0, 4) ? day.slice(0, 4) + '/' : ''}${short(day)} 周${'日一二三四五六'[weekday(day)]}`
  const time = (s) => s?.slice(11, s.slice(17, 19) === '00' ? 16 : 19) || ''
  const wall = (s) => s?.replace('T', ' ').slice(0, s.slice(17, 19) === '00' ? 16 : 19) || '未定日期'
  const label = (r) => (r.source === 'local' ? `本机${kinds[r.kind] || ''}` : r.kind_label || names[r.source])
  const interval = (r) => {
    if (!r.start)
      return r.deadline_status === 'none'
        ? '无截止时间'
        : r.deadline_status === 'unknown'
          ? '截止时间待核实'
          : '未定日期'
    if (r.all_day)
      return (
        r.start.slice(0, 10) +
        (r.end && add(r.end.slice(0, 10), -1) !== r.start.slice(0, 10)
          ? ` 至 ${add(r.end.slice(0, 10), -1)}`
          : '') +
        ' 全天'
      )
    const end = r.end ? ` 至 ${r.end.slice(0, 10) === r.start.slice(0, 10) ? time(r.end) : wall(r.end)}` : ''
    return `${wall(r.start)}${end}${r.timing === 'deadline' ? ' 截止' : ''}`
  }
  const can = (tool) => !state.info?.read_only && available(tool)
  const defaults = () => {
    const monday = add(today(), -((weekday(today()) + 6) % 7))
    return {
      from: monday,
      to: add(monday, 6),
      course: '',
      query: '',
      source: '',
      offset: 0,
      include_done: true,
    }
  }
  let mode = 'agenda',
    filters = defaults(),
    selected = '',
    clashes = false,
    cached = null,
    previous = null
  const nav = () => go('cal')
  const show = async (nextMode) => {
    if (nextMode !== mode) {
      selected = ''
      clashes = false
      filters = defaults()
      if (nextMode === 'local') filters.from = filters.to = ''
      state.tab = 0
    }
    mode = nextMode
    return nav()
  }
  const controls = () =>
    `<div class="pl-menu">${Object.entries(tabs)
      .map(
        ([key, name]) =>
          `<button type="button" aria-pressed="${mode === key}" data-act="${ctx.act(() => show(key))}">${name}</button>`,
      )
      .join('')}</div>`
  const reload = () => {
    cached = null
    return nav()
  }
  const redraw = (change) => {
    change()
    cached = previous
    return nav()
  }
  const choose = (patch) => {
    filters = { ...filters, offset: 0, ...patch }
    selected = ''
    clashes = false
    return reload()
  }
  const openReminders = () => show('alerts')
  const openAll = () => {
    mode = 'local'
    return choose({ ...defaults(), from: '', to: '' })
  }
  const extras = {
    openAll,
    can,
    add,
    today,
    wall,
    interval,
    kinds,
    label,
    reload,
    show,
    choose,
    defaults,
    openReminders,
  }
  const editor = plannerEditor(ctx, extras)
  const files = plannerFiles(ctx, extras)
  const args = () => {
    const { source, ...fields } = filters
    if (mode === 'local') {
      delete fields.offset
      return fields
    }
    return { ...fields, ...(source ? { sources: [source] } : {}), limit: 10 }
  }
  const menu = () =>
    `<div class="row between wrap pl-tools">${controls()}${can('planner_save') ? btn('新建事项', () => editor.edit(null, selected || today()), 'btn', 'add') : ''}</div>`
  function row(r) {
    const due = r.timing === 'deadline'
    const when = r.all_day ? '全天' : time(r.start) || (r.deadline_status === 'none' ? '不限' : '待定')
    const detail =
      r.source === 'lesson'
        ? (r.first === r.last ? `第 ${r.first}` : `${r.first}–${r.last}`) + ' 节'
        : due
          ? '截止'
          : r.timing === 'window'
            ? '可作答'
            : r.end
              ? time(r.end)
              : ''
    const trail = [
      label(r),
      r.course_name && r.course_name !== r.title ? r.course_name : r.course_name ? '' : r.course,
      r.location,
      r.teacher,
      r.year_estimated ? '年份推算' : '',
      r.closed ? '已结束' : '',
    ].filter(Boolean)
    return item(
      `<div class="pl-time"><strong>${esc(when)}</strong><small>${esc(detail)}</small></div>
        <div class="pl-rail"></div><div class="grow"><h3 class="trunc">${esc(r.title)}</h3><small class="trunc">${esc(trail.join(' · '))}</small></div>
        ${r.done ? pill('已完成', 'good') : r.remind_at ? icon('bell') : r.conflict_count ? icon('alert') : icon('next')}`,
      () => detailView(r),
      'pl-row pl-' + r.source + (r.done ? ' pl-done' : ''),
    )
  }
  function detailView(r) {
    const fields = [
      ['时间', interval(r)],
      ['课程', r.course_name || r.course],
      ['地点', r.location],
      ['授课', r.teacher],
      ['状态', r.status],
      ['作答', r.answer],
      ['限时', r.duration_minutes ? `${r.duration_minutes} 分钟` : ''],
      ['开始', r.opens_at ? wall(r.opens_at) : ''],
      ['提醒', r.remind_at ? wall(r.remind_at) : r.dismissed ? '已关闭' : ''],
      ['备注', r.notes],
    ]
    const info = `<div class="stack">${pill(label(r), r.editable ? 'neutral' : '')}<dl class="pl-info">${fields
      .filter(([, v]) => v)
      .map(([k, v]) => `<dt>${esc(k)}</dt><dd>${esc(v)}</dd>`)
      .join('')}</dl>`
    const alerts = [
      r.timing === 'window' ? '这是可作答的时间范围，具体用时由考试规定。' : '',
      r.source === 'activity' ? '活动列表只说明开放状态，是否已参与请查看本人记录。' : '',
      r.year_estimated ? '截止年份由月日推算，请核对平台时间。' : '',
      r.editable ? '只保存在当前账号的运行主机。' : '',
    ]
      .filter(Boolean)
      .map((s) => hint(s))
      .join('')
    let buttons = ''
    if (r.editable) buttons = editor.actions(r)
    else {
      if (r.source === 'homework')
        buttons += btn(
          '查看作业',
          () => showWork({ ...r, course: { key: r.course, name: r.course_name }, deadline: r.start }),
          'btn-outline',
          'work',
        )
      if (r.source === 'exam') buttons += btn('考试安排', () => go('exam'), 'btn-outline', 'exam')
      if (r.source === 'activity' && r.live && available('live_class')) {
        buttons += btn(
          '直播与回放',
          () => ctx.liveDetail({ course: r.course, activity_id: r.activity_id }),
          'btn-outline',
          'liveclass',
        )
      } else if (r.source === 'activity' && r.course)
        buttons += btn(
          '查看课堂',
          () => ctx.courseSection({ key: r.course, name: r.course_name }, 'activities', '课堂活动'),
          'btn-outline',
          'classroom',
        )
      if (r.source === 'lesson' && r.course)
        buttons += btn(
          '查看课程',
          () => ctx.courseCard({ key: r.course, name: r.course_name, teacher: r.teacher }),
          'btn-outline',
          'book',
        )
      if (can('planner_save')) buttons += btn('添加本机提醒', () => editor.copy(r), 'btn', 'bell')
    }
    modal(r.title, info + alerts + `<div class="row wrap">${buttons}</div></div>`)
  }
  function days(data) {
    if (!filters.from || !filters.to) return ''
    const count = Math.round((Date.parse(filters.to) - Date.parse(filters.from)) / 86400000) + 1
    const move = (n) => choose({ from: add(filters.from, n * count), to: add(filters.to, n * count) })
    const crossYear = filters.from.slice(0, 4) !== filters.to.slice(0, 4)
    const title = crossYear
      ? filters.from.replaceAll('-', '/') + ' – ' + filters.to.replaceAll('-', '/')
      : filters.from.slice(0, 4) +
        ' 年 · ' +
        short(filters.from) +
        (count > 1 ? ' – ' + short(filters.to) : '')
    const control = `<div class="row between pl-weeks"><div class="row"><button class="square" type="button" aria-label="上一时段" data-act="${ctx.act(() => move(-1))}">${icon('back')}</button>
      ${btn(title, () => editor.filter(mode, filters), 'text')}
      <button class="square" type="button" aria-label="下一时段" data-act="${ctx.act(() => move(1))}">${icon('next')}</button></div>
      ${btn(
        '本周',
        () => {
          const { from, to } = defaults()
          return choose({ from, to })
        },
        'subtle',
      )}</div>`
    if (count > 92) return `<section class="panel pl-calendar">${control}</section>`
    const calendar = Array.from({ length: count }, (_, i) => {
      const day = add(filters.from, i)
      const entries = data.items.filter((r) => covers(r, day))
      const dots = [...new Set(entries.map((r) => r.source))]
        .slice(0, 4)
        .map((src) => `<i class="pl-${src}"></i>`)
        .join('')
      return `<button type="button" aria-pressed="${selected === day}" aria-label="${day}，${entries.length} 项" class="pl-date${day === today() ? ' pl-today' : ''}" data-act="${ctx.act(
        () =>
          redraw(() => {
            selected = selected === day ? '' : day
          }),
      )}">
        <small>周${'日一二三四五六'[weekday(day)]}</small><strong>${Number(day.slice(-2))}</strong><span>${dots}</span></button>`
    }).join('')
    return `<section class="panel pl-calendar">${control}<div class="pl-days">${calendar}</div></section>`
  }
  function covers(r, day) {
    return (
      !!r.start &&
      r.start.slice(0, 10) <= day &&
      (r.start.slice(0, 10) === day || (r.end && r.end > day + 'T00:00:00'))
    )
  }
  function warnings(data) {
    if (data.complete) return ''
    const reasons = {
      OUTSIDE_TERM: '日期范围包含当前学期以外的日期。',
      OPEN_FORM_REQUIRED: '需打开作答页才能核实截止时间。',
      NO_COURSE_KEY: '部分项目没有可核实的课程编号，已排除。',
      NO_TIMES: '学校未提供完整时间。',
      UNPARSED: '部分考试时间无法识别。',
      ROW_LIMIT: '项目过多，请缩小范围。',
    }
    const details = () =>
      modal(
        '未核实范围',
        `<div class="stack">${data.errors.map((e) => `<p>${esc([names[e.source], e.course, e.work_id && '作业 #' + e.work_id, reasons[e.reason] || e.message || e.reason].filter(Boolean).join(' · '))}</p>`).join('')}
        ${data.undated.length ? hint(`${data.undated.length} 项没有确定时间，单列在日程下方。`) : ''}${data.next_offset != null || filters.offset ? hint('作业和课堂活动按课程分页，翻页后按该批数据重新核对冲突。') : ''}</div>`,
      )
    return `<div class="row between pl-warning">${icon('alert')}<small class="grow">${data.next_offset != null || filters.offset ? '作业和课堂按课程分页' : '部分项目缺少时间或课程信息'}</small>${btn('核对范围', details, 'text')}</div>`
  }
  function timeline(data) {
    const items = data.items.filter(
      (r) => (!selected || covers(r, selected)) && (!clashes || r.conflict_count),
    )
    const groups = new Map()
    for (const r of items) {
      const day = selected || r.start.slice(0, 10)
      if (!groups.has(day)) groups.set(day, [])
      groups.get(day).push(r)
    }
    const blocks = [...groups]
      .map(
        ([day, items]) =>
          `<section class="pl-group"><h3>${esc(dateLabel(day))}</h3>${items.map(row).join('')}</section>`,
      )
      .join('')
    const heading = selected ? dateLabel(selected) : mode === 'local' ? '个人安排' : '时间轴'
    const chips = [
      filters.course,
      filters.source && names[filters.source],
      filters.query,
      clashes && '时间交叠',
      !filters.include_done && '未完成',
    ].filter(Boolean)
    const body = `<div class="pl-timeline">${chips.length ? `<div class="row wrap">${chips.map((s) => pill(s)).join('')}${btn('清除筛选', () => choose({ query: '', source: '', course: '', include_done: true }), 'text')}</div>` : ''}
      ${blocks || empty('当前范围没有定时事项')}
      ${!selected && !clashes && data.undated.length ? `<section class="pl-group"><h3>日期待定</h3>${data.undated.map(row).join('')}</section>` : ''}</div>`
    return panel(
      `${heading} · ${items.length}`,
      body,
      btn('筛选', () => editor.filter(mode, filters), 'text', 'search'),
    )
  }
  function insights(data) {
    const rows = new Map(data.items.map((r) => [r.id, r]))
    const count = data.conflict_count
    const list = () => {
      const labels = {
        overlap: '时间重叠',
        deadline: '时间点落在其他安排内',
        window: '考试窗口交叠，可另选时间',
      }
      modal(
        '时间交叠',
        `<div class="stack">${data.conflicts
          .map(
            (edge) => `<div class="pl-pair">
      ${pill(labels[edge.type], edge.type === 'overlap' ? 'warn' : 'neutral')}<small>${esc(wall(edge.start))}</small>
      ${[edge.left, edge.right].map((id) => item(`<b class="trunc">${esc(rows.get(id).title)}</b>${icon('next')}`, () => detailView(rows.get(id)), 'row between')).join('')}</div>`,
          )
          .join('')}
      ${data.conflicts_truncated ? hint('只展示前 240 对，请缩小日期范围。') : ''}</div>`,
      )
    }
    const counts = Object.entries(names)
      .filter(([s]) => data.counts[s])
      .map(
        ([s, label]) => `<div class="pl-count pl-${s}"><span>${label}</span><b>${data.counts[s]}</b></div>`,
      )
      .join('')
    const actions = can('planner_import') ? btn('导入 .ics', files.importFile, 'btn-outline', 'upload') : ''
    const download = can(mode === 'local' ? 'planner_export' : 'export_agenda')
      ? btn('导出 .ics', () => files.exportFile(mode, args(), data), 'btn-outline', 'down')
      : ''
    const conflicts = count
      ? `<div class="stack tight">${next(`${count} 处时间交叠`, list)}<small>按当前范围核对，考试开放窗口单独标注。</small>${btn(
          clashes ? '显示全部' : '只看交叠事项',
          () =>
            redraw(() => {
              clashes = !clashes
              selected = ''
            }),
          'subtle',
        )}</div>`
      : empty('当前已知时间没有交叠')
    return `<div class="deck pl-side">${panel('日程概览', `<div class="stack">${counts ? `<div class="pl-counts">${counts}</div>` : ''}${conflicts}</div>`)}
      ${actions || download ? panel('日历文件', `<div class="stack"><small>${mode === 'local' ? '仅处理当前账户的本机事项。' : '导出当前查询范围，含本机日程。导入仅添加本机事项。'}</small><div class="pl-files">${actions}${download}</div></div>`) : ''}</div>`
  }
  function schedule(data) {
    const pageBtns = `<div class="row between">${filters.offset ? btn('上一批课程', () => choose({ offset: Math.max(0, filters.offset - 10) }), 'btn-outline', 'back') : ''}
        ${data.next_offset != null ? btn('下一批课程', () => choose({ offset: data.next_offset }), 'btn-outline', 'next') : ''}</div>`
    return `<div class="deck">${days(data)}${warnings(data)}<div class="pl-layout"><div class="deck">${timeline(data)}${pageBtns}</div>${insights(data)}</div></div>`
  }
  async function home() {
    if (!available('planner_reminders')) return ''
    try {
      const data = await call('planner_reminders', { limit: 3 })
      const cards = [...data.due, ...data.upcoming].slice(0, 3)
      if (!cards.length) return ''
      return panel(
        '本机提醒',
        cards
          .map((r) =>
            ctx.line(
              'bell',
              r.title,
              `${r.remind_at <= data.now ? '已到提醒时间' : '即将提醒'} · ${wall(r.remind_at)}`,
              () => detailView(r),
              2,
            ),
          )
          .join(''),
        next('全部提醒', openReminders),
      )
    } catch {
      return hint('本机提醒暂时无法读取，请到日程与课表核对。')
    }
  }
  async function reminders() {
    const data = await call('planner_reminders', { hours: 168, limit: 100 })
    const lines = (rows) =>
      rows
        .map((r) =>
          ctx.line('bell', r.title, `${wall(r.remind_at)} 提醒 · ${interval(r)}`, () => detailView(r), 2),
        )
        .join('') || empty('没有待处理提醒')
    return `<div class="deck">${panel('本机提醒', '<small>只提醒你主动设置的日程、待办和通知，不接收平台推送。</small>', btn('系统提醒', alerts.alertSettings, 'btn-outline', 'bell'))}
      ${panel(`已到时间 · ${data.due_count}`, lines(data.due))}
      ${panel(`未来七天 · ${data.upcoming_count}`, lines(data.upcoming))}
      ${!data.complete ? hint('每组仅展示前 100 条，请在本机事项中查看更多。') : ''}</div>`
  }
  async function page() {
    let body
    const id = currentId()
    const routing = state.seq
    if (mode === 'week') {
      try {
        body = await calendar()
      } catch (e) {
        body = hint(e.message, 'error')
      }
    } else if (mode === 'alerts') {
      body = await reminders()
    } else {
      let data = cached?.id === id ? cached.data : null
      cached = null
      let offline = ''
      if (!data)
        try {
          data = await call(mode === 'local' ? 'planner_events' : 'agenda', args(), id)
        } catch (e) {
          if (mode !== 'agenda') throw e
          if (routing !== state.seq || id !== currentId()) return ''
          mode = 'local'
          filters = { ...defaults(), from: '', to: '' }
          selected = ''
          clashes = false
          data = await call('planner_events', {}, id)
          offline = hint(`未能连接平台，当前仅显示本机事项。${e.message}`)
        }
      if (routing !== state.seq || id !== currentId()) return ''
      previous = { id, data }
      body = offline + schedule(data)
    }
    return `<div class="deck pl-root">${menu()}${body}</div>`
  }
  return { page, home, openReminders, openLocal: openAll, openWeek: () => show('week'), ...alerts }
}

function plannerEditor(ctx, helpers) {
  const { $, sheet, esc, btn, modal, close, call, toast, hint, currentId, state, courseList } = ctx
  const { can, add, today, kinds, interval, label, show, choose, defaults } = helpers
  const option = (value, name, selected) =>
    `<option value="${esc(value)}"${value === selected ? ' selected' : ''}>${esc(name)}</option>`
  const binding = (r) => ({ id: r.id, revision: r.revision })
  const cancel = () => btn('取消', close, 'btn-outline')
  const footer = (actions) => `<div class="row wrap pl-footer">${actions}</div>`
  const change = async (method, args, success, mode = 'local') => {
    const open = state.dialog,
      id = currentId()
    const result = await call(method, args, id)
    await ctx.syncAlerts?.()
    if (open !== state.dialog || id !== currentId()) return
    close()
    toast(typeof success === 'function' ? success(result) : success)
    if (mode === 'local') return chooseLocal()
    return show(mode)
  }
  const chooseLocal = async () => helpers.openAll()
  function edit(existing = null, day = today(), copy = null) {
    const row = existing || copy || {}
    const now = new Date(Date.now() + 8 * 3600 * 1000 + 3600000).toISOString()
    const hour = day === today() ? now.slice(11, 13) : '09'
    const date = day === today() ? now.slice(0, 10) : day
    const start = existing || copy ? row.start || '' : `${date}T${hour}:00`
    const isAll = !!row.all_day
    const dateType = isAll ? 'date' : 'datetime-local'
    const ifAll = (s, end) => (!s ? '' : isAll ? (end ? add(s.slice(0, 10), -1) : s.slice(0, 10)) : s)
    const kind = copy ? 'todo' : row.kind || 'event'
    const form = `<div class="stack pl-form">
      <small>${copy ? '从平台信息复制时间，后续变动不会自动同步。' : '仅保存在当前账号的运行主机，不会更改学习通记录。'}</small>
      <label>事项标题<input id="pl-title" required autocomplete="off" maxlength="180" value="${esc(row.title || '')}" placeholder="例如，图书馆小组讨论"></label>
      <div class="pl-two"><label>类型<select id="pl-kind">${Object.entries(kinds)
        .map(([k, v]) => option(k, v, kind))
        .join('')}</select></label>
      <label class="pl-check"><input id="pl-all" type="checkbox"${isAll ? ' checked' : ''}>全天</label></div>
      <div class="pl-two">
      <label>开始或截止<input id="pl-start" type="${dateType}" step="1" value="${esc(ifAll(start, false))}"></label>
      <label><span id="pl-end-text">${isAll ? '结束日期（含当天）' : '结束时间（可选）'}</span><input id="pl-end" type="${dateType}" step="1" value="${esc(ifAll(copy ? '' : row.end, true))}"></label></div>
      <small>使用北京时间。未定日期的待办可清空时间和提醒。</small>
      <div class="pl-two"><label>提前提醒（分钟）<input id="pl-mins" type="number" min="0" max="43200" step="1" value="${esc(copy ? 15 : (row.reminder_minutes ?? ''))}" placeholder="留空不提醒，0 为准时"></label>
        <label>地点<input id="pl-where" value="${esc(row.location || '')}" maxlength="240"></label></div>
      <details class="pl-more"${row.course || row.notes || row.transparent ? ' open' : ''}><summary>课程、备注${existing ? '' : '与重复排课'}</summary><div class="stack">
      <label>课程编号<input id="pl-course" value="${esc(row.course || '')}" placeholder="课程 key，例如 11:21"></label>
      <label>备注<textarea id="pl-notes" maxlength="3000">${esc(copy ? `来自${label(row)}，请以平台最新信息为准。` : row.notes || '')}</textarea></label>
      ${
        existing
          ? ''
          : `<div class="pl-two"><label>总次数<input id="pl-repeat" type="number" min="1" max="52" value="1"></label>
          <label>间隔周数<input id="pl-gap" type="number" min="1" max="4" value="1"></label></div>
          <small>多次排课按周生成独立事项，每项可以单独修改或删除。</small>`
      }
      <label class="pl-check"><input id="pl-transparent" type="checkbox"${row.transparent ? ' checked' : ''}>不占用时间，不计入交叠</label>
      </div></details>`
    const save = async () => {
      for (const field of sheet.querySelectorAll('input,select,textarea')) {
        if (!field.checkValidity()) {
          field.reportValidity()
          return
        }
      }
      const value = (k) => $('#pl-' + k).value.trim()
      const all = $('#pl-all').checked
      const event = {
        title: value('title'),
        kind: value('kind'),
        all_day: all,
        start: value('start'),
        end: all && value('end') ? add(value('end'), 1) : value('end'),
        location: value('where'),
        notes: value('notes'),
        course: value('course'),
        transparent: $('#pl-transparent').checked,
      }
      if (value('mins') !== '') event.reminder_minutes = Number(value('mins'))
      const body = existing
        ? { ...binding(existing), event }
        : { event, repeat_count: Number(value('repeat')), interval_weeks: Number(value('gap')) }
      const commit = () => change('planner_save', body, (r) => `已保存 ${r.count} 项本机日程`)
      if (!existing && body.repeat_count > 1) {
        if (!event.start) throw new Error('请先确定重复日程的开始日期。')
        const last = add(event.start.slice(0, 10), 7 * body.interval_weeks * (body.repeat_count - 1))
        modal(
          '核对重复排课',
          `<div class="stack"><h3>${esc(event.title)}</h3><p>从 ${esc(event.start.replace('T', ' '))} 起，每 ${body.interval_weeks} 周一次，最后一次在 ${esc(last)}。</p>
            ${hint(`共 ${body.repeat_count} 项，保存后可逐项编辑。`)}
            ${footer(cancel() + btn('确认保存', commit))}</div>`,
        )
      } else await commit()
    }
    modal(
      existing ? '编辑本机事项' : copy ? '添加本机提醒' : '新建本机事项',
      form + footer(cancel() + btn('保存到本机', save, 'btn', 'check')) + '</div>',
    )
    $('#pl-all').addEventListener('change', (e) => {
      const all = e.target.checked
      for (const input of [$('#pl-start'), $('#pl-end')]) {
        const d = input.value.slice(0, 10)
        input.type = all ? 'date' : 'datetime-local'
        if (d) input.value = all ? d : d + (input.id === 'pl-end' ? 'T10:00' : 'T09:00')
      }
      $('#pl-end-text').textContent = all ? '结束日期（含当天）' : '结束时间（可选）'
    })
  }
  function remove(r) {
    modal(
      '删除本机事项',
      `<div class="stack"><h3 class="details">${esc(r.title)}</h3><p>${esc(interval(r))}</p>
       ${hint('只删除这一项。删除后无法撤销。')}
       ${footer(cancel() + btn('确认删除', () => change('planner_remove', { ...binding(r), title: r.title }, '已删除本机事项'), 'btn danger'))}</div>`,
    )
  }
  function actions(r) {
    const buttons = []
    const mark = (action, message, minutes) =>
      change(
        'planner_mark',
        { ...binding(r), action, ...(minutes ? { minutes } : {}) },
        message,
        action === 'snooze' || action === 'dismiss' ? 'alerts' : 'local',
      )
    if (can('planner_mark')) {
      buttons.push(
        r.done
          ? btn('重新打开', () => mark('reopen', '已重新打开'))
          : btn('标为完成', () => mark('done', '已在本机标记完成'), 'btn', 'check'),
      )
      if (r.remind_at) {
        buttons.push(
          btn('延后 10 分钟', () => mark('snooze', '已从现在起延后 10 分钟', 10), 'btn-outline', 'clock'),
        )
        buttons.push(btn('关闭提醒', () => mark('dismiss', '已关闭提醒'), 'btn-outline'))
      } else if (!r.done && r.dismissed && r.reminder_minutes != null) {
        buttons.push(btn('恢复提醒', () => mark('restore', '已恢复原提醒时间'), 'btn-outline', 'bell'))
      }
    }
    if (can('planner_save')) buttons.push(btn('编辑事项', () => edit(r), 'btn-outline'))
    if (can('planner_remove')) buttons.push(btn('删除事项', () => remove(r), 'subtle'))
    return buttons.join('')
  }
  async function filter(mode, filters) {
    const local = mode === 'local'
    const form = `<div class="stack pl-form"><div class="pl-two">
      <label>起始日期<input type="date" id="pl-after" value="${esc(filters.from)}"></label>
      <label>结束日期<input type="date" id="pl-before" value="${esc(filters.to)}"></label></div>
      <small>${local ? '日期留空查看全部，未定日期的待办单列。' : '包含首尾日期，每次最多 92 天。'}</small>
      <label>课程${local ? `<input id="pl-subject" value="${esc(filters.course)}" placeholder="课程 key，例如 11:21">` : `<select id="pl-subject"><option value="">全部课程</option>${filters.course ? option(filters.course, filters.course, filters.course) : ''}</select>`}</label>
      ${
        local
          ? ''
          : `<label>日程来源<select id="pl-source">${Object.entries({
              '': '全部来源',
              lesson: '上课',
              activity: '课堂活动',
              exam: '考试',
              homework: '作业',
              local: '本机事项',
            })
              .map(([k, v]) => option(k, v, filters.source))
              .join('')}</select></label>`
      }
      <label>关键词<input id="pl-search" type="search" maxlength="180" placeholder="标题、备注、教师、地点" value="${esc(filters.query)}"></label>
      <label class="pl-check"><input type="checkbox" id="pl-completed"${filters.include_done ? ' checked' : ''}>显示已完成事项</label>`
    const reset = () => choose({ ...defaults(), ...(local ? { from: '', to: '' } : {}) })
    const apply = () => {
      const from = $('#pl-after').value,
        to = $('#pl-before').value
      if (!from !== !to || (from && to < from)) throw new Error('请填写完整且有效的日期范围。')
      return choose({
        from: !local && !from ? defaults().from : from,
        to: !local && !to ? defaults().to : to,
        query: $('#pl-search').value.trim(),
        course: $('#pl-subject').value.trim(),
        source: $('#pl-source')?.value || '',
        include_done: $('#pl-completed').checked,
      })
    }
    const id = modal(
      '筛选日程',
      form + footer(btn('重置', reset, 'btn-outline') + btn('应用筛选', apply)) + '</div>',
    )
    if (local) return
    try {
      const courses = await courseList()
      if (id !== state.dialog) return
      $('#pl-subject').innerHTML =
        option('', '全部课程', filters.course) +
        courses.map((c) => option(c.key, `${c.name} · ${c.key}`, filters.course)).join('')
    } catch {
      if (id === state.dialog)
        $('#pl-subject').outerHTML =
          `<input id="pl-subject" value="${esc(filters.course)}" placeholder="请填写完整课程 key">`
    }
  }
  return { edit, copy: (r) => edit(null, today(), r), actions, filter }
}

function plannerFiles(ctx, helpers) {
  const { pick, call, currentId, modal, close, esc, btn, hint, state, toast, busy, pretty } = ctx
  function importFile() {
    modal(
      '导入 iCalendar',
      `<div class="stack"><p>选择 UTF-8 编码的 .ics 文件，最多 256 KiB。导入仅新增本机事项，重复项目会跳过。</p>
      ${hint('文件将交给当前运行主机解析。不访问外部附件或链接，不回复邀请，也不会修改学习通。')}
      ${btn('选择 .ics 文件', () => pick(preview), 'btn', 'upload')}</div>`,
    )
  }
  async function preview(file) {
    if (!file.name.toLowerCase().endsWith('.ics') || file.size > 256 * 1024)
      throw new Error('请选择不超过 256 KiB 的 .ics 文件。')
    const n = state.dialog,
      id = currentId()
    let text
    try {
      text = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer())
    } catch {
      throw new Error('无法读取文件，请使用 UTF-8 格式。')
    }
    if (n !== state.dialog || id !== currentId()) return
    const calendar = { text }
    const plan = await call('planner_import', { calendar }, id)
    if (n !== state.dialog || id !== currentId()) return
    const apply = async () => {
      if (currentId() !== id) throw new Error('账号已变化，请重新选择文件。')
      const n = state.dialog
      const result = await call(
        'planner_import',
        { calendar, issued_at: plan.issued_at, target: plan.target },
        id,
      )
      await ctx.syncAlerts?.()
      if (n !== state.dialog || id !== currentId()) return
      close()
      toast(`已导入 ${result.count} 项本机日程`)
      return helpers.openAll()
    }
    const rows = plan.items
      .map(
        (r) => `<li><b>${esc(r.title)}</b><small>${esc(helpers.interval(r))}</small>
      ${r.location ? `<small>${esc(r.location)}</small>` : ''}${r.reminder_minutes != null ? `<small>提前 ${r.reminder_minutes} 分钟提醒</small>` : ''}
      ${r.notes ? `<p class="details">${esc(r.notes)}</p>` : ''}</li>`,
      )
      .join('')
    const warnings = plan.warnings
      .map((w) => `<small>第 ${esc(w.index)} 项 · ${esc(w.message)}</small>`)
      .join('')
    modal(
      '核对导入日程',
      `<div class="stack"><strong>${esc(plan.account_name)} · 新增 ${plan.count} 项</strong><p>重复 ${plan.duplicates} 项，已变更 ${plan.changed} 项，跳过 ${plan.skipped} 项。</p>
      ${plan.changed ? hint('相同标识的内容有变动，原记录会保留。') : ''}
      ${plan.ignored ? hint(`已忽略 ${plan.ignored} 个外部字段或不支持的提醒。`) : ''}
      ${warnings}${rows ? `<ol class="pl-review">${rows}</ol>` : ''}
      <div class="row wrap">${btn('取消', close, 'btn-outline')}${plan.target ? btn('确认导入', apply, 'btn', 'check') : ''}</div></div>`,
    )
  }
  function exportFile(mode, args, data) {
    const local = mode === 'local'
    const method = local ? 'planner_export' : 'export_agenda'
    const native =
      !!window.webkit?.messageHandlers?.axxtOfflineExport ||
      (state.info.os === 'android' && state.info.embedded && navigator.userAgent.includes('AgentXuexitong/'))
    const run = async (inline) => {
      const q = { ...args, inline }
      const alarm = ctx.$('#pl-alarm')?.value
      if (alarm) q.alarm_minutes = Number(alarm)
      const id = currentId()
      const n = modal('导出日程', busy('正在生成日历文件…'))
      const r = await call(method, q, id)
      if (n !== state.dialog || id !== currentId()) return
      if (inline) {
        const bytes = r.chunks.map((s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0)))
        const url = URL.createObjectURL(new Blob(bytes, { type: 'text/calendar;charset=utf-8' }))
        const a = document.createElement('a')
        a.href = url
        a.download = r.name
        document.body.append(a)
        a.click()
        a.remove()
        setTimeout(() => URL.revokeObjectURL(url), 30000)
      }
      modal(
        '日历文件已生成',
        `<div class="stack"><p>共 ${r.events} 项，跳过 ${r.skipped} 项。</p>
        ${r.complete ? '' : hint('部分日期或来源未核实，文件只含本次读取到的已知事项。')}${r.path ? `<p class="details">${esc(r.path)}</p>` : ''}
        ${r.errors?.length ? `<details><summary>查看未核实范围</summary>${pretty(r.errors)}</details>` : ''}
        <div class="row wrap">${r.offline_id && ctx.offlineDownload ? btn('查看离线资料', () => ctx.offlineDownload(method, {}, r), 'btn', 'offline') : ''}
        ${btn('完成', close, r.offline_id ? 'btn-outline' : 'btn')}</div></div>`,
      )
    }
    modal(
      '导出 iCalendar',
      `<div class="stack">
       <p>${local ? '导出当前筛选的本机事项和提醒。' : '重新读取当前日期、课程和来源范围，导出本批次全部已知日程。单日高亮和交叠筛选仅用于查看。'}</p>
       ${data.complete ? '' : hint('当前范围存在未核实信息，平台时间未知的项目不会导出。')}
       ${local ? '' : `<label>平台事项提醒<select id="pl-alarm"><option value="">不添加提醒</option><option value="0">准时提醒</option><option value="15">提前 15 分钟</option><option value="60">提前 1 小时</option><option value="1440">提前 1 天</option></select></label>`}
       <small>文件可能包含个人日程、备注和地点。日历应用的导入和提醒支持可能存在差异。</small>
       ${native ? hint('保存后在离线资料中选择「导出原件」，用系统文件选择器保存到其他位置。', 'info') : ''}
       <div class="row wrap">${native ? '' : btn('下载 .ics', () => run(true), 'btn', 'down')}${btn('保存到离线资料', () => run(false), native ? 'btn' : 'btn-outline')}</div></div>`,
    )
  }
  return { importFile, exportFile }
}
