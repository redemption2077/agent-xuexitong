// No localStorage, HTML from notes, automatic uploads, or background platform requests.
export function createNotesUI({
  $,
  sheet,
  state,
  esc,
  btn,
  item,
  line,
  hint,
  empty,
  panel,
  pill,
  badge,
  busy,
  icon,
  modal,
  close,
  toast,
  explain,
  call,
  available,
  go,
  currentId,
  shareAction,
  stageNotes,
  courseList,
}) {
  const blank = () => ({ query: '', course: '', tag: '', notebook_id: '', favorites: false, trash: false })
  let filter = blank()
  let mode = 'local',
    folder = '',
    keyword = '',
    offset = 0,
    associated = null,
    writing = null
  let dirty = false,
    locked = false,
    previewOpen = false
  const pageSize = 20
  const can = (tool) => !state.info.read_only && available(tool)
  const cloudWrite = (tool) => can(tool) && can('confirm') && can('cancel')
  const note = (s) => `<small class="details">${esc(s)}</small>`
  const row = (...items) => `<div class="row wrap nt-actions">${items.join('')}</div>`
  const foot = (...items) => `<footer class="nt-actions">${items.join('')}</footer>`
  const details = (text) => `<p class="nt-text details">${esc(text)}</p>`
  const pathName = (trail) => trail.map((v) => v.name).join(' / ')
  const when = (v) =>
    v
      ? new Date(v < 1e11 ? v * 1000 : v).toLocaleString('zh-CN', {
          month: '2-digit',
          day: '2-digit',
          hour: '2-digit',
          minute: '2-digit',
          hour12: false,
        })
      : ''
  const goBack = (text, fn) => btn(text, fn, 'text', 'back')
  const cancel = () => btn('取消', close, 'btn-outline')
  const revision = (r) => ({ note_id: r.id, revision: r.revision })
  const refresh = () => go('notes')
  const reset = (tab) => {
    filter = blank()
    filter.trash = tab === 'trash'
    filter.favorites = tab === 'favorites'
    mode = tab
    offset = 0
    folder = ''
    keyword = ''
    associated = null
    writing = null
    dirty = false
  }
  const change = (tab) => {
    reset(tab)
    return refresh()
  }
  const toFolder = (path) => {
    folder = path
    offset = 0
    keyword = ''
    return refresh()
  }
  const select = (key, label, options, value = '', emptyLabel = '') =>
    `<select id="nt-${key}" aria-label="${esc(label)}">${emptyLabel ? `<option value="">${esc(emptyLabel)}</option>` : ''}
    ${options.map(([id, name]) => `<option value="${esc(id)}" ${id === value ? 'selected' : ''}>${esc(name)}</option>`).join('')}</select>`
  const tagRow = (r) => `<div class="row wrap nt-tags">
    ${r.pinned ? pill('置顶', 'warn') : ''}${r.favorite ? pill('已收藏', 'good') : ''}
    ${r.tags.map((t) => `<span>#${esc(t)}</span>`).join('')}</div>`
  const courseText = (r) => [r.course_name, r.course].filter(Boolean).join(' · ')
  const categories = (d) => {
    const labels = [
      ['local', '本机笔记', d?.counts.all],
      ['favorites', '本机收藏', d?.counts.favorites],
      ['trash', '回收站', d?.counts.trash],
    ]
    if (available('cloud_notebooks')) labels.push(['platform', '学习通笔记'])
    return `<div class="nt-tabs">${labels
      .map(([id, title, count]) =>
        item(
          esc(title) + (count === undefined ? '' : `<span aria-hidden="true">${esc(count)}</span>`),
          () => change(id),
          'nt-tab' + (id === mode ? ' selected' : ''),
        ),
      )
      .join('')}</div>`
  }
  const pagination = (d) =>
    offset || d.next_offset != null
      ? row(
          offset
            ? btn(
                '上一页',
                () => {
                  offset = Math.max(0, offset - pageSize)
                  return refresh()
                },
                'btn-outline',
                'back',
              )
            : '',
          note(`共 ${d.total} 条 · 第 ${Math.floor(offset / pageSize) + 1} 页`),
          d.next_offset != null
            ? btn(
                '下一页',
                () => {
                  offset = d.next_offset
                  return refresh()
                },
                'btn-outline',
                'next',
              )
            : '',
        )
      : ''
  function search() {
    const q = $('#nt-query').value.trim()
    if (mode === 'platform') keyword = q
    else {
      filter = {
        ...filter,
        query: q,
        notebook_id: $('#nt-book-filter').value,
        tag: $('#nt-tag').value,
        course: $('#nt-course').value,
      }
      if (associated?.key !== filter.course) associated = null
    }
    offset = 0
    return refresh()
  }
  function searchField(q, placeholder) {
    return `<div class="row nt-search"><input type="search" autocomplete="off" maxlength="200" aria-label="搜索笔记" id="nt-query" value="${esc(q)}" placeholder="${esc(placeholder)}">
      ${btn('搜索', search, 'btn-outline', 'search')}</div>`
  }
  async function once(fn) {
    if (locked) throw new Error('请等待当前操作完成。')
    locked = true
    try {
      return await fn()
    } finally {
      locked = false
    }
  }
  function guard(next) {
    if (locked || previewOpen) {
      toast('请先处理当前操作。')
      return false
    }
    if (dirty) {
      modal(
        '放弃未保存的内容？',
        '<p>离开后会丢失本次修改。</p>' +
          foot(
            btn('继续编辑', close, 'btn-outline'),
            btn('放弃并离开', () => {
              writing = null
              dirty = false
              if (next !== 'notes') reset('local')
              return go(next)
            }),
          ),
      )
      return false
    }
    if (next !== 'notes') reset('local')
    return true
  }
  function forCourse(c) {
    if (!guard('notes')) return
    reset('local')
    associated = c
    filter.course = c.key
    return refresh()
  }
  function byBook(id) {
    filter = { ...blank(), notebook_id: id }
    mode = 'local'
    offset = 0
    associated = null
    return refresh()
  }
  function manageBooks(d) {
    const rows = d.notebooks
      .map(
        (b) => `<div class="row wrap nt-book-row">
      <div class="grow"><h3 class="details">${esc(b.name)}</h3>${note(`${b.count} 条笔记 · ${b.trash} 条在回收站`)}</div>
      ${b.revision && can('save_notebook') ? btn('重命名', () => editBook(b), 'subtle') : ''}
      ${b.revision && !b.count && !b.trash && can('remove_notebook') ? btn('移除', () => removeBook(b), 'subtle nt-danger') : ''}
      ${btn('查看', () => byBook(b.id), 'text', 'next')}</div>`,
      )
      .join('')
    modal(
      '管理本机笔记本',
      `<div class="list">${rows}</div>` +
        (can('save_notebook') ? btn('新建笔记本', () => editBook(), 'btn', 'add') : ''),
    )
  }
  function editBook(book) {
    const title = book ? '重命名笔记本' : '新建笔记本'
    modal(
      title,
      `<label>本机笔记本名称<input id="nt-book-name" maxlength="80" required autocomplete="off" value="${esc(book?.name)}"></label>` +
        foot(
          cancel(),
          btn('保存笔记本', async () => {
            const name = $('#nt-book-name').value.trim()
            if (!name) throw new Error('请填写笔记本名称。')
            const saved = await once(() =>
              call('save_notebook', {
                name,
                ...(book ? { notebook_id: book.id, revision: book.revision } : {}),
              }),
            )
            await byBook(saved.id)
            toast(book ? '已重命名' : '已创建本机笔记本')
          }),
        ),
    )
    $('#nt-book-name').focus()
  }
  function removeBook(b) {
    modal(
      '移除空笔记本',
      details(b.name) +
        '<p>只移除本机的空笔记本。</p>' +
        foot(
          cancel(),
          btn(
            '确认移除',
            async () => {
              await once(() =>
                call('remove_notebook', { notebook_id: b.id, name: b.name, revision: b.revision }),
              )
              await change('local')
              toast('已移除空笔记本')
            },
            'btn danger',
          ),
        ),
    )
  }
  function exportDialog(record, total) {
    const run = (format) => async () => {
      const params = record ? { note_id: record.id, trash: Boolean(record.deleted_at) } : filter
      const data = await once(() => call('export_notes', { ...params, format }))
      modal(
        `已导出 ${data.count} 条本机笔记`,
        '<strong>已保存到运行主机</strong>' +
          details(data.path) +
          note(`${Math.ceil(data.bytes / 1024)} KiB · 明文文件`) +
          foot(
            btn('完成', close, 'btn-outline'),
            available('offline_files') ? btn('查看离线资料', () => go('offline'), 'btn', 'file') : '',
          ),
      )
    }
    modal(
      '导出本机笔记',
      details(record ? record.title : `当前筛选的全部 ${total} 条，包含其他分页。`) +
        '<p>导出文件是明文，保存在运行主机上。已有文件会保留。</p>' +
        foot(btn('导出 JSON', run('json'), 'btn-outline'), btn('导出 Markdown', run('markdown'))),
    )
  }
  async function update(r, patch) {
    await once(() => call('save_note', { ...revision(r), ...patch }))
    if (offset > 0 && filter.favorites && patch.favorite === false) offset = 0
    return refresh()
  }
  function remove(r, permanent) {
    const text = permanent
      ? '将永久删除这条本机笔记和收藏标记，无法恢复。平台原件与导出文件不受影响。'
      : '此条目会保留在本机回收站，可随时恢复。'
    modal(
      permanent ? '永久删除？' : '移至回收站？',
      details(r.title) +
        `<p>${text}</p>` +
        (permanent
          ? '<label>输入完整标题确认<input id="nt-confirm-name" autocomplete="off" required></label>'
          : '') +
        foot(
          cancel(),
          btn(
            permanent ? '确认永久删除' : '确认移入回收站',
            async () => {
              if (permanent && $('#nt-confirm-name').value !== r.title)
                throw new Error('输入的标题与当前笔记不符。')
              await once(() =>
                call(permanent ? 'purge_note' : 'trash_note', {
                  ...revision(r),
                  ...(permanent ? { title: r.title, permanent: true } : {}),
                }),
              )
              offset = 0
              await refresh()
              toast(permanent ? '已永久删除本机条目' : '已移至回收站')
            },
            'btn danger',
          ),
        ),
    )
  }
  function localDetail(r, d) {
    const archived = Boolean(r.deleted_at)
    let controls = ''
    if (archived)
      controls = row(
        can('restore_note')
          ? btn(
              '恢复笔记',
              async () => {
                await once(() => call('restore_note', revision(r)))
                offset = 0
                await refresh()
                toast('已恢复到原笔记本')
              },
              'btn',
              'back',
            )
          : '',
        can('purge_note') ? btn('永久删除', () => remove(r, true), 'subtle nt-danger') : '',
      )
    else if (can('save_note'))
      controls = row(
        btn('编辑笔记', () => edit(d, r), 'btn', 'doc'),
        btn(
          r.favorite ? '取消收藏' : '加入收藏',
          () => update(r, { favorite: !r.favorite }),
          'btn-outline',
          'star',
        ),
        btn(r.pinned ? '取消置顶' : '置顶', () => update(r, { pinned: !r.pinned }), 'btn-outline'),
        can('trash_note') ? btn('移至回收站', () => remove(r, false), 'subtle nt-danger') : '',
      )
    const info = [r.notebook_name, courseText(r), when(r.updated_at)].filter(Boolean).join(' · ')
    const source = r.origin ? note('来自学习通的独立文本副本，修改仅保存在本机。') : ''
    modal(
      r.title,
      note(info) +
        tagRow(r) +
        details(r.body) +
        (r.reference ? details(r.reference) : '') +
        source +
        controls +
        row(
          can('export_notes') ? btn('导出此条', () => exportDialog(r), 'text', 'down') : '',
          !archived && can('stage_notes') ? btn('生成待交文件', () => stageNotes([r]), 'text', 'inbox') : '',
          !archived && r.body && cloudWrite('prepare_cloud_note')
            ? btn('在学习通新建副本', () => chooseFolder('', r), 'text', 'upload')
            : '',
        ),
    )
  }
  async function openLocal(note_id, context) {
    const id = currentId()
    const n = modal('本机笔记', busy())
    try {
      const r = await call('note', { note_id }, id)
      if (n !== state.dialog || id !== currentId()) return
      const data = context || (await call('notes', { limit: 1 }, id))
      if (n === state.dialog && id === currentId()) localDetail(r, data)
    } catch (e) {
      if (n === state.dialog) modal('无法打开笔记', hint(e.message, 'error') + btn('返回列表', refresh))
    }
  }
  function card(r, d) {
    const meta = [r.notebook_name, r.course_name || r.course].filter(Boolean).join(' · ')
    return item(
      `<div class="row between"><span class="trunc quiet">${esc(meta)}</span>${r.favorite ? icon('star') : icon('notes')}</div>
      <h3>${esc(r.title)}</h3><p class="nt-snippet">${esc(r.excerpt || r.reference || courseText(r))}</p>${tagRow(r)}
      <small>${esc(r.deleted_at ? '移入时间 ' + when(r.deleted_at) : when(r.updated_at))}</small>`,
      () => openLocal(r.id, d),
      'panel nt-card' + (r.favorite ? ' nt-favorite' : ''),
    )
  }
  async function localPage() {
    const d = await call('notes', { ...filter, offset, limit: pageSize })
    const courses = d.courses.slice()
    if (associated && !courses.some((c) => c.key === associated.key)) courses.unshift(associated)
    const actions = row(
      can('save_note') && !filter.trash ? btn('写笔记', () => edit(d), 'btn', 'add') : '',
      can('save_note') && !filter.trash
        ? btn('收藏链接', () => edit(d, null, true), 'btn-outline', 'star')
        : '',
      btn('笔记本', () => manageBooks(d), 'btn-outline', 'book'),
      d.total && !filter.trash && can('stage_notes')
        ? btn('合并待交', () => stageNotes([], filter), 'btn-outline', 'inbox')
        : '',
      d.total && can('export_notes') ? btn('导出', () => exportDialog(null, d.total), 'subtle', 'down') : '',
    )
    const filters = `<div class="nt-filters">
      ${select(
        'book-filter',
        '筛选笔记本',
        d.notebooks.map((b) => [b.id, b.name]),
        filter.notebook_id,
        '全部笔记本',
      )}
      ${select(
        'course',
        '筛选课程',
        courses.map((c) => [c.key, courseText({ course_name: c.name, course: c.key })]),
        filter.course,
        '全部课程',
      )}
      ${select(
        'tag',
        '筛选标签',
        d.tags.map((t) => [t, t]),
        filter.tag,
        '全部标签',
      )}
      ${filter.notebook_id || filter.course || filter.tag || filter.query ? btn('清空筛选', () => change(mode), 'text', 'sync') : ''}</div>`
    const text =
      mode === 'trash'
        ? '回收站为空'
        : mode === 'favorites'
          ? '还没有本机收藏'
          : d.counts.all
            ? '没有匹配的本机笔记'
            : '记录第一条笔记'
    const listing = d.total
      ? `<div class="nt-grid">${d.items.map((r) => card(r, d)).join('')}</div>` + pagination(d)
      : `<section class="panel nt-empty">${badge('notes', 3)}<h2>${text}</h2>${note(mode === 'trash' ? '移入回收站的本机笔记可在这里找回。' : '笔记可以关联课程、添加标签，也可以单独收藏链接。')}</section>`
    return `<div class="deck nt-board">${categories(d)}
      <div class="row between wrap">${note(`本机共 ${d.counts.all} 条 · 仅保存在当前账号的运行主机`)}${actions}</div>
      <section class="panel stack nt-tools">${searchField(filter.query, '搜索标题、正文、课程或标签')}${filters}</section>
      ${listing}</div>`
  }

  function edit(d, r = null, link = false) {
    const courses = associated ? [associated, ...d.courses] : d.courses
    const key = r?.course ?? filter.course
    writing = {
      local: true,
      d,
      r,
      link,
      course: key ? { key, name: r?.course_name || courses.find((c) => c.key === key)?.name || '' } : null,
    }
    return refresh()
  }
  function editCloud(trail, r = null, book = false) {
    writing = { local: false, book, trail, r }
    return refresh()
  }
  function back() {
    if (!dirty) writing = null
    return refresh()
  }
  async function chooseCourse() {
    const n = modal('选择关联课程', busy('正在读取我的课程…'))
    const courses = await courseList()
    if (n !== state.dialog || !writing) return
    modal(
      '选择关联课程',
      `<div class="list">${courses.map((c) => line('book', c.name, c.key, () => setCourse(c))).join('') || empty('暂无课程')}</div>`,
    )
  }
  function setCourse(c) {
    close()
    writing.course = c
    dirty = true
    $('#nt-selected-course').textContent = c ? [c.name, c.key].filter(Boolean).join(' · ') : '未关联课程'
  }
  const tags = () =>
    $('#nt-tags')
      .value.split(/[,，]/)
      .map((t) => t.trim())
      .filter(Boolean)
  function folderLabel() {
    return pathName(writing.trail)
  }
  function localFields(w) {
    const r = w.r
    const books = w.d.notebooks.map((b) => [b.id, b.name])
    return `<label>笔记本${select('destination', '保存到笔记本', books, r?.notebook_id || filter.notebook_id || 'unfiled')}</label>
      <label>标签<input id="nt-tags" value="${esc(r?.tags.join('，'))}" placeholder="用逗号分隔" autocomplete="off"></label>
      <label>收藏链接<input id="nt-reference" value="${esc(r?.reference)}" type="url" autocomplete="off" placeholder="https://"></label>
      ${note('仅记录不含查询参数的 HTTPS 链接，不自动访问。')}
      <div class="stack tight"><strong>关联课程</strong><span id="nt-selected-course" class="details quiet">${esc(w.course ? [w.course.name, w.course.key].filter(Boolean).join(' · ') : '未关联课程')}</span>
      ${row(
        available('courses') ? btn('选择我的课程', chooseCourse, 'text', 'book') : '',
        btn('解除关联', () => setCourse(null), 'text'),
      )}</div>
      <div class="row wrap"><label class="row"><input id="nt-favorite" type="checkbox" ${(r?.favorite ?? (w.link || filter.favorites)) ? 'checked' : ''}>加入收藏</label>
      <label class="row"><input id="nt-pin" type="checkbox" ${r?.pinned ? 'checked' : ''}>置顶</label></div>`
  }
  function editor() {
    const w = writing,
      r = w.r
    const title = w.local
      ? r
        ? '编辑笔记'
        : w.link
          ? '收藏链接'
          : '新建本机笔记'
      : w.book
        ? '新建平台子笔记本'
        : '新建平台笔记'
    const controls = btn(
      w.local ? '保存到本机' : '生成平台预览',
      saveEditor,
      'btn',
      w.local ? 'check' : 'doc',
    )
    const body = `<div class="stack">
      <label>${w.book ? '子笔记本名称' : '标题'}<input id="nt-title" maxlength="${w.local ? 160 : w.book ? 80 : 120}" value="${esc(r?.title)}" autocomplete="off" required></label>
      ${
        w.book
          ? ''
          : `<label>正文<textarea id="nt-body" rows="12" maxlength="${w.local ? 50000 : 18000}" placeholder="${w.local ? '记录要点、摘录与想法' : '输入要保存到学习通的纯文本'}">${esc(r?.body)}</textarea></label>
      <small id="nt-length">${esc(r?.body?.length || 0)} / ${w.local ? 50000 : 18000}</small>`
      }
      <div id="nt-issue" hidden></div>
      ${!w.local ? foot(controls) : ''}</div>`
    return `<div id="nt-editor" class="deck nt-board">
      <div class="row between">${goBack('返回列表', back)}${pill(w.local ? '仅保存到本机' : '学习通平台', w.local ? 'neutral' : 'warn')}</div>
      ${
        w.local
          ? `<div class="nt-layout">${panel(title, body)}${panel('整理', `<div class="stack">${localFields(w)}${controls}</div>`)}</div>`
          : `${hint('将新建在“' + folderLabel() + '”。请先核对平台可见范围，正文以纯文本发送，不传附件或本机标签。')}${panel(title, body)}`
      }
    </div>`
  }
  function editorError(e) {
    const el = $('#nt-issue')
    if (!el) return explain(e)
    el.hidden = false
    el.innerHTML =
      hint(e.message, 'error') +
      (e.code === 'STALE' && writing?.local
        ? btn('将本次修改另存为新笔记', () => saveEditor(null, true), 'btn-outline', 'add')
        : '')
    el.scrollIntoView({ block: 'center' })
  }
  async function saveEditor(_, copy = false) {
    if (locked || previewOpen || !writing) return
    const w = writing
    const title = $('#nt-title').value.trim()
    const body = $('#nt-body')?.value || ''
    if (!title) return editorError(new Error('请填写标题或笔记本名称。'))
    if (!w.local) {
      const folder_path = w.trail.at(-1).folder_path
      return previewChange(
        w.book ? 'prepare_cloud_notebook' : 'prepare_cloud_note',
        w.book ? { folder_path, name: title } : { folder_path, title, body },
      )
    }
    const data = {
      title,
      body,
      tags: tags(),
      reference: $('#nt-reference').value.trim(),
      notebook_id: $('#nt-destination').value,
      course: w.course?.key || '',
      course_name: w.course?.name || '',
      favorite: $('#nt-favorite').checked,
      pinned: $('#nt-pin').checked,
    }
    if (w.link && !data.reference) return editorError(new Error('请填写要收藏的 HTTPS 链接。'))
    if (w.r && !copy) Object.assign(data, revision(w.r))
    const form = $('#nt-editor')
    form.inert = true
    try {
      const out = await once(() => call('save_note', data))
      dirty = false
      writing = null
      offset = 0
      if (!w.r || copy) {
        reset('local')
        filter.notebook_id = out.notebook_id
      }
      await refresh()
      toast('已保存到本机')
    } catch (e) {
      editorError(e)
    } finally {
      form.inert = false
    }
  }
  async function previewChange(tool, args) {
    if (!cloudWrite(tool)) return
    const n = modal('正在核对平台目标', busy())
    try {
      const p = await once(() => call(tool, args))
      if (n !== state.dialog || p.account_id !== currentId()) {
        await call('cancel', { ticket: p.ticket })
        if (n === state.dialog) throw new Error('账号已变化，请重新核对。')
        return
      }
      let used = false
      previewOpen = true
      const cancelPreview = async () => {
        if (used) return
        used = true
        previewOpen = false
        try {
          await once(() => call('cancel', { ticket: p.ticket }))
        } catch (e) {
          toast(e.message)
        }
      }
      const commit = async () => {
        if (used || locked) return
        used = true
        previewOpen = false
        const wait = modal('正在新建', busy('请勿重复提交，正在读取平台记录…'))
        try {
          const r = await once(() => call('confirm', { ticket: p.ticket, target: p.target }))
          dirty = false
          writing = null
          mode = 'platform'
          folder = args.folder_path
          keyword = ''
          offset = 0
          if (wait !== state.dialog) {
            await refresh()
            return
          }
          const done = r.state === 'verified'
          modal(
            done ? '平台已核实' : '请核对平台记录',
            details(r.target) +
              (done ? pill('新建成功', 'good') : hint('结果未核实。请先查看平台记录，不要重复提交。')) +
              btn('查看平台列表', refresh),
          )
          sheet.addEventListener(
            'close',
            () => {
              if (state.dialog === wait + 2 && $('#nt-editor') && !writing) refresh().catch(explain)
            },
            { once: true },
          )
        } catch (e) {
          if (e.code === 'STALE' || e.code === 'REJECTED') {
            if (wait === state.dialog) modal('未完成新建', hint(e.message, 'error') + btn('返回编辑', close))
          } else {
            dirty = false
            writing = null
            mode = 'platform'
            folder = args.folder_path
            keyword = ''
            offset = 0
            await refresh()
            if (state.page === 'notes')
              modal(
                '请先核对平台记录',
                hint('尚未核实是否保存成功。请检查目标笔记本，不要重复提交。') + btn('查看平台列表', close),
              )
          }
        }
      }
      const info = p.preview
      const review = modal(
        '核对平台操作',
        details(p.target) +
          note(`${p.account_name} · ${p.account} · 有效期 ${p.valid_seconds} 秒`) +
          hint(info.notice) +
          note('目标笔记本 · ' + pathName(info.notebooks)) +
          `<h3 class="details">${esc(info.title)}</h3>` +
          (info.body ? details(info.body) : '') +
          foot(
            btn(
              '返回修改',
              async () => {
                await cancelPreview()
                close()
              },
              'btn-outline',
            ),
            btn('确认新建', commit),
          ),
      )
      sheet.addEventListener(
        'close',
        () => {
          if (!used && review !== state.dialog) cancelPreview().catch(explain)
        },
        { once: true },
      )
    } catch (e) {
      if (n === state.dialog) modal('无法生成平台预览', hint(e.message, 'error') + btn('返回编辑', close))
    }
  }

  function breadcrumbs(trail, open) {
    return `<div class="row wrap nt-crumbs">${btn('全部笔记本', () => open(''), 'text', 'book')}
      ${trail.map((f) => icon('next') + btn(f.name, () => open(f.folder_path), 'text')).join('')}</div>`
  }
  async function chooseFolder(path, r) {
    const n = modal('选择学习通笔记本', busy())
    const data = await call('cloud_notebooks', { folder_path: path })
    if (n !== state.dialog) return
    const open = (next) => chooseFolder(next, r)
    modal(
      '选择学习通笔记本',
      breadcrumbs(data.trail, open) +
        `<div class="list">${data.items
          .filter((v) => !v.collection)
          .map((v) => line('book', v.name, '打开子目录', () => open(v.folder_path)))
          .join('')}</div>` +
        (path
          ? btn('选择此笔记本', () => editCloud(data.trail, r))
          : note('选择已有笔记本。下一步可以修改副本的标题和正文。')),
    )
  }
  async function importSnapshot(r) {
    const n = modal('保存本机副本', busy())
    const data = await call('notes', { limit: 1 })
    if (n !== state.dialog) return
    modal(
      '保存本机副本',
      details(r.title) +
        note('仅保存当前可见的文字，不复制附件，也不会自动同步后续修改。') +
        `<label>本机笔记本${select(
          'destination',
          '本机笔记本',
          data.notebooks.map((b) => [b.id, b.name]),
          'unfiled',
        )}</label>
      <label>标签<input id="nt-tags" autocomplete="off" placeholder="用逗号分隔"></label>
      <label class="row"><input type="checkbox" id="nt-collect">加入本机收藏</label>` +
        foot(
          cancel(),
          btn('保存副本', async () => {
            const params = {
              folder_path: r.folder_path,
              note_id: r.id,
              revision: r.revision,
              notebook_id: $('#nt-destination').value,
              tags: tags(),
              favorite: $('#nt-collect').checked,
            }
            await once(() => call('import_cloud_note', params))
            await change(params.favorite ? 'favorites' : 'local')
            toast('已保存独立的本机文本副本')
          }),
        ),
    )
  }
  async function cloudDetail(record) {
    const n = modal('学习通笔记', busy())
    const r = await call('cloud_note', { folder_path: folder, note_id: record.id })
    if (n !== state.dialog) return
    modal(
      r.title || '未命名平台笔记',
      note(pathName(r.trail)) +
        (r.filtered ? hint('有内容被过滤或超长，无法保存完整副本。') : '') +
        (r.body ? details(r.body) : empty('平台没有返回可见文字。')) +
        note('这里只显示文字，未读取图片、附件或协作数据。') +
        (r.body
          ? shareAction({ kind: 'cloud_note', folder_path: r.folder_path, note_id: r.id }, '摘录并添加批注')
          : '') +
        (can('import_cloud_note') && !r.filtered && r.body
          ? btn('保存本机副本', () => importSnapshot(r), 'btn', 'down')
          : ''),
    )
  }
  async function platformPage() {
    const params = { folder_path: folder }
    const seq = state.seq
    try {
      const d = await call('cloud_notebooks', params)
      if (seq !== state.seq) return ''
      const list = folder
        ? await call('cloud_notes', { ...params, offset, limit: pageSize, query: keyword })
        : null
      if (seq !== state.seq) return ''
      const books = d.items
        .map((f, i) =>
          item(
            `${badge(f.collection ? 'star' : 'book', i)}<div class="grow">
        <h3 class="details">${esc(f.name)}</h3>${note(f.collection ? '平台收藏本 · 只读' : f.count != null ? `${f.count} 条笔记` : '查看内容')}</div>${icon('next')}`,
            () => toFolder(f.folder_path),
            'panel row nt-folder',
          ),
        )
        .join('')
      const cards = list?.items
        .map((r) =>
          item(
            `<h3>${esc(r.title || '未命名平台笔记')}</h3>
        <p class="nt-snippet">${esc(r.excerpt || '查看文字详情')}</p><small>${esc(when(r.updated_at))}</small>`,
            () => cloudDetail(r),
            'panel nt-card',
          ),
        )
        .join('')
      const actions =
        folder && !d.trail.some((v) => v.collection)
          ? row(
              cloudWrite('prepare_cloud_note')
                ? btn('新建平台笔记', () => editCloud(d.trail), 'btn', 'add')
                : '',
              cloudWrite('prepare_cloud_notebook') && d.trail.length < d.maximum_depth
                ? btn('新建子笔记本', () => editCloud(d.trail, null, true), 'btn-outline', 'book')
                : '',
            )
          : ''
      return `<div class="deck nt-board">${categories()}
        <div class="row wrap between">${breadcrumbs(d.trail, toFolder)}${actions}</div>
        ${note('在线读取学习通笔记与平台返回的收藏本。本机收藏和回收站不会同步。')}
        ${d.partial || list?.partial ? hint('本次平台列表可能未列全。') : ''}
        ${books ? `<div class="nt-grid">${books}</div>` : !folder ? empty('平台未返回可用的笔记本。') : ''}
        ${
          list
            ? searchField(keyword, '在此笔记本的标题和摘要中搜索') +
              (cards ? `<div class="nt-grid">${cards}</div>` : empty('当前范围没有匹配的笔记。')) +
              pagination(list)
            : ''
        }</div>`
    } catch (e) {
      return `<div class="deck nt-board">${categories()}${hint(e.message, 'error')}${row(
        btn('重新读取', refresh, 'btn-outline'),
        btn('返回本机笔记', () => change('local')),
      )}</div>`
    }
  }
  document.addEventListener('input', (e) => {
    if (!writing || state.page !== 'notes' || !e.target.closest('#nt-editor')) return
    dirty = true
    if (e.target.id === 'nt-body')
      $('#nt-length').textContent = `${e.target.value.length} / ${e.target.maxLength}`
  })
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.target.id === 'nt-query') search().catch(explain)
  })
  document.addEventListener('change', (e) => {
    if (state.page === 'notes' && e.target.closest('.nt-filters') && e.target.isConnected)
      search().catch(explain)
  })
  window.addEventListener('beforeunload', (e) => {
    if (state.page === 'notes' && (locked || dirty || previewOpen)) {
      e.preventDefault()
      e.returnValue = true
    }
  })
  async function page() {
    return writing ? editor() : mode === 'platform' ? platformPage() : localPage()
  }
  async function openById(note_id) {
    if (!note_id || !guard('notes')) return
    const id = currentId(),
      seq = state.seq
    reset('local')
    await refresh()
    if (state.page !== 'notes' || id !== currentId() || state.seq !== seq + 1 || writing || sheet.open) return
    await openLocal(note_id)
  }
  return { page, guard, forCourse, openById }
}
