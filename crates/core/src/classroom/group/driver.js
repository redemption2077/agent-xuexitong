// Evaluated only in the dedicated, foreground official task page.
// All arguments come from the Rust controller. No API calls, page globals, HTML or injected script.
(input) => {
  const reply = (result) => ({ result })
  if (window !== top || location.href !== input.url || location.origin !== 'https://mobilelearn.chaoxing.com')
    return reply('wrong_page')
  if (!document.body || document.readyState === 'loading') return reply('loading')
  if (Date.now() >= input.deadline * 1000) return reply('changed')
  const all = (selector) => Array.from(document.querySelectorAll(selector))
  const visible = (el) => {
    if (!el.getClientRects().length || el.closest('[hidden],[inert],[aria-hidden="true"]')) return false
    for (let n = el; n; n = n.parentElement) {
      const css = getComputedStyle(n)
      if (css.visibility !== 'visible' || Number(css.opacity) === 0 || css.display === 'none') return false
    }
    return true
  }
  const enabled = (el) =>
    !el.matches(':disabled,[readonly]') &&
    !el.closest('[aria-disabled="true"], [aria-readonly="true"],.disabled') &&
    getComputedStyle(el).pointerEvents !== 'none'
  const reachable = (el) => {
    el.scrollIntoView({ behavior: 'instant', block: 'nearest', inline: 'nearest' })
    const box = el.getBoundingClientRect()
    const x = (Math.max(0, box.left) + Math.min(innerWidth, box.right)) / 2
    const y = (Math.max(0, box.top) + Math.min(innerHeight, box.bottom)) / 2
    const hit = document.elementFromPoint(x, y)
    return hit && (el === hit || el.contains(hit))
  }
  const page = document.body.innerText
  if (!page.trim()) return reply('loading')
  if (input.op === 'open') return reply('opened')
  if (
    /请先登录|重新登录|账号登录|验证码|人脸识别|活体检测|拖动滑块|安全验证|仅限.*客户端|无提交权限|已提交|已批阅|活动已结束|已截止|无法提交/.test(page) ||
    (!input.is_leader && /仅.*组长.*可提交/.test(page)) ||
    all('dialog[open], [role="dialog"], [role="alertdialog"], [aria-modal="true"], input[type=password], iframe').some(visible)
  ) return reply('blocked')

  // Compare any page-supplied identifiers too. A URL match alone is insufficient for a write.
  const ids = (keys) => all('input[type="hidden"]').filter((v) => keys.includes(v.name) || keys.includes(v.id))
  const expected = new URL(input.url).searchParams
  for (const [keys, value] of [
    [['activeId', 'activeid'], expected.get('activeId')],
    [['courseId', 'courseid'], expected.get('courseId')],
    [['classId', 'clazzId', 'clazzid'], expected.get('classId')],
    [['uid', 'puid', 'userId'], input.uid],
    [['groupId', 'taskGroupId'], input.group_id],
  ]) {
    if (ids(keys).some((el) => el.value && el.value !== value)) return reply('wrong_page')
  }
  const compact = (str) => str.replace(/\s/g, '')
  const contains = (text) => !!compact(text) && compact(page).includes(compact(text))
  if (
    !ids(['uid', 'puid', 'userId']).some((el) => el.value === input.uid) ||
    !contains(input.title) ||
    (input.group_id && !ids(['groupId', 'taskGroupId']).some((el) => el.value === input.group_id))
  ) return reply('manual')

  const fields = all('textarea, [contenteditable="true"], [contenteditable="plaintext-only"]').filter(visible)
  if (fields.length === 0) return reply('loading')
  if (fields.length !== 1) return reply('manual')
  const field = fields[0]
  const area = field.tagName === 'TEXTAREA'
  const description = [
    field.id, field.getAttribute('name'), field.getAttribute('aria-label'),
    field.getAttribute('placeholder'), field.getAttribute('data-placeholder'),
    ...(field.labels ? Array.from(field.labels, (e) => e.innerText) : []),
  ].join(' ')
  if (!enabled(field) || !/答案|作答|任务|作品|成果|answer|taskContent/i.test(description) ||
      /评语|评论|回复|讨论|反馈|搜索|comment|reply|search/i.test(description)) return reply('manual')
  if (all('input[type=file]').some((e) => e.files.length) ||
      all('input[type=hidden]').some((e) => /attachment|fileIds?|objectIds?|noteId/i.test(e.name || e.id) && !['','[]','0'].includes(e.value)) ||
      all('[data-attachment], [data-objectid], .attachment, .file-list li').some(visible) ||
      (!area && field.querySelector(':not(br,p,div,span)'))) return reply('occupied')
  const text = () => area ? field.value : field.innerText
  const empty = () => area ? text() === '' : !field.textContent && !text().trim()
  if (input.op === 'inspect') return reply(empty() ? 'ready' : 'occupied')
  if (!input.text || typeof input.text !== 'string' || (area && field.maxLength >= 0 && input.text.length > field.maxLength))
    return reply('manual')
  if (input.op === 'fill') {
    if (!empty()) return reply('occupied')
    if (!reachable(field)) return reply('blocked')
    // Fire the editor's ordinary input events without interpreting the text as markup.
    if (!field.dispatchEvent(new InputEvent('beforeinput', { bubbles: true, cancelable: true, inputType: 'insertText', data: input.text })))
      return reply('blocked')
    if (!field.isConnected || !empty() || !visible(field) || !enabled(field) || location.href !== input.url) return reply('changed')
    if (area) field.value = input.text
    else field.innerText = input.text
    field.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: input.text }))
    field.dispatchEvent(new Event('change', { bubbles: true }))
    return reply(field.isConnected && text() === input.text ? 'filled' : 'changed')
  }
  if (text() !== input.text) return reply('changed')
  if (input.op === 'check') return reply('filled')
  if (input.op !== 'click') return reply('manual')
  const submit = all('button, input[type=submit], input[type=button], [role=button], a').filter(
    (el) => visible(el) && /^(提交|提交任务|提交作品|提交答案|提交成果)$/.test(compact(el.innerText || el.value || '')),
  )
  if (submit.length !== 1 || !enabled(submit[0])) return reply('manual')
  const button = submit[0]
  if (!reachable(button)) return reply('blocked')
  const form = field.form || field.closest('form')
  if (!form && compact(button.innerText || button.value || '') === '提交') return reply('manual')
  if ((button.form || button.closest('form')) !== form || button.hasAttribute('formaction') ||
      (form && (new URL(form.action || location.href, location.href).origin !== location.origin || !form.matches(':valid'))) ||
      (button.tagName === 'A' && !['', '#'].includes(button.getAttribute('href') || ''))) return reply('manual')
  if (Date.now() >= input.deadline * 1000 || location.href !== input.url || text() !== input.text)
    return reply('changed')
  button.click()
  return reply('clicked')
}
