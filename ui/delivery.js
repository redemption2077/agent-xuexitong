// Only metadata leaves the sending device before the recipient has accepted. There is
// no background polling. A refresh retrieves the server's last confirmed checkpoint.
export function createDeliveryUI(ctx) {
  const {
    state,
    call,
    api,
    btn,
    line,
    modal,
    panel,
    esc,
    pill,
    busy,
    close,
    toast,
    refresh,
    pick,
    fileHeader,
    available,
    currentId,
    hint,
    empty,
    go,
    sheet,
    offlineDownload,
  } = ctx
  const sizes = (n) =>
    n >= 1048576 ? (n / 1048576).toFixed(1) + ' MiB' : n >= 1024 ? Math.ceil(n / 1024) + ' KiB' : n + ' B'
  const compatible = (r) =>
    r.bytes > 0 &&
    r.bytes <= 32 * 1048576 &&
    new TextEncoder().encode(r.name).length <= 190 &&
    /\.(epub|md|txt|pdf|docx?|pptx?|xlsx?|csv|ics|png|jpe?g)$/i.test(r.name)
  const fresh = (n) => n === state.dialog && sheet.open
  const time = (n) =>
    new Date(n * 1000).toLocaleString('zh-CN', {
      month: 'numeric',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    })
  const hostLabel = (peer) =>
    esc(peer.url) + ' · 主机账号 ' + esc(peer.account_id === 'primary' ? '主账号' : peer.account_id)
  const active = (r) => ['waiting', 'accepted'].includes(r.state)
  const format = (r) => `<div class="dl-label"><h3>${esc(r.name)}</h3><small>${sizes(r.bytes)}</small>
      <details><summary>SHA-256 校验值</summary><code>${esc(r.sha256)}</code></details></div>`
  const badges = {
    waiting: '待同意',
    accepted: '已同意',
    received: '已接收',
    declined: '已拒绝',
    cancelled: '已取消',
    expired: '已过期',
  }
  const row = (r, title, action, i) =>
    line(
      active(r) ? 'sync' : 'doc',
      r.file.name,
      title + ' · ' + sizes(r.file.bytes),
      action,
      i,
      pill(
        r.state === 'accepted' && r.offset ? '传输中' : badges[r.state] || '待核对',
        r.state === 'received' ? 'good' : '',
      ),
    )
  const refreshButton = () => btn('刷新交接', refresh, 'text', 'sync')
  let selected = null
  async function update(message) {
    close()
    await refresh()
    toast(message)
  }
  function choice(title, body, action, label, danger = false) {
    modal(
      title,
      body +
        `<footer class="wrap">${btn('取消', close, 'btn-outline')}${btn(label, action, danger ? 'btn danger' : 'btn')}</footer>`,
    )
  }
  async function run(label, fn) {
    const n = modal(label, busy('正在核对文件与连接…'))
    try {
      const msg = await fn()
      if (fresh(n)) await update(msg)
    } catch (e) {
      if (fresh(n))
        modal(
          '请核对交接结果',
          hint(e.message, 'error') +
            '<p>先刷新两端的记录。仍显示传输中时可继续，同一文件无需重新发出邀请。</p>' +
            refreshButton(),
        )
    }
  }
  function progress(r, position = r.offset) {
    return active(r)
      ? `<small>有效至 ${esc(time(r.expires))}</small>` +
          (position
            ? `<div class="dl-progress"><progress value="${Number(position)}" max="${Number(r.file.bytes)}"></progress>
        <small>已传输 ${sizes(position)} / ${sizes(r.file.bytes)}，以接收回执为准。</small></div>`
            : '')
      : ''
  }
  async function host() {
    if (!state.info?.status?.data?.stored_session || !available('delivery_offer')) return ''
    try {
      const devices = (await call('devices')).items
      if (!devices.length) return ''
      const list = (await call('delivery_status')).items
      const names = new Map(devices.map((d) => [d.id, d.name]))
      const rows = list
        .map((r, i) =>
          row(
            r,
            (r.direction === 'to_phone' ? '发送到 ' : '来自 ') + (names.get(r.device_id) || '配对设备'),
            () => manageHost(r, names.get(r.device_id)),
            i,
          ),
        )
        .join('')
      const choose = () =>
        modal(
          '选择接收设备',
          `<div class="list">${devices.map((d, i) => line('phone', d.name, '已配对 · ' + d.id.slice(0, 8), () => chooseFile(d), i)).join('')}</div>`,
        )
      return panel(
        '双向文件交接',
        `<div class="stack dl-panel"><p class="quiet">把离线资料交给自己的手机或平板，或接收设备主动发来的书和文档。双方确认后才会传输原件。</p>
       <div class="row wrap">${btn('发送离线资料', choose, 'btn', 'upload')}<small>每份最多 32 MiB</small></div>
       <div class="list dl-list">${rows || empty('还没有交接记录')}</div></div>`,
        refreshButton(),
      )
    } catch (e) {
      return panel('文件交接', hint(e.message, 'error'), refreshButton())
    }
  }
  async function chooseFile(device, offset = 0) {
    const n = modal('选择离线资料', busy())
    const data = await call('offline_files', { filter: 'ready', offset, limit: 40 })
    if (!fresh(n)) return
    const rows = data.items
      .filter(compatible)
      .map((file, i) => line('doc', file.name, sizes(file.bytes), () => offer(file, device), i))
      .join('')
    modal(
      '选择离线资料',
      `<p class="details">接收设备 · ${esc(device.name)}</p>
      <p class="quiet">仅显示已完成的电子书、文档、课件、表格和图片，最多 32 MiB。</p>
      <div class="list dl-list">${rows || empty('这一页没有合适的文件')}</div>
      <div class="row between wrap">
       ${offset ? btn('上一页', () => chooseFile(device, offset - 40), 'text', 'back') : ''}
       ${btn('查看离线资料', () => go('offline'), 'text', 'file')}
       ${data.next_offset != null ? btn('下一页', () => chooseFile(device, data.next_offset), 'text', 'next') : ''}</div>`,
    )
  }
  async function offer(file, device) {
    const n = modal('核对发送邀请', busy('正在校验文件…'))
    const args = { device_id: device.id, offline_id: file.offline_id }
    const p = await call('delivery_offer', args)
    if (!fresh(n)) return
    if (!p.confirmation || p.device.id !== device.id || p.delivery.file.sha256 !== file.sha256)
      throw new Error('文件或设备已变化，请刷新资料。')
    choice(
      '核对发送邀请',
      `<p class="details">接收设备 · ${esc(p.device.name)} · ${esc(p.device.id.slice(0, 8))}</p>
      ${format(p.delivery.file)}${hint('先发送文件名、大小和校验值。对方在 15 分钟内同意后才可取回原件。', 'info')}`,
      () =>
        run('发送邀请', async () => {
          await call('delivery_offer', { ...args, confirmation: p.confirmation })
          return '邀请已发出，请在接收设备上刷新交接。'
        }),
      '确认发出邀请',
    )
  }
  function manageHost(r, peer) {
    const inbound = r.direction === 'to_host'
    const content = `<p class="details">${inbound ? '来自' : '发送到'} · ${esc(peer)}</p>${format(r.file)}
      ${progress(r)}${pill(badges[r.state] || '待核对')}`
    const decide = (decision, title) =>
      btn(
        title,
        () =>
          choice(
            title,
            content +
              (decision === 'accept'
                ? hint('设备再次确认发送后，原件将进入本机当前账号的离线资料，不会上传到学习通。', 'info')
                : ''),
            () =>
              run(title, async () => {
                await call('delivery_decide', { delivery_id: r.delivery_id, sha256: r.file.sha256, decision })
                return decision === 'accept' ? '已同意，请在设备上刷新后确认发送。' : '交接已停止'
              }),
            '确认' + title,
            decision !== 'accept',
          ),
        decision === 'accept' ? 'btn' : 'btn-outline',
      )
    let actions = ''
    if (active(r))
      actions = inbound
        ? decide('decline', '拒绝接收') + (r.state === 'waiting' ? decide('accept', '同意接收') : '')
        : decide('cancel', '取消邀请')
    if (r.saved_name)
      actions =
        `<p class="details">已保存 · ${esc(r.saved_name)}</p>` +
        btn('打开离线资料', () => go('offline'), 'btn', 'offline')
    modal('交接详情', content + `<div class="row wrap">${actions}${refreshButton()}</div>`)
  }

  function request(peer, path, data = {}, extra = {}) {
    if (peer.device_id !== state.info.remote?.device_id || state.info.read_only || !state.info.local)
      throw new Error('设备连接已变化，请刷新。')
    return api('delivery/' + path, data, { 'X-Axxt-Target': peer.device_id, ...extra })
  }
  async function phone() {
    const peer = state.info?.remote
    if (!peer || !state.info.local || state.info.read_only) return ''
    try {
      const data = await request(peer, 'list')
      const receipts = new Map(data.receipts.map((r) => [r.delivery_id, r]))
      const ready = data.receipts.filter((r) => r.state === 'received')
      const rows = data.items
        .filter((r) => !(receipts.get(r.delivery_id)?.state === 'received' && r.state === 'received'))
        .map((r, i) =>
          row(
            r,
            r.direction === 'to_host' ? '发送到主机' : '主机发来',
            () => managePhone(peer, r, receipts.get(r.delivery_id)),
            i,
          ),
        )
        .join('')
      const files = ready
        .map((r, i) =>
          line(
            'book',
            r.file.name,
            '临时接收 · ' + sizes(r.file.bytes) + ' · ' + time(r.keep_until) + ' 前保留',
            () => receipt(peer, r),
            i,
          ),
        )
        .join('')
      if (
        selected &&
        (selected.target !== peer.device_id ||
          currentId() !== selected.account ||
          (data.online && !data.items.some((r) => r.delivery_id === selected.id && active(r))))
      )
        selected = null
      return panel(
        '传书与文件',
        `<div class="stack dl-panel">
        ${
          data.online
            ? `<p class="quiet">先发送文件信息，主机同意后再由你确认发送。请保持两端应用开启。</p>
          <div class="row wrap">${btn('向主机发送文件', () => pick((f) => selectedFile(peer, f)), 'btn', 'upload')}</div>`
            : hint('暂时无法查询交接。请核对连接、主机账号与双方版本，再刷新。已收到的临时副本仍可导出。')
        }
        ${files ? `<div><h3>接收区</h3><div class="list dl-list">${files}</div></div>` : ''}
        <div class="list dl-list">${rows || (!files ? empty('暂无交接记录') : '')}</div></div>`,
        refreshButton(),
      )
    } catch (e) {
      return panel('传书与文件', hint(e.message, 'error'), refreshButton())
    }
  }
  async function selectedFile(peer, file, existing = null) {
    if (!compatible({ name: file.name, bytes: file.size }))
      throw new Error('请选择不超过 32 MiB 的电子书、文档、课件、表格或图片。')
    const n = modal('核对文件', busy('仅在本机检查文件…'))
    const meta = await request(peer, 'inspect', file, fileHeader(file.name))
    if (!fresh(n)) return
    if (existing) {
      const orig = existing.file
      if (meta.sha256 !== orig.sha256 || meta.name !== orig.name || meta.bytes !== orig.bytes)
        throw new Error('文件已改变，请重新选择已核对的原文件。')
      return send(peer, existing, file)
    }
    choice(
      '向主机发出邀请',
      `<p class="details">目标主机 · ${hostLabel(peer)}</p>${format(meta)}
      ${hint('确认后只向主机发送文件名、大小和校验值。收到同意后，请再次确认发送原件。', 'info')}`,
      () =>
        run('发出邀请', async () => {
          const offer = await request(peer, 'propose', meta)
          if (offer.state === 'received') return '主机已收到相同文件，无需再次发送。'
          selected = { file, target: peer.device_id, account: currentId(), id: offer.delivery_id }
          return '邀请已发出，请在主机同意后刷新。'
        }),
      '发出邀请',
    )
  }
  function send(peer, r, file) {
    choice(
      '确认发送原件',
      `<p class="details">目标主机 · ${hostLabel(peer)}</p>${format(r.file)}${progress(r)}
      ${hint('文件将保存到已配对主机的离线资料，不提交到学习通。', 'info')}`,
      () =>
        run('正在发送', async () => {
          const result = await request(peer, 'send/' + r.delivery_id, file, fileHeader(file.name))
          if (result.state !== 'received') throw new Error('尚未核实接收结果，请刷新。')
          selected = null
          return '主机已确认收妥。'
        }),
      '确认发送',
    )
  }
  function managePhone(peer, r, cache) {
    const receive = r.direction === 'to_phone'
    const content = `<p class="details">${receive ? '来自' : '发送到'} · ${hostLabel(peer)}</p>${format(r.file)}
      ${progress(r, receive ? cache?.offset || 0 : r.offset)}${pill(badges[r.state] || '待核对')}`
    let actions = ''
    if (active(r)) {
      const decision = receive ? 'decline' : 'cancel'
      const title = receive ? '拒绝接收' : '取消邀请'
      actions = btn(
        title,
        () =>
          choice(
            title,
            content,
            () =>
              run(title, async () => {
                await request(peer, 'decide/' + r.delivery_id, { decision, sha256: r.file.sha256 })
                return '交接已停止。'
              }),
            '确认' + title,
            true,
          ),
        'btn-outline',
      )
      if (receive) {
        const label = cache?.state === 'received' ? '补发回执' : cache?.offset ? '继续接收' : '同意并接收'
        actions += btn(
          label,
          () =>
            run('正在接收', async () => {
              const out = await request(peer, 'receive/' + r.delivery_id, r.file)
              return out.confirmed ? '文件已核验，请在接收区导出或另存。' : '文件已收妥，主机回执暂未确认。'
            }),
          'btn',
          'down',
        )
      } else if (r.state === 'accepted') {
        const ready =
          selected?.target === peer.device_id &&
          selected?.account === currentId() &&
          selected?.id === r.delivery_id
        actions += btn(
          ready ? (r.offset ? '继续发送' : '发送原件') : '重新选择原文件',
          () => (ready ? send(peer, r, selected.file) : pick((f) => selectedFile(peer, f, r))),
          'btn',
          'upload',
        )
      }
    }
    modal(
      '设备交接',
      content +
        (receive && active(r) ? hint('只接收信任的文件。接收区是临时存储，解除连接后将清理。') : '') +
        `<div class="row wrap">${actions}${refreshButton()}</div>`,
    )
  }
  function receipt(peer, r) {
    const content = format(r.file) + `<small>暂存至 ${esc(time(r.keep_until))}，解除配对会提前清理。</small>`
    let actions = btn('保存到此设备', () => offlineDownload('delivery_export', {}, r), 'btn', 'down')
    if (state.info.status.data?.stored_session)
      actions += r.offline_id
        ? `<small class="details">已加入当前账号 · ${esc(r.saved_name)}</small>`
        : btn(
            '加入离线资料',
            () =>
              run('保存离线资料', async () => {
                const result = await request(peer, 'keep/' + r.delivery_id)
                return '已保存 · ' + result.saved_name
              }),
            'btn-outline',
            'offline',
          )
    actions += btn(
      '清理临时副本',
      () =>
        choice(
          '清理临时副本',
          content + '<p>仅清理接收区副本，保留已导出的原件和保存到离线资料的文件。</p>',
          () =>
            run('清理临时副本', async () => {
              await request(peer, 'clear/' + r.delivery_id)
              return '已清理临时副本。'
            }),
          '确认清理',
          true,
        ),
      'text',
    )
    modal('已核验的接收文件', content + `<div class="row wrap">${actions}</div>`)
  }
  return { host, phone }
}
