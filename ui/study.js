// Study status is always read from the selected host. A visible player clock
// is a local observation. Only an independent task-card receipt is conclusive.
export function createStudyUI(ctx) {
  const {
    state,
    sheet,
    esc,
    btn,
    line,
    hint,
    empty,
    panel,
    badge,
    pill,
    busy,
    modal,
    close,
    toast,
    call,
    available,
    currentId,
    courseList,
    courseSection,
    openQuestions,
    go,
  } = ctx
  const kinds = {
    video: '视频',
    audio: '音频',
    document: '文档',
    image: '图片',
    vote: '投票问卷',
    read: '阅读',
    hyperlink: '超链接',
    book: '图书',
    quiz: '测验',
    live: '直播与回放',
    microCourse: '速课',
  }
  const taskStates = {
    pending: '待完成',
    passed: '已完成',
    optional: '选学',
    resource: '资源',
    unknown: '待核实',
    changed: '资源已变化',
  }
  const states = {
    starting: '准备中',
    opening: '正在打开',
    reading: '阅读中',
    playing: '播放中',
    waiting_user: '等待本人操作',
    awaiting_reader: '等待读完',
    continue_requested: '正在继续',
    checking: '正在核对',
    finished: '平台已确认',
    stopped: '已关闭',
    interrupted: '连接已中断',
    needs_review: '需核对记录',
    failed: '未正常打开',
    stop_requested: '正在关闭',
  }
  const reasons = {
    tap_play: '请在官方播放器中点播放。',
    verification: '请本人在官方页面完成验证。',
    interaction: '页面出现弹题或验证，请本人处理。',
    locate: '请在当前页面中找到对应的任务点。',
    embedded: '播放器内的进度暂时不可读，请在官方页面继续学习。',
    hidden: '请切回官方页面继续学习。',
    unavailable: '播放器报告资源不可用，请核对官方页面。',
    loading: '正在加载官方播放器。',
    page_changed: '页面已变化，请核对当前任务。',
  }
  const active = (d) =>
    [
      'starting',
      'opening',
      'reading',
      'playing',
      'waiting_user',
      'awaiting_reader',
      'continue_requested',
      'checking',
      'stop_requested',
    ].includes(d.status)
  const supported = (t) => ['video', 'audio', 'book', 'document'].includes(t.kind)
  const typeIcon = (t) =>
    ({
      video: 'study',
      audio: 'study',
      document: 'doc',
      book: 'library',
      live: 'liveclass',
      microCourse: 'liveclass',
      quiz: 'work',
    })[t.kind] || 'book'
  const fmt = (sec) => {
    const value = Math.max(0, Math.floor(Number(sec) || 0))
    return Math.floor(value / 60) + ' 分 ' + String(value % 60).padStart(2, '0') + ' 秒'
  }
  const time = (s) =>
    s
      ? new Date(s * 1000).toLocaleString('zh-CN', {
          month: 'numeric',
          day: 'numeric',
          hour: '2-digit',
          minute: '2-digit',
        })
      : ''
  const info = (t) =>
    [
      kinds[t.kind] || '其他资源',
      t.duration ? fmt(t.duration) : '',
      t.document_pages ? t.document_pages + ' 页' : '',
      t.play_time_ms != null ? '播放位置 ' + fmt(Math.floor(t.play_time_ms / 1000)) : '',
      t.state_source === 'learning_records' ? '本人学习记录已核实' : '',
      t.manual_preview ? '仅手动预览' : '',
      t.requires_person ? '需本人核验' : '',
    ]
      .filter(Boolean)
      .join(' · ')
  const list = (s, msg) => (s ? '<div class="list">' + s + '</div>' : empty(msg))
  const message = (s) => (s ? '<p class="quiet details">' + esc(s) + '</p>' : '')
  const valid = (n, id) => n === state.dialog && currentId() === id && sheet.open
  const tag = (s) =>
    pill(
      taskStates[s] || '待核实',
      s === 'passed' ? 'good' : s === 'unknown' || s === 'changed' ? 'warn' : 'neutral',
    )
  const statusTag = (d) =>
    pill(states[d.status] || '待核实', d.status === 'finished' ? 'good' : active(d) ? '' : 'neutral')
  function row(t, i, stateName) {
    return (
      '<div class="lineitem">' +
      badge(typeIcon(t), i) +
      '<div class="grow"><h3 class="details">' +
      esc(t.name) +
      '</h3><small>' +
      esc(info(t)) +
      '</small></div>' +
      tag(stateName) +
      '</div>'
    )
  }
  async function load(title, fn, render) {
    const id = currentId()
    const n = modal(title, busy())
    try {
      const result = await fn(id)
      if (valid(n, id)) return render(result, id)
    } catch (error) {
      if (valid(n, id))
        modal(
          title,
          hint(error.message, 'error') +
            (error.data?.window_id ? btn('查看窗口记录', () => detail(error.data.window_id)) : ''),
        )
    }
  }
  function preview(tool, args) {
    return load(
      '核对学习窗口',
      (id) => call(tool, args, id),
      (p, id) => {
        if (p.state !== 'preview' || p.account_id !== id) throw new Error('当前账号已改变，请重新读取任务。')
        const sequence = p.preview.sequence || []
        const start = () => {
          if (id !== currentId()) return toast('请在原账号重新预览。')
          return load(
            '正在打开窗口',
            () => call('confirm', { ticket: p.ticket, target: p.target }, id),
            (r) => (r.window_id ? detail(r.window_id) : ctx.showResult('学习窗口', r)),
          )
        }
        const cancel = async () => {
          const n = state.dialog
          await call('cancel', { ticket: p.ticket }, id)
          if (valid(n, id)) {
            close()
            toast('已取消打开窗口')
          }
        }
        modal(
          '核对学习窗口',
          '<div class="stack tight"><strong class="details">' +
            esc(p.target) +
            '</strong>' +
            message('当前账号 · ' + (p.account || p.account_name) + '　' + p.valid_seconds + ' 秒内有效') +
            '</div>' +
            (sequence.length ? list(sequence.map((t, i) => row(t, i, t.initial)).join('')) : '') +
            hint(p.preview.message, 'info') +
            '<footer>' +
            btn('取消', cancel, 'btn-outline') +
            btn('确认打开窗口', start, 'btn', 'study') +
            '</footer>',
        )
      },
    )
  }
  const studyTask = (args) => preview('prepare_study', args)
  const courseWindow = (c, activityId = '') =>
    preview('prepare_window', { course: c.key, activity_id: activityId })
  function directory(c, data) {
    const units = data.units || []
    const grouped = units.map(() => [])
    const ungrouped = []
    for (const [index, ch] of data.items.entries()) {
      const meta = [
        ch.number,
        ch.locked ? '暂未开放' : ch.badge || '',
        ch.pending_count != null ? ch.pending_count + ' 项待完成' : '',
      ]
      const section = line(
        'book',
        ch.title,
        meta.filter(Boolean).join(' · '),
        () => (ch.locked ? toast('章节暂未开放') : showTasks(c, ch)),
        index,
      )
      const group = Number.isInteger(ch.unit_index) && grouped[ch.unit_index]
      if (group) group.push(section)
      else ungrouped.push(section)
    }
    const progress = data.progress
      ? message('已完成任务点 ' + data.progress.finished + ' / ' + data.progress.total)
      : ''
    const headings = units
      .map(
        (u, index) =>
          '<h3 class="details">' +
          esc(u.title) +
          '</h3>' +
          (grouped[index].join('') || message(data.complete ? '本章暂无小节' : '未读到小节')),
      )
      .join('')
    return progress + headings + ungrouped.join('') + (data.empty ? empty('暂无章节') : '')
  }
  function cardContents(data) {
    return (data.content_pages || [])
      .map((page) => {
        const parts = [
          page.has_text ? '正文' : '',
          page.image_count ? '图片 ' + page.image_count + ' 张' : '',
          page.link_count ? '链接 ' + page.link_count + ' 个' : '',
          page.media_count ? '音视频 ' + page.media_count + ' 个' : '',
        ].filter(Boolean)
        return parts.length ? message('第 ' + (page.page + 1) + ' 页 · ' + parts.join(' · ')) : ''
      })
      .join('')
  }
  function showTasks(c, ch) {
    const base = { course: c.key, chapter_id: ch.chapter_id }
    return load(
      ch.title,
      (id) => call('tasks', base, id),
      (data) => {
        const rows = data.items
        const first = rows.find((r) => !['passed', 'optional'].includes(r.state))
        const start =
          data.complete && first?.state === 'pending' && supported(first) && available('prepare_study')
        const open = (t) => {
          const position = { ...base, page: t.page, card_index: t.card_index }
          if (['live', 'microCourse'].includes(t.kind) && ctx.liveDetail && available('live_classes'))
            return ctx.liveDetail(position)
          if (t.kind === 'quiz' && t.job_id && available('quiz')) {
            const args = { ...base, job_id: t.job_id }
            return modal(
              t.name,
              hint(t.state === 'passed' ? '仅显示本人获准查看的测验记录。' : '打开测验可能记录开始时间。') +
                btn(t.state === 'passed' ? '查看本人答卷' : '打开测验', () => openQuestions('quiz', args)),
            )
          }
          if (
            data.complete &&
            supported(t) &&
            (t.state !== 'unknown' || t.manual_preview) &&
            available('prepare_study')
          )
            return studyTask({ ...position, job_id: t.job_id })
          return modal(
            t.name,
            message(info(t)) +
              hint('此项请在官方课程页核实。') +
              (available('prepare_window') ? btn('打开官方课程页', () => courseWindow(c)) : ''),
          )
        }
        const content = rows
          .map((t, i) =>
            line(
              typeIcon(t),
              t.name,
              (data.pages > 1 ? '第 ' + (t.page + 1) + ' 页 · ' : '') + info(t),
              () => open(t),
              i,
              tag(t.state),
            ),
          )
          .join('')
        const summary =
          (data.unknown || !data.complete ? '已确认 ' : '') +
          rows.filter((t) => t.state === 'pending').length +
          ' 项待完成' +
          (data.unknown ? ' · ' + data.unknown + ' 项待核实' : '')
        modal(
          ch.title,
          '<div class="row between wrap">' +
            btn('课程章节', () => courseSection(c, 'chapters', '课程章节'), 'text', 'back') +
            '<span class="quiet">' +
            esc(summary) +
            '</span></div>' +
            (data.complete ? '' : hint('本章分页、待完成数量或内容未能核实，请到官方课程页核对。')) +
            (data.record_issue ? hint('部分任务的本人学习记录未能核实，无法据此判断是否完成。') : '') +
            cardContents(data) +
            (content ? list(content) : message(data.complete ? '本章未列出任务附件' : '附件清单未核实')) +
            '<div class="row wrap between">' +
            btn('刷新任务点', () => showTasks(c, ch), 'btn-outline', 'sync') +
            (start ? btn('按顺序学习', () => studyTask(base), 'btn', 'study') : '') +
            '</div>' +
            (start ? message('按待做顺序学习，在测验、互动或未识别的任务前停止。也可以单独选择一项。') : ''),
        )
      },
    )
  }
  function progress(offset = 0) {
    if (typeof offset !== 'number') offset = 0
    return load(
      '任务点进度',
      (id) => call('progress', { offset }, id),
      (p) => {
        const rows = p.items
          .map((r, i) =>
            line(
              'book',
              r.course.name,
              r.progress ? '已完成 ' + r.progress.finished + ' / ' + r.progress.total : '进度未知',
              () => courseSection(r.course, 'chapters', '课程章节'),
              i,
            ),
          )
          .join('')
        modal(
          '任务点进度',
          list(rows, '当前范围没有课程') +
            '<div class="row between wrap">' +
            (offset ? btn('上一批', () => progress(Math.max(0, offset - 10)), 'btn-outline') : '') +
            (p.next_offset != null ? btn('下一批', () => progress(p.next_offset), 'btn-outline') : '') +
            '</div>',
        )
      },
    )
  }

  function status(d) {
    const p = d.progress || {}
    const details = [
      d.course_name || d.course,
      d.chapter_id ? '章节 ' + d.chapter_id : '',
      time(d.updated),
    ].filter(Boolean)
    const clock =
      p.seconds != null
        ? '播放器位置 ' + fmt(p.seconds) + (p.duration ? ' / ' + fmt(p.duration) : '')
        : p.page
          ? '阅读器当前在第 ' + p.page + ' 页'
          : ''
    const sequence = (d.sequence || [])
      .map((t, i) => row(t, i, d.verified?.includes(t.job_id) ? 'passed' : t.initial))
      .join('')
    return (
      '<div class="stack"><div class="row between wrap"><strong class="details">' +
      esc(d.current?.name || d.title || '章节学习') +
      '</strong>' +
      statusTag(d) +
      '</div>' +
      message(details.join(' · ')) +
      message(clock) +
      (d.status === 'awaiting_reader'
        ? hint(
            (d.demo ? '模拟平台' : '平台') + '已返回完成记录。页面会保留到你读完，读完后可继续原清单。',
            'info',
          )
        : '') +
      (d.demo && d.status !== 'awaiting_reader'
        ? hint('离线演示仅使用模拟记录，不会播放课程或访问学习平台。', 'info')
        : '') +
      (d.reason || reasons[p.reason] ? hint(d.reason || reasons[p.reason], 'info') : '') +
      (sequence
        ? '<div><h3>学习清单</h3>' +
          list(sequence) +
          message('播放器时间仅供参考，完成情况请核对平台记录。') +
          '</div>'
        : '') +
      '</div>'
    )
  }
  const check = (key) =>
    load(
      '核对任务进度',
      (id) => call('study_check', { window_id: key }, id),
      (data) => {
        const count = data.verified.length
        modal(
          '核对任务进度',
          message((data.demo ? '模拟回查' : '平台回查') + ' · ' + time(data.checked_at)) +
            '<h3>本次待做任务已核实 ' +
            count +
            ' 项</h3>' +
            list(data.items.map((t, i) => row(t, i, t.state)).join(''), '没有任务') +
            btn('返回窗口', () => detail(key), 'btn-outline', 'back'),
        )
      },
    )
  function detail(key) {
    return load(
      '学习窗口',
      (id) => call('window_status', { window_id: key }, id),
      (d, id) => {
        const stop = () =>
          modal(
            '关闭学习窗口？',
            hint('关闭后不能在这个窗口继续学习。已完成的任务仍可回查。') +
              '<footer>' +
              btn('返回', () => detail(key), 'btn-outline') +
              btn('确认关闭窗口', () =>
                load(
                  '关闭学习窗口',
                  () => call('stop_window', { window_id: key }, id),
                  () => detail(key),
                ),
              ) +
              '</footer>',
          )
        const n = modal(
          '学习窗口',
          '<div data-study-status aria-live="polite">' +
            status(d) +
            '</div>' +
            '<div class="row wrap">' +
            (d.status === 'awaiting_reader' && available('study_next')
              ? btn(
                  '读完，继续',
                  () =>
                    load(
                      '继续学习',
                      () => call('study_next', { window_id: key, job_id: d.current.job_id }, id),
                      () => detail(key),
                    ),
                  'btn',
                  'next',
                )
              : '') +
            (d.mode === 'study' && available('study_check')
              ? btn(
                  '核对任务进度',
                  () => check(key),
                  d.status === 'awaiting_reader' ? 'btn-outline' : 'btn',
                  'stats',
                )
              : '') +
            btn('刷新窗口', () => detail(key), 'btn-outline', 'sync') +
            ((active(d) || d.can_close) && available('stop_window')
              ? btn('关闭窗口', stop, 'text', 'close')
              : '') +
            '</div>' +
            btn('全部学习窗口', windows, 'text', 'back'),
        )
        // Refresh only local observations. No write or network read is scheduled.
        const tick = async () => {
          if (!valid(n, id)) return
          if (document.hidden) {
            setTimeout(tick, 3000)
            return
          }
          try {
            const next = await call('window_status', { window_id: key }, id)
            if (!valid(n, id)) return
            if (
              !active(next) ||
              (d.status === 'awaiting_reader') !== (next.status === 'awaiting_reader') ||
              (next.status === 'awaiting_reader' && d.current?.job_id !== next.current?.job_id)
            )
              return detail(key)
            sheet.querySelector('[data-study-status]').innerHTML = status(next)
            setTimeout(tick, 3000)
          } catch (e) {
            if (valid(n, id)) toast(e.message)
          }
        }
        if (!d.demo && active(d)) setTimeout(tick, 3000)
      },
    )
  }
  function recent(data) {
    return list(
      data.items
        .map((d, i) =>
          line(
            d.mode === 'study' ? 'study' : 'book',
            d.current?.name || d.title || d.course_name || '章节学习',
            [d.course_name || d.course, time(d.updated)].filter(Boolean).join(' · '),
            () => detail(d.window_id),
            i,
            statusTag(d),
          ),
        )
        .join(''),
      '还没有学习窗口，选择课程和章节即可开始。',
    )
  }
  function windows() {
    return load(
      '全部学习窗口',
      (id) => call('window_list', {}, id),
      (data) =>
        modal('全部学习窗口', recent(data) + btn('进入学习中心', () => go('study'), 'btn-outline', 'study')),
    )
  }
  async function page() {
    const [records, courses] = await Promise.all([call('window_list'), courseList().catch(() => null)])
    const choices = courses
      ?.filter((c) => !c.archived)
      .map((c, i) =>
        line('book', c.name, c.teacher || c.key, () => courseSection(c, 'chapters', '课程章节'), i),
      )
      .join('')
    return (
      '<div class="deck"><div class="row between wrap">' +
      message('选择章节，打开本人可见的官方学习页。') +
      btn('查看课程进度', () => progress(), 'btn-outline', 'stats') +
      '</div>' +
      (state.info.demo
        ? hint('当前是离线演示。可体验选择、确认和进度回查，学习记录仅保存在演示环境。', 'info')
        : '') +
      '<div class="cols">' +
      panel(
        '选择课程',
        list(choices, courses ? '当前没有可学习的课程' : '课程暂时无法读取，请刷新。'),
        btn('课程管理', () => go('book'), 'text', 'next'),
      ) +
      panel(
        '最近窗口',
        recent(records),
        btn('刷新', () => go('study'), 'text', 'sync'),
      ) +
      '</div></div>'
    )
  }
  return { page, windows, progress, directory, showTasks, courseWindow, studyTask }
}
