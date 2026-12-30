// This module owns just five view preferences. No student identifiers,
// application credentials, drafts, or other storage keys are read or erased.
const key = 'axxt.appearance.v1'
const defaults = Object.freeze({
  theme: 'system',
  size: 'standard',
  spacing: 'standard',
  reduce_motion: false,
  touch: false,
})
const choices = {
  theme: [
    ['system', '跟随系统'],
    ['light', '浅色'],
    ['dark', '深色'],
  ],
  size: [
    ['standard', '标准'],
    ['large', '较大'],
    ['xlarge', '特大'],
  ],
  spacing: [
    ['standard', '默认'],
    ['relaxed', '舒展'],
    ['wide', '宽松'],
  ],
}
function validated(raw) {
  if (
    !raw ||
    Array.isArray(raw) ||
    Object.keys(raw).length !== 5 ||
    !Object.keys(choices).every((name) => choices[name].some(([v]) => v === raw[name])) ||
    typeof raw.reduce_motion !== 'boolean' ||
    typeof raw.touch !== 'boolean'
  )
    throw new Error('invalid appearance settings')
  return { ...raw }
}
const isDefault = (prefs) => Object.keys(defaults).every((field) => prefs[field] === defaults[field])

export function createAppearanceUI({ $, state, api, esc, icon, btn, panel }) {
  const root = document.documentElement
  const dark = window.matchMedia('(prefers-color-scheme: dark)')
  const motion = window.matchMedia('(prefers-reduced-motion: reduce)')
  let prefs = { ...defaults },
    mode = 'browser',
    saving = Promise.resolve(),
    generation = 0,
    paletteChange = 0,
    status = ''
  function browserValue() {
    const saved = window.localStorage.getItem(key)
    return saved ? validated(JSON.parse(saved)) : { ...defaults }
  }
  function setText(selector, value) {
    const node = $(selector)
    if (node && node.textContent !== value) node.textContent = value
  }
  function announce(message) {
    status = message
    setText('#ap-status', message)
  }
  function apply() {
    const actual = prefs.theme === 'system' ? (dark.matches ? 'dark' : 'light') : prefs.theme
    if (root.dataset.axTheme && root.dataset.axTheme !== actual) {
      // Foreground and surface must change together, including buttons that
      // normally animate hover colors. A cross-fade can make text disappear.
      root.dataset.axRecolor = 'true'
      const change = ++paletteChange
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (change === paletteChange) delete root.dataset.axRecolor
        }),
      )
    }
    root.dataset.axTheme = actual
    root.dataset.axSize = prefs.size
    root.dataset.axSpacing = prefs.spacing
    root.dataset.axMotion = prefs.reduce_motion || motion.matches ? 'reduced' : 'normal'
    root.dataset.axTouch = prefs.touch ? 'large' : 'standard'
    $('meta[name="color-scheme"]')?.setAttribute('content', actual)
    $('meta[name="theme-color"]')?.setAttribute('content', actual === 'dark' ? '#101824' : '#f4f6fa')
    const settings = $('#ap-settings')
    if (!settings) return
    const nav = $('.nav-sections')
    const selected = nav?.querySelector('.navbtn.selected')
    if (nav && selected) {
      const end = selected.getBoundingClientRect().bottom - nav.getBoundingClientRect().bottom
      if (end > 0) nav.scrollTop += end
    }
    for (const field of settings.querySelectorAll('input[data-ap]')) {
      const name = field.dataset.ap
      field.checked = field.type === 'checkbox' ? prefs[name] : field.value === prefs[name]
    }
    setText(
      '#ap-effective',
      (prefs.theme === 'system' ? '随系统 · ' : '') + (actual === 'dark' ? '深色' : '浅色'),
    )
    setText('#ap-demo-size', { standard: '标准字号', large: '较大字号', xlarge: '特大字号' }[prefs.size])
    setText(
      '#ap-motion-tip',
      motion.matches
        ? '系统已要求减少动效。即使关闭此选项，应用也会遵循系统设置。'
        : '关闭界面转场、按钮位移和加载旋转。',
    )
    setText('#ap-status', status)
  }
  try {
    prefs = browserValue()
  } catch {
    status = '未能读取本地偏好，正在使用默认外观。'
  }
  apply()
  for (const query of [dark, motion]) {
    if (query.addEventListener) query.addEventListener('change', apply)
    else query.addListener?.(apply)
  }
  // Local application windows retain their settings across ephemeral WebViews
  // and changing localhost ports. Public/read-only clients remain browser-local.
  async function restore() {
    const epoch = ++generation
    await saving
    if (epoch !== generation) return
    mode = state.info?.local && !state.info.read_only ? 'device' : 'browser'
    try {
      const restored = mode === 'device' ? validated(await api('appearance')) : browserValue()
      if (generation !== epoch) return
      prefs = restored
      status = ''
    } catch {
      if (generation !== epoch) return
      status = '无法读取已保存的外观，仍可在本页调整或恢复默认。'
    }
    apply()
  }
  window.addEventListener('storage', (event) => {
    if (mode !== 'browser' || event.key !== key) return
    try {
      prefs = event.newValue ? validated(JSON.parse(event.newValue)) : { ...defaults }
      status = ''
      apply()
    } catch {
      announce('浏览器里的外观偏好格式无效，已保留当前显示。')
    }
  })
  function save(next) {
    const epoch = ++generation
    const snapshot = validated(next)
    const local = mode === 'device'
    const erase = isDefault(snapshot)
    prefs = snapshot
    apply()
    announce('正在保存…')
    saving = saving.then(async () => {
      try {
        if (local) await api('appearance', snapshot)
        else if (erase) window.localStorage.removeItem(key)
        else window.localStorage.setItem(key, JSON.stringify(snapshot))
        if (generation === epoch)
          announce(erase ? '已恢复默认并清除外观偏好。' : local ? '已保存到此设备。' : '已保存到此浏览器。')
      } catch {
        if (generation === epoch)
          announce(
            erase ? '已恢复当前显示，清除保存的偏好失败，请重试。' : '当前显示已调整，但偏好未保存，请重试。',
          )
      }
    })
    return saving
  }
  document.addEventListener('change', (event) => {
    const field = event.target
    if (!(field instanceof HTMLInputElement) || !field.isConnected || !field.closest('#ap-settings')) return
    const name = field.dataset.ap
    if (!Object.hasOwn(defaults, name)) return
    const value = field.type === 'checkbox' ? field.checked : field.value
    if (prefs[name] !== value) save({ ...prefs, [name]: value })
  })
  const skip = document.createElement('button')
  skip.type = 'button'
  skip.textContent = '跳到主要内容'
  skip.className = 'ap-skip'
  skip.addEventListener('click', () => {
    const main = $('#content') || $('#app main')
    if (!main) return
    main.setAttribute('tabindex', '-1')
    main.focus({ preventScroll: true })
    window.scrollTo({ top: 0, behavior: 'instant' })
  })
  document.body.prepend(skip)
  const option = (name, value, label) => {
    const checked = prefs[name] === value ? 'checked' : ''
    const image =
      name === 'theme'
        ? `<span class="ap-mini ap-mini-${value}" aria-hidden="true"><i></i><i></i><i></i></span>`
        : ''
    return `<label class="ap-choice">${image}<span class="ap-caption"><input type="radio" data-ap="${name}" name="ap-${name}" value="${value}" ${checked}><span>${label}</span></span></label>`
  }
  const fieldset = (
    name,
    legend,
  ) => `<fieldset class="ap-set ap-${name}"><legend>${legend}</legend><div class="ap-options">
    ${choices[name].map(([value, label]) => option(name, value, label)).join('')}</div></fieldset>`
  const toggle = (name, label, tip) => `<label class="ap-toggle"><span class="grow"><strong>${label}</strong>
       <small id="ap-${name === 'reduce_motion' ? 'motion' : 'touch'}-tip">${tip}</small></span>
       <input type="checkbox" data-ap="${name}" aria-label="${label}" aria-describedby="ap-${name === 'reduce_motion' ? 'motion' : 'touch'}-tip" ${prefs[name] ? 'checked' : ''}></label>`
  function page() {
    const controls = panel(
      '显示与排版',
      `<div class="ap-controls">
      ${fieldset('theme', '主题')}${fieldset('size', '字号')}${fieldset('spacing', '正文行距')}</div>`,
      '<span id="ap-effective" class="pill"></span>',
    )
    const sample = panel(
      '阅读预览',
      `<div class="ap-paper">
      <div class="ap-sample-label">${icon('book')} <small>课堂笔记 · 示例</small></div>
      <h3>光线与色彩</h3><p>观察同一片树叶在阳光下和阴影里的颜色。换一个角度，再看叶面最亮的地方发生了什么变化。</p>
      </div>`,
      '<small id="ap-demo-size"></small>',
    )
    const aids = panel(
      '操作辅助',
      `<div class="ap-toggles">${toggle('touch', '放大点击区域', '增大常用按钮和选项的触摸范围。')}
      ${toggle('reduce_motion', '减少动效', '关闭界面转场、按钮位移和加载旋转。')}</div>
      <p class="ap-help">按 Tab 在控件间移动，用方向键切换选项，空格键切换开关。页面首个焦点可直接跳到主要内容。</p>`,
    )
    const scope =
      mode === 'device' ? '保存在此设备的应用中，切换账号后沿用。' : '仅保存在当前浏览器的此站点中。'
    const reset = `<section class="panel ap-reset"><h2>偏好设置</h2>
      <p>${scope}不修改系统或官方页面的设置。</p>
      ${btn('恢复默认', () => save({ ...defaults }), 'btn-outline', 'sync')}
      <small>仅清除本应用的外观偏好，保留登录、文件和学习记录。</small>
      <p class="ap-status" id="ap-status" role="status" aria-live="polite">${esc(status)}</p>
      </section>`
    requestAnimationFrame(apply)
    return `<div id="ap-settings" class="ap-layout"><div class="ap-primary">${controls}</div><div class="ap-preview">${sample}</div>
      <div class="ap-assist">${aids}</div><div class="ap-storage">${reset}</div></div>`
  }
  return { page, restore }
}
