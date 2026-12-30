// Evaluated only in the dedicated, foreground official task page.
// All arguments come from the Rust controller. No API calls, page globals, HTML or injected script.
async (input) => {
  const reply = (result) => ({ result })
  if (
    window !== top ||
    location.href !== input.url ||
    location.origin !== 'https://mobilelearn.chaoxing.com'
  )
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
  const teamAction = /^(join|create)(_|$)/.test(input.op)
  const creation = input.op === 'create_fill' || input.op === 'create'
  const dialogs = all('dialog[open], [role="dialog"], [role="alertdialog"], [aria-modal="true"]').filter(
    visible,
  )
  if (
    document.visibilityState === 'hidden' ||
    /请先登录|重新登录|账号登录|验证码|人脸识别|活体检测|拖动滑块|安全验证|仅限.*客户端|活动已结束|已截止/.test(
      page,
    ) ||
    (!teamAction &&
      (/无提交权限|已提交|已批阅|无法提交/.test(page) ||
        (!input.is_leader && /仅.*组长.*可提交/.test(page)))) ||
    dialogs.length > (creation ? 1 : 0) ||
    all('input[type=password], iframe').some(visible)
  )
    return reply('blocked')
  const safeForm = (form) =>
    !form ||
    (new URL(form.action || location.href, location.href).origin === location.origin &&
      !form.querySelector('[formaction]'))
  const safeButton = (button) =>
    enabled(button) &&
    button.isConnected &&
    reachable(button) &&
    safeForm(button.form || button.closest('form')) &&
    !button.hasAttribute('formaction') &&
    (button.tagName !== 'A' || ['', '#'].includes(button.getAttribute('href') || ''))
  const buttons = (pattern) =>
    all('button, input[type=submit], input[type=button], [role=button], a').filter(
      (el) => visible(el) && pattern.test((el.innerText || el.value || '').replace(/\s/g, '')),
    )
  // Compare any page-supplied identifiers too. A URL match alone is insufficient for a write.
  const ids = (keys) =>
    all('input[type="hidden"]').filter((v) => keys.includes(v.name) || keys.includes(v.id))
  const expected = new URL(input.url).searchParams
  const targetIds = [
    [['activeId', 'activeid'], expected.get('activeId')],
    [['courseId', 'courseid'], expected.get('courseId')],
    [['classId', 'clazzId', 'clazzid'], expected.get('classId')],
    [['uid', 'puid', 'userId'], input.uid],
    [['groupId', 'taskGroupId'], input.group_id],
  ]
  const conflict = () =>
    targetIds.some(([keys, value]) =>
      ids(keys).some(
        (el) =>
          el.value && el.value !== value && !(teamAction && keys[0] === 'groupId' && el.value === '0'),
      ),
    )
  if (conflict()) return reply('wrong_page')
  const compact = (str) => str.replace(/\s/g, '')
  const identity = () =>
    ids(['uid', 'puid', 'userId']).some((el) => el.value === input.uid) &&
    !!compact(input.title) &&
    compact(document.body.innerText).includes(compact(input.title)) &&
    (!input.group_id || ids(['groupId', 'taskGroupId']).some((el) => el.value === input.group_id))
  if (!identity()) return reply('manual')
  // Reading an attachment is asynchronous. Recheck the document as well as
  // the exact editor and account after every await and again before a click.
  const current = () =>
    location.href === input.url &&
    document.visibilityState !== 'hidden' &&
    Date.now() < input.deadline * 1000 &&
    !conflict() &&
    identity()

  if (teamAction) {
    const target = input.team
    if (!target?.name || input.group_id || /已加入|退出小组|更换小组|已满员，无法加入/.test(page))
      return reply('blocked')
    if (input.op.startsWith('join')) {
      const matches = buttons(/^(加入|加入小组|加入分组)$/).filter((button) => {
        const row = button.closest('[data-group-id],[data-group-name],.group-item,.groupItem,tr,li')
        if (!row || /已满|满员|不可加入/.test(row.innerText)) return false
        const label =
          row.dataset.groupName ||
          row.querySelector('.group-name,.groupName,[data-name],td')?.innerText?.trim()
        const id = row.dataset.groupId || button.dataset.groupId
        return (
          label === target.name && row.innerText.includes(target.name) && (!target.id || id === target.id)
        )
      })
      if (matches.length !== 1 || !safeButton(matches[0])) return reply('manual')
      if (input.op === 'join_inspect') return reply('ready')
      if (!current() || input.op !== 'join') return reply('changed')
      matches[0].click()
      return reply('clicked')
    }
    const fields = all(
      'input[name="groupName"], input#groupName, input[placeholder*="小组名"],input[placeholder*="分组名"]',
    ).filter(visible)
    const entry = buttons(/^(新建分组|新建小组)$/)
    if (input.op === 'create_inspect' || input.op === 'create_begin') {
      if (fields.length === 1 && fields[0].value === '' && enabled(fields[0]))
        return reply(input.op === 'create_inspect' ? 'ready' : 'opened')
      if (fields.length || entry.length !== 1 || !safeButton(entry[0]) || entry[0].type === 'submit')
        return reply('manual')
      if (input.op === 'create_inspect') return reply('ready')
      if (!current()) return reply('changed')
      entry[0].click()
      return reply('opened')
    }
    if (fields.length !== 1 || !enabled(fields[0]) || !reachable(fields[0])) return reply('manual')
    const field = fields[0]
    const editor = field.closest('form,dialog,[role=dialog],.group-editor,[data-group-editor]')
    if (
      !editor ||
      (dialogs.length && !dialogs[0].contains(field)) ||
      !safeForm(field.form) ||
      editor.querySelector(
        'input[type=checkbox]:checked, input[type=radio]:checked,select,[data-member-id],.selected-member,[name=memberIds],[name=userIds]',
      )
    )
      return reply('blocked')
    if (input.op === 'create_fill') {
      if (
        !current() ||
        field.value !== '' ||
        (field.maxLength >= 0 && target.name.length > field.maxLength)
      )
        return reply('occupied')
      field.value = target.name
      field.dispatchEvent(new Event('input', { bubbles: true }))
      field.dispatchEvent(new Event('change', { bubbles: true }))
      return reply(field.isConnected && field.value === target.name ? 'filled' : 'changed')
    }
    const submit = buttons(/^(创建小组|创建分组|确认创建|完成建组|新建分组)$/).filter((b) =>
      editor.contains(b),
    )
    if (
      input.op !== 'create' ||
      submit.length !== 1 ||
      !safeButton(submit[0]) ||
      !current() ||
      field.value !== target.name ||
      !field.isConnected
    )
      return reply('manual')
    submit[0].click()
    return reply('clicked')
  }

  const fields = all('textarea, [contenteditable="true"], [contenteditable="plaintext-only"]').filter(
    visible,
  )
  if (fields.length === 0) return reply('loading')
  if (fields.length !== 1) return reply('manual')
  const field = fields[0]
  const area = field.tagName === 'TEXTAREA'
  const description = [
    field.id,
    field.getAttribute('name'),
    field.getAttribute('aria-label'),
    field.getAttribute('placeholder'),
    field.getAttribute('data-placeholder'),
    ...(field.labels ? Array.from(field.labels, (e) => e.innerText) : []),
  ].join(' ')
  if (
    !enabled(field) ||
    !/答案|作答|任务|作品|成果|answer|taskContent/i.test(description) ||
    /评语|评论|回复|讨论|反馈|搜索|comment|reply|search/i.test(description)
  )
    return reply('manual')
  const form = field.form || field.closest('form')
  if (!safeForm(form)) return reply('manual')
  const controls = all('input[type=file]')
  const files = controls.filter((el) => el.files.length)
  const hidden = all('input[type=hidden]').some(
    (e) =>
      /attachment|fileIds?|objectIds?|noteId/i.test(e.name || e.id) && !['', '[]', '0'].includes(e.value),
  )
  const chips = all('[data-attachment], [data-objectid], .attachment, .file-list li').filter(visible)
  const expectedFile = input.file
  const checking = expectedFile && ['file_check', 'click'].includes(input.op)
  if (
    (!area && field.querySelector(':not(br,p,div,span)')) ||
    hidden ||
    (!checking && (files.length || chips.length))
  )
    return reply('occupied')
  let uploader, hit, verifiedFile
  if (expectedFile) {
    const candidates = controls.filter((el) => {
      if (el.disabled || el.hasAttribute('webkitdirectory') || (el.form || el.closest('form')) !== form)
        return false
      const name = [
        el.name,
        el.id,
        el.getAttribute('aria-label'),
        ...Array.from(el.labels || [], (v) => v.innerText),
      ].join(' ')
      return (
        /附件|作品|文件|attachment|taskfile|upload/i.test(name) &&
        !/头像|评语|评论|回复|avatar|comment|reply/i.test(name)
      )
    })
    if (candidates.length !== 1) return reply('manual')
    uploader = candidates[0]
    hit = visible(uploader) ? uploader : Array.from(uploader.labels || []).find(visible)
    const accepted = uploader.accept
      .split(',')
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean)
    if (
      !hit ||
      !enabled(hit) ||
      (accepted.length &&
        !accepted.some(
          (type) =>
            type === expectedFile.mime ||
            type === '*/*' ||
            (type.endsWith('/*') && expectedFile.mime.startsWith(type.slice(0, -1))) ||
            (type.startsWith('.') && expectedFile.name.toLowerCase().endsWith(type)),
        ))
    )
      return reply('manual')
    if (
      checking &&
      (files.length !== 1 ||
        files[0] !== uploader ||
        uploader.files.length !== 1 ||
        chips.length > 1 ||
        (chips.length && !chips[0].innerText.includes(expectedFile.name)))
    )
      return reply('changed')
  }
  const text = () => (area ? field.value : field.innerText)
  const empty = () =>
    input.previous ? text() === input.previous : area ? text() === '' : !field.textContent && !text().trim()
  if (input.op === 'inspect') return reply(empty() ? 'ready' : 'occupied')
  if (
    !input.text ||
    typeof input.text !== 'string' ||
    (area && field.maxLength >= 0 && input.text.length > field.maxLength)
  )
    return reply('manual')
  if (input.op === 'fill') {
    if (!empty()) return reply('occupied')
    if (!reachable(field)) return reply('blocked')
    // Fire the editor's ordinary input events without interpreting the text as markup.
    if (
      !field.dispatchEvent(
        new InputEvent('beforeinput', {
          bubbles: true,
          cancelable: true,
          inputType: 'insertText',
          data: input.text,
        }),
      )
    )
      return reply('blocked')
    if (!field.isConnected || !empty() || !visible(field) || !enabled(field) || !current())
      return reply('changed')
    if (area) field.value = input.text
    else field.innerText = input.text
    field.dispatchEvent(
      new InputEvent('input', { bubbles: true, inputType: 'insertText', data: input.text }),
    )
    field.dispatchEvent(new Event('change', { bubbles: true }))
    return reply(field.isConnected && text() === input.text ? 'filled' : 'changed')
  }
  if (text() !== input.text) return reply('changed')
  if (input.op === 'check') return reply('filled')
  if (expectedFile) {
    const block = 256 * 1024
    const total = expectedFile.bytes
    const large = total > block
    if (
      !Number.isInteger(total) ||
      total <= 0 ||
      total > 8 * 1024 * 1024 ||
      !/^[a-f0-9]{64}$/.test(expectedFile.sha256) ||
      (large ? !/^[A-Za-z0-9_-]{32}$/.test(input.transfer || '') : !!input.transfer) ||
      typeof DataTransfer !== 'function'
    )
      return reply('manual')
    const sameEditor = () =>
      current() &&
      field.isConnected &&
      visible(field) &&
      enabled(field) &&
      text() === input.text &&
      uploader.isConnected &&
      !uploader.disabled &&
      (uploader.form || uploader.closest('form')) === form &&
      safeForm(form) &&
      enabled(hit)
    const unpack = (value) => Uint8Array.from(atob(value), (c) => c.charCodeAt(0))
    const key = large ? Symbol.for('axxt-group-' + input.transfer) : null
    const hashMatches = async (bytes) => {
      if (bytes.length !== total) return false
      if (!globalThis.crypto?.subtle) return true
      const digest = await crypto.subtle.digest('SHA-256', bytes)
      return (
        Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('') ===
        expectedFile.sha256
      )
    }
    if (input.op === 'part') {
      // Only stage bytes on this still-empty, authorized picker. No event or
      // remote upload can occur until the one final attachment operation.
      if (!large || !sameEditor() || !input.encoded || uploader.files.length) return reply('changed')
      if (input.offset === 0 && !uploader[key]) {
        const buffer = { hash: expectedFile.sha256, offset: 0, pieces: [] }
        Object.defineProperty(uploader, key, { value: buffer, configurable: true })
        setTimeout(
          () => {
            if (uploader[key] === buffer) delete uploader[key]
          },
          Math.max(0, input.deadline * 1000 - Date.now()),
        )
      }
      const buffer = uploader[key]
      if (
        !buffer ||
        buffer.hash !== expectedFile.sha256 ||
        buffer.offset !== input.offset ||
        buffer.file ||
        buffer.offset >= total
      )
        return reply('changed')
      const bytes = unpack(input.encoded)
      if (bytes.length !== Math.min(block, total - buffer.offset)) return reply('changed')
      buffer.pieces.push(bytes)
      buffer.offset += bytes.length
      return reply('staged')
    }
    if (input.op === 'attach') {
      if (!sameEditor() || !reachable(hit) || uploader.files.length) return reply('changed')
      let bytes
      if (large) {
        const buffer = uploader[key]
        if (
          !buffer ||
          buffer.hash !== expectedFile.sha256 ||
          buffer.offset !== total ||
          buffer.file ||
          input.encoded
        )
          return reply('changed')
        bytes = new Uint8Array(await new Blob(buffer.pieces).arrayBuffer())
        buffer.pieces = []
      } else {
        if (!input.encoded) return reply('manual')
        bytes = unpack(input.encoded)
      }
      if (!(await hashMatches(bytes)) || !sameEditor() || uploader.files.length) return reply('changed')
      const dt = new DataTransfer()
      const file = new File([bytes], expectedFile.name, { type: expectedFile.mime })
      if (large) {
        const buffer = uploader[key]
        if (!buffer || buffer.file) return reply('changed')
        // Keep an immutable source for byte-for-byte readback, also in
        // isolated documents that do not provide Web Crypto.
        Object.defineProperty(buffer, 'file', { value: file })
      }
      dt.items.add(file)
      uploader.files = dt.files
      if (!sameEditor() || uploader.files.length !== 1) return reply('changed')
      // Some uploaders initiate transfer on either input or change. Dispatch
      // the single change event only, never a second upload or a retry.
      uploader.dispatchEvent(new Event('change', { bubbles: true }))
      return reply(uploader.isConnected && uploader.files.length === 1 ? 'attached' : 'uncertain')
    }
    if (!checking) return reply('manual')
    const selected = uploader.files[0]
    if (
      !selected ||
      selected.name !== expectedFile.name ||
      selected.size !== total ||
      selected.type !== expectedFile.mime
    )
      return reply('changed')
    const source = large ? uploader[key]?.file : input.encoded
    if (!source) return reply('changed')
    const original = large ? new Uint8Array(await source.arrayBuffer()) : unpack(source)
    const observed = new Uint8Array(await selected.arrayBuffer())
    if (
      original.length !== total ||
      !(await hashMatches(observed)) ||
      !observed.every((byte, i) => byte === original[i]) ||
      !sameEditor() ||
      uploader.files.length !== 1 ||
      uploader.files[0] !== selected
    )
      return reply('changed')
    verifiedFile = selected
    if (input.op === 'file_check') return reply('attached')
    if (large) delete uploader[key]
    // A native multipart form can submit the File. For a custom uploader, wait
    // for an explicit, single completed attachment row before enabling submit.
    if (
      !(form && form.method === 'post' && form.enctype === 'multipart/form-data' && uploader.name) &&
      !(chips.length === 1 && /已上传|上传成功/.test(chips[0].innerText))
    )
      return reply('manual')
  }
  if (!['click', 'draft'].includes(input.op)) return reply('manual')
  const save = input.op === 'draft'
  const submit = buttons(
    save ? /^(暂存|暂存草稿|保存草稿|存为草稿)$/ : /^(提交|提交任务|提交作品|提交答案|提交成果)$/,
  )
  if (submit.length !== 1 || !enabled(submit[0])) return reply('manual')
  const button = submit[0]
  if (!safeButton(button)) return reply('blocked')
  if (!form && compact(button.innerText || button.value || '') === '提交') return reply('manual')
  if ((button.form || button.closest('form')) !== form || (form && !form.matches(':valid')))
    return reply('manual')
  if (save && button.type === 'submit' && form) return reply('manual')
  if (
    expectedFile &&
    (uploader.files.length !== 1 || uploader.files[0] !== verifiedFile || !uploader.isConnected)
  )
    return reply('changed')
  if (!current() || !field.isConnected || text() !== input.text) return reply('changed')
  button.click()
  return reply('clicked')
}
