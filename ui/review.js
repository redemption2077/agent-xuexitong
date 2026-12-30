// Local review only. Card collection is explicit, and never opens a course, paper or answer link.
export function createReviewUI(ctx) {
  const {
    app,
    sheet,
    state,
    esc,
    call,
    available,
    currentId,
    btn,
    line,
    pill,
    panel,
    hint,
    empty,
    modal,
    close,
    toast,
    go,
    courseList,
    courseSection,
    explain,
    busy,
  } = ctx
  const sources = { mistake: '平台错题', homework: '本人作业', exam: '已交试卷', personal: '本人材料' }
  const kinds = { single: '单选', multiple: '多选', judge: '判断', blanks: '填空', text: '简答' }
  const filters = {
    all: '全部题目',
    due: '待复习',
    new: '新题',
    learning: '学习中',
    mastered: '已掌握',
    trash: '回收站',
  }
  const ratings = { again: '忘记了', hard: '有些吃力', good: '记住了', easy: '很熟悉' }
  const fresh = () => ({ course: '', category: '', filter: 'all', query: '', starred: false, offset: 0 })
  let owner = '',
    filter = fresh()
  const active = (n, id) => n === state.dialog && sheet.open && id === currentId()
  const local = () => available('review_attempt') && available('review_rate')
  const read = (id, reveal = false) => call('review_card', { card_id: id, reveal })
  const handle = (c) => ({ card_id: c.card_id, revision: c.revision })
  const value = (v) => (Array.isArray(v) ? v.join(' / ') : String(v ?? ''))
  const moment = (seconds) =>
    new Date(seconds * 1000).toLocaleString('zh-CN', {
      month: 'numeric',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
      hour12: false,
    })
  function reset() {
    owner = currentId()
    filter = fresh()
  }
  function forCourse(c) {
    reset()
    filter.course = typeof c === 'string' ? c : c.key
    return go('review')
  }
  function refresh(changes = {}) {
    Object.assign(filter, { offset: 0 }, changes)
    return go('review')
  }
  const field = (label, answer) =>
    value(answer).trim()
      ? `<div class="rv-field"><small>${esc(label)}</small><p class="details">${esc(value(answer))}</p></div>`
      : ''
  const info = (c) =>
    [sources[c.source], kinds[c.kind], c.course_name || c.course, c.category].filter(Boolean).join(' · ')
  const due = (c) =>
    c.trashed
      ? '已移除'
      : c.pending_rating
        ? '待自评'
        : c.attempts === 0
          ? '新题'
          : c.due
            ? '待复习'
            : moment(c.due_at) + ' 复习'
  const ratingPills = (c) =>
    `<div class="row wrap">${pill(due(c), c.due && !c.trashed ? 'warn' : 'neutral')}${pill('掌握度 ' + c.level + ' / 6', c.mastered ? 'good' : 'neutral')}${c.starred ? pill('已收藏') : ''}</div>`
  const details = (c) =>
    field('平台原答', c.previous) +
    field(c.source === 'personal' ? '本人参考答案' : '平台公布的参考答案', c.reference) +
    field('解析', c.analysis) +
    field('我的备注', c.note)
  const origin = (c) =>
    `<div class="rv-source"><small class="details">${esc(info(c))}</small>${c.title ? `<b class="details">${esc(c.title)}</b>` : ''}</div>`
  async function saveQuestion(material) {
    const account = currentId()
    const seq = state.seq
    const d = await call('review_add', { material }, account)
    if (currentId() === account && state.seq === seq) {
      toast(
        d.added
          ? '已加入本机错题本'
          : d.updated
            ? '已补充平台公布的答案，保留原复习记录'
            : '本机错题本已有这道题',
      )
      if (state.page !== 'review') reset()
      if (state.page === 'review' && sheet.open && (d.added || d.updated)) {
        sheet.addEventListener(
          'close',
          () => {
            if (state.seq === seq && currentId() === account) refresh().catch(explain)
          },
          { once: true },
        )
      }
    }
    return d
  }
  async function update(c, action, extra = {}) {
    const id = currentId(),
      n = state.dialog
    await call('review_update', { ...handle(c), action, ...extra }, id)
    if (active(n, id)) await refresh({ offset: filter.offset })
  }
  const question = (c) =>
    origin(c) +
    field('材料', c.prompt.material) +
    `<h3 class="rv-stem details">${esc(c.prompt.stem)}</h3>` +
    (c.prompt.has_media ? hint('已保存可见文字。题图或其他附件仍需在原页面核对。', 'info') : '')
  function erase(c) {
    modal(
      '永久删除这道题？',
      `<h3 class="details">${esc(c.stem)}</h3>${hint('会一并删除本机备注、复习安排和练习记录，无法撤销。不会修改平台内容。')}<footer>${btn('取消', () => showCard(c), 'btn-outline')}${btn('永久删除', () => update(c, 'purge', { permanent: true }), 'btn danger')}</footer>`,
    )
  }
  function annotate(c) {
    modal(
      '分类与备注',
      `<p class="details">${esc(c.stem)}</p><label>分类<input id="rv-edit-category" maxlength="48" value="${esc(c.category)}" placeholder="例如 概念易混"></label>
      <label>我的备注<textarea id="rv-edit-note" maxlength="6000" placeholder="记录易错原因或思路">${esc(c.note)}</textarea></label>
      <footer>${btn('取消', () => showCard(c), 'btn-outline')}${btn('保存分类与备注', () => update(c, 'annotate', { category: sheet.querySelector('#rv-edit-category').value.trim(), note: sheet.querySelector('#rv-edit-note').value }))}</footer>`,
    )
  }
  async function showCard(summary) {
    const account = currentId(),
      n = modal('本机题目', busy())
    const c = await read(summary.card_id, true)
    if (!active(n, account)) return
    const edit = available('review_update')
    const controls = c.trashed
      ? edit
        ? btn('还原题目', () => update(c, 'restore')) + btn('永久删除…', () => erase(c), 'btn-outline')
        : ''
      : (local() ? btn('练习这题', () => practice([c])) : '') +
        (edit
          ? btn(
              c.starred ? '取消收藏' : '收藏',
              () => update(c, c.starred ? 'unstar' : 'star'),
              'btn-outline',
            ) +
            btn('分类与备注', () => annotate(c), 'btn-outline') +
            btn('移到回收站', () => update(c, 'trash'), 'text')
          : '')
    const options = c.prompt.options
      .map((o) => `<div class="details">${esc(o.label)} · ${esc(o.text)}</div>`)
      .join('')
    const history = c.history
      .map(
        (
          a,
        ) => `<div class="rv-record"><small>${esc(moment(a.at))} · ${a.correct === true ? '核对一致' : a.correct === false ? '核对不一致' : '自评'}${a.rating ? ' · ' + ratings[a.rating] : ''}</small>
        <p class="details">${esc(value(a.answer))}</p></div>`,
      )
      .join('')
    modal(
      '本机题目',
      question(c) +
        options +
        ratingPills(c) +
        details(c) +
        (!c.prompt.has_reference ? hint('未提供明确参考答案。只支持自评。', 'info') : '') +
        `<small>本机练习 ${c.attempts} 次 · 有明确核对结果 ${c.checked} 次 · 一致 ${c.correct} 次</small>` +
        (history ? `<details><summary>最近练习记录</summary>${history}</details>` : '') +
        (c.pending_rating && !c.trashed && local()
          ? `<div class="stack"><b>为上一次练习安排复习</b>${rateButtons(c, () => refresh())}</div>`
          : '') +
        `<footer>${controls}</footer>`,
    )
  }
  function rateButtons(c, done) {
    const grade = async (rating) => {
      const account = currentId(),
        n = state.dialog
      const item = await call('review_rate', { ...handle(c), rating }, account)
      if (!active(n, account)) return
      toast('下次复习 · ' + moment(item.due_at))
      return done(rating)
    }
    return `<div class="rv-ratings">${Object.entries(ratings)
      .map(([key, name]) => btn(name, () => grade(key), key === 'good' ? 'btn' : 'btn-outline'))
      .join('')}</div>`
  }
  function controls(q) {
    let body = ''
    if (q.kind === 'judge' || q.options.length) {
      const choices =
        q.kind === 'judge'
          ? [
              { label: '正确', text: '正确' },
              { label: '错误', text: '错误' },
            ]
          : q.options
      body = choices
        .map(
          (
            o,
          ) => `<label class="rv-choice"><input type="${q.kind === 'multiple' ? 'checkbox' : 'radio'}" name="rv-choice" value="${esc(o.label)}">
      <span class="details">${q.kind === 'judge' ? '' : esc(o.label) + ' · '}${esc(o.text)}</span></label>`,
        )
        .join('')
    } else if (q.kind === 'blanks') {
      body = Array.from(
        { length: q.blanks },
        (_, i) => `<label>第 ${i + 1} 空<input type="text" autocomplete="off" maxlength="16000"></label>`,
      ).join('')
    } else
      body =
        '<label>我的回答<textarea maxlength="16000" placeholder="先独立回想，再核对答案"></textarea></label>'
    return `<div class="rv-prompts" id="rv-answer">${body}</div>`
  }
  function practice(queue) {
    if (!queue.length) {
      toast('当前筛选范围内没有可练习的题目')
      return
    }
    const account = currentId(),
      results = []
    let index = 0
    const finish = () => {
      const repeat = results.filter((r) => r.repeat)
      const summary = `<div class="rv-numbers">
        <div><small>本次练习</small><b>${results.length}</b></div><div><small>核对一致</small><b>${results.filter((r) => r.correct === true).length}</b></div>
        <div><small>核对不一致</small><b>${results.filter((r) => r.correct === false).length}</b></div><div><small>自评</small><b>${results.filter((r) => r.correct === null).length}</b></div></div>`
      const redo = async () => {
        const n = modal('复习错题', busy())
        const fresh = []
        for (const r of repeat) {
          if (!active(n, account)) return
          fresh.push(await read(r.id))
        }
        if (active(n, account)) practice(fresh)
      }
      modal(
        '本次练习完成',
        summary +
          hint('记录只保存在本机，未改变平台成绩或学习进度。', 'info') +
          `<footer>${repeat.length ? btn('重做不熟悉的题目', redo, 'btn-outline') : ''}${btn('返回错题本', () => refresh())}</footer>`,
      )
    }
    const show = () => {
      const c = queue[index],
        q = c.prompt
      const submit = async () => {
        if (account !== currentId()) return
        const node = sheet.querySelector('#rv-answer')
        const parts = Array.from(node.querySelectorAll('input:checked,input[type=text],textarea'), (v) =>
          v.value.trim(),
        )
        if (!parts.length || !parts.every(Boolean)) throw new Error('请先完成本题。')
        const answer = ['blanks', 'multiple'].includes(q.kind) ? parts : parts[0]
        const r = await call('review_attempt', { ...handle(c), answer }, account)
        if (!active(n, account)) return
        const next = (rating) => {
          results.push({
            id: c.card_id,
            correct: r.correct_now,
            repeat: r.correct_now === false || rating === 'again' || rating === 'hard',
          })
          index++
          return index < queue.length ? show() : finish()
        }
        const result =
          r.check === 'self'
            ? '没有明确参考答案，请自行回顾。'
            : r.check === 'compare'
              ? '请对照参考内容自评。'
              : r.correct_now
                ? '与参考答案一致。'
                : '与参考答案不一致，已安排 10 分钟后复习。'
        modal(
          '本机练习反馈',
          question(c) +
            hint(result, r.correct_now === false ? '' : 'info') +
            field('本次作答', r.history[0].answer) +
            details(r) +
            (r.pending_rating
              ? `<h3>这次回忆起来感觉如何？</h3>${rateButtons(r, next)}`
              : `<footer>${btn(index + 1 < queue.length ? '下一题' : '完成练习', () => next('again'))}</footer>`),
        )
      }
      const n = modal(
        '本机练习 · ' + (index + 1) + ' / ' + queue.length,
        question(c) +
          controls(q) +
          `<small>${q.can_check ? '按明确的参考答案核对' : '本题仅供自评'} · 不计入平台成绩</small>
        <footer>${btn('结束练习', () => refresh(), 'btn-outline')}${btn('核对本题', submit)}</footer>`,
      )
    }
    show()
  }
  function personal(courses) {
    const updateControls = () => {
      const kind = sheet.querySelector('#rv-type').value
      sheet.querySelector('#rv-options-field').hidden = !['single', 'multiple'].includes(kind)
      sheet.querySelector('#rv-blank-field').hidden = kind !== 'blanks'
      sheet.querySelector('#rv-key').placeholder = {
        single: '例如 A',
        multiple: '例如 A、C',
        judge: '正确或错误',
        blanks: '按空位顺序，每行一项',
        text: '作为自评参考，不自动判对',
      }[kind]
    }
    const account = currentId()
    const save = async () => {
      const read = (key) => sheet.querySelector('#rv-' + key).value.trim()
      const kind = read('type')
      const material = {
        kind,
        source: 'personal',
        stem: read('stem'),
        analysis: read('analysis'),
        course: filter.course,
        course_name: courses.find((c) => c.key === filter.course)?.name || '',
      }
      if (kind === 'blanks') material.blanks = Number(read('blanks'))
      if (kind === 'single' || kind === 'multiple') {
        const rows = read('options')
          .split('\n')
          .map((s) => s.trim())
        if (rows.length < 2 || rows.length > 26 || !rows.every(Boolean))
          throw new Error('请每行填写一个选项，共 2 到 26 个。')
        material.options = rows.map((text, i) => ({ label: String.fromCharCode(65 + i), text }))
      }
      const reference = read('key')
      if (reference)
        material.reference = kind === 'blanks' ? reference.split('\n').map((s) => s.trim()) : reference
      const data = await call(
        'review_add',
        { material, category: read('category'), note: read('note') },
        account,
      )
      if (!active(n, account)) return
      toast(data.added ? '已保存本人题目' : '这道题已在错题本中')
      return refresh({ category: '', query: '', starred: false, filter: 'all' })
    }
    const n = modal(
      '新增本人题目',
      `<label>题型<select id="rv-type">${Object.entries(kinds)
        .map(([k, v]) => `<option value="${k}">${v}</option>`)
        .join('')}</select></label>
      <label>题干<textarea id="rv-stem" maxlength="16000" placeholder="填写本人有权使用的题目"></textarea></label>
      <label id="rv-options-field">选项<textarea id="rv-options" placeholder="每行一个选项，按顺序自动编号 A、B、C…"></textarea></label>
      <label id="rv-blank-field" hidden>空位数<input id="rv-blanks" type="number" min="1" max="100" value="1"></label>
      <label>本人参考答案（选填）<textarea id="rv-key" maxlength="16000"></textarea></label>
      <label>解析（选填）<textarea id="rv-analysis" maxlength="16000"></textarea></label>
      <label>分类（选填）<input id="rv-category" maxlength="48" value="${esc(filter.category)}"></label>
      <label>备注（选填）<textarea id="rv-note" maxlength="6000"></textarea></label>
      <small>${filter.course ? '关联当前课程 · ' + esc(filter.course) : '未关联课程'} · 仅保存在本机</small>
      <footer>${btn('取消', close, 'btn-outline')}${btn('保存本人题目', save)}</footer>`,
    )
    sheet.querySelector('#rv-type').addEventListener('change', updateControls)
    updateControls()
  }
  async function fromCourse() {
    const account = currentId(),
      n = modal('选择课程', busy())
    const courses = await courseList()
    if (!active(n, account)) return
    const list = courses
      .map((c, i) => line('book', c.name, c.key, () => courseSection(c, 'mistakes', '错题集'), i))
      .join('')
    modal(
      '从课程选择错题',
      hint('只会读取你选择的课程。点「加入本机错题本」后才保存指定题目。', 'info') +
        `<div class="list">${list || empty('没有可用课程')}</div>`,
    )
  }
  const option = (key, value, chosen) =>
    `<option value="${esc(key)}" ${key === chosen ? 'selected' : ''}>${esc(value)}</option>`
  app.addEventListener('change', (e) => {
    if (state.page !== 'review') return
    const key = { 'rv-course': 'course', 'rv-category-filter': 'category', 'rv-filter': 'filter' }[
      e.target.id
    ]
    if (key) refresh({ [key]: e.target.value }).catch(explain)
  })
  app.addEventListener('keydown', (e) => {
    if (state.page === 'review' && e.target.id === 'rv-search' && e.key === 'Enter' && !e.isComposing)
      refresh({ query: e.target.value.trim() }).catch(explain)
  })
  function pageResult(data) {
    const counts = data.counts
    const practiceSet = async (due_only) => {
      const id = currentId(),
        n = modal('本机练习', busy())
      const { course, category, query, starred } = filter
      const r = await call(
        'review_practice',
        { course, category, query, starred, due_only, filter: filter.filter },
        id,
      )
      if (!active(n, id)) return
      if (!r.items.length) {
        close()
        toast('当前筛选范围内没有可练习的题目')
        return
      }
      practice(r.items)
    }
    const courses = data.courses.slice()
    if (filter.course && !courses.some((c) => c.key === filter.course))
      courses.unshift({ key: filter.course })
    const activeControls = available('review_add')
      ? btn('新增本人题目', () => personal(courses), 'btn-outline', 'add') +
        (available('mistakes') ? btn('从课程选错题', fromCourse, 'btn-outline', 'book') : '')
      : ''
    const actions =
      local() && data.total && filter.filter !== 'trash'
        ? (data.due_in_selection ? btn('复习到期题目', () => practiceSet(true), 'btn', 'review') : '') +
          btn('重新练习', () => practiceSet(false), 'btn-outline')
        : ''
    const totals = `<div class="rv-numbers">${[
      ['本机题目', counts.active],
      ['待复习', counts.due],
      ['已掌握', counts.mastered],
      ['已收藏', counts.starred],
    ]
      .map(([name, num]) => `<div><small>${name}</small><b>${num}</b></div>`)
      .join('')}</div>`
    const toolbar = `<div class="rv-filter"><label>课程<select id="rv-course">${option('', '所有课程', filter.course)}${courses.map((c) => option(c.key, (c.name ? c.name + ' · ' : '') + c.key, filter.course)).join('')}</select></label>
      <label>分类<select id="rv-category-filter">${option('', '全部分类', filter.category)}${data.categories.map((k) => option(k, k, filter.category)).join('')}</select></label>
      <label>状态<select id="rv-filter">${Object.entries(filters)
        .map(([k, v]) => option(k, v + (k === 'trash' ? '（' + counts.trash + '）' : ''), filter.filter))
        .join('')}</select></label></div>
      <div class="row wrap rv-lookup"><input id="rv-search" type="search" maxlength="140" aria-label="搜索题干、来源与备注" placeholder="搜索题干、来源与备注" value="${esc(filter.query)}">
      ${btn('搜索', () => refresh({ query: app.querySelector('#rv-search').value.trim() }), 'btn-outline', 'search')}
      ${btn(filter.starred ? '显示全部' : '仅看收藏', () => refresh({ starred: !filter.starred }), filter.starred ? 'btn' : 'btn-outline')}
      ${btn('重置', () => refresh(fresh()), 'text')}</div>`
    const rows = data.items
      .map(
        (
          c,
        ) => `<article class="rv-card"><div class="row wrap between"><small class="details">${esc(info(c))}</small>
      ${pill(due(c), c.due && !c.trashed ? 'warn' : 'neutral')}</div><h3 class="details">${esc(c.stem)}</h3>
      <div class="row wrap between"><small>${c.starred ? '已收藏 · ' : ''}掌握度 ${c.level} / 6 · 练习 ${c.attempts} 次</small><div class="row wrap">
        ${btn('查看详情', () => showCard(c), 'text', 'doc')}
        ${!c.trashed && local() ? btn('练习', async () => practice([await read(c.card_id)]), 'btn-outline', 'review') : ''}
      </div></div></article>`,
      )
      .join('')
    const nav = `<div class="row wrap between">${filter.offset ? btn('上一页', () => refresh({ offset: Math.max(0, filter.offset - 20) }), 'text', 'back') : ''}
      ${data.next_offset != null ? btn('下一页', () => refresh({ offset: data.next_offset }), 'text', 'next') : ''}</div>`
    return `<div class="deck rv-page">${panel(
      '本机复习',
      totals +
        `<p class="quiet">按当前筛选条件练习，每轮最多 10 题。练习记录仅保存在当前账号的本机目录。</p>
      <div class="row wrap">${actions}${activeControls}</div>`,
      pill('不计入平台成绩', 'neutral'),
    )}
      ${panel(filters[filter.filter], toolbar + (rows || empty(filter.filter === 'trash' ? '回收站里没有匹配题目' : '还没有匹配的题目。可从平台错题、本人作业或已交试卷中逐题加入。')) + nav, pill('共 ' + data.total + ' 题', 'neutral'))}</div>`
  }
  async function page() {
    if (owner !== currentId()) reset()
    const data = await call('review_set', filter)
    if (owner !== currentId()) return ''
    if (filter.offset && data.total <= filter.offset) {
      filter.offset = Math.max(0, Math.floor((data.total - 1) / 20) * 20)
      return page()
    }
    return pageResult(data)
  }
  return { page, forCourse, saveQuestion }
}
