// Per-device, opt-in local reminders. Never fetch the platform inbox or register a push service.
export function webAlerts(deliver, simulated = false) {
  const key = 'axxt_local_alerts_v1'
  let preference = {},
    timers = new Map(),
    active = new Map()
  if (!simulated) {
    try {
      preference = JSON.parse(sessionStorage.getItem(key) || '{}') || {}
    } catch {}
  }
  function clear() {
    for (const timer of timers.values()) clearTimeout(timer)
    timers.clear()
    for (const notification of active.values()) notification.close()
    active.clear()
    preference = {}
    if (!simulated)
      try {
        sessionStorage.removeItem(key)
      } catch {}
    return { mask: 0, count: 0 }
  }
  async function fire(info, slot) {
    const tag = slot.kind + ':' + slot.at
    timers.delete(tag)
    if (simulated || preference !== info || Notification.permission !== 'granted') return
    try {
      if (!(await deliver(info, slot)) || preference !== info) return
      const message = slot.kind === 'planner' ? '有日程到达提醒时间。' : '有通知到达提醒时间。'
      const notice = new Notification('Agent 学习通', {
        body: message + '请打开应用查看。',
        tag: 'axxt-local-' + tag,
      })
      active.set(tag, notice)
      notice.onclose = () => active.delete(tag)
      notice.onclick = () => {
        window.focus()
        notice.close()
      }
    } catch {}
  }
  return {
    kind: simulated ? 'demo' : 'browser',
    async send(req) {
      if (req.op === 'clear') return clear()
      if (req.op === 'status') {
        if (!simulated && preference.mask && Notification.permission !== 'granted') return clear()
        return { ...preference, mask: preference.mask || 0, count: timers.size }
      }
      if (req.op === 'enable') {
        if (!simulated) {
          const allowed =
            Notification.permission === 'granted' ? 'granted' : await Notification.requestPermission()
          if (allowed !== 'granted') throw new Error('系统通知未获准。可以在浏览器的网站设置中更改。')
        }
        clear()
        preference = { scope_id: req.scope_id, mask: req.mask }
        if (!simulated)
          try {
            sessionStorage.setItem(key, JSON.stringify(preference))
          } catch {}
        return preference
      }
      if (
        req.op !== 'replace' ||
        !preference.mask ||
        preference.mask !== req.mask ||
        preference.scope_id !== req.scope_id
      )
        throw new Error('会话已变化，请重新开启系统提醒。')
      const keep = new Set(req.recent.map((r) => r.kind + ':' + r.at))
      for (const [tag, n] of active)
        if (!keep.has(tag)) {
          n.close()
          active.delete(tag)
        }
      const now = Date.now()
      const next = new Map()
      for (const slot of req.items) {
        const wait = slot.at * 1000 - now
        if (wait <= 0 || wait > 605100000) continue
        const tag = slot.kind + ':' + slot.at
        next.set(tag, timers.get(tag) ?? (simulated ? 0 : setTimeout(fire, wait, preference, slot)))
      }
      // A foreground refresh can arrive just as an in-tab timer becomes due.
      // Keep that timer until its callback verifies the active slot.
      for (const [tag, t] of timers) {
        if (!simulated && keep.has(tag)) next.set(tag, t)
        else if (!next.has(tag)) clearTimeout(t)
      }
      timers = next
      return { count: timers.size }
    },
  }
}

function alertTransport(info, deliver) {
  if (info.demo) return webAlerts(deliver, true)
  const bridge = window.webkit?.messageHandlers?.axxtAlerts
  if (bridge)
    return {
      kind: 'apple',
      async send(message) {
        try {
          return await bridge.postMessage(message)
        } catch (e) {
          throw new Error(typeof e === 'string' ? e : '无法更新系统提醒，请核对设备权限。')
        }
      },
    }
  if (info.os === 'android' && info.embedded && navigator.userAgent.includes('AgentXuexitong/')) {
    return {
      kind: 'android',
      async send(request) {
        const result = window.prompt('axxt:local:alerts', JSON.stringify(request))
        if (!result) throw new Error('当前设备未能处理提醒请求。')
        const output = JSON.parse(result)
        if (output.error) throw new Error(output.error)
        return output
      },
    }
  }
  if (
    window.isSecureContext &&
    typeof window.Notification === 'function' &&
    typeof Notification.requestPermission === 'function' &&
    !/iPhone|iPad|Android/.test(navigator.userAgent)
  ) {
    return webAlerts(deliver)
  }
  return {
    kind: 'unsupported',
    async send() {
      return { mask: 0 }
    },
  }
}

