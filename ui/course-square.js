// Only anonymous catalogue records enter this view. No private course URL, cookie,
// online media address, window credential or session identifier is rendered here.
export function createCourseSquareUI(ctx, back) {
  const {
    $,
    state,
    sheet,
    modal,
    close,
    call,
    api,
    go,
    esc,
    btn,
    badge,
    icon,
    item,
    pill,
    hint,
    empty,
    busy,
  } = ctx
  let filters = { source: 'xueyin', page: 1, category_id: '', kind: 'all', query: '' }
  let categories
  async function catalogOptions() {
    if (!categories) categories = await call('course_categories').catch(() => null)
    return categories
  }
  ctx.app.addEventListener('change', (e) => {
    if (e.target.id === 'en-source')
      load({ source: e.target.value, query: '', page: 1, kind: 'all', category_id: '' })
  })
  ctx.app.addEventListener('keydown', (e) => {
    if (e.target.id === 'en-keyword' && e.key === 'Enter' && !e.isComposing) {
      e.preventDefault()
      $('#en-square .en-query .btn')?.click()
    }
  })
  const options = (items, selected) =>
    items
      .map(
        ([value, label]) =>
          '<option value="' +
          esc(value) +
          '"' +
          (value === selected ? ' selected' : '') +
          '>' +
          esc(label) +
          '</option>',
      )
      .join('')
  const providers = [
    ['xueyin', '学银在线'],
    ['elective', '超星选修课'],
    ['english', '英文慕课'],
  ]
  const types = [
    ['all', '全部类型'],
    ['mooc', '学银慕课'],
    ['national', '国家级金课'],
    ['provincial', '省级金课'],
  ]
  const identity = (course) =>
    '<div class="en-identity">' +
    badge('book', 2) +
    '<div class="grow"><h3>' +
    esc(course.name) +
    '</h3><p>' +
    esc([course.school, course.teacher || course.provider].filter(Boolean).join(' · ')) +
    '</p></div></div>'
  function controls(catalog) {
    const tags = catalog
      ? [
          ['', '全部层次和学科'],
          ...catalog.levels.map((level) => [level.id, level.name]),
          ...catalog.categories.map((c) => [c.id, c.name]),
        ]
      : []
    const choice =
      filters.source === 'xueyin'
        ? '<div class="en-classification">' +
          (tags.length
            ? '<select aria-label="层次和学科" id="en-category">' +
              options(tags, filters.category_id) +
              '</select>'
            : '') +
          '<select aria-label="课程类型" id="en-kind">' +
          options(types, filters.kind) +
          '</select>' +
          btn(
            '按分类浏览',
            () =>
              load({
                query: '',
                page: 1,
                category_id: $('#en-category')?.value || '',
                kind: $('#en-kind').value,
              }),
            'btn-outline',
          ) +
          '</div>'
        : ''
    return (
      '<div class="en-query">' +
      '<select aria-label="公开课程来源" id="en-source">' +
      options(providers, filters.source) +
      '</select>' +
      '<label class="en-search">' +
      icon('search') +
      '<input type="search" id="en-keyword" aria-label="公开课程关键词" autocomplete="off" maxlength="64" value="' +
      esc(filters.query) +
      '" placeholder="' +
      (filters.source === 'english' ? '输入英文关键词，例如 art' : '输入公开课程关键词') +
      '"></label>' +
      btn('搜索', search, 'btn', 'search') +
      '</div>' +
      choice
    )
  }

  function search() {
    const query = $('#en-keyword').value.trim()
    if (!query && filters.source === 'english') throw new Error('请输入英文关键词。')
    return load({ query, page: 1, category_id: '', kind: 'all' })
  }

  function load(change) {
    filters = { ...filters, ...change }
    return go('enrollment')
  }

  async function trailer(course) {
    const n = modal('课程介绍短片', busy('正在核对公开介绍短片…'))
    try {
      const clip = await api('trailer/start', { course_id: course.course_id })
      if (n !== state.dialog || !sheet.open) return
      if (!/^\/api\/trailer\/watch\/[A-Za-z0-9_-]{32}$/.test(clip.path))
        throw new Error('播放地址未通过核对。')
      const showing = modal(
        '课程介绍短片',
        '<h3 class="details">' +
          esc(course.name) +
          '</h3><video class="en-film" controls playsinline controlslist="nodownload" preload="metadata" aria-label="课程介绍短片"></video>' +
          '<p class="quiet" id="en-video-note">' +
          (state.info.demo
            ? '本地合成演示短片，无声。'
            : '仅播放公开介绍，不计入学习进度。播放凭据过期时请重新打开。') +
          '</p>' +
          '<footer class="en-footer">' +
          btn(
            '返回课程详情',
            () => {
              release()
              display(course)
            },
            'btn-outline',
            'back',
          ) +
          '</footer>',
      )
      const video = sheet.querySelector('.en-film')
      function release() {
        sheet.removeEventListener('close', release)
        video.pause()
        video.removeAttribute('src')
        video.load()
      }
      sheet.addEventListener('close', release, { once: true })
      video.addEventListener('error', () => {
        if (showing === state.dialog && sheet.open)
          $('#en-video-note').textContent = '当前无法播放。请重新打开详情，或在官方页面核对。'
      })
      video.src = clip.path
      await video.play().catch(() => {})
    } catch (e) {
      if (n === state.dialog && sheet.open)
        modal(
          '课程介绍短片',
          hint(e.message, 'error') + btn('返回课程详情', () => display(course), 'btn-outline'),
        )
    }
  }

  function display(c) {
    const sections = c.sections.length
      ? c.sections
          .map(
            (s) =>
              '<section class="stack tight"><h3>' +
              esc(s.name) +
              '</h3><p class="details">' +
              esc(s.text) +
              (s.truncated ? '…' : '') +
              '</p></section>',
          )
          .join('')
      : c.summary
        ? '<p class="details">' + esc(c.summary) + '</p>'
        : ''
    const outline = c.chapters.length
      ? '<section class="stack tight"><h3>公开目录 · ' +
        c.chapters.length +
        ' 章</h3>' +
        c.chapters
          .map(
            (section) =>
              '<details class="en-chapter"><summary>' +
              esc(section.name) +
              '</summary>' +
              section.lessons.map((title) => '<p>' + esc(title) + '</p>').join('') +
              '</details>',
          )
          .join('') +
        '</section>'
      : ''
    const current =
      c.terms.length > 1
        ? '<label class="en-terms">查看其他期次<select id="en-terms">' +
          options(
            c.terms.map((t) => [t.course_id, t.name]),
            c.course_id,
          ) +
          '</select></label>'
        : ''
    const link =
      !state.info.demo && /^[1-9][0-9]{0,17}$/.test(c.course_id)
        ? '<a class="btn-outline" rel="noopener noreferrer" target="_blank" href="https://www.xueyinonline.com/detail/' +
          esc(c.course_id) +
          '">在学银核对报名条件</a>'
        : ''
    const meta = [c.status, c.term, c.period, c.hours ? c.hours + ' 学时' : ''].filter(Boolean).join(' · ')
    modal(
      '公开课程详情',
      identity(c) +
        (meta ? '<p class="quiet details">' + esc(meta) + '</p>' : '') +
        (c.textbook ? '<small class="details">教材 · ' + esc(c.textbook) + '</small>' : '') +
        current +
        (c.trailer_available ? btn('播放介绍短片', () => trailer(c), 'btn-outline', 'study') : '') +
        (c.complete ? '' : hint('部分公开介绍或章节未能完整读取。')) +
        sections +
        outline +
        '<small>本页仅供公开浏览。正式报名以平台显示的开放范围和资格为准，未替你报名。</small>' +
        '<footer class="en-footer">' +
        link +
        btn('完成', close) +
        '</footer>',
    )
    if (current)
      $('#en-terms').addEventListener('change', (e) => details({ course_id: e.currentTarget.value }))
  }

  async function details(c) {
    if (c.elective_id) {
      modal(
        '超星选修课',
        identity(c) +
          '<p class="quiet details">选修课编号 · ' +
          esc(c.elective_id) +
          '</p>' +
          (c.credit_label ? '<p>平台标注 · ' + esc(c.credit_label) + '</p>' : '') +
          hint('本来源只展示公开目录。可选范围及报名条件由所在单位决定，未代为报名。', 'info') +
          '<footer>' +
          btn('完成', close) +
          '</footer>',
      )
      return
    }
    const n = modal('公开课程详情', busy())
    try {
      const data = await call('public_course', { course_id: c.course_id })
      if (n === state.dialog && sheet.open && data.course_id === c.course_id) display(data)
    } catch (e) {
      if (n === state.dialog && sheet.open) modal('公开课程详情', hint(e.message, 'error'))
    }
  }

  function card(c, index) {
    const description = [c.school, c.teacher || c.provider].filter(Boolean).join(' · ')
    return item(
      '<div class="row between">' +
        badge('book', index) +
        (c.status
          ? pill(c.status, c.status === '进行中' ? 'good' : 'neutral')
          : pill(c.category || '公开目录', 'neutral')) +
        '</div><h3 class="details">' +
        esc(c.name) +
        '</h3><small class="en-instructors">' +
        esc(description) +
        '</small>' +
        '<div class="row between"><small>' +
        esc(c.level || c.learners_label || c.credit_label || '') +
        '</small>' +
        icon('next') +
        '</div>',
      () => details(c),
      'course en-public-card c' + (index % 6),
    )
  }

  async function page() {
    const request = state.seq
    const signed = !!state.info.status.data?.stored_session
    const action = signed
      ? btn('管理我的课程', back, 'btn-outline', 'back')
      : btn('登录我的账号', () => go('account'), 'btn-outline', 'person')
    const heading =
      '<div class="row between wrap"><div class="grow"><h2>课程广场</h2><small>公开检索不使用学习通登录信息。请勿在关键词中输入邀请码或个人资料。</small></div>' +
      action +
      '</div>'
    const current = { ...filters }
    const [catalog, results] = await Promise.all([
      current.source === 'xueyin' ? catalogOptions() : null,
      current.source === 'english' && !current.query
        ? null
        : call('course_square', current).catch((error) => ({ error })),
    ])
    if (request !== state.seq) return ''
    let body
    if (!results) body = empty('输入英文单词搜索，例如 art。')
    else if (results.error) body = hint(results.error.message, 'error')
    else if (!results.items.length) body = empty('没有找到匹配的公开课程')
    else {
      const label = [
        providers.find(([k]) => k === current.source)[1],
        current.query ? '“' + current.query + '”' : '',
        typeof results.total === 'number' ? results.total + ' 门' : '',
      ]
        .filter(Boolean)
        .join(' · ')
      const paged = results.total_pages > 1
      const pager = paged
        ? '<div class="en-pages">' +
          (results.page > 1 ? btn('上一页', () => load({ page: results.page - 1 }), 'btn-outline') : '') +
          '<small>第 ' +
          esc(results.page) +
          ' / ' +
          esc(results.total_pages) +
          ' 页</small>' +
          (results.next_page ? btn('下一页', () => load({ page: results.next_page }), 'btn-outline') : '') +
          '</div>'
        : ''
      body =
        '<div class="row between wrap"><h3 class="details">' +
        esc(label) +
        '</h3>' +
        pager +
        '</div>' +
        '<div class="grid en-public-list">' +
        results.items.map(card).join('') +
        '</div>' +
        (results.items.length > 4 ? pager : '')
    }
    return (
      '<div class="deck" id="en-square">' +
      heading +
      '<div class="panel stack">' +
      controls(catalog) +
      '</div>' +
      body +
      '</div>'
    )
  }
  return { page }
}
