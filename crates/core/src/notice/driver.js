// Fixed document adapter. All values supplied by Rust are data, never selectors or code.
function noticeDriver(input) {
  const { op, id, title, uid, message, action, deadline } = input
  const stop = (result) => ({ result })
  if (
    location.origin !== 'https://notice.chaoxing.com' ||
    !location.pathname.startsWith('/pc/notice/') ||
    Date.now() >= deadline * 1000
  )
    return stop('wrong_page')
  const all = (root, selector) => Array.from(root.querySelectorAll(selector))
  const text = (node) => (node?.innerText || '').trim()
  const visible = (node) => {
    if (!node || !node.isConnected || node.closest('[hidden],[aria-hidden=true],[inert]')) return false
    const style = node.ownerDocument.defaultView.getComputedStyle(node)
    return node.getClientRects().length > 0 && style.visibility === 'visible' && style.opacity !== '0'
  }
  const active = (node) => visible(node) && !node.matches(':disabled,[aria-disabled=true],.disabled')
  const only = (nodes) => (nodes.length === 1 ? nodes[0] : null)
  const attr = (el, names) => {
    const values = names.map((name) => el.getAttribute(name)).filter(Boolean)
    return new Set(values).size === 1 ? values[0] : ''
  }
  const blocked = (root) =>
    all(root, 'input[type=password],.captcha,.verify-code,[role=alertdialog],.layui-layer-dialog').some(
      visible,
    )
  const guarded = (el) =>
    !el.closest(
      '.notice-content,.noticeContent,.notice-body,.reply-content,.comment-content,[contenteditable=true]',
    )
  const exact = (root, selectors, expected) =>
    all(root, selectors).some(
      (el) => visible(el) && guarded(el) && text(el).replace(/\s+/gu, ' ') === expected,
    )
  const titleClass = '.notice-title,.noticeTitle,.notice_name,.title,[data-role="notice-title"],h1,h2,h3'
  const same = (item) =>
    attr(item, ['data-notice-id', 'noticeid', 'data-noticeid', 'data-id']) === id &&
    exact(item, titleClass, title)
  if (blocked(document)) return stop('blocked')
  if (op === 'list' || op === 'open') {
    if (location.pathname !== '/pc/notice/myNotice') return stop('wrong_page')
    const candidates = all(
      document,
      '.notice-item,.noticeItem,.notice_list li,.notice-list li,.noticeList li,li[noticeid],li[data-notice-id],tr[noticeid],tr[data-notice-id]',
    ).filter((row) => visible(row) && guarded(row) && same(row))
    if (candidates.length === 0) return stop('loading')
    const row = only(candidates)
    if (!row) return stop('ambiguous')
    if (op === 'list') return stop('ready')
    const titleNode = only(
      all(row, titleClass).filter(
        (el) => visible(el) && guarded(el) && text(el).replace(/\s+/gu, ' ') === title,
      ),
    )
    if (!active(titleNode) || titleNode.closest('form,[download],[target="_blank"]')) return stop('blocked')
    const link = titleNode.closest('a[href]')
    if (link && link.getAttribute('href') !== '#') {
      let url
      try {
        url = new URL(link.href)
      } catch {
        return stop('blocked')
      }
      if (
        url.origin !== location.origin ||
        !url.pathname.startsWith('/pc/notice/') ||
        !['noticeId', 'id'].some((k) => url.searchParams.get(k) === id)
      )
        return stop('blocked')
    }
    titleNode.click()
    return stop('opened')
  }
  const docs = [document]
  for (const frame of all(document, 'iframe').filter(visible)) {
    try {
      const doc = frame.contentDocument
      if (doc && doc.location.origin === location.origin && doc.location.pathname.startsWith('/pc/notice/'))
        docs.push(doc)
    } catch {
      /* never inspect a cross-origin document */
    }
  }
  const views = docs
    .flatMap((doc) =>
      all(doc, '.notice-detail,.noticeDetail,.notice_detail,#noticeDetail,[data-role="notice-detail"]'),
    )
    .filter((root) => visible(root) && guarded(root) && same(root))
  if (!views.length) return stop('loading')
  const view = only(views)
  if (!view || blocked(view.ownerDocument)) return stop('blocked')
  const controls = (root, labels) =>
    only(
      all(root, 'button,a,[role=button],input[type=button]').filter(
        (el) =>
          active(el) &&
          guarded(el) &&
          !el.closest('[download],[target="_blank"]') &&
          (!el.hasAttribute('href') ||
            ['', '#', 'javascript:void(0);', 'javascript:void(0)'].includes(el.getAttribute('href'))) &&
          labels.includes(el.tagName === 'INPUT' ? el.value : text(el)),
      ),
    )
  if (action === 'receipt') {
    const footer = only(
      all(view, '.notice-actions,.notice-footer,.notice-receipt,[data-role="receipt"]').filter(
        (el) => visible(el) && guarded(el),
      ),
    )
    if (!footer) return stop('manual')
    if (op === 'observe') {
      const acknowledged = exact(
        footer,
        '.receipt-status,.read-status,[data-role="receipt-status"]',
        '已确认收到',
      )
      return stop(acknowledged ? 'acknowledged' : 'loading')
    }
    const button = controls(footer, ['确认收到', '确认回执', '确认已读', '我已阅读'])
    if (!button) return stop('manual')
    if (op === 'inspect') return stop('ready')
    if (op !== 'send') return stop('blocked')
    button.click()
    return stop('sent')
  }
  if (action !== 'reply') return stop('blocked')
  const matches = all(
    view,
    '.notice-replies .reply-item,.comment-list .comment-item,[data-role="notice-reply"]',
  ).filter(
    (el) =>
      visible(el) &&
      guarded(el) &&
      attr(el, ['data-uid', 'data-puid', 'puid']) === uid &&
      all(el, '.reply-content,.comment-content,[data-role="reply-text"]').some(
        (n) => visible(n) && text(n) === message,
      ),
  )
  if (op === 'observe') {
    const reply = only(matches)
    const saved = reply && attr(reply, ['data-reply-id', 'data-comment-id', 'replyid'])
    return stop(
      saved && /^[1-9][0-9]{0,23}$/.test(saved) && !reply.matches('.pending,.sending,.failed')
        ? 'replied'
        : 'loading',
    )
  }
  if (matches.length) return stop('duplicate')
  const form = only(
    all(view, '.notice-reply,.reply-box,.comment-box,[data-role="reply-editor"]').filter(
      (el) => visible(el) && guarded(el),
    ),
  )
  if (
    !form ||
    all(form, 'input[type=file],.attachment,.file-list').some(
      (el) => el.files?.length || el.childElementCount,
    )
  )
    return stop('manual')
  const edit = only(all(form, 'textarea,[contenteditable="true"]').filter(active))
  const button = controls(form, ['回复', '发送', '发表评论', '发表', '发布回复'])
  if (!edit || edit.readOnly || !message) return stop('manual')
  const current = () => (edit.tagName === 'TEXTAREA' ? edit.value : edit.innerText)
  if (op === 'send') {
    if (!button || current() !== message) return stop('changed')
    button.click()
    return stop('sent')
  }
  if (current() !== '' || edit.querySelector('img,video,iframe')) return stop('occupied')
  if (op === 'inspect') return stop('ready')
  if (op !== 'fill') return stop('blocked')
  edit.focus()
  if (edit.tagName === 'TEXTAREA') edit.value = message
  else edit.textContent = message
  edit.dispatchEvent(new edit.ownerDocument.defaultView.Event('input', { bubbles: true }))
  return stop(current() === message ? 'filled' : 'changed')
}
