// Search the selected sources only. Nothing in a result can invoke another tool.
export function createSearchUI(ctx) {
  const { $, state, modal, btn, call, currentId, esc, line, empty, hint, busy, courseCard, toast } = ctx
  const kinds = {
    courses: ['课程', 'book'],
    chapters: ['章节', 'study'],
    homework: ['作业', 'work'],
    activities: ['课堂', 'classroom'],
    materials: ['资料', 'file'],
    exams: ['考试', 'exam'],
    notices: ['通知', 'bell'],
    notes: ['本机笔记', 'notes'],
    offline: ['离线文件', 'offline'],
    drive: ['云盘', 'cloud'],
    chats: ['会话名', 'message'],
    bookshelf: ['书架', 'library'],
  }
  let epoch = 0
  function open(text = '') {
    if (!state.info.status.data?.stored_session) return ctx.go('enrollment')
    const user = currentId()
    const d = modal(
      '全局搜索',
      `<div class="stack app-search">
        <div class="row"><input type="search" id="ax-query" aria-label="搜索关键词" maxlength="100" placeholder="输入课程名、班号或关键词" autocomplete="off">
        ${btn('搜索', () => run(), 'btn', 'search')}</div>
        <div class="source-grid" role="group" aria-label="检索来源">${Object.entries(kinds)
          .map(
            ([key, [label]]) =>
              `<label><input type="checkbox" value="${key}" ${key === 'courses' ? 'checked' : ''}><span>${label}</span></label>`,
          )
          .join('')}</div>
        <div id="ax-scope"></div>
        <p id="ax-tip" class="quiet">选择最多六种来源。只查会话名称，不读取聊天内容。</p>
        <div id="ax-matches" aria-live="polite"></div>
       </div>`,
    )
    const input = $('#ax-query'),
      matches = $('#ax-matches'),
      scope = $('#ax-scope')
    const current = () => state.dialog === d && user === currentId() && input.isConnected
    const sources = () => [...$('.source-grid').querySelectorAll('input:checked')].map((el) => el.value)
    const scoped = (names) =>
      names.some((s) => ['chapters', 'homework', 'activities', 'materials'].includes(s))
    let selected = '',
      pageNo = 0
    const suggestions = () => {
      epoch++
      selected = $('#ax-range')?.value || selected
      matches.innerHTML = ''
      if (!current()) return
      const names = sources()
      const query = input.value.trim().toLowerCase()
      if (names.length === 1 && names[0] === 'courses' && state.courses) {
        matches.innerHTML = `<div class="list">${state.courses
          .filter((c) =>
            [c.teacher, c.name, c.key].some((v) =>
              String(v || '')
                .toLowerCase()
                .includes(query),
            ),
          )
          .slice(0, 25)
          .map((c, i) => line('book', c.name, c.teacher + ' · ' + c.key, () => courseCard(c), i))
          .join('')}</div>`
      }
    }
    function scopePicker() {
      if (!current()) return
      const names = sources()
      scope.innerHTML = ''
      selected = ''
      if (!scoped(names)) return
      if (names.some((s) => !['courses', 'chapters', 'homework', 'activities', 'materials'].includes(s))) {
        scope.innerHTML = '<p class="quiet">课程相关来源按本学期分批查找，其他来源查当前账号。</p>'
        return
      }
      if (!state.courses) {
        scope.innerHTML = btn(
          '限定某门课程',
          async () => {
            const generation = ++epoch
            await ctx.courseList()
            if (generation === epoch) scopePicker()
          },
          'text',
          'book',
        )
      } else {
        scope.innerHTML = `<select id="ax-range" aria-label="课程范围"><option value="">本学期课程 · 分批检索</option>${state.courses.map((c) => `<option value="${esc(c.key)}">${esc(c.name)} · ${esc(c.key)}</option>`).join('')}</select>`
        $('#ax-range').onchange = () => {
          selected = $('#ax-range').value
          suggestions()
        }
      }
    }
    $('.source-grid').onchange = (e) => {
      if (sources().length > 6) {
        e.target.checked = false
        toast('一次最多选择六种来源。')
        return
      }
      if (!sources().length) e.target.checked = true
      scopePicker()
      suggestions()
    }
    const goTo = async (hit) => {
      if (!current()) return
      let k = hit.locator,
        c = hit.course
      switch (hit.source) {
        case 'courses':
          return courseCard(c)
        case 'chapters':
          return k.locked ? toast('章节尚未开放') : ctx.showTasks(c, k)
        case 'homework':
          return ctx.showWork({ ...k, title: hit.title, course: c })
        case 'activities':
          return ctx.openActivity({ ...k, course: c })
        case 'materials':
          return k.open_folder
            ? ctx.courseSection(c, 'materials', '课程资料', { folder: k.open_folder })
            : ctx.materialsItem(c.key, k.folder, k.id)
        case 'notices':
          return ctx.openNotice({ ...k, title: hit.title })
        case 'notes':
          return ctx.openNote(k.id)
        case 'offline':
          return ctx.openOffline(k.offline_id)
        case 'chats':
          return ctx.openChat(k.id)
        case 'drive':
          return ctx.openDriveFolder(k.open_folder || k.folder || '')
        case 'bookshelf':
          return ctx.scanBook(k.book_id)
        case 'exams': {
          const list = await call('exams', {}, user)
          if (!current()) return
          const rows = list.items.filter((r) => r.exam_key === k.exam_key)
          if (rows.length !== 1) return toast('考试安排已变化，请重新检索。')
          return ctx.examDetails(rows[0])
        }
      }
    }
    async function run(course_offset = 0, offset = 0) {
      if (!current()) return
      const query = input.value.trim()
      if (!query) {
        input.focus()
        return toast('请输入搜索关键词。')
      }
      const picks = sources()
      const token = ++epoch
      pageNo = course_offset
      matches.innerHTML = busy('正在查找所选来源…')
      try {
        const data = await call(
          'search',
          { query, sources: picks, course: selected, course_offset, offset, limit: 30 },
          user,
        )
        if (!current() || token !== epoch) return
        const failures = data.errors || []
        const incomplete = failures.length || data.more.length || data.truncated
        const result = data.items
          .map((hit, i) => {
            const [name, ic] = kinds[hit.source]
            const sub = [name, hit.source === 'courses' ? hit.course.key : hit.course?.name, hit.context]
              .filter(Boolean)
              .join(' · ')
            return line(ic, hit.title, sub, () => goTo(hit), i)
          })
          .join('')
        const nav = []
        if (offset > 0)
          nav.push(btn('上一页', () => run(course_offset, Math.max(0, offset - 30)), 'btn-outline', 'back'))
        else if (course_offset)
          nav.push(btn('上一批课程', () => run(Math.max(0, course_offset - 3), 0), 'btn-outline', 'back'))
        if (data.next_offset != null)
          nav.push(btn('下一页', () => run(course_offset, data.next_offset), 'btn-outline', 'next'))
        else if (data.next_course_offset != null)
          nav.push(btn('下一批课程', () => run(data.next_course_offset, 0), 'btn-outline', 'next'))
        const message = [
          data.courses_scanned ? `已查第 ${pageNo + 1}–${pageNo + data.courses_scanned} 门课` : '',
          `本批 ${data.total_in_batch} 条`,
        ]
          .filter(Boolean)
          .join(' · ')
        matches.innerHTML = `<div class="stack"><div class="row wrap between"><small>${esc(message)}</small></div>
          ${failures.map((e) => hint([kinds[e.source]?.[0], e.course, e.message].filter(Boolean).join(' · '), 'error')).join('')}
          ${data.more.map((r) => hint(kinds[r.source]?.[0] + '只读取了部分内容，请在对应页面继续查找。')).join('')}
          ${data.truncated ? hint('结果数量已达上限，请缩小范围。') : ''}
          <div class="list">${result || empty(incomplete ? '已读取部分中没有匹配项' : '本批未找到匹配项')}</div>
          <div class="row wrap between">${nav.join('')}</div></div>`
      } catch (e) {
        if (current() && token === epoch) matches.innerHTML = hint(e.message, 'error')
      }
    }
    input.oninput = suggestions
    input.onkeydown = (e) => {
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault()
        void run()
      }
      if (e.key === 'ArrowDown' && matches.querySelector('button')) {
        e.preventDefault()
        matches.querySelector('button').focus()
      }
    }
    input.value = typeof text === 'string' ? text : ''
    input.focus()
    suggestions()
    if (input.value) return run()
  }
  return { open }
}
