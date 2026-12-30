// All names and paths come from the selected account. The service re-fetches every
// target and consumes the preview only once. Never make a link request on page load.
export function createCloudUI(ctx) {
  const {
    $,
    app,
    sheet,
    state,
    esc,
    act,
    btn,
    line,
    hint,
    empty,
    badge,
    pill,
    busy,
    icon,
    modal,
    close,
    toast,
    call,
    available,
    go,
    currentId,
    pick,
  } = ctx
  let nextView
  const operations = {
    mkdir: '新建文件夹',
    upload: '上传到云盘',
    rename: '重命名',
    move: '移动',
    trash: '移入回收站',
    restore: '还原',
    purge: '永久删除',
    pin: '更新置顶',
    share: '公开分享一天',
  }
  const dangerous = (op) => ['trash', 'purge', 'share'].includes(op)
  const can = (op) => available('prepare_drive_' + op)
  const current = (v) => state.page === 'cloud' && currentId() === v.owner
  const active = (v, dialog) => current(v) && state.dialog === dialog
  const request = (v, name, args = {}) => {
    if (!current(v)) throw new Error('账号已切换，请重新打开云盘。')
    return call(name, args, v.owner)
  }
  const open = (v, patch = {}) => {
    if (!current(v)) return
    nextView = { ...v, ...patch }
    return go('cloud')
  }
  const folder = (v, address = '') => open(v, { folder: address, trash: false, query: '' })
  const identity = (v) => esc(state.info.status?.data?.account_name || v.owner)
  const size = (value) =>
    value >= 1048576
      ? (value / 1048576).toFixed(1) + ' MiB'
      : value >= 1024
        ? (value / 1024).toFixed(1) + ' KiB'
        : value + ' B'
  const date = (stamp) => {
    if (!stamp) return ''
    const value = Number(stamp)
    const d = new Date(value < 1e12 ? value * 1000 : value)
    if (!Number.isFinite(d.getTime())) return ''
    return d.toLocaleDateString('zh-CN', {
      timeZone: 'Asia/Shanghai',
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    })
  }
  const details = (row) =>
    [row.kind === 'folder' ? '文件夹' : row.size, date(row.deleted || row.modified)]
      .filter(Boolean)
      .join(' · ')
  const subject = (row, extra = {}) => ({
    file_id: row.id,
    revision: row.revision,
    ...(row.folder ? { folder: row.folder } : {}),
    ...extra,
  })
  function trail(crumbs, choose) {
    return (
      '<div class="cloud-trail">' +
      crumbs
        .map(
          (c, i) =>
            (i ? icon('next') : '') +
            (i === crumbs.length - 1
              ? '<strong>' + esc(c.name) + '</strong>'
              : btn(c.name, () => choose(c.folder), 'text')),
        )
        .join('') +
      '</div>'
    )
  }

  async function dialog(v, title, fn) {
    const n = modal(title, busy())
    try {
      const data = await fn()
      if (active(v, n)) return data
    } catch (error) {
      if (active(v, n)) {
        const stateChanged = error.code === 'STALE' || error.code === 'DRIVE_CHANGED'
        const uncertain = error.code === 'UNCERTAIN' || error.code === 'CHECK_PREVIOUS'
        modal(
          uncertain ? '请先核实云盘记录' : title,
          hint(error.message, 'error') +
            (stateChanged ? '<p class="quiet">请刷新列表，确认最新的名称和目录后再操作。</p>' : '') +
            (uncertain ? '<p class="quiet">请先核实实际文件或分享状态，避免重复操作。</p>' : '') +
            '<footer>' +
            btn('刷新列表', () => open(v), 'btn-outline', 'sync') +
            '</footer>',
        )
      }
    }
  }
  async function prepare(v, op, args) {
    const title = operations[op]
    const p = await dialog(v, '核对' + title, () => request(v, 'prepare_drive_' + op, args))
    if (!p) return
    if (p.state !== 'preview' || p.account_id !== v.owner) throw new Error('账号或预览发生变化。')
    const fields = p.preview
    const confirmation = op === 'pin' ? (args.pinned ? '置顶' : '取消置顶') : title
    modal(
      '核对' + confirmation,
      '<div class="cloud-verify">' +
        badge('person', 0) +
        '<div class="grow"><strong>' +
        esc([...new Set([p.account_name, p.account].filter(Boolean))].join(' · ')) +
        '</strong>' +
        '<small>预览在 ' +
        esc(p.valid_seconds) +
        ' 秒内有效</small></div></div>' +
        '<p class="details">' +
        esc(fields.message) +
        '</p>' +
        (fields.sha256
          ? '<details class="cloud-hash"><summary>查看文件校验值</summary><small>SHA-256</small><code>' +
            esc(fields.sha256) +
            '</code></details>'
          : '') +
        (fields.file_id ? '<small>项目编号 ' + esc(fields.file_id) + '</small>' : '') +
        '<footer class="cloud-footer">' +
        btn(
          '取消预览',
          async () => {
            const data = await dialog(v, '取消预览', () => request(v, 'cancel', { ticket: p.ticket }))
            if (data) {
              close()
              toast('已取消，未修改云盘')
            }
          },
          'btn-outline',
        ) +
        btn(
          '确认' + confirmation,
          async () => {
            const result = await dialog(v, confirmation, () =>
              request(v, 'confirm', { ticket: p.ticket, target: p.target }),
            )
            if (!result) return
            if (result.state !== 'verified' || result.account_id !== v.owner) {
              modal('请先核实云盘记录', hint('未能核对结果，请勿重复执行。', 'error'))
              return
            }
            const after =
              op === 'move' || op === 'restore'
                ? { folder: args.destination || fields.destination_id, query: '', trash: false }
                : {}
            await open(v, after)
            if (!current(v)) return
            if (op === 'share' && result.share_link) {
              modal(
                '已生成一天期公开链接',
                hint(
                  state.info.demo
                    ? '这是本机模拟链接，不能用于访问或转发。'
                    : '任何获得该链接的人都能访问。未自动发送给他人。',
                ) +
                  '<p class="details">' +
                  esc(fields.name) +
                  '</p>' +
                  '<label class="stack tight">分享链接<input class="cloud-url" readonly value="' +
                  esc(result.share_link) +
                  '"></label>' +
                  '<small>到期时间（北京时间） ' +
                  esc(
                    new Date(Number(result.expires_at_ms)).toLocaleString('zh-CN', {
                      timeZone: 'Asia/Shanghai',
                    }),
                  ) +
                  '</small>' +
                  '<footer>' +
                  btn('完成', close) +
                  '</footer>',
              )
            } else {
              toast(confirmation + ' · 已核实')
            }
          },
          dangerous(op) ? 'btn danger' : 'btn',
        ) +
        '</footer>',
    )
  }
  function edit(v, op, row) {
    const serious = op === 'share' || op === 'purge'
    const text = op === 'mkdir' ? '文件夹名称' : op === 'rename' ? '新名称' : '完整文件名'
    const message =
      op === 'share'
        ? '将创建公开链接，一天内任何持链接者都可访问。请确认你有权公开该文件。'
        : op === 'purge'
          ? '文件将被永久删除，无法从回收站还原。'
          : ''
    const value = op === 'rename' ? row.name : ''
    modal(
      operations[op],
      (message ? hint(message, op === 'purge' ? 'error' : '') : '') +
        (serious ? '<p class="details">为确认操作，请输入「' + esc(row.name) + '」。</p>' : '') +
        '<label class="stack tight">' +
        text +
        '<input id="cloud-name" autocomplete="off" maxlength="210" value="' +
        esc(value) +
        '"></label>' +
        '<footer>' +
        btn('取消', close, 'btn-outline') +
        btn(
          '预览' + operations[op],
          () => {
            const name = sheet.querySelector('#cloud-name').value
            if (!name.trim() || name !== name.trim()) throw new Error('请填写名称，不要添加首尾空格。')
            if (serious && name !== row.name) throw new Error('请输入完整文件名及扩展名。')
            return prepare(
              v,
              op,
              op === 'mkdir'
                ? { folder: v.folder, name }
                : subject(row, serious ? { confirm_name: name } : { new_name: name }),
            )
          },
          serious ? 'btn danger' : 'btn',
        ) +
        '</footer>',
    )
    const field = sheet.querySelector('#cloud-name')
    field.focus()
    if (value) field.select()
  }
  async function move(v, row, dest = '') {
    const listing = await dialog(v, '选择目标文件夹', () => request(v, 'drive', { folder: dest }))
    if (!listing) return
    const folders = listing.items.filter((f) => f.open_folder && !f.restricted && f.id !== row.id)
    const same = row.parent === listing.folder
    modal(
      '选择目标文件夹',
      '<p class="details">移动「' +
        esc(row.name) +
        '」</p>' +
        trail(listing.breadcrumbs, (address) => move(v, row, address)) +
        '<div class="list">' +
        (folders
          .map((f) => line('file', f.name, '打开文件夹', () => move(v, row, f.open_folder), 2))
          .join('') || empty('这里没有其他可选的文件夹')) +
        '</div>' +
        (!listing.complete
          ? hint('目录未读完，不能移入此处。')
          : same
            ? hint('这里是原目录，请选择其他位置。', 'info')
            : '') +
        '<footer>' +
        btn('取消', close, 'btn-outline') +
        (!same && listing.complete && !listing.restricted
          ? btn('移到这里', () => prepare(v, 'move', subject(row, { destination: listing.path })))
          : '') +
        '</footer>',
    )
  }
  async function upload(v, offset = 0) {
    const inbox = await dialog(v, '选择文件', () => request(v, 'inbox', { offset, limit: 30 }))
    if (!inbox) return
    const choose = (file) => prepare(v, 'upload', { folder: v.folder, file })
    modal(
      '上传到云盘',
      '<p class="details">上传位置 · ' +
        esc(v.directory) +
        '</p>' +
        btn(
          '从设备选择',
          () =>
            pick(async (file) => {
              if (!current(v)) return
              const item = await dialog(v, '暂存到当前账号', () => ctx.stage(file))
              if (item) return choose(item.name)
            }),
          'btn-outline',
          'upload',
        ) +
        '<small>从设备选择的文件会先暂存到当前账号。每份最多 50 MiB，取消上传仍保留待交副本。</small>' +
        '<h3>待交文件</h3><div class="list">' +
        (inbox.files.map((f, i) => line('doc', f.name, size(f.bytes), () => choose(f.name), i)).join('') ||
          empty('没有待交文件')) +
        '</div><div class="row between wrap">' +
        (offset > 0 ? btn('上一批', () => upload(v, Math.max(0, offset - 30)), 'text', 'back') : '') +
        (inbox.next_offset == null ? '' : btn('下一批', () => upload(v, inbox.next_offset), 'text', 'next')) +
        '</div>',
    )
  }
  async function stage(v, row) {
    const data = await dialog(v, '存为待交文件', () => request(v, 'drive_stage', subject(row)))
    if (!data) return
    modal(
      '已存为待交文件',
      '<p class="details">' +
        esc(data.name) +
        '</p>' +
        '<small>' +
        esc(size(data.bytes)) +
        ' · 仅保存到当前账号，未提交作业。</small>' +
        '<footer>' +
        btn('完成', close, 'btn-outline') +
        btn('查看待交文件', () => go('file')) +
        '</footer>',
    )
  }
  async function quota(v) {
    const values = await dialog(v, '云盘容量', () => request(v, 'drive_quota'))
    if (!values) return
    modal(
      '云盘容量',
      '<div class="cloud-verify">' +
        badge('cloud', 0) +
        '<div class="grow"><strong>已用 ' +
        esc(values.used) +
        ' / 共 ' +
        esc(values.total) +
        '</strong><small>' +
        identity(v) +
        ' · 按平台显示单位</small></div></div><footer>' +
        btn('完成', close) +
        '</footer>',
    )
  }
  function info(v, row) {
    const options = []
    const action = (label, fn, icon = '', danger = false) =>
      options.push(btn(label, fn, danger ? 'btn-outline cloud-danger' : 'btn-outline', icon))
    if (!v.trash) {
      if (row.open_folder) action('打开文件夹', () => folder(v, row.open_folder), 'file')
      if (row.kind === 'file' && available('drive_download')) {
        action(
          '下载到离线资料',
          () => ctx.offlineDownload('drive_download', { file_id: row.id, folder: row.folder }),
          'down',
        )
      }
      if (row.can_stage && available('drive_stage')) action('存为待交文件', () => stage(v, row), 'inbox')
      if (v.query) action('打开所在目录', () => folder(v, row.folder), 'file')
      if (!row.restricted) {
        if (can('rename')) action('重命名', () => edit(v, 'rename', row))
        if (can('move')) action('移动到', () => move(v, row))
        if (can('pin') && row.pinned != null)
          action(row.pinned ? '取消置顶' : '置顶', () =>
            prepare(v, 'pin', subject(row, { pinned: !row.pinned })),
          )
        if (can('share') && row.kind === 'file' && !row.shared)
          action('公开分享一天', () => edit(v, 'share', row))
        if (can('trash')) action('移入回收站', () => prepare(v, 'trash', subject(row)), '', true)
      }
    } else if (!row.restricted) {
      if (can('restore') && row.parent)
        action('还原到原目录', () => prepare(v, 'restore', subject(row)), 'back')
      if (can('purge') && row.kind === 'file') action('永久删除', () => edit(v, 'purge', row), '', true)
    }
    modal(
      row.name,
      '<div class="cloud-verify">' +
        badge(row.kind === 'folder' ? 'file' : 'doc', row.kind === 'folder' ? 2 : 0) +
        '<div class="grow"><p class="details">' +
        esc(v.trash ? '回收站' : row.directory) +
        '</p><small>' +
        esc(details(row)) +
        '</small></div></div>' +
        (row.restricted ? hint('此项目受限或位于共享目录，未开放云端修改。', 'info') : '') +
        (v.trash && !row.parent ? hint('平台未提供原目录，无法安全还原。') : '') +
        (v.trash && row.kind === 'folder'
          ? hint('回收站无法核对全部子项目，这里仅可还原文件夹。', 'info')
          : '') +
        (row.shared && !v.trash ? hint('此文件已分享。请在官方云盘「我的分享」管理现有链接。', 'info') : '') +
        '<div class="cloud-actions">' +
        options.join('') +
        '</div><small>项目编号 ' +
        esc(row.id) +
        '</small>',
    )
  }
  function renderRow(v, row) {
    const directory = row.kind === 'folder'
    const openRow = () =>
      directory && !v.trash && row.open_folder ? folder(v, row.open_folder) : info(v, row)
    const flags = (row.pinned ? pill('置顶') : '') + (row.shared ? pill('已分享') : '')
    const meta = [details(row), v.query ? row.directory : ''].filter(Boolean).join(' · ')
    return (
      '<div class="cloud-entry"><button type="button" class="cloud-main" data-act="' +
      act(openRow) +
      '">' +
      badge(directory ? 'file' : 'doc', directory ? 2 : 0) +
      '<span class="grow"><span class="cloud-filename">' +
      esc(row.name) +
      '</span>' +
      '<small class="cloud-meta">' +
      esc(meta) +
      '</small>' +
      (v.query ? '<small class="cloud-dir">' + esc(row.directory) + '</small>' : '') +
      '</span>' +
      flags +
      '<small class="cloud-weight">' +
      esc(directory ? '文件夹' : row.size || '—') +
      '</small>' +
      '<small class="cloud-date">' +
      esc(date(v.trash ? row.deleted : row.modified) || '—') +
      '</small>' +
      '</button>' +
      '<button type="button" class="cloud-manage" aria-label="' +
      esc('管理 ' + row.name) +
      '" data-act="' +
      act(() => info(v, row)) +
      '">' +
      '<span class="cloud-label">管理</span><span class="cloud-ellipsis" aria-hidden="true">•••</span>' +
      '</button></div>'
    )
  }
  async function page() {
    const owner = currentId()
    const v = nextView?.owner === owner ? nextView : { folder: '', query: '', trash: false, owner }
    nextView = null
    const result = await request(
      v,
      v.trash ? 'drive_trash' : v.query ? 'drive_search' : 'drive',
      v.trash ? {} : { folder: v.folder, ...(v.query ? { query: v.query } : {}) },
    )
    if (!current(v)) return ''
    if (!v.trash) {
      v.folder = result.path
      v.directory = result.directory
    }
    const canWrite = !v.trash && !v.query && !result.restricted && result.complete
    const rows = [...result.items].sort(
      (a, b) =>
        Number(!!b.pinned) - Number(!!a.pinned) || Number(b.kind === 'folder') - Number(a.kind === 'folder'),
    )
    const search = () => {
      const query = $('#cloud-query').value.trim()
      return open(v, { query, trash: false })
    }
    const toolbar =
      '<div class="cloud-toolbar"><div class="row wrap">' +
      btn('我的文件', () => folder(v), v.trash ? 'subtle' : 'btn-outline', 'cloud') +
      (available('drive_trash')
        ? btn('回收站', () => open(v, { trash: true, query: '' }), v.trash ? 'btn-outline' : 'subtle')
        : '') +
      (available('drive_quota') ? btn('查看容量', () => quota(v), 'text') : '') +
      '</div>' +
      '<div class="row wrap">' +
      (canWrite && can('mkdir') ? btn('新建文件夹', () => edit(v, 'mkdir'), 'btn-outline', 'add') : '') +
      (canWrite && can('upload') && available('inbox')
        ? btn('上传文件', () => upload(v), 'btn', 'upload')
        : '') +
      '</div></div>'
    const location = v.trash ? '<strong>回收站</strong>' : trail(result.breadcrumbs, (p) => folder(v, p))
    const filter =
      !v.trash && available('drive_search')
        ? '<div class="cloud-search"><input id="cloud-query" type="search" aria-label="搜索云盘" maxlength="120" placeholder="搜索当前目录及子目录" value="' +
          esc(v.query) +
          '">' +
          '<button type="button" id="cloud-find" class="square" aria-label="搜索" data-act="' +
          act(search) +
          '">' +
          icon('search') +
          '</button></div>'
        : ''
    const summary = v.query
      ? '搜索「' + v.query + '」 · ' + rows.length + ' 项，已查 ' + result.visited + ' 个目录'
      : v.trash
        ? '回收站内 ' + rows.length + ' 项 · 保留期限由平台决定'
        : rows.filter((f) => f.kind === 'folder').length +
          ' 个文件夹 · ' +
          rows.filter((f) => f.kind === 'file').length +
          ' 个文件'
    const notice = !result.complete
      ? hint('当前仅显示已读到的部分内容。请缩小检索范围或重新读取。')
      : result.restricted
        ? hint('当前目录为共享或受限目录，可浏览，不能修改。', 'info')
        : ''
    return (
      '<section class="panel cloud-view">' +
      toolbar +
      '<div class="cloud-location">' +
      location +
      filter +
      '</div>' +
      '<div class="cloud-caption"><small>' +
      identity(v) +
      ' · ' +
      esc(summary) +
      '</small>' +
      (v.query
        ? btn('清除搜索', () => open(v, { query: '' }), 'text', 'close')
        : btn('刷新', () => open(v), 'text', 'sync')) +
      '</div>' +
      notice +
      (rows.length
        ? '<div class="cloud-head"><small class="grow">名称</small><small class="cloud-weight">大小</small><small class="cloud-date">' +
          (v.trash ? '删除日期' : '修改日期') +
          '</small><small class="cloud-label">操作</small></div>'
        : '') +
      '<div class="cloud-list">' +
      (rows.map((r) => renderRow(v, r)).join('') ||
        empty(v.query ? '未找到匹配项目' : v.trash ? '回收站为空' : '这个文件夹还没有内容')) +
      '</div></section>'
    )
  }
  app.addEventListener('keydown', (e) => {
    if (e.target.id === 'cloud-query' && e.key === 'Enter' && !e.isComposing) {
      e.preventDefault()
      $('#cloud-find')?.click()
    }
  })
  function openFolder(folder = '') {
    nextView = { owner: currentId(), folder, query: '', trash: false }
    return go('cloud')
  }
  return { page, openFolder }
}
