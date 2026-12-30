import { createBatchPlanner } from './batch-planner.js'

// The selected host account and the account pinned to this page may differ
// (another tab or the CLI can switch the host while this page is open).
export function createAccountsUI({
  $,
  api,
  call,
  available,
  state,
  go,
  modal,
  close,
  esc,
  btn,
  item,
  badge,
  pill,
  hint,
  busy,
  empty,
  panel,
  toast,
  icon,
  follow,
  currentId,
  clearAlerts,
}) {
  const can = (name) => !state.info.read_only && available(name)
  const sheet = $('#sheet')
  const account = () => {
    const r = state.info.status.data || {}
    return {
      id: currentId(),
      name: r.account_name || r.account?.name || '默认账号',
      account: r.account,
      stored_session: r.stored_session,
    }
  }
  const note = (s) => `<small class="details">${esc(s)}</small>`
  const who = (a) =>
    a.error?.message ||
    [a.account?.name === a.name && a.account?.school ? '' : a.account?.name, a.account?.school]
      .filter(Boolean)
      .join(' · ') ||
    (a.stored_session ? '已保存会话，身份待核对' : '未登录')
  const nameplate = (a) => `<div class="row ac-identity">
    <span class="avatar">${esc([...(a.account?.name || a.name)][0])}</span>
    <div class="grow"><div class="row wrap"><h3>${esc(a.name)}</h3>${a.id === currentId() ? pill('当前') : ''}</div>
    ${note(who(a))}</div></div>`
  const footer = (left, right) => `<footer class="ac-actions">${left}${right}</footer>`
  const cancel = () => btn('取消', close, 'btn-outline')
  const credentialWarning = () => {
    const code = state.info.status.error?.code
    if (code === 'CREDENTIAL_MIGRATION_REQUIRED')
      return hint('此账号的旧会话尚未加密。请在主机上按凭据指南迁移，原文件已保留。')
    if (['CREDENTIAL_KEY_REQUIRED', 'INVALID_CREDENTIAL_KEY', 'CREDENTIAL_UNLOCK_FAILED'].includes(code))
      return hint('无法解锁已有会话，请在主机上检查密钥文件配置。不要退出或覆盖此账号。', 'error')
    return ''
  }

  let locked = false,
    leaving = false
  async function exclusive(fn) {
    if (locked) return
    locked = true
    $('#app').inert = sheet.inert = true
    try {
      return await fn()
    } finally {
      if (!leaving) {
        locked = false
        $('#app').inert = sheet.inert = false
      }
    }
  }

  // Recreate the entire document on identity changes. This also disposes
  // pending callbacks, QR blobs, unsaved forms and all per-feature caches.
  async function restart(id, page = 'account') {
    leaving = true
    $('#app').inert = sheet.inert = true
    if (id !== currentId()) await clearAlerts?.()
    history.replaceState({ axxtReturn: { id, page } }, '', location.pathname)
    location.reload()
  }
  function switchTo(a) {
    return exclusive(async () => {
      const r = await call('account_switch', { account_id: a.id })
      if (r.active_id !== a.id) throw new Error('未能确认切换结果，请刷新账号列表。')
      restart(a.id)
    })
  }
  function edit(a = null) {
    const title = a ? '重命名账号' : '新增账号'
    const save = async () => {
      const input = $('#ac-name')
      const name = input.value.trim()
      if (!name || [...name].length > 40) {
        input.focus()
        throw new Error('请输入 1 到 40 个字符的账号名称。')
      }
      const result = await exclusive(() =>
        a
          ? call('account_rename', { account_id: a.id, name })
          : call('account_create', { name, activate: false }),
      )
      if (!result) return
      if (a) return restart(currentId())
      await go('account')
      if (state.page === 'account' && can('login_qr')) {
        modal(
          '账号已添加',
          `<h3 class="details">${esc(name)}</h3><p class="quiet">当前账号保持不变。可现在登录新账号，也可以稍后登录。</p>` +
            footer(btn('稍后登录', close, 'btn-outline'), loginButton(result)),
        )
      }
    }
    modal(
      title,
      `<label>账号名称<input id="ac-name" autocomplete="off" value="${esc(a?.name)}" placeholder="如：校内账号" required></label>
      <p class="quiet">${a ? '只修改本机名称，已绑定的学习通身份不变。' : '请为每个身份单独建立账号。已有账号和登录会话会保留。'}</p>` +
        footer(cancel(), btn(a ? '保存名称' : '添加账号', save)),
    )
    const input = $('#ac-name')
    input.focus()
    input.select()
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) sheet.querySelector('.btn').click()
    })
  }
  function remove(a) {
    modal(
      '移除账号',
      nameplate(a) +
        '<p>将移除这条未登录的本机账号记录。含课程快照、本机笔记、错题本、日程、书架、待交文件或下载等数据的账号无法移除。</p>' +
        footer(
          cancel(),
          btn(
            '确认移除',
            () =>
              exclusive(async () => {
                await call('account_remove', { account_id: a.id, name: a.name })
                restart(currentId())
              }),
            'btn danger',
          ),
        ),
    )
  }
  function logout(a = account()) {
    if (!can('logout') || !a.stored_session || (a.id === currentId() && credentialWarning())) return
    modal(
      '退出登录',
      nameplate(a) +
        '<p>清除此账号在本机的登录会话、课程范围、收藏地点、设备配对和操作记录。保留账号名称、身份绑定、课程快照、本机笔记与收藏、错题本、日程、书架、待交文件与下载。其他账号不受影响。</p>' +
        footer(
          cancel(),
          btn(
            '确认退出',
            () =>
              exclusive(async () => {
                await call('logout', {}, a.id)
                if (a.id === currentId()) await clearAlerts?.()
                restart(currentId())
              }),
            'btn danger',
          ),
        ),
    )
  }
  function loginButton(a) {
    return (
      btn(state.info.demo ? '模拟登录' : '扫码登录', () => login(a), 'btn', 'scan') +
      (state.info.local && !state.info.demo ? btn('网页登录', () => authOptions(a), 'btn-outline') : '')
    )
  }
  function authOptions(a) {
    const renew = Boolean(a.stored_session)
    if (!can('login_qr') || a.error || (a.id === currentId() && credentialWarning())) return
    modal(
      renew ? '重新登录' : '网页登录',
      nameplate(a) +
        (renew
          ? hint(
              '只接受相同的账号和学校。成功后旧的待确认操作会过期，保留操作记录、文件和设备配对。取消或失败会保留原登录。',
            )
          : '') +
        (state.info.local && !state.info.demo
          ? '<p>在独立的超星登录页完成验证。只在官方页面输入密码或验证码，勿发给 Agent。</p>'
          : '') +
        '<div class="row wrap">' +
        (state.info.local && !state.info.demo
          ? btn('打开官方登录页', () => browserLogin(a), 'btn', 'next')
          : '') +
        (renew
          ? btn(state.info.demo ? '模拟续登' : '扫码重新登录', () => login(a, true), 'btn-outline', 'scan')
          : '') +
        cancel() +
        '</div>',
    )
  }
  async function browserLogin(a) {
    if (!state.info.local || state.info.demo || !can('login_qr')) return
    const n = modal(
      '请在官方窗口登录',
      nameplate(a) +
        busy('等待身份核对，最长五分钟…') +
        hint('关闭本提示不会关闭登录窗口。如需取消，请关闭官方登录窗口。'),
    )
    try {
      const result = await api(
        'login/browser',
        { renew: Boolean(a.stored_session) },
        { 'X-Axxt-Account': a.id },
      )
      if (result.account_id !== a.id || result.status !== 'verified')
        throw new Error('未能确认登录身份，请刷新账号列表。')
      if (n !== state.dialog) return toast('已完成登录，请刷新账号列表。')
      restart(currentId(), state.page === 'account' ? 'account' : 'home')
    } catch (e) {
      if (n === state.dialog)
        modal(
          '登录未完成',
          hint(e.message, 'error') +
            footer(
              cancel(),
              btn('返回登录', () => authOptions(a)),
            ),
        )
    }
  }
  async function login(a = account(), renew = false) {
    if (
      !can('login_qr') ||
      Boolean(a.stored_session) !== renew ||
      (a.id === currentId() && credentialWarning())
    )
      return go('account')
    const title = (state.info.demo ? '模拟登录' : renew ? '扫码重新登录' : '扫码登录') + ' · ' + a.name
    const n = modal(title, busy(state.info.demo ? '正在模拟登录…' : '正在获取二维码…'))
    const active = () => n === state.dialog && sheet.open
    const success = (result) => {
      if (result.account_id && result.account_id !== a.id)
        throw new Error('登录结果与所选账号不一致，请核对。')
      restart(currentId(), state.page === 'account' ? 'account' : 'home')
    }
    const failure = (e) => {
      if (!active()) return
      const retry = !e.code?.includes('CREDENTIAL') && e.code !== 'ALREADY_LOGGED_IN'
      modal(
        title,
        hint(e.message, 'error') +
          footer(
            btn('管理账号', () => go('account'), 'btn-outline'),
            retry ? btn('重新登录', () => login(a, renew)) : '',
          ),
      )
    }
    try {
      const v = await call('login_qr', { renew }, a.id)
      if (!active()) return
      if (v.status === 'verified') return success(v)
      const challenge = v.challenge
      const blob = await api(
        'qr',
        null,
        {
          ...(challenge ? { 'X-Axxt-Challenge': challenge } : {}),
          ...(a.id ? { 'X-Axxt-Account': a.id } : {}),
        },
        true,
      )
      if (!active()) return
      const url = URL.createObjectURL(blob)
      sheet.addEventListener('close', () => URL.revokeObjectURL(url), { once: true })
      sheet.querySelector('.body').innerHTML =
        `<img class="qr" src="${esc(url)}" alt="学习通登录二维码"><p id="qr-state" class="quiet">请用本人学习通扫码确认。已绑定的账号只能用原身份登录。请勿转发二维码。</p>` +
        (challenge && can('login_cancel')
          ? btn(
              '取消本次扫码',
              async () => {
                await call('login_cancel', { challenge }, a.id)
                if (active()) {
                  close()
                  toast('已取消扫码')
                }
              },
              'btn-outline',
            )
          : '')
      const poll = async () => {
        if (!active()) return
        try {
          const r = await call('login_poll', challenge ? { challenge } : {}, a.id)
          if (!active()) return
          if (r.status === 'verified') return success(r)
          if (r.status === 'confirm_on_phone') $('#qr-state').textContent = '请在学习通上确认登录。'
          setTimeout(poll, 2500)
        } catch (e) {
          failure(e)
        }
      }
      setTimeout(poll, 2500)
    } catch (e) {
      failure(e)
    }
  }
  function management(a) {
    const changes = can('account_rename') ? btn('重命名', () => edit(a), 'btn-outline', 'doc') : ''
    const removable =
      !a.error &&
      !a.stored_session &&
      !a.active &&
      a.id !== currentId() &&
      a.id !== 'primary' &&
      can('account_remove')
    const signOut =
      !a.error && a.stored_session && can('logout') && !(a.id === currentId() && credentialWarning())
    if (!changes && !signOut && !removable) return ''
    return item(
      `管理<span class="ac-sr"> ${esc(a.name)}</span>`,
      () =>
        modal(
          '账号管理',
          nameplate(a) +
            changes +
            (signOut
              ? btn('重新登录', () => authOptions(a), 'btn-outline', 'sync') +
                btn('退出登录', () => logout(a), 'btn-outline', 'exit')
              : '') +
            (removable ? btn('移除账号', () => remove(a), 'btn-outline ac-remove') : ''),
        ),
      'subtle ac-manage',
    )
  }
  function accountRow(a) {
    const here = a.id === currentId()
    const change = can('account_switch') && (!here || !a.active)
    const loginHere = !a.error && !a.stored_session && can('login_qr') && !(here && credentialWarning())
    return `<div class="ac-row${here ? ' ac-here' : ''}">
      ${nameplate(a)}<div class="row wrap ac-controls">
      ${loginHere ? loginButton(a) : a.error ? pill('不可用', 'warn') : a.stored_session ? pill('已登录', 'good') : ''}
      ${change ? btn(here ? '设为默认' : '切换', () => switchTo(a), 'btn-outline', 'sync') : ''}
      ${!here && state.info.read_only && ready(a) ? btn('仅本页查看', () => restart(a.id), 'btn-outline') : ''}
      ${management(a)}</div></div>`
  }
  async function verifySession() {
    const n = modal('当前身份', busy('正在核对登录会话…'))
    try {
      const profile = await call('profile')
      if (n !== state.dialog) return
      const a = { ...account(), account: profile }
      modal(
        '当前身份',
        nameplate(a) +
          (profile.verified ? pill('在线核对通过', 'good') : hint('身份待核实')) +
          btn('完成', close),
      )
    } catch (e) {
      if (n === state.dialog) modal('暂时无法核对', hint(e.message, 'error') + btn('关闭窗口', close))
    }
  }
  function session() {
    const ctx = state.info.status.data
    const credentials = ctx?.credentials
    const label = (mode) =>
      mode === 'aes_256_gcm' ? '已加密' : mode === 'private_file' ? '本机私有文件（未加密）' : '未保存'
    return panel(
      '当前会话',
      `<div class="stack">${credentialWarning()}
      <div class="stack tight">
        ${credentials ? `<p>会话文件 · ${label(credentials.session)}</p>${credentials.session === credentials.mode ? '' : note('新登录使用' + (credentials.mode === 'aes_256_gcm' ? ' AES-256-GCM 加密' : '本机私有文件，未加密'))}` : ''}
        ${note('登录状态取自本机记录，在线核对可检查会话是否仍有效。')}
      </div>
      <div class="row wrap">${ctx?.stored_session && available('profile') ? btn('在线核对', verifySession, 'btn-outline', 'person') + btn('个人资料', () => go('profile'), 'btn-outline', 'account') : ''}
      ${available('doctor') ? btn('诊断信息', () => follow('doctor', {}, '诊断信息'), 'subtle', 'grid') : ''}</div>
      ${note([state.info.os, state.info.version].filter(Boolean).join(' · '))}</div>`,
    )
  }
  async function roster() {
    return available('accounts') ? call('accounts') : { active_id: currentId(), items: [account()] }
  }
  async function route() {
    const data = await roster()
    const rows = data.items
      .slice()
      .sort((a, b) => Number(b.id === currentId()) - Number(a.id === currentId()))
    const other = data.active_id !== currentId() && rows.find((a) => a.id === data.active_id)
    const list = `<div class="stack">
      ${other ? hint('主机默认账号为“' + other.name + '”。本页仍使用标记为“当前”的账号。', 'info') : ''}
      <div class="ac-rows">${rows.map(accountRow).join('')}</div>
      ${note('每个账号单独保存登录会话、课程范围和文件。切换时会清空本页缓存。')}</div>`
    const batch = available('batch_read')
      ? item(
          badge('batch', 3) +
            `<div class="grow"><h2>批量操作</h2>
      ${note(state.info.read_only ? '按账号编排常用查询' : '跨账号查询、保存模板和逐项提交')}</div>` +
            icon('next'),
          () => go('batch'),
          'ac-batch-link panel row',
        )
      : ''
    return `<div class="ac-layout deck">
      ${panel('本机账号', list, can('account_create') ? btn('新增账号', () => edit(), 'btn', 'add') : '')}
      <div class="deck">${batch}${session()}</div></div>`
  }
  function signIn() {
    const warning = credentialWarning()
    return `<p class="quiet details">${esc(account().name)} · 登录后可在本机、命令行与 Agent 中共用这次会话。</p>
      ${warning || (can('login_qr') ? loginButton(account()) : hint('当前服务为只读，请在主机登录。'))}
      ${available('accounts') ? btn('管理与切换账号', () => go('account'), 'btn-outline', 'person') : ''}`
  }

  // Only this tab holds editable fields and the authority to confirm a preview.
  // Batch history is for checking receipts or cancelling abandoned previews.
  let batch = null,
    expiryTimer
  const modes = [
    { key: 'courses', label: '课程列表', icon: 'book', first: '查询课程' },
    { key: 'classroom', label: '进行中的课堂', icon: 'classroom', first: '查询课堂' },
    { key: 'attendance', label: '考勤记录', icon: 'cal', first: '读取可选课程' },
    {
      key: 'prepare_checkin',
      label: '签到与签退',
      icon: 'check',
      first: '查找签到与签退',
      detail: 'checkin_info',
      category: 'attendance',
      types: [2, 54, 74],
    },
    {
      key: 'prepare_poll',
      label: '投票与问卷',
      icon: 'stats',
      first: '查找投票与问卷',
      detail: 'poll',
      category: 'interaction',
      types: [14, 43],
    },
  ]
  const states = {
    ok: '查询成功',
    pending: '待确认',
    running: '执行中',
    completed: '已处理',
    verified: '已核实',
    recorded: '平台已记录，答案未核实',
    accepted: '已受理，待核实',
    partial: '部分完成',
    cancelled: '已取消',
    failed: '失败',
    rejected: '被拒绝',
    uncertain: '结果待核实',
    expired: '已过期',
    skipped: '未执行',
    stale: '目标已变化',
  }
  const status = (key) =>
    pill(
      Object.hasOwn(states, key) ? states[key] : '状态待核实',
      ['ok', 'verified'].includes(key)
        ? 'good'
        : ['completed', 'cancelled', 'skipped'].includes(key)
          ? 'neutral'
          : 'warn',
    )
  const label = (key) => modes.find((m) => m.key === key)?.label || designer.title(key)
  const writeEnabled = () => ['batch_prepare', 'batch_confirm', 'batch_cancel', 'batch_status'].every(can)
  const choices = () =>
    modes.filter((m) => available(m.key) && (!m.detail || (writeEnabled() && available(m.detail))))
  const ready = (a) => a.stored_session && !a.error
  const gated = (text, fn, id) => btn(text, fn).replace('<button ', `<button disabled id="${id}" `)
  const startOver = () => {
    batch = null
    return go('batch')
  }
  const redraw = (phase) => {
    batch.phase = phase
    batch.redrawing = true
    try {
      return go('batch')
    } finally {
      if (batch) batch.redrawing = false
    }
  }
  const backToStart = () => redraw('choose')
  function choose() {
    const sections = [false, true]
      .map((write) => {
        const options = choices().filter((m) => Boolean(m.detail) === write)
        if (!options.length) return ''
        return `<div class="stack tight ac-operations"><small>${write ? '提交操作 · 需逐项确认' : '只读查询'}</small>
      ${options.map((m) => `<label class="ac-option"><input name="ac-operation" type="radio" value="${m.key}" ${batch.mode.key === m.key ? 'checked' : ''}>${icon(m.icon)}${m.label}</label>`).join('')}</div>`
      })
      .join('')
    const people = batch.accounts
      .map(
        (a, i) =>
          `<label class="ac-option"><input type="checkbox" autocomplete="off" data-participant="${i}" ${ready(a) ? (batch.selected.includes(a) ? 'checked' : '') : 'disabled'}>
      ${nameplate(a)}${a.error ? pill('不可用', 'warn') : ''}</label>`,
      )
      .join('')
    const selected = batch.selected.length
    const select = panel(
      '选择账号',
      `<div class="stack">
      <div class="stack tight">${people}</div>
      ${note('每批最多 20 个账号。仅查询你选中的账号，可分别指定目标。')}
      <div class="ac-actions">${btn('管理账号', () => go('account'), 'subtle')}${gated(batch.mode.first, begin, 'ac-begin').replace('disabled ', selected ? '' : 'disabled ')}</div></div>`,
      `<span class="pill" id="ac-count">已选 ${selected}</span>`,
    )
    return (
      designer.launcher() +
      `<div class="ac-layout ac-choice deck">${panel('选择操作', `<div class="stack">${sections}</div>`)}${select}</div>`
    )
  }
  function selection() {
    const ids = document.querySelectorAll('[data-participant]:checked')
    return Array.from(ids, (el) => batch.accounts[Number(el.dataset.participant)]).filter(ready)
  }
  document.addEventListener('change', (e) => {
    if (!batch || !e.target.closest('#ac-batch')) return
    if (e.target.matches('[data-participant], [name="ac-operation"]')) {
      const count = selection().length
      $('#ac-count').textContent = '已选 ' + count
      const mode = choices().find((m) => m.key === $('[name="ac-operation"]:checked')?.value)
      $('#ac-begin').textContent = mode?.first || '查询'
      $('#ac-begin').disabled = !mode || !count || count > 20
      if (count > 20) toast('每批最多选择 20 个账号。')
    } else if (e.target.matches('[data-ack]')) updateReview()
    else if (e.target.matches('[data-target]')) {
      const i = Number(e.target.dataset.target)
      batch.entries[i].choice = e.target.value
    }
  })

  async function run(message, fn) {
    if (locked) return
    const box = $('#ac-progress')
    box.hidden = false
    box.textContent = message
    try {
      const phase = await exclusive(fn)
      if (phase) await redraw(phase)
    } catch (e) {
      const feedback = $('#ac-feedback')
      if (!feedback) return toast(e.message)
      feedback.innerHTML = hint(e.message, 'error')
      feedback.hidden = false
      feedback.scrollIntoView({ block: 'center' })
    } finally {
      box.hidden = true
    }
  }
  async function batchCall(tool, args) {
    try {
      return await call(tool, args)
    } catch (e) {
      if (Array.isArray(e.data?.items) && e.data.status) return e.data
      throw e
    }
  }
  function validateRows(data, items) {
    if (
      data.items?.length !== items.length ||
      items.some((entry, i) => {
        const r = data.items[i]
        return r.index !== i || r.account_id !== entry.account_id || r.tool !== entry.tool
      })
    )
      throw new Error('批次返回的账号、操作或顺序不一致，已停止。')
  }
  const errorOf = (r) =>
    r.error?.message || (typeof r.error === 'string' ? r.error : '') || '读取失败，请检查会话后重试。'
  async function read(entries, tool, args = () => ({})) {
    if (!entries.length) return []
    const items = entries.map((e) => ({ account_id: e.a.id, tool, args: args(e) }))
    const result = await batchCall('batch_read', { items })
    validateRows(result, items)
    return result.items
  }
  async function scan(entries, more = false) {
    const m = batch.mode
    const tool = m.key === 'courses' || m.key === 'attendance' ? 'courses' : 'classroom'
    const rows = await read(entries, tool, (e) =>
      tool === 'courses'
        ? {}
        : {
            ongoing: true,
            category: m.category || 'all',
            offset: more ? e.data.next_offset : 0,
            limit: 20,
          },
    )
    entries.forEach((e, i) => {
      const r = rows[i]
      e.error = ['ok', 'partial'].includes(r.status) ? '' : errorOf(r)
      if (e.error) return
      const d = r.result
      e.data = more
        ? { ...d, items: [...e.data.items, ...d.items], errors: [...e.data.errors, ...d.errors] }
        : d
      if (!more) e.choice = ''
    })
  }
  function begin() {
    const selected = selection()
    const mode = choices().find((m) => m.key === $('[name="ac-operation"]:checked')?.value)
    if (!mode || !selected.length || selected.length > 20) return
    return run('正在读取所选账号…', async () => {
      batch.receipt = null
      batch.selected = selected
      batch.mode = mode
      batch.entries = selected.map((a) => ({ a }))
      await scan(batch.entries)
      return mode.detail || mode.key === 'attendance' ? 'pick' : 'read'
    })
  }
  const identityPanel = (e, body, right = '') =>
    `<section class="panel stack ac-result"><div class="row between wrap">${nameplate(e.a)}${right}</div>${body}</section>`
  const step = (title, subtitle) => `<div class="stack tight"><h2>${esc(title)}</h2>${note(subtitle)}</div>`
  const optionsFor = (e) =>
    batch.mode.key === 'attendance'
      ? e.data || []
      : (e.data?.items || []).filter((a) => a.status_code === 1 && batch.mode.types.includes(a.type_id))
  const describe = (r) =>
    r.course
      ? [
          r.title,
          r.course.name + ' [' + r.course.key + ']',
          r.title === r.type_name ? '' : r.type_name,
          r.time,
          '编号 ' + r.id,
        ]
          .filter(Boolean)
          .join(' · ')
      : [r.name, r.teacher, r.key].filter(Boolean).join(' · ')
  function scanNote(e) {
    const incomplete = e.data?.errors?.length
    return (
      (incomplete ? hint(`有 ${incomplete} 门课未查到，请核对查询范围。`) : '') +
      (e.data?.next_offset != null
        ? btn(
            '读取下一批课程',
            () =>
              run('正在读取更多课程…', async () => {
                await scan([e], true)
                return batch.phase
              }),
            'text',
            'add',
          )
        : '')
    )
  }
  function retry(e) {
    return (
      hint(e.error, 'error') +
      btn(
        '重新查询此账号',
        () =>
          run('正在重新查询…', async () => {
            if (batch.phase === 'read' && batch.mode.key === 'attendance') await attendance([e])
            else await scan([e])
            return batch.phase
          }),
        'text',
        'sync',
      )
    )
  }
  function pickTargets() {
    const verb = batch.mode.detail ? '课堂活动' : '课程'
    const rows = batch.entries
      .map((e, i) => {
        const list = optionsFor(e)
        const control = list.length
          ? `<label>选择${verb}<select data-target="${i}" required>
        <option value="">请选择${verb}</option>${list.map((v, j) => `<option value="${j}" ${e.choice === String(j) ? 'selected' : ''}>${esc(describe(v))}</option>`).join('')}
      </select></label>`
          : hint('没有可选的' + verb + '，可移除此账号或重新查询。')
        return identityPanel(
          e,
          e.error ? retry(e) : control + scanNote(e),
          batch.entries.length > 1
            ? btn(
                '移除此项',
                () => {
                  batch.entries.splice(i, 1)
                  batch.selected = batch.entries.map((r) => r.a)
                  return redraw('pick')
                },
                'text',
                'close',
              )
            : '',
        )
      })
      .join('')
    return (
      step('分别选择' + verb, '每个账号选择一项，目标可以不同。') +
      rows +
      footer(
        btn('重新选择账号', backToStart, 'btn-outline'),
        btn(batch.mode.detail ? '读取活动要求' : '查询考勤', chooseTargets),
      )
    )
  }
  const targetArgs = (e) => ({ course: e.target.course.key, activity_id: e.target.id })
  async function attendance(entries) {
    const rows = await read(entries, 'attendance', (e) => ({ course: e.target.key }))
    entries.forEach((e, i) => {
      const r = rows[i]
      e.error = ['ok', 'partial'].includes(r.status) ? '' : errorOf(r)
      e.records = r.result
    })
  }
  function chooseTargets() {
    for (const [i, e] of batch.entries.entries()) {
      const field = $(`[data-target="${i}"]`)
      if (!field) throw new Error(e.a.name + ' 没有可选目标，请移除此项或重新查询。')
      if (!field.reportValidity()) return
      e.target = optionsFor(e)[Number(field.value)]
    }
    if (!batch.mode.detail)
      return run('正在查询考勤…', async () => {
        await attendance(batch.entries)
        return 'read'
      })
    return run('正在核对所选活动…', async () => {
      const rows = await read(batch.entries, batch.mode.detail, targetArgs)
      batch.entries.forEach((e, i) => {
        const r = rows[i]
        e.detail = r.result
        e.issue = r.status === 'ok' ? blocked(r.result) : errorOf(r)
        e.files = []
        e.places = []
      })
      if (batch.mode.detail === 'checkin_info') {
        for (const key of ['places', 'inbox']) {
          const subset = batch.entries.filter(
            (e) => !e.issue && (key === 'places' ? e.detail.location_required : e.detail.mode === 'photo'),
          )
          const material = await read(subset, key)
          subset.forEach((e, i) => {
            const r = material[i]
            if (r.status !== 'ok') e.issue = errorOf(r)
            else if (key === 'places') {
              e.places = r.result.items
              if (!e.places.length) e.issue = '没有已保存的地点，请在该账号的课堂中单独提供位置。'
            } else {
              e.files = r.result.files.filter((f) => /\.(jpe?g|png)$/i.test(f.name))
              if (!e.files.length) e.issue = '此账号暂无待交照片，请在该账号的课堂中单独拍照或选图。'
            }
          })
        }
      }
      return 'fill'
    })
  }
  const methodNames = {
    normal: '普通',
    code: '签到码',
    gesture: '手势',
    qr: '二维码',
    photo: '拍照',
    location: '位置',
  }
  function blocked(d) {
    if (batch.mode.detail === 'checkin_info') {
      if (d.official_required) return '需在本人设备完成' + (d.requirements || []).join('、') + '。'
      if (!d.can_prepare || !Object.hasOwn(methodNames, d.mode))
        return (d.record?.status || '考勤状态或活动要求尚未核实') + '，无法预览。'
    } else {
      if (!d.writable)
        return d.participated ? '已有参与记录，无法重复提交。' : '此活动暂不可提交，请在课堂中核对。'
      if (
        d.questions.some(
          (q) => q.images?.length || q.unrendered_media || q.options.some((o) => o.images?.length),
        )
      )
        return '此活动含题图，请在该账号的课堂中查看原题并作答。'
    }
    return ''
  }
  function signFields(e) {
    const d = e.detail
    const choose = (key, title, rows) => `<label>${title}<select data-field="${key}" required>
      <option value="">请选择</option>${rows.map((r) => `<option value="${esc(key === 'place_id' ? r.id : r.name)}">${esc(r.name)}</option>`).join('')}</select></label>`
    let fields = pill(methodNames[d.mode] + d.action)
    if (['code', 'gesture'].includes(d.mode)) {
      const gesture = d.mode === 'gesture'
      fields += `<label>${gesture ? '手势顺序' : '现场签到码'}<input data-field="code" type="password" autocomplete="off" required maxlength="20"
        pattern="${gesture ? '[0-9]+' : '[a-zA-Z0-9]+'}" placeholder="${gesture ? '按九宫格数字顺序填写' : '请输入老师公布的签到码'}"></label>`
      if (state.info.demo) fields += note(gesture ? '演示手势为 12589' : '演示签到码为 2468')
    } else if (d.mode === 'qr') {
      fields +=
        '<label>现场二维码内容<input data-field="qr_link" type="password" autocomplete="off" required maxlength="4096" placeholder="请粘贴完整链接或 SIGNIN 内容"></label>'
      if (d.rotating) fields += note('现场码会刷新，请及时核对。')
    } else if (d.mode === 'photo') {
      fields +=
        choose('photo_file', '本账号待交照片', e.files) + note('确认后将原图上传到此账号的学习通云盘。')
    }
    if (d.location_required)
      fields +=
        choose('place_id', '本账号收藏地点', e.places) +
        note('请核实本人现场位置。确认后会向学习通提供所选地点。')
    if (d.follow_up) fields += note('此次课还需签退，请留意后续活动。')
    return fields
  }
  function pollFields(e, person) {
    return e.detail.questions
      .map((q, i) => {
        const n = i + 1,
          multiple = q.kind === 'multiple'
        let fields = ''
        if (!q.supported) fields = note('此题需在官方课堂作答。')
        else if (q.kind === 'text')
          fields = `<textarea aria-label="第 ${n} 题回答" maxlength="3000"></textarea>`
        else if (q.kind === 'blanks')
          fields = q.blanks
            .map(
              (_, k) =>
                `<input type="text" aria-label="第 ${n} 题第 ${k + 1} 空" maxlength="3000" autocomplete="off">`,
            )
            .join('')
        else
          fields = q.options
            .map(
              (o) =>
                `<label class="ac-option"><input name="ac-${person}-${i}" type="${multiple ? 'checkbox' : 'radio'}" value="${esc(o.value)}"><span class="details">${esc(o.value)} · ${esc(o.content)}</span></label>`,
            )
            .join('')
        return `<fieldset data-question="${i}"><legend>${n}. ${esc(q.title || e.target.title)}</legend><div class="stack tight">
        ${note((q.required ? '必答' : '选答') + (multiple ? ` · 选 ${q.min_choices} 至 ${q.max_choices} 项` : ''))}${fields}</div></fieldset>`
      })
      .join('')
  }
  function fill() {
    const rows = batch.entries
      .map((e, i) =>
        identityPanel(
          e,
          `<strong class="details">${esc(describe(e.target))}</strong>
      <div class="stack ac-fields" data-entry="${i}">${e.issue ? hint(e.issue) : batch.mode.detail === 'poll' ? pollFields(e, i) : signFields(e)}</div>`,
        ),
      )
      .join('')
    const blocked = batch.entries.some((e) => e.issue)
    return (
      step('填写各账号的内容', '生成预览前请核对每个活动。此步不会提交。') +
      rows +
      footer(
        btn('返回选目标', () => redraw('pick'), 'btn-outline'),
        blocked ? '' : btn('生成批量预览', prepare),
      )
    )
  }
  function formArgs(e, i) {
    const values = targetArgs(e)
    const scope = $(`[data-entry="${i}"]`)
    if (e.issue) throw new Error(e.issue)
    if (batch.mode.detail === 'checkin_info') {
      for (const field of scope.querySelectorAll('[data-field]')) {
        if (!field.reportValidity()) return
        values[field.dataset.field] = field.value.trim()
      }
      return values
    }
    const answers = Object.create(null)
    for (const [j, q] of e.detail.questions.entries()) {
      if (!q.supported) continue
      const el = scope.querySelector(`[data-question="${j}"]`)
      const filled = Array.from(el.querySelectorAll('input:checked,input[type="text"],textarea'), (n) =>
        n.value.trim(),
      )
      if (!q.required && !filled.some(Boolean)) continue
      if (
        !filled.length ||
        filled.some((v) => !v) ||
        (q.kind === 'multiple' && (filled.length < q.min_choices || filled.length > q.max_choices))
      ) {
        el.querySelector('input,textarea')?.focus()
        throw new Error(`${e.a.name}，请核对第 ${j + 1} 题的回答。`)
      }
      answers[q.id] = ['multiple', 'blanks'].includes(q.kind) ? filled : filled[0]
    }
    return { ...values, revision: e.detail.revision, answers }
  }
  function prepare() {
    if (!writeEnabled()) return
    const items = []
    for (const [i, e] of batch.entries.entries()) {
      const args = formArgs(e, i)
      if (!args) return
      items.push({ account_id: e.a.id, tool: batch.mode.key, args })
    }
    return run('正在逐项生成预览，尚未提交…', async () => {
      batch.receipt = null
      try {
        const data = await batchCall('batch_prepare', { items })
        batch.receipt = data
        validateRows(data, items)
        if (data.status !== 'pending') return 'failed'
        if (
          !data.batch_id ||
          !data.target ||
          !Number.isFinite(data.expires_at) ||
          data.items.some((r, i) => {
            const p = r.preview
            const target = p?.preview?.form || p?.preview
            const args = items[i].args
            return (
              r.status !== 'pending' ||
              !p?.target ||
              !p.account ||
              p.action !== r.tool.slice(8) ||
              target?.course !== args.course ||
              target?.activity !== args.activity_id
            )
          })
        )
          throw new Error('预览中的目标或参数不完整，已停止。')
        return 'review'
      } catch (e) {
        batch.receipt = { batch_id: batch.receipt?.batch_id }
        batch.problem = e instanceof TypeError ? '未收到主机的完整答复，请检查连接。' : e.message
        return 'interrupted'
      }
    })
  }
  function preview(p) {
    const v = p.preview
    if (p.action === 'poll') {
      return v.form.questions
        .map((q, i) => {
          const selected = (v.answers[q.id] || []).map((x) => {
            const o = q.options.find((v) => v.value === x)
            return o ? o.value + ' · ' + o.content : x
          })
          return `<div class="stack tight">${note(`${i + 1}. ${q.title || '选择'}`)}<strong class="details">${esc(selected.join('、') || '选答题未填写')}</strong></div>`
        })
        .join('')
    }
    const details = [
      methodNames[v.mode] + v.action,
      v.code_length && v.code_length + ' 位，内容已隐藏',
      v.mode === 'qr' && '已匹配现场码',
      v.photo?.name || v.photo,
      v.location_source,
    ].filter(Boolean)
    return `<strong class="details">${esc(details.join(' · '))}</strong>${v.upload ? hint(v.upload) : ''}`
  }
  const time = (sec) => new Date(sec * 1000).toLocaleString('zh-CN', { hour12: false })
  function updateReview() {
    const button = $('#ac-confirm')
    if (!button || batch?.phase !== 'review') return
    const count = document.querySelectorAll('[data-ack]:checked').length
    const expired = Date.now() >= batch.receipt.expires_at * 1000
    button.disabled = expired || count !== batch.entries.length || !writeEnabled()
    button.hidden = expired
    $('#ac-expiry').hidden = !expired
    $('#ac-reviewed').textContent = expired
      ? '预览已过期，请核对状态'
      : `已核对 ${count} / ${batch.entries.length} 项`
  }
  function review() {
    const data = batch.receipt
    const rows = data.items
      .map((r, i) => {
        const p = r.preview
        return identityPanel(
          batch.entries[i],
          `<p class="details">${esc(p.target)}</p>
        <div class="ac-summary stack">${batch.custom ? designer.preview(p) : preview(p)}</div>${note('平台身份 · ' + p.account)}
        <label class="ac-option"><input data-ack type="checkbox" autocomplete="off">已核对第 ${i + 1} 项的账号、目标和内容</label>`,
        )
      })
      .join('')
    clearTimeout(expiryTimer)
    expiryTimer = setTimeout(updateReview, Math.max(0, data.expires_at * 1000 - Date.now() + 20))
    return (
      step('逐项核对', '预览有效至 ' + time(data.expires_at) + '。确认后按顺序执行，已发出的操作无法撤回。') +
      rows +
      `<div class="panel stack ac-approval"><strong id="ac-reviewed">已核对 0 / ${data.items.length} 项</strong>
      ${footer(
        btn('取消批次', () => finish(false), 'btn-outline') +
          (batch.custom ? btn('取消并修改', () => finish(false, 'compose'), 'btn-outline') : ''),
        gated('确认执行 ' + data.items.length + ' 项', () => finish(true), 'ac-confirm') +
          btn('核对批次状态', checkReceipt).replace('<button ', '<button hidden id="ac-expiry" '),
      )}</div>`
    )
  }
  function validateReceipt(data) {
    if (data.batch_id !== batch.receipt.batch_id) throw new Error('回执和预览的批次编号不一致，已停止。')
    validateRows(
      data,
      batch.entries.map((e) => ({ account_id: e.a.id, tool: e.tool || batch.mode.key })),
    )
  }
  function finish(confirm, destination) {
    if (batch.phase !== 'review' || locked || !writeEnabled()) return
    if (confirm) {
      updateReview()
      if ($('#ac-confirm').disabled) return
    }
    const { batch_id, target } = batch.receipt
    if (batch.custom && destination !== 'compose') designer.clearContent()
    clearTimeout(expiryTimer)
    // Never offer a second send if the response was lost.
    return run(confirm ? '正在执行，请勿重复操作…' : '正在取消批次…', async () => {
      batch.receipt = { batch_id }
      try {
        const data = await batchCall(
          confirm ? 'batch_confirm' : 'batch_cancel',
          confirm ? { batch_id, target } : { batch_id },
        )
        validateReceipt(data)
        if (destination === 'compose' && data.status === 'cancelled') {
          batch.receipt = null
          return 'compose'
        }
        batch.receipt = data
        return 'report'
      } catch (e) {
        batch.problem = e instanceof TypeError ? '未收到主机的完整答复，请检查连接。' : e.message
        return 'interrupted'
      }
    }).then(() => {
      if (destination && destination !== 'compose' && batch?.receipt?.status === 'cancelled')
        return go(destination)
    })
  }

  function readReport() {
    const mode = batch.mode.key
    const rows = batch.entries
      .map((e) => {
        if (e.error) return identityPanel(e, retry(e), status('failed'))
        const data = mode === 'attendance' ? e.records : e.data
        const collection = Array.isArray(data) ? data : data.items
        const records = collection
          .map(
            (v) => `<div class="row between"><div class="grow">
        <h3>${esc(v.name || v.title || '考勤记录')}</h3>${note([v.teacher, v.key, v.course?.name, v.submitted_at || v.started || v.time].filter(Boolean).join(' · '))}</div>
        ${v.status ? pill(v.status, v.participated ? 'good' : 'neutral') : ''}</div>`,
          )
          .join('')
        const summary =
          mode === 'attendance'
            ? `<strong class="details">${esc(describe(e.target))}</strong>
        <div class="row wrap">${Object.entries(data.counts || {})
          .map(([k, v]) => pill(k + ' ' + v))
          .join('')}</div>
        ${data.complete ? '' : hint('平台未返回完整的考勤记录。')}`
            : scanNote(e)
        const partial =
          data.errors?.length || data.next_offset != null || (mode === 'attendance' && !data.complete)
        return identityPanel(
          e,
          summary + `<div class="ac-data list">${records || empty('暂无记录')}</div>`,
          partial ? pill('部分结果', 'warn') : pill(collection.length + ' 条记录', 'good'),
        )
      })
      .join('')
    return (
      step('查询结果', '本次查询不会提交任何操作。') +
      `<div class="ac-reports">${rows}</div>` +
      footer(btn('编辑查询清单', designer.fromQuick, 'btn-outline'), btn('新建批次', startOver))
    )
  }
  function receiptRows(data, accounts) {
    return data.items
      .map((r) => {
        const a = accounts.find((a) => a.id === r.account_id)
        const e = batch?.entries?.[r.index]
        const reason = {
          ANSWER_MISMATCH: '核对失败，请核对平台的逐题记录。',
          ACK_ONLY: '请求已受理，尚未核实交卷记录。',
        }
        const info = r.result?.message || r.error?.message || reason[r.error?.code] || r.error?.code || ''
        const target =
          r.result?.target ||
          r.preview?.target ||
          (data === batch?.receipt && e?.a.id === r.account_id
            ? e.caption || (e.target ? describe(e.target) : '')
            : '')
        return `<div class="ac-receipt stack tight">
        <div class="row between wrap"><h3>${esc(a?.name || r.account_id)} · ${esc(label(r.tool))}</h3>${status(r.status)}</div>
        ${target ? note(target) : ''}${info ? `<p class="details">${esc(info)}</p>` : ''}</div>`
      })
      .join('')
  }
  const needsCheck = (data) =>
    data.items.some((r) => ['running', 'recorded', 'accepted', 'uncertain'].includes(r.status))
  const verify = () => hint('有操作未核实，请先核对平台记录，勿重复提交。')
  const checkReceipt = () =>
    run('正在读取批次状态…', async () => {
      const r = await call('batch_status', { batch_id: batch.receipt.batch_id })
      validateReceipt(r)
      clearTimeout(expiryTimer)
      batch.receipt = r
      return 'report'
    })
  function report() {
    const r = batch.receipt
    const failed = batch.phase === 'failed'
    const pending = r.status === 'pending'
    return panel(
      failed ? '预览失败' : '批次结果',
      `<div class="stack">
      ${failed ? hint('未能完成全部预览，整批没有提交。请核对原因后重新选择目标。') : ''}
      ${needsCheck(r) ? verify() : ''}
      ${pending ? hint('此预览未提交。请先取消，再重新生成预览。') : ''}
      <div class="list">${receiptRows(r, batch.accounts)}</div>
      ${note('批次编号 · ' + r.batch_id)}
      ${footer(
        pending
          ? btn('取消批次', () => cancelOld(r, true), 'btn-outline')
          : failed
            ? btn('重新选择目标', () => redraw('pick'), 'btn-outline')
            : btn('核对批次状态', checkReceipt, 'btn-outline', 'sync'),
        pending ? btn('核对批次状态', checkReceipt, 'btn', 'sync') : btn('新建批次', startOver),
      )}
      </div>`,
      status(r.status),
    )
  }
  function interrupted() {
    const id = batch.receipt?.batch_id
    return panel(
      '请核对批次状态',
      `<div class="stack">${hint(batch.problem, 'error')}
      <p>尚未取得完整回执。请先查看批次记录，不要重复提交。仍待确认的批次可以取消。</p>
      ${id ? note('批次编号 · ' + id) : ''}
      ${id ? btn('核对批次状态', checkReceipt, 'btn', 'sync') : btn('查看批次记录', historyView)}
      ${btn('返回批量操作', startOver, 'btn-outline')}</div>`,
    )
  }
  function cancelOld(data, inPage = false) {
    modal(
      '取消待确认批次',
      note(time(data.issued_at)) +
        `<div class="list">${receiptRows(data, batch.accounts)}</div>` +
        footer(
          btn('保留批次', close, 'btn-outline'),
          btn('确认取消', async () => {
            const r = await exclusive(() => call('batch_cancel', { batch_id: data.batch_id }))
            if (!r) return
            if (inPage || batch?.receipt?.batch_id === r.batch_id) {
              close()
              batch.receipt = r
              return redraw('report')
            }
            return historyView()
          }),
        ),
    )
  }
  async function historyView() {
    const n = modal('批次记录', busy())
    const list = await call('batch_status')
    if (n !== state.dialog || !batch) return
    const rows = list.items
      .map(
        (r) => `<details class="ac-history">
      <summary><span>${esc(time(r.issued_at))} · ${r.items.length} 项</span>${status(r.status)}</summary>
      <div class="stack">${note('批次编号 · ' + r.batch_id)}<div class="list">${receiptRows(r, batch.accounts)}</div>
      ${needsCheck(r) ? verify() : ''}
      ${r.status === 'pending' && can('batch_cancel') ? btn('取消此批次', () => cancelOld(r), 'btn-outline') : ''}</div>
      </details>`,
      )
      .join('')
    modal(
      '批次记录',
      `<p class="quiet">这里只保留最近的批次状态。已关闭的预览无法继续提交，可取消后重新预览。</p>
      <div class="list">${rows || empty('暂无批次记录')}</div>` +
        btn('刷新记录', historyView, 'btn-outline', 'sync'),
    )
  }
  const designer = createBatchPlanner({
    $,
    sheet,
    state,
    esc,
    note,
    hint,
    empty,
    btn,
    item,
    icon,
    pill,
    busy,
    modal,
    close,
    toast,
    panel,
    footer,
    available,
    can,
    writeEnabled,
    ready,
    run,
    redraw,
    call,
    batchCall,
    validateRows,
    status,
    readPreview: preview,
    signFields,
    startOver,
    go,
    getBatch: () => batch,
  })
  async function batchView() {
    if (!batch) {
      const seq = state.seq
      const data = await roster()
      if (seq !== state.seq) return ''
      if (!choices().length) return empty('当前服务未提供可用的批量查询。')
      batch = { phase: 'choose', accounts: data.items, selected: [], mode: choices()[0] }
    }
    const phase = batch.phase
    const draw = {
      choose,
      compose: designer.render,
      pick: pickTargets,
      fill,
      review,
      read: readReport,
      failed: report,
      report,
      interrupted,
    }
    const statusLink =
      available('batch_status') && phase !== 'review' ? btn('批次记录', historyView, 'text', 'clock') : ''
    return `<div class="deck" id="ac-batch">
      <div class="row between wrap">${phase === 'choose' ? btn('账户', () => go('account'), 'text', 'back') : pill(batch.mode.label)}${statusLink}</div>
      <div id="ac-progress" role="status" hidden></div><div id="ac-feedback" hidden></div>
      ${draw[phase]()}</div>`
  }
  function guard(page) {
    if (locked || leaving) return true
    if (!batch || batch.redrawing) return false
    if (designer.guard(page)) return true
    if (page === 'batch') {
      if (['fill', 'review'].includes(batch.phase)) {
        toast('请先完成当前填写或取消预览。')
        return true
      }
      if (batch.phase === 'choose') batch = null
      return false
    }
    if (batch.phase === 'review') {
      modal(
        '离开批量预览？',
        '<p>离开前会取消待确认的批次，不会提交。</p>' +
          footer(
            btn('留在此页', close, 'btn-outline'),
            btn('取消并离开', () => {
              close()
              return finish(false, page)
            }),
          ),
      )
      return true
    }
    if (batch.phase === 'fill') {
      modal(
        '放弃本次填写？',
        '<p>离开将清空所有账号尚未预览的内容。</p>' +
          footer(
            btn('继续填写', close, 'btn-outline'),
            btn('放弃并离开', () => {
              batch = null
              return go(page)
            }),
          ),
      )
      return true
    }
    batch = null
    return false
  }
  return { route, batchView, signIn, login, logout, guard, resetSelection: () => restart(null) }
}
