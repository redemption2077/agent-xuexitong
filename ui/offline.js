// Local downloads are addressed by an opaque ID and the account pinned to this document.
// PDF.js is loaded on demand. Only page pixels are rendered, without a viewer, scripts or links.
export function createOfflineUI(ctx) {
  const {
    $,
    sheet,
    state,
    esc,
    act,
    btn,
    line,
    panel,
    pill,
    icon,
    hint,
    busy,
    empty,
    modal,
    close,
    toast,
    call,
    api,
    available,
    go,
    currentId,
  } = ctx
  const filters = [
    ['', '全部'],
    ['favorite', '收藏'],
    ['interrupted', '待继续'],
    ['ready', '已下载'],
    ['missing', '需检查'],
  ]
  const size = (n) =>
    n >= 1048576 ? (n / 1048576).toFixed(1) + ' MiB' : n >= 1024 ? Math.ceil(n / 1024) + ' KiB' : n + ' B'
  const writable = () => !state.info.read_only && available('offline_mark')
  const time = (n) => new Date(n * 1000).toLocaleDateString('zh-CN')
  const label = (r) =>
    r.source?.kind === 'course'
      ? '课程资料 · ' + r.source.course
      : r.source?.kind === 'drive'
        ? '个人云盘'
        : '本机文件'
  const where = () => (state.info.local ? '此设备' : '当前主机')
  const fresh = (n) => n === state.dialog && sheet.open
  const pager = 20
  let query = '',
    filter = '',
    offset = 0,
    owner = '',
    folder,
    dispose = null
  function clearReader() {
    dispose?.()
    dispose = null
    sheet.classList.remove('of-wide')
  }
  sheet.addEventListener('close', clearReader)
  function browse(next = 0) {
    clearReader()
    offset = next
    return go('offline')
  }
  function search() {
    query = $('#of-query').value.trim()
    return browse()
  }
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.target.id === 'of-query') {
      e.preventDefault()
      search().catch(ctx.explain)
    }
  })
  function fileStatus(r) {
    if (r.state === 'missing') return pill('需检查', 'warn')
    if (r.pending) return pill(r.resumable ? '可续传' : '待重试', 'warn')
    return pill(
      { pdf: 'PDF', image: '图片', text: '文本' }[r.kind] || r.name.split('.').pop().toUpperCase().slice(0, 8),
    )
  }
  const progress = (r) =>
    r.pending
      ? `<div class="of-progress"><progress ${r.total ? `max="${Number(r.total)}" value="${Number(r.bytes)}"` : ''}></progress>
      <small>${size(r.bytes)} / ${r.total ? size(r.total) : '大小待定'}</small></div>`
      : ''
  function dataRow(r, i) {
    const sub = [r.folder, label(r), size(r.bytes), time(r.updated), r.note].filter(Boolean).join(' · ')
    return `<button type="button" data-act="${act(() => openFile(r))}" class="lineitem of-row">
        <span class="badge c${i % 6}">${icon(r.pending ? 'sync' : r.favorite ? 'star' : 'doc')}</span>
        <span class="grow"><strong class="trunc">${esc(r.name)}</strong><small class="trunc">${esc(sub)}</small>${progress(r)}</span>
        ${fileStatus(r)}${icon('next')}</button>`
  }
  async function page() {
    if (owner !== currentId()) {
      owner = currentId()
      folder = undefined
      query = filter = ''
      offset = 0
    }
    const list = await call('offline_files', { filter, folder, query, offset, limit: pager }, owner)
    if (!list.total && offset) {
      offset = 0
      return page()
    }
    if (list.total && offset >= list.total) {
      offset = Math.floor((list.total - 1) / pager) * pager
      return page()
    }
    if (folder && !list.folders.some((f) => f.name === folder)) {
      folder = undefined
      return browse()
    }
    const tabs = filters
      .map(
        ([key, title]) =>
          `<button type="button" class="of-filter" aria-pressed="${filter === key}" data-act="${act(() => {
            filter = key
            return browse()
          })}">${title}</button>`,
      )
      .join('')
    const count = list.interrupted ? ` · ${list.interrupted} 项待继续` : ''
    const summary = `<div class="of-intro"><div class="row between wrap"><div class="grow">
        <h2>${esc(where())} · ${list.all} 项</h2><p class="quiet">${size(list.bytes)}${count} · 当前账号的下载与阅读进度</p></div>
        <div class="row wrap of-shortcuts">
          ${available('snapshot_status') ? btn('课程快照', () => go('snapshot'), 'btn-outline', 'book') : ''}
          ${writable() ? btn('查找已有下载', existing, 'btn-outline', 'file') : ''}
        </div></div></div>`
    const searchBar = `<div class="row of-search"><input id="of-query" aria-label="搜索文件名、备注或摘录" type="search" maxlength="200" value="${esc(query)}" placeholder="搜索文件名、备注或摘录">
      ${btn('搜索', search, 'btn-outline', 'search')}</div><div class="of-tabs">${tabs}</div>`
    const rows = list.items.map(dataRow).join('')
    const blank = list.all
      ? empty('没有匹配的文件') +
        btn(
          '显示全部',
          () => {
            folder = undefined
            filter = query = ''
            return browse()
          },
          'text',
        )
      : `<div class="of-blank">${icon('offline')}<h3>暂时没有离线资料</h3>
        <p class="quiet">从课程资料或个人云盘下载后，就能在这里阅读和整理。</p>
        <div class="row wrap">${available('materials') ? btn('我的课程', () => go('book'), 'btn-outline', 'book') : ''}${available('drive') ? btn('个人云盘', () => go('cloud'), 'btn', 'cloud') : ''}</div></div>`
    const pagination = `<div class="row between wrap of-pager">${offset ? btn('上一页', () => browse(Math.max(0, offset - pager)), 'text', 'back') : ''}
      ${list.total ? `<small>第 ${offset + 1}–${offset + list.items.length} 项，共 ${list.total} 项</small>` : ''}
      ${list.next_offset != null ? btn('下一页', () => browse(list.next_offset), 'text', 'next') : ''}</div>`
    return `<div class="deck of-library">${summary}${panel(
      '我的离线资料',
      searchBar + `<div class="list">${rows || blank}</div>` + pagination,
      `<div class="row of-list-tools">${btn(folder === undefined ? '资料分类' : folder || '未分类', () => categories(list.folders), 'text of-folder', 'file')}
           ${btn('刷新', () => browse(offset), 'text', 'sync')}</div>`,
    )}
       <small>${state.info.local ? '原件保留在课程或云盘，离线副本只存于此设备。' : '下载保存在自托管主机。请保持与主机的连接，导出后可在当前设备使用。'}</small></div>`
  }
  function categories(groups) {
    const select = (name) => {
      folder = name
      query = filter = ''
      return browse()
    }
    const row = (title, name, count = '') => `<div class="of-group">
        ${btn(title, () => select(name), 'text of-name', 'file')}<small>${count}</small>
        ${writable() && name ? btn('编辑', () => editGroup({ name, count }, groups), 'subtle') : ''}</div>`
    modal(
      '资料分类',
      `<p class="quiet">分类只在当前账号内整理资料，不移动磁盘上的文件。</p>
      <div class="list">${row('全部资料', undefined)}${row('未分类', '')}${groups.map((g) => row(g.name, g.name, g.count)).join('')}</div>
      ${writable() ? btn('新建分类', () => editGroup(null, groups), 'btn', 'add') : ''}`,
    )
  }
  function editGroup(group, groups, record) {
    const save = async () => {
      const name = $('#of-group-name').value.trim()
      if (!name) throw new Error('请填写分类名称。')
      const out = await call(
        'offline_folder',
        group ? { action: 'rename', name: group.name, new_name: name } : { action: 'create', name },
      )
      if (record) return move(record, out.folders)
      if (group && group.name === folder) folder = name
      await browse()
    }
    const erase = () =>
      modal(
        '移除空分类',
        `<p class="details">确认移除分类「${esc(group.name)}」？</p><footer>
      ${btn('取消', () => categories(groups), 'btn-outline')}
      ${btn(
        '确认移除',
        async () => {
          await call('offline_folder', { action: 'remove', name: group.name })
          folder = undefined
          await browse()
        },
        'btn danger',
      )}</footer>`,
      )
    modal(
      group ? '编辑分类' : '新建分类',
      `<label>分类名称<input id="of-group-name" maxlength="40" value="${esc(group?.name || '')}" placeholder="如：期末复习"></label>
      <footer class="wrap">${group && !group.count ? btn('移除空分类', erase, 'text of-danger') : ''}
        ${btn('返回', () => (record ? move(record, groups) : categories(groups)), 'btn-outline')}${btn('保存分类', save)}</footer>`,
    )
  }
  async function move(record, groups) {
    if (!groups) {
      const stamp = modal('移至分类', busy())
      groups = (await call('offline_files', { limit: 1 })).folders
      if (!fresh(stamp)) return
    }
    const moveTo = async (name) => {
      const v = await call('offline_mark', { offline_id: record.offline_id, folder: name })
      await changed(v)
    }
    const list = ['', ...groups.map((g) => g.name)]
      .map((v, i) =>
        line('file', v || '未分类', v === record.folder ? '当前位置' : '移至这里', () => moveTo(v), i),
      )
      .join('')
    modal(
      '移至分类',
      `<div class="list">${list}</div><footer>${btn('返回', () => details(record), 'btn-outline')}
       ${btn('新建分类', () => editGroup(null, groups, record), 'btn', 'add')}</footer>`,
    )
  }
  function addBookmark(r, page, selected, chapter) {
    clearReader()
    const title = Array.from((chapter || '第 ' + (page + 1) + ' 页').replace(/[\\/]/g, '·'))
      .slice(0, 80)
      .join('')
    const save = async () => {
      const entry = {
        offline_id: r.offline_id,
        page,
        title: $('#of-bookmark-title').value.trim(),
        excerpt: $('#of-excerpt')?.value || '',
      }
      await call('offline_bookmark', entry)
      await bookmarks(r)
    }
    modal(
      '添加书签',
      `<label>书签标题<input id="of-bookmark-title" maxlength="80" value="${esc(title)}"></label>
      ${r.kind === 'pdf' ? '' : `<label>本页摘录（可选）<textarea id="of-excerpt" maxlength="400" placeholder="选中正文后点「书签与摘录」，或粘贴本页原文。">${esc(selected)}</textarea></label>`}
      <small>${esc(r.name)} · 第 ${page + 1} 页</small>
      <footer>${btn('返回阅读', () => read(r, page), 'btn-outline')}${btn('保存书签', save)}</footer>`,
    )
  }
  async function bookmarks(r) {
    clearReader()
    const stamp = modal('书签与摘录', busy())
    const data = await call('offline_bookmarks', { offline_id: r.offline_id })
    if (!fresh(stamp)) return
    r = { ...r, bookmark_count: data.items.length }
    const remove = (b) =>
      modal(
        '移除书签',
        `<p class="details">确认移除「${esc(b.title)}」及附带摘录？保留原文和已保存的笔记。</p>
        <footer>${btn('取消', () => bookmarks(r), 'btn-outline')}${btn(
          '移除书签',
          async () => {
            await call('offline_unbookmark', {
              offline_id: r.offline_id,
              bookmark_id: b.bookmark_id,
              title: b.title,
            })
            await bookmarks(r)
          },
          'btn danger',
        )}</footer>`,
      )
    const rows = data.items
      .map(
        (b) => `<section class="of-annotation"><div class="row between wrap">
       <strong class="details">${esc(b.title)}</strong><small>第 ${b.page + 1} 页</small></div>
       ${b.excerpt ? `<p class="of-note">${esc(b.excerpt)}</p>` : ''}
       <div class="row wrap">${btn('定位到此页', () => read(r, b.page), 'text', 'book')}
        ${b.excerpt && available('save_note') ? btn('转为笔记', () => asNote(r, b), 'text', 'notes') : ''}
        ${writable() ? btn('移除', () => remove(b), 'text of-danger') : ''}</div></section>`,
      )
      .join('')
    modal(
      '书签与摘录',
      `<div class="stack">${rows || empty('还没有书签')}</div>${btn('文件详情', () => details(r), 'btn-outline', 'back')}`,
    )
  }
  function asNote(r, b) {
    const title = Array.from(b.title + ' · ' + r.name)
      .slice(0, 160)
      .join('')
    const body = b.excerpt + '\n\n摘自《' + r.name + '》第 ' + (b.page + 1) + ' 页'
    modal(
      '保存到本机笔记',
      `<label>笔记标题<input id="of-note-title" maxlength="160" value="${esc(title)}"></label>
      <label>笔记内容<textarea id="of-note-body" maxlength="50000" rows="6">${esc(body)}</textarea></label>
      <small>仅保存到当前账号的本机笔记，不同步到平台。</small>
      <footer>${btn('返回', () => bookmarks(r), 'btn-outline')}${btn('保存笔记', async () => {
        await call('save_note', {
          title: $('#of-note-title').value.trim(),
          body: $('#of-note-body').value,
          tags: ['摘录'],
        })
        modal(
          '笔记已保存',
          `<p>已加入本机笔记，保留原书签和摘录。</p><footer>${btn('书签与摘录', () => bookmarks(r), 'btn-outline')}${btn('查看笔记', () => go('notes'))}</footer>`,
        )
      })}</footer>`,
    )
  }
  async function existing() {
    const n = modal('查找已有下载', busy('正在核对应用下载目录…'))
    const data = await api('offline-existing')
    if (!fresh(n)) return
    const rows = data.items
      .map((f, i) =>
        line(
          'doc',
          f.name,
          size(f.bytes) + ' · ' + time(f.modified),
          () => {
            modal(
              '加入离线资料',
              `<h3 class="details">${esc(f.name)}</h3>
        <p class="quiet">只为所选文件建立当前账号的本机记录。请先确认这个文件属于你。</p>
        <footer>${btn('返回', existing, 'btn-outline')}${btn('核对并加入', async () => {
          const stamp = modal('加入离线资料', busy('正在校验…'))
          const result = await api('offline-existing/' + encodeURIComponent(f.candidate_id), {})
          if (fresh(stamp)) await saved(result)
        })}</footer>`,
            )
          },
          i,
        ),
      )
      .join('')
    modal(
      '查找已有下载',
      `<p class="quiet">仅检查应用专用下载目录中未登记的私有文件。点击文件可核对后加入。</p>
      <div class="list">${rows || empty('暂时没有可加入的下载')}</div>${data.truncated ? hint('这里只显示部分文件，整理已有记录后可再次查找。') : ''}`,
    )
  }

  async function saved(record) {
    folder = undefined
    query = filter = ''
    await browse()
    if (state.page === 'offline' && record.offline_id) details(record)
  }
  async function download(tool, args, savedRecord = null) {
    if (tool === 'delivery_export') {
      if (
        !state.info.local ||
        state.info.read_only ||
        !savedRecord?.device_id ||
        savedRecord.device_id !== state.info.remote?.device_id ||
        savedRecord.state !== 'received'
      )
        throw new Error('请刷新接收记录后重试。')
      return saveCopy({
        ...savedRecord.file,
        offline_id: savedRecord.delivery_id,
        device_id: savedRecord.device_id,
      })
    }
    if (
      ![
        'download',
        'drive_download',
        'assignment_file',
        'quiz_file',
        'notice_file',
        'message_download',
        'export_calendar',
        'export_agenda',
        'planner_export',
        'export_notes',
        'offline_resume',
      ].includes(tool) ||
      !available(tool)
    )
      throw new Error('此操作当前不可用。')
    const id = currentId()
    const n = modal(
      '保存到离线资料',
      busy(tool === 'offline_resume' ? '正在重新核对文件和下载进度…' : '正在下载并校验文件…'),
    )
    try {
      const record = savedRecord || (await call(tool, args, id))
      if (!fresh(n) || currentId() !== id) return
      if (!record.offline_id) {
        ctx.showResult('下载结果', record)
        return
      }
      details(
        record,
        record.resumed_bytes
          ? '已从 ' + size(record.resumed_bytes) + ' 处继续下载，校验完成。'
          : '已保存到离线资料。',
      )
    } catch (e) {
      if (!fresh(n)) return
      modal(
        '下载未完成',
        hint(e.message, 'error') +
          `<div class="row wrap">
        ${btn(
          '查看离线资料',
          () => {
            filter = ''
            query = ''
            return browse()
          },
          'btn-outline',
          'offline',
        )}
        ${btn('关闭', close, 'subtle')}</div>`,
      )
    }
  }

  function details(record, message = '') {
    clearReader()
    const valid = record.state === 'ready',
      write = writable()
    const action = (name, fn, style = 'btn-outline', key = '') => btn(name, fn, style, key)
    const canRead =
      valid && (['text', 'document'].includes(record.kind) || (write && ['pdf', 'image'].includes(record.kind)))
    const options = []
    if (canRead)
      options.push(
        action(
          record.kind === 'image' ? '预览图片' : record.page ? '继续阅读' : '阅读',
          () => read(record),
          'btn',
          'book',
        ),
      )
    if (record.bookmark_count)
      options.push(
        action('书签与摘录 · ' + record.bookmark_count, () => bookmarks(record), 'btn-outline', 'book'),
      )
    if (write && valid) {
      options.push(action('导出原件', () => saveCopy(record), 'btn-outline', 'down'))
      if (record.can_stage)
        options.push(
          action(
            '复制到待交',
            async () => {
              const result = await call('offline_stage', { offline_id: record.offline_id })
              details(record, '已复制到待交文件，尚未上传。文件名为 ' + result.name)
            },
            'btn-outline',
            'inbox',
          ),
        )
    }
    if (write && record.pending) {
      const resume = (restart) => download('offline_resume', { offline_id: record.offline_id, restart })
      if (record.resumable) options.push(action('继续下载', () => resume(false), 'btn', 'down'))
      options.push(
        action('重新下载', () => {
          modal(
            '重新下载',
            `<p class="details">${esc(record.name)}</p><p>重新核对平台文件并从头下载，旧的临时进度将被替换。</p><footer>
          ${btn('返回', () => details(record), 'btn-outline')}${btn('从头下载', () => resume(true))}</footer>`,
          )
        }),
      )
    }
    if (write && valid) {
      options.push(
        action(
          record.favorite ? '取消收藏' : '收藏',
          async () => {
            const v = await call('offline_mark', { offline_id: record.offline_id, favorite: !record.favorite })
            await changed(v)
          },
          'subtle',
          'star',
        ),
        action('编辑备注', () => note(record), 'subtle', 'notes'),
        action('移至分类', () => move(record), 'subtle', 'file'),
      )
    }
    const warning =
      record.state === 'missing'
        ? '本机文件缺失或大小发生变化，无法读取。'
        : record.pending
          ? record.resumable
            ? '将先核对平台版本，再继续下载。'
            : '缺少可靠版本信息，需要重新下载。'
          : record.kind === 'file'
            ? '此格式或大小暂不支持界面预览，可导出到其他应用打开。'
            : ''
    const footer = `<div class="row between wrap">${action('离线资料', () => browse(offset), 'text', 'offline')}
       ${write ? action('移除', () => remove(record, record.state === 'missing'), 'text of-danger') : ''}</div>`
    modal(
      record.name,
      `<div class="row between wrap">${fileStatus(record)}<small>${esc(label(record))} · ${size(record.bytes)}</small></div>
      ${message ? hint(message, 'info') : ''}${warning ? hint(warning) : ''}${progress(record)}
      ${record.folder ? `<small class="details">资料分类 · ${esc(record.folder)}</small>` : ''}
      ${record.note ? `<p class="of-note">${esc(record.note)}</p>` : ''}
      ${record.page ? `<small>已读到第 ${record.page + 1} 页</small>` : ''}
      <div class="row wrap">${options.join('')}</div>
      <details class="of-hash"><summary>文件校验信息</summary><small>SHA-256${record.pending ? '（已收部分）' : ''}</small><code>${esc(record.sha256)}</code></details>${footer}`,
    )
  }

  function openFile(r) {
    details(r)
  }
  async function changed(r) {
    if (state.page === 'offline') await browse(offset)
    details(r)
  }
  function note(r) {
    modal(
      '编辑备注',
      `<label>仅此账号本机可见<textarea id="of-note" maxlength="200" rows="4">${esc(r.note)}</textarea></label>
      <footer>${btn('取消', () => details(r), 'btn-outline')}${btn('保存备注', async () => {
        const v = await call('offline_mark', { offline_id: r.offline_id, note: $('#of-note').value.trim() })
        await changed(v)
      })}</footer>`,
    )
  }
  async function remove(r, forget_only) {
    const n = modal('核对移除', busy('正在核对文件…'))
    const args = { offline_id: r.offline_id, forget_only }
    try {
      const preview = await call('offline_remove', args)
      if (!fresh(n)) return
      if (
        preview.state !== 'awaiting_confirmation' ||
        preview.file.offline_id !== r.offline_id ||
        preview.file.sha256 !== r.sha256
      ) {
        throw new Error('记录已变化，请重新查看。')
      }
      const confirm = async () => {
        const removed = await call('offline_remove', { ...args, confirmation: preview.confirmation })
        if (!removed.removed) throw new Error('未能核对移除结果。')
        await browse(offset)
        toast(removed.deleted_file ? '已删除本机副本' : '已移除记录，原文件未改动')
      }
      modal(
        '核对移除',
        `<h3 class="details">${esc(preview.file.name)}</h3>
        <small>${size(preview.file.bytes)} · ${esc(label(r))}</small>
        ${hint(preview.instruction)}
        ${!forget_only && !r.pending ? btn('只移除记录，保留文件', () => remove(r, true), 'text') : ''}
        <footer>${btn('取消', () => details(r), 'btn-outline')}
        ${btn(forget_only ? '确认移除记录' : '确认删除副本', confirm, 'btn danger')}</footer>`,
      )
    } catch (e) {
      if (!fresh(n)) return
      modal(
        '无法移除',
        hint(e.message, 'error') +
          `<div class="row wrap">${btn('刷新资料', () => browse(offset), 'btn-outline')}
        ${!forget_only ? btn('只移除记录', () => remove(r, true), 'text') : ''}</div>`,
      )
    }
  }

  async function response(r, preview = false) {
    const res = await api(
      (r.device_id ? 'delivery/file/' : 'offline/') +
        encodeURIComponent(r.offline_id) +
        (preview ? '/preview' : ''),
      null,
      r.device_id ? { 'X-Axxt-Target': r.device_id } : {},
      'response',
    )
    const mime = res.headers.get('content-type') || ''
    if (mime.startsWith('application/json')) {
      const failure = await res.json()
      throw new Error(failure.error?.message || '无法打开文件。')
    }
    const image = preview && r.kind === 'image'
    if (
      mime !== (image ? 'image/png' : 'application/octet-stream') ||
      res.headers.get('x-axxt-sha256') !== r.sha256 ||
      (!image && Number(res.headers.get('content-length')) !== r.bytes)
    ) {
      await res.body?.cancel()
      throw new Error('文件校验信息已变化，请刷新后重试。')
    }
    return res
  }
  async function saveCopy(r) {
    const request = {
      offline_id: r.offline_id,
      account_id: currentId(),
      ...(r.device_id ? { device_id: r.device_id } : {}),
      name: r.name,
      sha256: r.sha256,
      bytes: r.bytes,
    }
    const apple = window.webkit?.messageHandlers?.axxtOfflineExport
    if (apple) {
      if (await apple.postMessage(request)) toast('文件已导出')
      return
    }
    if (state.info.os === 'android' && state.info.embedded && navigator.userAgent.includes('AgentXuexitong/')) {
      if (window.prompt('axxt:offline:export', JSON.stringify(request)) !== 'started')
        throw new Error('无法打开系统文件选择器。请完成上一次导出后重试。')
      return
    }
    if (r.bytes > 32 * 1048576 && typeof window.showSaveFilePicker === 'function') {
      try {
        const handle = await window.showSaveFilePicker({ suggestedName: r.name })
        const res = await response(r)
        await res.body.pipeTo(await handle.createWritable())
        toast('文件已导出')
      } catch (e) {
        if (e.name !== 'AbortError') throw e
      }
      return
    }
    const blob = await (await response(r)).blob()
    if (blob.size !== r.bytes) throw new Error('文件传输未完成，请重试。')
    const link = document.createElement('a')
    const url = URL.createObjectURL(blob)
    link.href = url
    link.download = r.name
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 30000)
  }
  async function read(r, at = r.page || 0) {
    clearReader()
    const n = modal(r.name, busy('正在核对本机文件…'))
    const back = () => details(r)
    try {
      if (r.kind === 'image') {
        const blob = await (await response(r, true)).blob()
        if (!fresh(n)) return
        const url = URL.createObjectURL(blob)
        dispose = () => URL.revokeObjectURL(url)
        sheet.classList.add('of-wide')
        sheet.querySelector('.body').innerHTML =
          `<img class="of-picture" src="${esc(url)}" alt="${esc(r.name)}">${btn('文件详情', back, 'text', 'back')}`
        return
      }
      let total = 0,
        page = at,
        pdf = null,
        task = null,
        paint = null,
        zoom = 1
      dispose = () => {
        paint?.cancel()
        task?.destroy().catch(() => {})
      }
      if (r.kind === 'pdf') {
        const bytes = await (await response(r, true)).arrayBuffer()
        if (!fresh(n)) return
        const lib = await import('/vendor/pdfjs/pdf.min.mjs')
        if (!fresh(n)) return
        lib.GlobalWorkerOptions.workerSrc = '/vendor/pdfjs/pdf.worker.min.mjs'
        task = lib.getDocument({
          data: new Uint8Array(bytes),
          disableRange: true,
          disableStream: true,
          disableAutoFetch: true,
          useWorkerFetch: false,
          enableXfa: false,
          disableWorkerRendering: true,
          useWasm: false,
          maxImageSize: 16000000,
          canvasMaxAreaInBytes: 64000000,
          stopAtErrors: true,
          verbosity: lib.VerbosityLevel.ERRORS,
        })
        pdf = await task.promise
        total = pdf.numPages
        if (!Number.isInteger(total) || total < 1 || total > 100000) throw new Error('页数超出预览范围。')
        if (page >= total) page = 0
      }
      let rendering = false
      async function show(value) {
        if (rendering || !fresh(n)) return
        rendering = true
        try {
          let data
          if (!pdf) {
            data = await call('offline_read', { offline_id: r.offline_id, page: value })
            if (data.sha256 !== r.sha256 || data.state !== 'ready' || typeof data.text !== 'string')
              throw new Error('文件已变化，请刷新后再试。')
            total = data.pages
          }
          if (!fresh(n)) return
          page = value
          sheet.classList.add('of-wide')
          const mark = async () => {
            r = await call('offline_mark', { offline_id: r.offline_id, page })
            const msg = $('#of-position')
            if (msg) msg.textContent = '已记到第 ' + (page + 1) + ' 页'
          }
          const jump = async () => {
            const target = Number($('#of-page').value)
            if (!Number.isInteger(target) || target < 1 || target > total) throw new Error('请填写有效页码。')
            await show(target - 1)
          }
          const adjust = async (delta) => {
            zoom = Math.min(2, Math.max(0.75, zoom + delta))
            await show(page)
          }
          let selected = ''
          function capture() {
            const s = window.getSelection()
            if (s?.rangeCount && sheet.querySelector('.of-text')?.contains(s.anchorNode))
              selected = s.toString().trim().slice(0, 400)
          }
          const bookmark = () => {
            capture()
            addBookmark(r, page, selected, data?.chapter)
          }
          const contents = data?.outline?.length
            ? `<div class="of-outline">
            <label>阅读目录<select id="of-outline">${data.outline.map((c, i) => `<option value="${Number(c.page)}" ${c.page <= page && (!data.outline[i + 1] || data.outline[i + 1].page > page) ? 'selected' : ''}>${esc(c.title)} · 第 ${Number(c.page) + 1} 页</option>`).join('')}</select></label>
            <small>纯文本重排，图表与排版请查看原件。${data.omitted_sections ? '已略过 ' + data.omitted_sections + ' 个无正文、隐藏或非阅读顺序中的部分。' : ''}</small></div>`
            : ''
          sheet.querySelector('.body').innerHTML = `<div class="of-reader">
            <div class="row wrap between">${btn('文件详情', back, 'text', 'back')}
              <div class="row wrap">${pdf ? btn('缩小', () => adjust(-0.25), 'text') + btn('放大', () => adjust(0.25), 'text') : ''}
              ${writable() ? btn(pdf ? '加书签' : '书签与摘录', bookmark, 'text of-save-mark') + btn('记住进度', mark, 'text', 'star') : ''}</div></div>
            ${contents}<div class="of-paper">${pdf ? '<canvas class="of-canvas" aria-label="PDF 页面"></canvas>' : `<article class="of-text">${esc(data.text)}</article>`}</div>
            <div class="row wrap between of-controls">
              ${page > 0 ? btn('上一页', () => show(page - 1), 'text', 'back') : '<span></span>'}
              <span class="row"><input aria-label="阅读页码" id="of-page" type="number" min="1" max="${total}" value="${page + 1}"><span>/ ${total}</span>${btn('跳转', jump, 'text')}</span>
              ${page + 1 < total ? btn('下一页', () => show(page + 1), 'text', 'next') : '<span></span>'}
            </div>${!pdf && data?.text ? ctx.shareAction?.({ kind: 'offline', offline_id: r.offline_id, page }, '摘录与引用') || '' : ''}
            <small id="of-position" role="status"></small></div>`
          sheet.scrollTop = 0
          sheet.querySelector('.of-save-mark')?.addEventListener('pointerdown', capture)
          $('#of-outline')?.addEventListener('change', (e) => show(Number(e.target.value)).catch(ctx.explain))
          if (pdf) {
            const p = await pdf.getPage(page + 1)
            if (!fresh(n)) return
            const canvas = sheet.querySelector('canvas.of-canvas')
            const dims = p.getViewport({ scale: 1 })
            if (!Number.isFinite(dims.width * dims.height) || dims.width <= 0 || dims.height <= 0)
              throw new Error('文档页面尺寸不可用。')
            const scale = Math.min(
              (2100 * zoom) / dims.width,
              3500 / dims.height,
              Math.sqrt(7200000 / dims.width / dims.height),
            )
            const viewport = p.getViewport({ scale })
            canvas.width = Math.max(1, Math.floor(viewport.width))
            canvas.height = Math.max(1, Math.floor(viewport.height))
            canvas.dataset.zoom = String(zoom)
            paint = p.render({ canvasContext: canvas.getContext('2d'), viewport, annotationMode: 0 })
            await paint.promise
            paint = null
            p.cleanup()
          }
        } finally {
          rendering = false
        }
      }
      await show(page)
    } catch (e) {
      if (!fresh(n)) return
      clearReader()
      const reason =
        r.kind === 'pdf' ? 'PDF 无法安全预览。部分加密文件、字体或图像编码需要其他阅读器。' : e.message
      modal(
        '无法预览',
        hint(reason, 'error') +
          `<div class="row wrap">${btn('文件详情', back, 'btn-outline', 'back')}
        ${writable() ? btn('导出原件', () => saveCopy(r), 'btn', 'down') : ''}</div>`,
      )
    }
  }
  async function openById(offline_id) {
    const id = currentId()
    const stamp = modal('离线资料', busy('正在核对本机记录…'))
    const record = await call('offline_read', { offline_id }, id)
    if (fresh(stamp) && id === currentId() && record.offline_id === offline_id) details(record)
  }
  return { page, download, openById }
}
