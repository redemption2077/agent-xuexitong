// Local copies only. A file selection is bound to the account and view that opened it.
// Never turn user-supplied Markdown or CSV into HTML, actions or navigation.
export function createInboxUI(ctx) {
  const {
    $,
    app,
    sheet,
    state,
    esc,
    btn,
    line,
    panel,
    badge,
    hint,
    empty,
    busy,
    modal,
    close,
    toast,
    call,
    available,
    currentId,
    pick,
    stage,
    go,
    showResult,
  } = ctx
  const signed = () => state.info.status?.data?.stored_session === true
  const size = (n) =>
    n >= 1048576 ? (n / 1048576).toFixed(1) + ' MiB' : n >= 1024 ? (n / 1024).toFixed(1) + ' KiB' : n + ' B'
  const view = () => ({ owner: currentId(), seq: state.seq, query: '', serial: 0 })
  const live = (v) => v.owner === currentId() && state.page === 'file' && state.seq === v.seq
  const liveModal = (v, n) => live(v) && state.dialog === n && sheet.open
  const ref = (file) => ({ name: file.name, revision: file.revision })
  const api = (v, name, args) => {
    if (!live(v)) throw new Error('账号或页面已切换，请重新选择待交文件。')
    return call(name, args, v.owner)
  }
  const label = () => state.info.status?.data?.account_name || currentId()
  const uploadAllowed = () => !state.info.read_only && available('inbox_create_text')
  const hash = (f) =>
    '<details class="ib-digest"><summary>检查 SHA-256</summary><code>' + esc(f.sha256) + '</code></details>'
  const fileMeta = (f) =>
    '<div class="ib-summary">' +
    badge(f.kind === 'text' ? 'notes' : 'doc', f.kind === 'image' ? 1 : 0) +
    '<div class="grow"><h3 class="details">' +
    esc(f.name) +
    '</h3><small>' +
    esc(size(f.bytes)) +
    ' · ' +
    esc(label()) +
    ' · 本机副本</small></div></div>'
  async function fetchModal(v, title, request) {
    const n = modal(title, busy())
    try {
      const result = await request()
      if (liveModal(v, n)) return result
    } catch (e) {
      if (liveModal(v, n))
        modal(
          title,
          hint(e.message, 'error') +
            '<footer>' +
            btn('刷新列表', () => go('file'), 'btn-outline', 'sync') +
            '</footer>',
        )
    }
  }
  async function updated(v, message) {
    if (!live(v)) return
    await go('file')
    if (v.owner === currentId() && state.page === 'file') toast(message)
  }
  function pickFile(v, image) {
    const stamp = state.dialog
    pick(
      async (file) => {
        if (!live(v) || stamp !== state.dialog) return
        if (!file.size) throw new Error('不能添加空文件。')
        if (image && !/\.(jpe?g|png)$/i.test(file.name)) {
          const ext = file.type === 'image/jpeg' ? 'jpg' : file.type === 'image/png' ? 'png' : ''
          if (!ext || file.name.includes('.')) throw new Error('请选择 PNG 或 JPEG 图片。')
          // Some mobile document providers return a filename without an extension.
          file = new File([file], file.name + '.' + ext, { type: file.type })
        }
        const staged = await fetchModal(v, '添加文件', () => stage(file))
        if (!staged) return
        await updated(v, '已暂存 ' + staged.name)
        if (image && state.page === 'file' && currentId() === v.owner) await details(view(), staged.name)
      },
      image ? 'image' : 'file',
    )
  }
  function create(v) {
    const save = async () => {
      if (!liveModal(v, n)) return
      const name = sheet.querySelector('#ib-create-name').value
      const text = sheet.querySelector('#ib-create-body').value
      if (!/\.(txt|md)$/i.test(name)) throw new Error('文件名请包含 .txt 或 .md 扩展名。')
      if (!text) throw new Error('请输入要保存的正文。')
      const result = await api(v, 'inbox_create_text', { name, text })
      if (liveModal(v, n)) await updated(v, '已保存 ' + result.name)
    }
    const n = modal(
      '新建待交文本',
      '<label class="stack tight">文件名<input id="ib-create-name" maxlength="210" autocomplete="off" placeholder="如 读书札记.md"></label>' +
        '<label class="stack tight">正文<textarea id="ib-create-body" rows="8" spellcheck="false" placeholder="输入要保存的正文"></textarea></label>' +
        '<small id="ib-bytes">0 B / 256 KiB</small>' +
        '<p class="quiet">支持 .txt 和 .md，按 UTF-8 保存。仅保存在当前账号，不上传或提交。</p>' +
        '<footer>' +
        btn('取消', close, 'btn-outline') +
        btn('保存到待交文件', save, 'btn', 'check') +
        '</footer>',
    )
    const text = sheet.querySelector('#ib-create-body')
    const meter = sheet.querySelector('#ib-bytes')
    text.addEventListener('input', () => {
      const count = new TextEncoder().encode(text.value).length
      meter.textContent = size(count) + ' / 256 KiB' + (count > 262144 ? ' · 已超过大小限制' : '')
      meter.classList.toggle('ib-warn', count > 262144)
    })
    sheet.querySelector('#ib-create-name').focus()
  }
  function rename(v, file) {
    const n = modal(
      '重命名待交文件',
      '<label class="stack tight">新文件名<input id="ib-new-name" maxlength="210" autocomplete="off" value="' +
        esc(file.name) +
        '"></label>' +
        '<p class="quiet">请保留扩展名。引用旧名称的预览将失效，不会覆盖同名文件。</p>' +
        '<footer>' +
        btn('取消', close, 'btn-outline') +
        btn('确认改名', async () => {
          if (!liveModal(v, n)) return
          const new_name = sheet.querySelector('#ib-new-name').value
          const renamed = await api(v, 'inbox_rename', { ...ref(file), new_name })
          if (liveModal(v, n)) await updated(v, '已改名为 ' + renamed.name)
        }) +
        '</footer>',
    )
    const field = sheet.querySelector('#ib-new-name')
    field.focus()
    field.setSelectionRange(0, Math.max(0, file.name.lastIndexOf('.')))
  }
  async function remove(v, file) {
    const preview = await fetchModal(v, '核对删除', () => api(v, 'inbox_remove', ref(file)))
    if (!preview) return
    if (
      preview.state !== 'awaiting_confirmation' ||
      preview.account_id !== v.owner ||
      preview.file?.revision !== file.revision
    )
      throw new Error('文件或账号已变化，请刷新列表。')
    const decide = async (cancel) => {
      if (!liveModal(v, n)) return
      const result = await fetchModal(v, cancel ? '取消删除' : '删除待交副本', () =>
        api(v, 'inbox_remove', {
          ...ref(file),
          confirmation: preview.confirmation,
          cancel,
        }),
      )
      if (!result) return
      if (cancel) {
        close()
        toast('已取消删除')
      } else if (result.removed) {
        await updated(v, '已删除本机待交副本')
      }
    }
    const n = modal(
      '删除待交副本',
      fileMeta(preview.file) +
        hint(preview.instruction, 'error') +
        hash(file) +
        '<small>确认在 3 分钟内有效。删除后不能撤销。</small>' +
        '<footer>' +
        btn('取消', () => decide(true), 'btn-outline') +
        btn('确认删除副本', () => decide(false), 'btn danger') +
        '</footer>',
    )
  }
  async function copyOffline(v, file) {
    const record = await fetchModal(v, '复制到离线资料', () => api(v, 'inbox_to_offline', ref(file)))
    if (!record) return
    modal(
      '已复制到离线资料',
      '<strong class="details">' +
        esc(record.name) +
        '</strong>' +
        '<small>已保留待交文件。此次操作没有上传或提交。</small>' +
        '<footer>' +
        btn('完成', close, 'btn-outline') +
        btn('查看离线资料', () => go('offline')) +
        '</footer>',
    )
  }
  async function upload(v, file, folder = '') {
    const listing = await fetchModal(v, '选择云盘目录', () => api(v, 'drive', { folder }))
    if (!listing) return
    const folders = listing.items.filter((item) => item.open_folder && !item.restricted)
    const path = listing.breadcrumbs
      .map((row, i) =>
        i === listing.breadcrumbs.length - 1
          ? '<strong class="details">' + esc(row.name) + '</strong>'
          : btn(row.name, () => upload(v, file, row.folder), 'text'),
      )
      .join(' / ')
    const prepare = async () => {
      const preview = await fetchModal(v, '核对上传', () =>
        api(v, 'prepare_drive_upload', { file: file.name, folder: listing.path }),
      )
      if (!preview) return
      if (preview.account_id !== v.owner || preview.preview?.sha256 !== file.sha256) {
        if (preview.account_id === v.owner && preview.ticket)
          await api(v, 'cancel', { ticket: preview.ticket })
        throw new Error('待交文件已发生变化，请重新核对文件。')
      }
      showResult('核对上传', preview)
    }
    modal(
      '选择云盘目录',
      fileMeta(file) +
        '<div class="ib-path">' +
        path +
        '</div>' +
        '<div class="list">' +
        (folders
          .map((row) => line('file', row.name, '打开文件夹', () => upload(v, file, row.open_folder), 2))
          .join('') || empty('当前目录没有其他可选的子目录')) +
        '</div>' +
        (!listing.complete || listing.restricted ? hint('目录未读完或平台限制操作，不能上传到此处。') : '') +
        '<footer>' +
        btn('关闭', close, 'btn-outline') +
        (listing.complete && !listing.restricted ? btn('预览上传到这里', prepare) : '') +
        '</footer>',
    )
  }
  async function details(v, name, revision = '', offsets = [0]) {
    const n = modal('查看待交文件', busy())
    try {
      const file = await api(v, 'inbox_file', { name, revision })
      if (!liveModal(v, n)) return
      let content = ''
      try {
        if (file.kind === 'image' && available('inbox_image')) {
          const pixels = await api(v, 'inbox_image', ref(file))
          if (pixels.mime !== 'image/png' || !/^[a-zA-Z0-9+/]+=*$/.test(pixels.base64))
            throw new Error('图片格式无效。')
          content =
            '<img class="ib-image" alt="' +
            esc(file.name) +
            '" src="data:image/png;base64,' +
            pixels.base64 +
            '">'
        } else if (file.kind === 'text') {
          const current = offsets.at(-1)
          const page = await api(v, 'inbox_file', { ...ref(file), preview: true, offset: current })
          content =
            '<pre class="ib-text">' +
            esc(page.text) +
            '</pre>' +
            (page.redacted ? hint('预览已过滤疑似敏感字段或控制字符，原文件没有改动。', 'info') : '') +
            (page.normalized_line_endings
              ? '<small>预览统一显示换行，保留原文件中的换行格式。</small>'
              : '') +
            (offsets.length > 1 || !page.complete
              ? '<div class="row between wrap">' +
                (offsets.length > 1
                  ? btn(
                      '上一页',
                      () => details(v, file.name, file.revision, offsets.slice(0, -1)),
                      'text',
                      'back',
                    )
                  : '') +
                '<small>第 ' +
                offsets.length +
                ' 页</small>' +
                (page.complete
                  ? ''
                  : btn(
                      '下一页',
                      () => details(v, file.name, file.revision, [...offsets, page.next_offset]),
                      'text',
                      'next',
                    )) +
                '</div>'
              : '')
        }
      } catch (error) {
        if (error.code === 'INBOX_CHANGED' || error.code === 'FILE_MISSING') throw error
        content = hint(error.message, 'info')
      }
      if (!liveModal(v, n)) return
      const options = []
      if (available('inbox_rename')) options.push(btn('重命名', () => rename(v, file), 'btn-outline'))
      if (signed() && available('inbox_to_offline'))
        options.push(btn('复制到离线资料', () => copyOffline(v, file), 'btn-outline', 'offline'))
      if (signed() && available('prepare_drive_upload'))
        options.push(btn('上传到云盘', () => upload(v, file), 'btn-outline', 'cloud'))
      if (available('inbox_remove'))
        options.push(btn('删除副本', () => remove(v, file), 'btn-outline ib-warn'))
      modal(
        '待交文件详情',
        fileMeta(file) +
          content +
          hash(file) +
          (options.length ? '<div class="ib-actions">' + options.join('') + '</div>' : ''),
      )
    } catch (error) {
      if (liveModal(v, n))
        modal(
          '无法查看待交文件',
          hint(error.message, 'error') + '<footer>' + btn('刷新', () => go('file')) + '</footer>',
        )
    }
  }
  function result(v, data) {
    const rows = data.files
      .map((f, i) => line('doc', f.name, size(f.bytes), () => details(v, f.name), i))
      .join('')
    const prev =
      data.offset > 0 ? btn('上一批', () => browse(v, Math.max(0, data.offset - 100)), 'text', 'back') : ''
    const more =
      data.next_offset != null ? btn('下一批', () => browse(v, data.next_offset), 'text', 'next') : ''
    const status =
      data.files.length && data.total > data.files.length
        ? '第 ' +
          (data.offset + 1) +
          '–' +
          (data.offset + data.files.length) +
          ' 项，共 ' +
          data.total +
          ' 项'
        : data.total + ' 项'
    return (
      (data.skipped
        ? hint('有 ' + data.skipped + ' 项不是可管理的私有副本，已跳过。请在当前主机核对。')
        : '') +
      '<div class="list notice">' +
      (rows || empty(v.query ? '没有匹配文件' : '暂时没有文件')) +
      '</div>' +
      '<div class="row between wrap ib-foot">' +
      prev +
      '<small>' +
      esc(status) +
      '</small>' +
      more +
      '</div>'
    )
  }
  async function browse(v, offset = 0) {
    const serial = ++v.serial
    const data = await api(v, 'inbox', { query: v.query, offset })
    if (live(v) && serial === v.serial) $('#ib-result').innerHTML = result(v, data)
  }
  app.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.target.id === 'ib-query') {
      e.preventDefault()
      $('#ib-search')?.click()
    }
  })
  function render(data) {
    const v = view()
    const search = () => {
      v.query = $('#ib-query').value.trim()
      return browse(v)
    }
    const more = uploadAllowed()
      ? '<div class="row wrap ib-shortcuts">' +
        btn('新建文本', () => create(v), 'btn-outline', 'add') +
        btn('拍照或选图', () => pickFile(v, true), 'btn-outline', 'scan') +
        '</div>'
      : ''
    const filter = data.total
      ? '<div class="ib-filter"><input type="search" id="ib-query" maxlength="120" aria-label="搜索待交文件" placeholder="搜索待交文件">' +
        '<button type="button" id="ib-search" class="square" aria-label="搜索待交文件名" data-act="' +
        ctx.act(search) +
        '">' +
        ctx.icon('search') +
        '</button></div>'
      : ''
    return panel(
      '待交文件',
      '<div class="ib-panel">' +
        '<p class="quiet">' +
        esc(label()) +
        ' · 本机待交副本，每份最多 50 MiB。添加文件不会自动上传或提交。</p>' +
        (more || filter ? '<div class="row between wrap ib-toolbar">' + more + filter + '</div>' : '') +
        '<div id="ib-result">' +
        result(v, data) +
        '</div></div>',
      uploadAllowed() ? btn('添加文件', () => pickFile(v, false), 'btn', 'upload') : '',
    )
  }
  return { panel: render }
}
