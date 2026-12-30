// The public catalog is anonymous. Reading progress and due dates belong to the current local account.
export function createLibraryUI({
  $,
  sheet,
  state,
  esc,
  btn,
  item,
  icon,
  panel,
  hint,
  pill,
  empty,
  busy,
  line,
  modal,
  close,
  toast,
  call,
  available,
  go,
  currentId,
  shareAction,
  beijing,
}) {
  const defaults = () => ({ query: '', page: 1, field: 'all', category: '', published_first: false })
  let section = 'catalog',
    channel = 'daily',
    query = defaults(),
    categoryName = '',
    localQuery = '',
    owner
  const native = /AgentXuexitong\//.test(navigator.userAgent)
  const signed = () => state.info.status.data?.stored_session
  const can = (name) => signed() && !state.info.read_only && available(name)
  const active = (n, id) => n === state.dialog && sheet.open && currentId() === id
  const row = (content) => '<div class="row wrap">' + content + '</div>'
  const meta = (b) =>
    [b.author, b.publisher, b.published, b.pages && b.pages + ' 页'].filter(Boolean).join(' · ')
  const heading = (b) =>
    '<h2 class="details">' +
    esc(b.title) +
    '</h2>' +
    (meta(b) ? '<small class="details">' + esc(meta(b)) + '</small>' : '')
  const subtitle = (text) => '<p class="quiet small">' + esc(text) + '</p>'
  const local = () =>
    subtitle(
      '本机记录 · ' + (state.info.status.data?.account_name || currentId()) + ' · 不与校馆或课程同步',
    )
  const stamp = (seconds) => {
    const d = new Date((seconds + 8 * 3600) * 1000)
    return d.toISOString().slice(0, 16).replace('T', ' ')
  }
  const reload = () => go('library')
  function change(name) {
    section = name
    localQuery = ''
    return reload()
  }
  function find(extra, label = '') {
    query = { ...defaults(), ...extra }
    categoryName = label
    return change('catalog')
  }
  const tabs = () =>
    '<div class="lib-tabs" role="group" aria-label="图书馆栏目">' +
    [
      ['catalog', '搜书'],
      ['lectures', '讲座'],
      ['shelf', '本机书架'],
      ['history', '阅读记录'],
      ['loans', '还书清单'],
    ]
      .map(([key, title]) => btn(title, () => change(key), key === section ? 'lib-active' : 'lib-tab'))
      .join('') +
    '</div>'

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.target.id === 'lib-query' && !sheet.open) {
      e.preventDefault()
      $('.lib-search button')?.click()
    }
  })
  function form() {
    const publicSearch = section === 'catalog'
    const submit = () => {
      const value = $('#lib-query').value.trim()
      if (publicSearch) return find({ query: value, field: $('#lib-field').value })
      localQuery = value
      return reload()
    }
    const select =
      '<select aria-label="搜索字段" id="lib-field">' +
      [
        ['all', '全部字段'],
        ['name', '书名'],
        ['author', '作者'],
      ]
        .map(
          ([key, title]) =>
            '<option value="' +
            key +
            '"' +
            (query.field === key ? ' selected' : '') +
            '>' +
            title +
            '</option>',
        )
        .join('') +
      '</select>'
    const label = publicSearch
      ? '输入书名或作者'
      : section === 'lectures'
        ? '筛选本栏标题、主讲人或简介'
        : section === 'loans'
          ? '按书名或馆名查找'
          : '按书名、作者或书签备注查找'
    return (
      '<div class="lib-search">' +
      (publicSearch ? select : '') +
      '<input id="lib-query" type="search" autocomplete="off" maxlength="80" aria-label="' +
      label +
      '" placeholder="' +
      label +
      '" value="' +
      esc(publicSearch ? query.query : localQuery) +
      '">' +
      btn('查找', submit, 'btn', 'search') +
      '</div>'
    )
  }
  function cards(items, open) {
    return (
      '<div class="lib-grid">' +
      items
        .map((b, i) =>
          item(
            '<span class="lib-spine lib-tone-' +
              (i % 5) +
              '" aria-hidden="true">' +
              icon('book') +
              '</span>' +
              '<span class="lib-copy"><strong>' +
              esc(b.title) +
              '</strong><small>' +
              esc(meta(b)) +
              '</small>' +
              (b.summary ? '<span class="lib-summary">' + esc(b.summary) + '</span>' : '') +
              (b.matches?.length
                ? '<small>目录命中 · ' +
                  esc(b.matches.map((h) => '第 ' + h.page + ' 页').join('、')) +
                  '</small>'
                : '') +
              (b.bookmarks
                ? '<small>' +
                  (b.page ? '读到第 ' + esc(b.page) + ' 页' : '尚未记录进度') +
                  ' · ' +
                  b.bookmarks.length +
                  ' 个书签</small>'
                : '') +
              '</span>',
            () => open(b),
            'lib-card',
          ),
        )
        .join('') +
      '</div>'
    )
  }
  async function catalog() {
    const browsing = !query.query && !query.category
    const data = browsing ? await call('library_catalog') : await call('book_search', query)
    const chips = data.categories
      .map((c) =>
        btn(
          c.name + (c.count ? ' · ' + c.count : ''),
          () => find({ ...query, category: c.category, page: 1 }, c.name),
          'lib-chip',
        ),
      )
      .join('')
    const categories = chips
      ? '<details class="lib-categories"><summary>按分类查找</summary>' + row(chips) + '</details>'
      : ''
    const filters = browsing
      ? ''
      : row(
          (categoryName ? pill(categoryName) : '') +
            btn('全部分类', () => find({}), 'text', 'back') +
            btn(
              query.published_first ? '恢复默认排序' : '按出版日期排序',
              () => find({ ...query, page: 1, published_first: !query.published_first }, categoryName),
              'text',
            ),
        )
    const step = (page) => find({ ...query, page }, categoryName)
    const pages =
      !browsing && data.total > 0
        ? '<footer class="lib-pages">' +
          (query.page > 1 ? btn('上一页', () => step(query.page - 1), 'btn-outline', 'back') : '') +
          '<span>第 ' +
          esc(query.page) +
          ' 页</span>' +
          (data.next_page ? btn('下一页', () => step(data.next_page), 'btn-outline', 'next') : '') +
          '</footer>'
        : ''
    const title = browsing ? '超星读书推荐' : '找到 ' + data.total + ' 条结果'
    return panel(
      title,
      '<div class="stack">' +
        filters +
        categories +
        (data.items.length
          ? cards(data.items, (b) => details(b.book_id))
          : empty('没有匹配的书目，请尝试其他关键词。')) +
        pages +
        (data.truncated ? subtitle('超星读书最多提供前 200 页，建议缩小检索范围。') : '') +
        '</div>',
      pill(state.info.demo ? '合成书目' : '公开目录'),
    )
  }
  async function details(book_id, saved = null) {
    const id = syncOwner(),
      n = modal('图书详情', busy())
    const b = await call('book_detail', { book_id }, id)
    if (!active(n, id)) return
    if (b.book_id !== book_id) throw new Error('返回的书目与所选版本不符。')
    const save = async () => {
      const dialog = state.dialog
      const result = await call('save_book', { book_id, revision: b.revision }, id)
      if (!active(dialog, id)) return
      await change('shelf')
      if (state.page === 'library' && id === currentId()) openSaved(result.book)
    }
    modal(
      '图书详情',
      heading(b) +
        row(
          (b.category ? pill(b.category, 'neutral') : '') +
            (b.trial ? pill(b.trial.label) : pill('暂无公开试读', 'neutral')),
        ) +
        (b.summary ? '<p class="details">' + esc(b.summary) + '</p>' : '') +
        subtitle('阅读范围由超星授权。资料页不代表学校馆藏或借阅资格。') +
        shareAction({ kind: 'book', book_id: b.book_id }, '引用书目到笔记') +
        row(
          (b.trial ? btn('在超星试读', () => trial(b, id, saved), 'btn', 'book') : '') +
            (saved
              ? btn('返回书架记录', () => openSaved(saved), 'btn-outline', 'back')
              : can('save_book')
                ? btn('加入本机书架', save, 'btn-outline', 'add')
                : '') +
            (!signed() ? btn('登录后使用书架', () => go('account'), 'btn-outline', 'account') : ''),
        ),
    )
  }
  async function trial(b, id, saved) {
    const n = modal('核对试读入口', busy())
    const t = await call('book_trial', { book_id: b.book_id, revision: b.revision }, id)
    if (!active(n, id)) return
    const back = btn('返回详情', () => details(b.book_id, saved), 'subtle', 'back')
    if (state.info.demo) {
      modal(
        '演示试读',
        heading(b) +
          hint('离线演示只核对模拟入口，不加载外部书页。', 'info') +
          subtitle('实际可读页数由超星阅读器决定，阅读进度由你自行记录。') +
          back,
      )
      return
    }
    const { url, link, frame } = readerControls(b, t, native)
    const copy = async () => {
      try {
        await navigator.clipboard.writeText(url)
        toast('已复制公开阅读地址')
      } catch {
        const input = $('#lib-address')
        if (input) {
          input.hidden = false
          input.select()
        }
      }
    }
    modal(
      b.title,
      subtitle('由超星阅读器决定可读范围。若页面受限，请在浏览器打开。') +
        row(link + btn('复制地址', copy, 'subtle') + back) +
        '<input id="lib-address" hidden readonly aria-label="公开阅读地址" value="' +
        url +
        '">' +
        frame,
    )
    const reader = $('.lib-reader')
    if (reader) sheet.addEventListener('close', () => reader.remove(), { once: true })
  }

  async function mutate(tool, args, message, reopen = false) {
    const n = state.dialog,
      id = currentId()
    const result = await call(tool, args, id)
    if (!active(n, id)) return
    if (!result.local_only) throw new Error('请刷新后核对本机记录。')
    close()
    await reload()
    if (state.page !== 'library' || id !== currentId()) return
    if (reopen && result.book) openSaved(result.book)
    else toast(message)
  }
  function confirm(title, message, submit) {
    modal(
      title,
      '<p class="details">' +
        esc(message) +
        '</p>' +
        '<footer>' +
        btn('取消', close, 'btn-outline') +
        btn('确认移除', submit, 'btn danger') +
        '</footer>',
    )
  }
  function openSaved(book, selectedPage) {
    const { book_id, revision, title, bookmarks, pages } = book
    const edit = can('book_update')
    const update = (action, page = 0, note = '') =>
      mutate(
        'book_update',
        { book_id, revision, action, page, note },
        '已从本机书架移除',
        action !== 'remove',
      )
    const pageNum = () => {
      const n = Number($('#lib-page').value)
      if (!Number.isInteger(n) || n < 1 || n > (pages || 100000))
        throw new Error('请填写本书范围内的页码。')
      return n
    }
    const editMark = (page) => {
      const before = bookmarks.find((m) => m.page === page)
      modal(
        '第 ' + page + ' 页书签',
        heading(book) +
          '<label>书签备注<input id="lib-note" maxlength="300" value="' +
          esc(before?.note) +
          '" placeholder="可选，最多 300 字"></label>' +
          row(
            btn('保存书签', () => update('bookmark', page, $('#lib-note').value.trim())) +
              btn('返回书目', () => openSaved(book, page), 'subtle') +
              (before
                ? btn(
                    '删除书签',
                    () =>
                      confirm('删除书签', '将移除《' + title + '》第 ' + page + ' 页的书签和备注。', () =>
                        update('unbookmark', page),
                      ),
                    'btn-outline',
                  )
                : ''),
          ),
      )
    }
    const marks = bookmarks
      .map((mark) =>
        line('star', '第 ' + mark.page + ' 页', mark.note || '无备注', () =>
          edit
            ? editMark(mark.page)
            : modal('书签备注', '<p class="details">' + esc(mark.note || '无备注') + '</p>'),
        ),
      )
      .join('')
    modal(
      '本机书架',
      heading(book) +
        local() +
        row(
          pill(book.page ? '读到第 ' + book.page + ' 页' : '尚未记录进度') +
            btn('查看详情与试读', () => details(book_id, book), 'text', 'book'),
        ) +
        (edit
          ? '<label>页码<input type="number" id="lib-page" min="1" max="' +
            esc(pages || 100000) +
            '" value="' +
            esc(selectedPage || book.page || 1) +
            '"></label>' +
            row(
              btn('记录进度', () => update('progress', pageNum())) +
                btn('编辑书签', () => editMark(pageNum()), 'btn-outline', 'star'),
            )
          : '') +
        '<h3>书签 · ' +
        bookmarks.length +
        '</h3><div class="list">' +
        (marks || empty('暂无书签')) +
        '</div>' +
        (edit
          ? btn(
              '移出书架',
              () =>
                confirm('移出书架', '将从本机移除《' + title + '》的书目、书签和阅读记录。', () =>
                  update('remove'),
                ),
              'subtle',
            )
          : ''),
    )
  }
  function editLoan(loan) {
    const args = loan ? { loan_id: loan.loan_id, revision: loan.revision } : {}
    const submit = (action) => {
      const add =
        action === 'add'
          ? { title: $('#lib-title').value.trim(), library: $('#lib-branch').value.trim() }
          : {}
      const due = ['add', 'adjust'].includes(action) ? { due_date: $('#lib-due').value } : {}
      return mutate('library_loan', { ...args, action, ...add, ...due }, '已更新本机还书清单')
    }
    const returned = !!loan?.returned_at
    modal(
      loan ? '借阅记录' : '登记还书日期',
      (loan
        ? heading(loan) + subtitle([loan.library, '应还 ' + loan.due_date].filter(Boolean).join(' · '))
        : '<label>书名<input id="lib-title" maxlength="220"></label><label>馆名<input id="lib-branch" maxlength="80" placeholder="可选"></label>') +
        (!returned && can('library_loan')
          ? '<label>应还日期<input type="date" id="lib-due" value="' +
            esc(loan?.due_date || beijing().day) +
            '"></label>'
          : '') +
        (returned ? subtitle('标记归还时间 · ' + stamp(loan.returned_at)) : '') +
        hint('只登记本机记录。实际借书、还书和续借需在校图书馆办理。', 'info') +
        (can('library_loan')
          ? row(
              (!returned
                ? btn(loan ? '修改应还日期' : '保存到清单', () => submit(loan ? 'adjust' : 'add'))
                : '') +
                (loan && !returned ? btn('标记已归还', () => submit('returned'), 'btn-outline') : '') +
                (loan
                  ? btn(
                      '删除记录',
                      () =>
                        confirm('删除记录', '将从本机移除《' + loan.title + '》的借阅记录。', () =>
                          submit('remove'),
                        ),
                      'subtle',
                    )
                  : ''),
            )
          : ''),
    )
  }
  function loans(data) {
    const rows = data.loans
      .map((loan) => {
        const days = loan.days_left
        const status =
          days === null
            ? '已标记归还'
            : days < 0
              ? '已过 ' + -days + ' 天'
              : days === 0
                ? '今天应还'
                : '还剩 ' + days + ' 天'
        return line(
          'cal',
          loan.title,
          [loan.library, loan.due_date].filter(Boolean).join(' · '),
          () => editLoan(loan),
          1,
          pill(status, days === null ? 'good' : days <= 3 ? 'warn' : 'neutral'),
        )
      })
      .join('')
    return panel(
      '还书清单',
      subtitle('日期由你登记，按北京时间排列。实际借还状态请在校馆核对。') +
        (rows || empty(localQuery ? '没有匹配的记录' : '暂无还书记录')),
      can('library_loan') ? btn('登记日期', () => editLoan(), 'btn-outline', 'add') : '',
    )
  }
  const channels = [
    ['daily', '每日讲座'],
    ['classics', '名师解经典'],
    ['highlights', '视野新知'],
    ['capsules', '知识胶囊'],
    ['topics', '微专题'],
  ]
  const speakers = (b) => b.teachers.map((t) => [t.name, t.role].filter(Boolean).join(' · ')).join('、')
  function lectureInfo(b) {
    return (
      '<h2 class="details">' +
      esc(b.title) +
      '</h2>' +
      (b.teachers.length ? subtitle(speakers(b)) : '') +
      row(
        (b.published ? pill(b.published, 'neutral') : '') +
          (b.episodes ? pill('共 ' + b.episodes + ' 集', 'neutral') : '') +
          (b.free_label ? pill('站点标注免费', 'good') : ''),
      ) +
      (b.intro ? '<p class="details">' + esc(b.intro) + '</p>' : '')
    )
  }
  async function checkLecture(item) {
    const id = currentId(),
      n = modal('核对讲座入口', busy())
    const result = await call('lecture_entry', { sid: item.id, revision: item.revision }, id)
    if (!active(n, id)) return
    const demo = state.info.demo
    const open = demo
      ? hint('离线演示不打开外部播放页，也不会播放媒体。', 'info')
      : lectureLink(item, result, native)
    modal(
      '讲座详情',
      lectureInfo({ ...item, intro: result.intro || item.intro }) +
        (result.duration ? subtitle('片长 · ' + result.duration) : '') +
        (result.keywords ? subtitle('关键词 · ' + result.keywords) : '') +
        open +
        subtitle('实际播放权限以超星页面为准。这里不记录课程学习时长。'),
    )
  }
  function showLecture(b) {
    modal(
      b.kind === 'topic' ? '专题介绍' : '讲座介绍',
      lectureInfo(b) +
        shareAction({ kind: 'lecture', channel, id: b.id }, '引用介绍到笔记') +
        (b.can_check_entry
          ? btn('查看官方播放入口', () => checkLecture(b), 'btn', 'next')
          : subtitle('当前仅提供公开介绍。更多内容及访问权限请向学校图书馆核实。')),
    )
  }
  async function lectures() {
    const filters = row(
      channels
        .map(([key, label]) =>
          btn(
            label,
            () => {
              channel = key
              return change('lectures')
            },
            channel === key ? 'lib-chip lib-chosen' : 'lib-chip',
          ),
        )
        .join(''),
    )
    let data
    try {
      data = await call('library_lectures', { channel, query: localQuery })
    } catch (e) {
      return panel(
        '超星名师讲坛',
        '<div class="stack">' +
          filters +
          hint(e.message, 'error') +
          row(btn('重试', reload, 'btn-outline')) +
          '</div>',
      )
    }
    const cards = data.items
      .map((b) =>
        item(
          '<span class="lib-copy"><strong>' +
            esc(b.title) +
            '</strong>' +
            '<small>' +
            esc(
              [speakers(b), b.published, b.episodes && '共 ' + b.episodes + ' 集']
                .filter(Boolean)
                .join(' · '),
            ) +
            '</small>' +
            (b.intro ? '<span class="lib-summary">' + esc(b.intro) + '</span>' : '') +
            (b.can_check_entry ? row(pill('有免费入口', 'good')) : '') +
            '</span>' +
            icon('next'),
          () => showLecture(b),
          'lib-card lib-lecture',
        ),
      )
      .join('')
    const scope = '仅筛选当前栏目推荐的 ' + data.listed + ' 条内容，匹配 ' + data.matched + ' 条。'
    return panel(
      '超星名师讲坛',
      '<div class="stack">' +
        filters +
        subtitle(scope) +
        (cards ? '<div class="lib-grid">' + cards + '</div>' : empty('这批推荐中没有匹配的内容。')) +
        '</div>',
      pill(state.info.demo ? '合成推荐' : '公开推荐'),
    )
  }
  function syncOwner() {
    const id = currentId()
    if (owner !== id) {
      owner = id
      section = 'catalog'
      channel = 'daily'
      query = defaults()
      categoryName = localQuery = ''
    }
    return id
  }
  async function page() {
    const id = syncOwner()
    const frame = (html) => '<div class="lib-page stack">' + tabs() + html + '</div>'
    const isPublic = section === 'catalog' || section === 'lectures'
    if (!isPublic && !signed()) {
      return frame(
        panel(
          '本机阅读记录',
          local() + empty('登录后可在当前账号下保存阅读记录。') + btn('前往账户', () => go('account')),
        ),
      )
    }
    const controls = form()
    let content = ''
    try {
      if (section === 'catalog') content = await catalog()
      else if (section === 'lectures') content = await lectures()
      else {
        const data = await call('bookshelf', { query: localQuery }, id)
        if (!data.local_only || data.account_id !== id) throw new Error('本机书架与当前账户不符。')
        if (section === 'shelf')
          content = panel(
            '本机书架',
            data.items.length
              ? cards(data.items, (b) => openSaved(b))
              : empty(localQuery ? '没有匹配的书目' : '从搜书结果打开一本书，加入书架后就能添加书签。'),
          )
        if (section === 'history') {
          const books = new Map(data.items.map((b) => [b.book_id, b]))
          const records = data.history
            .map((r) =>
              line(
                'clock',
                books.get(r.book_id)?.title,
                '第 ' + r.page + ' 页 · ' + stamp(r.recorded_at),
                () => openSaved(books.get(r.book_id), r.page),
              ),
            )
            .join('')
          content = panel(
            '最近的阅读记录',
            subtitle('仅显示最近 100 次手动记录的进度，北京时间。') + (records || empty('暂无阅读记录')),
          )
        }
        if (section === 'loans') content = loans(data)
      }
    } catch (e) {
      content = hint(e.message, 'error') + row(btn('重新读取', reload, 'btn-outline', 'sync'))
    }
    return frame(controls + (isPublic ? '' : local()) + content)
  }
  return { page, details }
}