export function createLocalAlerts(ctx, override) {
  const { state, currentId, available, call, modal, close, btn, hint, toast, esc, $ } = ctx
  let backend,
    inFlight = Promise.resolve(),
    epoch = 0,
    active = false,
    warned = false
  const valid = () =>
    state.info?.status?.data?.stored_session && available('planner_alerts') && !state.info.companion_only
  const status = () => backend.send({ op: 'status' })
  const plan = (id, mask) =>
    call('planner_alerts', { planner: Boolean(mask & 1), notices: Boolean(mask & 2) }, id)
  const verify = async (options, slot) => {
    if (!valid()) return false
    const id = currentId()
    const data = await plan(id, options.mask)
    return (
      id === currentId() &&
      options.scope_id === data.scope_id &&
      data.recent.some((r) => r.kind === slot.kind && r.at === slot.at)
    )
  }
  function init() {
    return (backend ??= override || alertTransport(state.info, verify))
  }
  function queued(fn) {
    const p = inFlight.then(fn)
    inFlight = p.catch(() => {})
    return p
  }
  function clearAlerts() {
    ++epoch
    active = false
    return queued(async () => {
      try {
        await init().send({ op: 'clear' })
        return true
      } catch {
        toast('未能撤销本机提醒，请在设备系统设置中检查。')
        return false
      }
    })
  }
  async function sync() {
    const ticket = epoch,
      id = currentId()
    const adapter = init()
    const previous = await status()
    active = Boolean(previous.mask)
    if (!active || ticket !== epoch) return { count: 0 }
    if (!valid()) {
      active = false
      return adapter.send({ op: 'clear' })
    }
    let data
    try {
      data = await plan(id, previous.mask)
    } catch (error) {
      if (
        [
          'LOGIN_REQUIRED',
          'BAD_SESSION',
          'ACCOUNT_NOT_FOUND',
          'ACCOUNT_CHANGED',
          'ACCOUNT_UNVERIFIED',
        ].includes(error.code)
      ) {
        active = false
        await adapter.send({ op: 'clear' })
      }
      throw error
    }
    if (ticket !== epoch) return { count: 0 }
    if (id !== currentId() || data.scope_id !== previous.scope_id) {
      active = false
      return adapter.send({ op: 'clear' })
    }
    const written = await adapter.send({
      op: 'replace',
      scope_id: data.scope_id,
      mask: previous.mask,
      items: data.items,
      recent: data.recent,
    })
    warned = false
    return { ...written, total: data.total, enabled: true }
  }
  function syncAlerts() {
    return queued(sync).catch(() => {
      if (!warned) {
        warned = true
        toast('本机系统提醒未能更新，请打开提醒设置核对。')
      }
      return null
    })
  }
  async function alertSettings() {
    const adapter = init()
    const kind = adapter.kind
    if (kind === 'unsupported') {
      modal('系统提醒', hint('当前浏览器不支持页面通知。可以使用原生应用，或将日程导入系统日历。'))
      return
    }
    if (!valid()) throw new Error('请先登录当前账号。')
    const current = currentId()
    const n = modal('系统提醒', ctx.busy('正在核对本机提醒…'))
    const [options, data] = await Promise.all([queued(status), plan(current, 3)])
    if (current !== currentId() || n !== state.dialog) return
    const enabled = Boolean(options.mask) && options.scope_id === data.scope_id
    const mask = enabled ? options.mask : 3
    const text = {
      demo: '离线演示只模拟安排，不申请系统权限，不发真实通知。',
      browser: '仅在此标签页保持打开时提醒。关闭或休眠可能错过提醒，系统可能延迟显示。',
      android: '使用 Android 非精确闹钟，省电、重启或系统限制可能延迟或取消提醒。重启后请重新打开应用。',
      apple: '安排后由系统在本机提醒，显示方式受系统权限和专注模式影响。',
    }[kind]
    const submit = async () => {
      const selected = Number($('#al-planner').checked) + 2 * Number($('#al-notice').checked)
      if (!selected) throw new Error('请选择至少一种提醒，或者关闭系统提醒。')
      if (current !== currentId()) throw new Error('当前账号已变化。')
      const generation = ++epoch,
        page = state.dialog
      // Invoke directly from this click. Neither startup nor data refresh requests permission.
      await adapter.send({ op: 'enable', scope_id: data.scope_id, mask: selected })
      if (current !== currentId() || page !== state.dialog || generation !== epoch) {
        await clearAlerts()
        return
      }
      const r = await syncAlerts()
      if (!r?.enabled) {
        await clearAlerts()
        throw new Error('无法核对提醒设置，请检查本机授权和登录状态。')
      }
      if (page === state.dialog)
        modal(
          '系统提醒已开启',
          `<div class="stack"><p>${kind === 'demo' ? '已模拟安排' : '已安排'} ${esc(r.count)} 个提醒时刻。</p>
          ${r.total > r.count ? hint(`最近七天有 ${r.total} 个提醒时刻，本次只安排最早的 ${r.count} 个。`) : ''}
          <small>${esc(text)}</small>${btn('完成', close)}</div>`,
        )
    }
    const disable = async () => {
      if (await clearAlerts()) {
        close()
        toast('已关闭并撤销此处安排的系统提醒')
      }
    }
    modal(
      '系统提醒',
      `<div class="stack pl-form"><h3>${enabled ? '已开启' : '未开启'} · ${esc(state.info.status.data.account_name || '当前账号')}</h3>
      <p>仅提醒你主动设定的时间。锁屏只显示提醒类别，不显示姓名、标题或正文。</p>
      <label class="pl-check"><input type="checkbox" id="al-planner"${mask & 1 ? ' checked' : ''}>个人日程与待办</label>
      <label class="pl-check"><input type="checkbox" id="al-notice"${mask & 2 ? ' checked' : ''}>通知中心的稍后提醒</label>
      ${hint(text, 'info')}
      <small>安排未来七天内最近的 32 个时刻，同类同时刻合并。切换账号或退出时清除。仅同步本机设置，不接收平台推送，不在后台检查收件箱。</small>
      <div class="row wrap">${enabled ? btn('关闭系统提醒', disable, 'btn-outline') : btn('取消', close, 'btn-outline')}
       ${btn(enabled ? '更新安排' : kind === 'demo' ? '模拟开启' : '确认开启', submit, 'btn', 'bell')}</div></div>`,
    )
  }
  function refreshActive() {
    if (active && !document.hidden) void syncAlerts()
  }
  document.addEventListener('visibilitychange', refreshActive)
  setInterval(refreshActive, 60000)
  return { syncAlerts, clearAlerts, alertSettings }
}
