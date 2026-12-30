// Student statistics use the same account-scoped read tools as the CLI. No background polling or persistent grades.
export function createInsightsUI(ctx) {
  const {
    app,
    state,
    call,
    currentId,
    courseList,
    courseSection,
    available,
    btn,
    line,
    panel,
    pill,
    esc,
    go,
    empty,
    hint,
  } = ctx
  const views = {
    course_insights: '成绩构成',
    learning_records: '学习记录',
    class_points: '课堂积分',
    score_distribution: '个人分数分布',
  }
  const categories = { all: '全部', work: '作业', quiz: '章节测验', exam: '考试' }
  const summaryNames = {
    job: '任务点',
    work: '课程作业',
    test: '章节测验',
    sign: '签到',
    groupTask: '分组任务',
    videoTest: '视频测验',
    'self-exam': '自测',
    'ai-evaluate-stat': 'AI 实践',
    live: '直播',
    cxclass: '在线课堂',
    weekPv: '访问次数',
    history: '学习明细',
    score: '综合成绩',
    overall: '成绩构成',
    standards: '考核说明',
    work_weights: '作业权重',
    rank: '本人排名',
  }
  let owner = '',
    selected = '',
    view = 'course_insights',
    index = 1,
    category = 'all'
  function choose(next = 'course_insights', n = 1, kind = 'all') {
    view = next
    index = n
    category = kind
    return go('insights')
  }
  function forCourse(course) {
    owner = currentId()
    selected = typeof course === 'string' ? course : course?.key || ''
    return choose()
  }
  app.addEventListener('change', (e) => {
    if (e.target.id === 'ins-course' && state.page === 'insights')
      forCourse(e.target.value).catch(ctx.explain)
  })
  const n = (v, suffix = '') =>
    typeof v === 'number' && Number.isFinite(v)
      ? esc(v.toLocaleString('zh-CN', { maximumFractionDigits: 3 })) + suffix
      : '—'
  const tiles = (items) =>
    `<div class="ins-tiles">${items.map(([label, value]) => `<div><small>${esc(label)}</small><strong>${value}</strong></div>`).join('')}</div>`
  const nav = (options, active, select) =>
    `<div class="ins-nav row wrap">${Object.entries(options)
      .map(([key, title]) => btn(title, () => select(key), key === active ? 'btn' : 'btn-outline'))
      .join('')}</div>`
  const meter = (label, value, max = 100) =>
    `<progress max="${esc(Math.max(1, max))}" value="${esc(value)}" aria-label="${esc(label)}"></progress>`
  const errors = (items) =>
    !items?.length
      ? ''
      : hint(
          items
            .map((e) => (summaryNames[e.section] || categories[e.section] || '部分统计') + ' · ' + e.message)
            .join('  '),
        )
  function score(d) {
    if (!d.available)
      return panel('综合成绩', hint(d.message || '暂时无法核实本人成绩。', 'info') + errors(d.errors))
    const caption = d.rank ? n(d.rank.mine) + ' / ' + n(d.rank.total) : '未显示'
    const head = tiles([
      ['本人综合成绩', n(d.score)],
      ['班级平均', n(d.class_average)],
      ['本人排名 / 人数', caption],
    ])
    const table = `<table class="ins-table"><thead><tr><th>考核项</th><th>权重</th><th>本人</th><th>班均</th></tr></thead>
      <tbody>${d.components.map((r) => `<tr><th>${esc(r.name)}${r.weight_percent != null ? meter(r.name + '权重', r.weight_percent) : ''}</th><td>${n(r.weight_percent, '%')}</td><td>${n(r.score)}</td><td>${n(r.class_average)}</td></tr>`).join('')}</tbody></table>`
    const work = d.work
      .map(
        (w) =>
          `<div class="ins-row"><span class="details">${esc(w.name)}</span><span>${n(w.score)}<small>权重 ${esc(w.weight_text || '—')}</small></span></div>`,
      )
      .join('')
    const standards = d.standards
      .map(
        (s) =>
          `<div class="ins-row"><div><b>${esc(s.name)}</b><small class="details">${esc(s.description)}</small></div><span>${n(s.score)}<small>权重 ${n(s.weight_percent, '%')}</small></span></div>`,
      )
      .join('')
    return (
      panel('综合成绩', head + errors(d.errors), pill('平台记录', 'neutral')) +
      `<div class="ins-columns"><div class="deck">${panel('分项权重', d.components.length ? table : empty('未显示分项权重'))}</div>
      <div class="deck">${standards ? panel('考核说明', standards) : ''}${work ? panel('作业权重', work) : ''}
        ${hint('未公布的成绩以横线表示。考试、作业和课堂活动的权重由课程设置，统计可能延迟更新。', 'info')}</div></div>`
    )
  }
  function history(d) {
    const s = d.summary || {}
    const counters = []
    if (s.job) counters.push(['任务点', n(s.job.done) + ' / ' + n(s.job.total)])
    if (s.sign) counters.push(['出勤率', n(s.sign.percent, '%')])
    if (d.duration?.video_minutes != null) counters.push(['累计观看', n(d.duration.video_minutes, ' 分钟')])
    if (d.duration?.reading_minutes != null)
      counters.push(['累计阅读', n(d.duration.reading_minutes, ' 分钟')])
    const stats = Object.entries(s)
      .filter(([k]) => k !== 'weekPv')
      .map(([k, r]) => {
        const metrics = []
        const labels = {
          percent: '完成率',
          score: '得分',
          average: '平均分',
          attended: '出勤',
          absent: '缺勤',
          late: '迟到',
          accuracy: '正确率',
          live_minutes: '直播',
          replay_minutes: '回看',
          minutes: '累计学习',
        }
        if (r.total != null || r.done != null)
          metrics.push(r.done == null ? '共 ' + n(r.total) : n(r.done) + ' / ' + n(r.total))
        for (const [m, label] of Object.entries(labels)) {
          if (r[m] == null) continue
          const unit = m === 'accuracy' || m === 'percent' ? '%' : m.endsWith('minutes') ? ' 分钟' : ''
          metrics.push((k === 'sign' && m === 'percent' ? '出勤率' : label) + ' ' + n(r[m], unit))
        }
        return `<div class="ins-row"><b>${esc(summaryNames[k] || k)}</b><span class="details">${metrics.join(' · ')}</span></div>`
      })
      .join('')
    const trend = (s.weekPv || [])
      .map(
        (day) =>
          `<div class="ins-bar"><span>${esc(day.date)}</span>${meter(day.date + '访问次数', day.count, Math.max(...s.weekPv.map((x) => x.count)))}<b>${n(day.count)}</b></div>`,
      )
      .join('')
    const items = d.items
      .map((r) => {
        const desc = [
          r.kind,
          r.chapter,
          r.watch_time && '已学 ' + r.watch_time,
          r.duration && '时长 ' + r.duration,
          r.score != null && '得分 ' + n(r.score),
          r.finished_at,
        ].filter(Boolean)
        return `<div class="ins-row"><div><b class="details">${esc(r.title)}</b><small class="details">${esc(desc.join(' · '))}</small></div>${pill(r.status || '状态未显示', r.complete ? 'good' : 'neutral')}</div>`
      })
      .join('')
    const controls = `<div class="row wrap">${d.page > 1 ? btn('上一页记录', () => choose(view, d.page - 1), 'btn-outline') : ''}${d.next_page ? btn('下一页记录', () => choose(view, d.next_page), 'btn-outline') : ''}</div>`
    const detail = panel(
      '章节学习明细',
      (items || empty(d.total_pages == null ? '暂时无法核对学习明细' : '这一页暂无记录')) + controls,
      d.total_pages ? pill(d.page + ' / ' + d.total_pages, 'neutral') : '',
    )
    return (
      errors(d.errors) +
      (counters.length ? panel('学习概况', tiles(counters)) : '') +
      (d.page === 1
        ? `<div class="ins-columns"><div class="deck">${detail}${trend ? panel('近期访问次数', trend) : ''}</div><div class="deck">${stats ? panel('学习统计', stats) : ''}</div></div>`
        : detail)
    )
  }
  function points(d, c) {
    return panel(
      '课堂互动',
      tiles([
        ['课堂积分', n(d.points)],
        ['活动成绩', n(d.activity_score)],
        ['活动参与率', n(d.participation_percent, '%')],
      ]) +
        `<p class="quiet">课堂积分和课程综合成绩的计分规则可以不同。具体权重请查看本课程的成绩构成。</p>` +
        (available('activities')
          ? btn('查看课堂活动', () => courseSection(c, 'activities', '课堂活动'), 'btn-outline', 'classroom')
          : ''),
    )
  }
  const groups = () => nav(categories, category, (key) => choose('score_distribution', 1, key))
  function distribution(d) {
    const chart = d.buckets
      .map(
        (b) =>
          `<div class="ins-bar"><span>${esc(b.label)}</span>${meter(b.label, b.count, d.included)}<b>${n(b.count)}</b></div>`,
      )
      .join('')
    const items = d.items
      .map(
        (r) =>
          `<div class="ins-row"><div><b class="details">${esc(r.title || '未命名')}</b><small>${esc(categories[r.category])} · ${esc(r.status)}</small></div><span>${n(r.percent, '%')}<small>${n(r.score)} / ${n(r.maximum)}</small></span></div>`,
      )
      .join('')
    const next = d.next
      .map((v) =>
        btn(
          '后续' + categories[v.category] + '成绩',
          () => choose('score_distribution', v.page, v.category),
          'btn-outline',
        ),
      )
      .join('')
    return (
      groups() +
      errors(d.errors) +
      `<div class="ins-columns"><div class="deck">${panel(
        '得分率分布',
        hint(d.message, 'info') +
          `<p class="quiet">当前范围内计入 ${d.included} 项，排除未批阅、未公开或缺少满分的 ${d.excluded} 项。</p>` +
          (!d.complete ? hint('当前为部分数据，仅统计本次读到的记录。') : '') +
          (d.included ? chart : empty('暂无可计算得分率的记录')) +
          `<div class="row wrap">${next}</div>`,
        pill('本地计算', 'neutral'),
      )}</div><div class="deck">${panel('本人已公布分数', items || empty('没有符合条件的分数'))}</div></div>`
    )
  }
  async function page() {
    if (owner !== currentId()) {
      owner = currentId()
      selected = ''
      view = 'course_insights'
      index = 1
      category = 'all'
    }
    const courses = (await courseList()).filter((c) => !c.archived || c.key === selected)
    const c = courses.find((c) => c.key === selected)
    if (!c)
      return panel(
        '选择课程',
        `<div class="list">${courses.map((row, i) => line('insights', row.name, (row.teacher || '授课教师未标明') + ' · ' + row.key, () => forCourse(row), i)).join('') || empty('暂无在学课程')}</div>`,
      )
    const tabs = Object.fromEntries(Object.entries(views).filter(([k]) => available(k)))
    const head = `<section class="panel stack"><div class="row wrap between"><label class="ins-switch">课程
      <select id="ins-course">${courses.map((row) => `<option value="${esc(row.key)}" ${row.key === c.key ? 'selected' : ''}>${esc(row.name)} · ${esc(row.key)}</option>`).join('')}</select></label>
      <div class="row wrap">${available('mistakes') ? btn('错题复习', () => courseSection(c, 'mistakes', '错题集'), 'btn-outline', 'doc') : ''}
      ${btn('切换课程', () => forCourse(''), 'text', 'back')}</div></div>${nav(tabs, view, (k) => choose(k))}</section>`
    const args = { course: c.key }
    if (view === 'learning_records' || view === 'score_distribution') args.page = index
    if (view === 'score_distribution') args.category = category
    let body
    try {
      if (!tabs[view]) throw new Error('当前连接未开放此项统计。')
      const d = await call(view, args)
      if (owner !== currentId() || d.course?.key !== selected) return ''
      body = {
        course_insights: score,
        learning_records: history,
        class_points: points,
        score_distribution: distribution,
      }[view](d, c)
    } catch (e) {
      body =
        (view === 'score_distribution' ? groups() : '') +
        panel(
          views[view],
          hint(e.message, 'error') + btn('重新读取', () => go('insights'), 'btn-outline', 'sync'),
        )
    }
    return `<div class="deck ins-page">${head}${body}</div>`
  }
  return { page, forCourse }
}