// Only trusted, non-demo, canonical landing pages can be rendered or copied.
// The caller supplies the runtime kind so both policies can be tested without navigating.
export function readerControls(b, t, native) {
  const url = 'https://book.chaoxing.com/ebook/read_' + b.book_id + '.html'
  if (
    typeof b.book_id !== 'string' ||
    !/^[0-9a-f]{41}$/.test(b.book_id) ||
    t.book_id !== b.book_id ||
    t.reader_link !== url ||
    t.demo !== false
  ) {
    throw new Error('未能核对这本书的公开阅读入口。')
  }
  const link =
    '<a href="' +
    url +
    '" referrerpolicy="no-referrer" rel="noopener noreferrer" class="btn-outline" target="' +
    (native ? '_self' : '_blank') +
    '">' +
    (native ? '用系统浏览器打开' : '新标签页打开') +
    '</a>'
  const frame = native
    ? ''
    : '<iframe title="超星官方阅读器" class="lib-reader" sandbox="allow-scripts" referrerpolicy="no-referrer" src="' +
      url +
      '"></iframe>'
  return { url, link, frame }
}

// Reconstruct only the public navigation link shown on the official homepage.
export function lectureLink(item, info, native) {
  if (
    !item.can_check_entry ||
    info.demo !== false ||
    item.id !== info.sid ||
    item.title !== info.title ||
    typeof info.sid !== 'string' ||
    !/^[0-9]{10}$/.test(info.sid) ||
    typeof info.scard !== 'string' ||
    !/^[0-9a-f]{32}$/.test(info.scard)
  ) {
    throw new Error('无法核实讲座入口，请重新查看推荐。')
  }
  return (
    '<a class="btn" rel="noopener noreferrer" referrerpolicy="no-referrer" target="' +
    (native ? '_self' : '_blank') +
    '" href="https://ssvideo.superlib.com/pc/video/play?sid=' +
    info.sid +
    '&amp;d=' +
    info.scard +
    '">在超星观看</a>'
  )
}
