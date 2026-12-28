// A finite set of user-visible operations. Values passed from Rust are data, never script.
async request => {
  const valid = () =>
    ['https://mooc1-api.chaoxing.com', 'https://mooc1.chaoxing.com'].includes(location.origin) &&
    location.pathname.startsWith('/exam-ans/') &&
    !location.pathname.endsWith('/examlist')
  if (!valid()) return { code: 'OFFICIAL_REQUIRED' }
  const norm = (s) =>
    String(s ?? '')
      .replace(/\s+/g, ' ')
      .trim()
  const txt = (el) => norm(el?.innerText ?? el?.textContent)
  const visible = (el) => el && el.getClientRects().length && getComputedStyle(el).visibility !== 'hidden'
  const enabled = (el) =>
    visible(el) &&
    !el.disabled &&
    el.getAttribute('aria-disabled') !== 'true' &&
    !el.classList.contains('disabled')
  const all = (root, selector) => Array.from(root.querySelectorAll(selector))
  const pick = (root, sel) => all(root, sel).find(visible)
  const nodes = '.questionLi,.questionWrap,.singleQuesId,[data-question-id]'
  const outside = (node) =>
    !node.closest(
      nodes + ',.question-title,.notice-content,[contenteditable=true],.stem_answer,.mark_name,.questionStem',
    )
  const get = (name) =>
    all(document, 'input[type=hidden]')
      .filter((n) => outside(n) && (n.name === name || n.id === name))
      .map((n) => n.value.trim())
      .filter(Boolean)
  const unique = (values) => {
    const set = new Set(values.filter(Boolean))
    return set.size > 1 ? '!' : Array.from(set)[0] || ''
  }
  function identity() {
    const url = new URL(location.href)
    const user = unique([...get('userId'), ...get('uid')])
    const paper = unique([
      ...get('testPaperId'),
      ...get('examId'),
      ...url.searchParams.getAll('tId'),
      ...url.searchParams.getAll('examId'),
    ])
    const attempt = unique([
      ...get('testUserRelationId'),
      ...get('examAnswerId'),
      ...url.searchParams.getAll('examAnswerId'),
    ])
    const label = txt(pick(document, '.examTitle,.exam-title,.paperTitle,.testPaperName,[data-exam-name]'))
    if (
      (user && user !== request.uid) ||
      [paper, attempt].includes('!') ||
      (label && label.replace(/\s+/g, '') !== request.exam.replace(/\s+/g, ''))
    )
      return null
    const id = paper || label
    if (!id) return ''
    return JSON.stringify([id, attempt])
  }
  const binding = identity()
  if (binding === null) return { code: 'TARGET_CHANGED' }
  const verification = () =>
    !!pick(
      document,
      '.verify-mask,iframe[src*="captcha"],.captcha:not([hidden]),.faceVerify,.face-verify,.verifyFace,.monitorTip,.verify-code,[data-requires-verification],input[name=verifyCode],input[name=examCode],input[name=captcha]',
    ) ||
    [
      'needFace',
      'needCaptcha',
      'faceRecognitionCompare',
      'faceDetection',
      'monitorStatus',
      'needVerify',
    ].some((k) => get(k).some((v) => !['0', 'false', '-1'].includes(v))) ||
    all(document, 'input[type=checkbox]').some(
      (e) => outside(e) && !e.checked && (e.required || /同意|承诺|已阅读/.test(txt(e.parentElement))),
    )
  const trustedButton = (node) => {
    if (!enabled(node) || !outside(node)) return false
    const href = node.getAttribute('href')
    if (!href || href === '#' || /^javascript:\s*(?:void\s*\(\s*0\s*\))?\s*;?$/i.test(href)) return true
    try {
      const u = new URL(href, location.href)
      return u.origin === location.origin && u.pathname.startsWith('/exam-ans/')
    } catch {
      return false
    }
  }
  const dialogSel = '[role=dialog],.modal,.popDiv,.popDivBox,.layui-layer,.alertDiv,.popConfirm,.dialog'
  const clickables = 'button,a,input[type=button],input[type=submit],[role=button],span[onclick],div[onclick]'
  const names = {
    start: ['开始考试', '进入考试', '继续考试', '开始答题', '继续答题'],
    next: ['下一题', '下一页'],
    previous: ['上一题', '上一页'],
    overview: ['整卷预览', '试卷预览', '预览整卷'],
    back: ['返回答题', '返回作答', '单题模式', '返回单题'],
    save: ['暂存', '暂时保存', '保存答案', '保存本题', '暂存答案'],
    submit: ['交卷', '去交卷', '提交试卷', '提交考试', '确认交卷'],
  }
  const buttonLabel = (b) => norm(b.innerText || b.value || b.getAttribute('aria-label')).replace(/\s/g, '')
  const findControl = (action, root = document) => {
    const a = all(root, clickables).filter(
      (el) =>
        trustedButton(el) &&
        names[action].includes(buttonLabel(el)) &&
        (root !== document || !el.closest(dialogSel)),
    )
    return a.length === 1 ? a[0] : null
  }
  const saving = () => !!pick(document, '[aria-busy="true"],.saving,.save-loading,.saveLoading')
  const saveText = () =>
    txt(pick(document, '.saveStatus,.save-status,.saveTime,.saveTip,.autoSaveTip,[role=status]'))
  const readTimer = () =>
    txt(
      pick(
        document,
        '#remainTime,.remainTime,#timeRemain,.countDown,.countdown,.timeCount,[data-countdown],#countDown',
      ),
    )
  const expired = () =>
    /^(?:剩余时间[：: ]*)?0{1,2}:00(?::00)?$/.test(readTimer()) ||
    get('timeOver').includes('true') ||
    get('remainTime').some((v) => v === '0')
  const blocked = () => !valid() || verification() || expired() || identity() !== binding
  const delay = (ms) => new Promise((done) => setTimeout(done, ms))
  const cleanAnswer = (t) =>
    String(t ?? '')
      .replace(/\r\n/g, '\n')
      .trim()
  const unchanged = (a, b) => {
    if (Array.isArray(a) && Array.isArray(b))
      return a.length === b.length && a.every((x, i) => unchanged(x, b[i]))
    if (a && b && typeof a === 'object' && typeof b === 'object')
      return (
        Object.keys(a).length === Object.keys(b).length &&
        Object.keys(a).every((k) => Object.hasOwn(b, k) && unchanged(a[k], b[k]))
      )
    return a === b
  }
  const editors = (node) => {
    const list = all(node, 'textarea,input[type=text],[contenteditable=true],iframe[id^="ueditor_"]').filter(
      (el) => enabled(el) && !el.readOnly,
    )
    return list
      .map((n) => {
        if (n.tagName !== 'IFRAME') return n
        try {
          const body = n.contentDocument?.body
          return body?.isContentEditable ? body : null
        } catch {
          return null
        }
      })
      .filter(Boolean)
  }
  const readInput = (n) => cleanAnswer('value' in n ? n.value : n.innerText)
  function inspectQuestion(node) {
    const id = String(
      node.getAttribute('data') ||
        node.dataset.questionId ||
        node.id.match(/(?:sigleQuestionDiv_|question)([0-9]+)$/)?.[1] ||
        '',
    )
    if (!/^[0-9]{1,24}$/.test(id)) return null
    const title = pick(node, '.mark_name,.tit,.qtContent,.question-title,.questionStem,.stem,.Zy_TItle')
    const stem = txt(title)
    const fields = all(node, 'input[type=hidden]')
    const hidden = (prefix) => fields.find((n) => n.id === prefix + id || n.name === prefix + id)?.value
    const info = norm(
      hidden('typeName') ||
        node.getAttribute('typename') ||
        txt(node.querySelector('.colorShallow,.questionType')) ||
        hidden('type') ||
        '',
    )
    const media = !!node.querySelector('img,audio,video,math,svg')
    const rich = editors(node)
    const kinds = [
      ['single', /单选|^0$/],
      ['multiple', /多选|^1$/],
      ['judge', /判断|^3$/],
      ['blanks', /填空|^2$/],
      ['text', /简答|论述|计算|作文|名词解释|^([4-8]|26)$/],
    ]
    let kind = kinds.find(([, re]) => re.test(info))?.[0] || 'unsupported'
    let rows = all(
      node,
      '.stem_answer .answerBg,.stem_answer .hoverDiv,.radioList,.qtDetail li,label:has(input[type=radio]),label:has(input[type=checkbox])',
    ).filter(visible)
    rows = rows.filter((n) => !rows.some((p) => p !== n && p.contains(n)))
    const picked = [],
      mapping = []
    const options = rows.map((row) => {
      const labelEl = row.querySelector('[class*="num_option"],[data-option-label],.optionLabel')
      const input = row.querySelector('input[type=radio],input[type=checkbox]')
      const printed = norm(
        txt(labelEl) ||
          row.getAttribute('name') ||
          txt(row).match(/^([A-Za-z])[.、．\s]/)?.[1] ||
          input?.value,
      )
      const underlying = norm(labelEl?.getAttribute('data') || input?.value || printed)
      const label =
        kind === 'judge'
          ? /^(true|正确|对|√)$/i.test(underlying)
            ? 'true'
            : /^(false|错误|错|×)$/i.test(underlying)
              ? 'false'
              : ''
          : printed.replace(/[.、．]$/, '').toUpperCase()
      const text = txt(pick(row, '.answer_p,.option-content,.optionContent,cc')) || txt(row)
      const saved = norm(hidden(kind === 'multiple' ? 'answers' : 'answer') || hidden('answer'))
      const checked = !!(
        input?.checked ||
        labelEl?.classList.contains('check_answer') ||
        row.classList.contains('selected') ||
        row.getAttribute('aria-checked') === 'true' ||
        (saved &&
          underlying &&
          (kind === 'multiple' ? saved.split(/[,，\s]*/).includes(underlying) : saved === underlying))
      )
      if (checked) picked.push(label)
      mapping.push({ el: input || row, label, underlying })
      return { label, text }
    })
    let answer = null
    if (['single', 'multiple', 'judge'].includes(kind)) {
      if (
        rows.length < 2 ||
        rows.length > 26 ||
        options.some((o) => !o.text || !o.label) ||
        new Set(options.map((o) => o.label)).size !== options.length ||
        new Set(mapping.map((v) => v.underlying)).size !== mapping.length ||
        (kind !== 'multiple' && picked.length > 1) ||
        mapping.some((r) => r.el.disabled)
      )
        kind = 'unsupported'
      else answer = kind === 'multiple' ? (picked.length ? picked.sort() : null) : picked[0] || null
    } else if (kind === 'text') {
      if (rich.length !== 1) kind = 'unsupported'
      else answer = readInput(rich[0]) || null
    } else if (kind === 'blanks') {
      if (!rich.length || rich.length > 128) kind = 'unsupported'
      else answer = rich.map(readInput)
    }
    if (
      !stem ||
      node.querySelector('.font-cxsecret') ||
      /[\uE000-\uF8FF]/.test(stem) ||
      all(node, '.stem_answer').length > 1
    )
      kind = 'unsupported'
    return {
      question: {
        id,
        kind,
        stem,
        options,
        blanks: kind === 'blanks' ? rich.length : 0,
        answer,
        has_media: media,
      },
      mapping,
      rich,
    }
  }
  function snapshot() {
    const totalText = txt(pick(document, '.questionCount,.question-count,.totalCount,[data-question-total]'))
    const count = Number(
      get('questionCount')[0] ||
        get('totalNum')[0] ||
        document.querySelector('[data-question-total]')?.dataset.questionTotal ||
        totalText.match(/\d+/)?.[0] ||
        0,
    )
    const total = Number.isInteger(count) && count > 0 && count <= 500 ? count : null
    const page = {
      phase: 'needs_user',
      notice: '请在官方窗口完成需要本人的操作。',
      remaining: readTimer(),
      questions: [],
      navigation: [],
      sheet: [],
      can_start: false,
      can_submit: false,
      total,
      busy: saving(),
    }
    const fields = new Map()
    if (expired()) {
      page.phase = 'closed'
      page.notice = '本次作答时间已结束。'
    } else if (verification()) page.notice = '当前需要本人阅读、确认或完成平台验证。'
    else if (
      location.pathname.endsWith('/look') ||
      pick(document, '.exam-success,.submit-success,[data-exam-submitted]')
    ) {
      page.phase = 'submitted'
      page.notice = '当前显示结果页，交卷情况请核对考试记录。'
    } else if (binding) {
      let qNodes = all(document, nodes).filter(visible)
      qNodes = qNodes.filter((n) => !qNodes.some((p) => p !== n && p.contains(n)))
      if (qNodes.length > 500) return null
      for (const el of qNodes) {
        const entry = inspectQuestion(el)
        if (!entry || fields.has(entry.question.id)) return null
        fields.set(entry.question.id, entry)
        page.questions.push(entry.question)
      }
      if (page.questions.length) {
        page.phase = 'answering'
        page.notice = ''
        const sheetEls = all(
          document,
          '.answerCard li[data],.answerSheet li[data],.answer-card [data],.answerCard li[data-index],.answerCard [data-question-number],.answerList li[data],#answerCard li[data],.cardList li[data]',
        ).filter((n) => outside(n))
        if (sheetEls.length && sheetEls.length <= 500) {
          const marks = sheetEls.map((n, i) => {
            const number = Number(n.dataset.questionNumber || txt(n).match(/^\d+$/)?.[0] || '')
            const state = (n.getAttribute('class') || '').split(/\s+/)
            const answered =
              state.some((x) =>
                ['answered', 'complated', 'completed', 'hasAnswer', 'done', 'finish'].includes(x),
              ) || n.dataset.answered === 'true'
            return { number, answered }
          })
          if (marks.every((x, i) => x.number === i + 1)) {
            page.sheet = marks
            if (!page.total) page.total = marks.length
          }
        }
        if (!page.total && location.pathname.endsWith('/preview') && page.questions.length > 1) {
          const whole = norm(
            txt(pick(document, '.examTitle,.testTitle,.paperTitle,.exam-head,.exam-info')),
          ).match(/共\s*(\d+)\s*题/)
          if (whole) page.total = Number(whole[1])
        }
        page.navigation = ['previous', 'next', 'overview', 'back'].filter((x) => findControl(x))
        page.can_submit = !!findControl('submit')
      } else if (findControl('start')) {
        page.phase = 'instructions'
        page.can_start = true
        page.notice =
          txt(
            pick(document, '.exam-notice,.examNotice,.testInstructions,.exam-instructions,.examDescription'),
          ) || '请核对官方考试说明和时限。'
      }
    }
    return { page, fields }
  }
  const before = snapshot()
  if (!before) return { code: 'EXAM_STRUCTURE' }
  if (request.op === 'inspect') return { page: before.page, identity: binding || 'unbound' }
  const same = (x, y) => unchanged({ ...x, remaining: '' }, { ...y, remaining: '' })
  if (
    request.op !== 'perform' ||
    !request.operation ||
    !binding ||
    binding !== request.identity ||
    blocked() ||
    saving() ||
    !same(request.expected, before.page)
  )
    return { result: 'stale' }
  const action = request.operation.op,
    input = request.operation.input
  if (action === 'start' || action === 'page') {
    const btn =
      action === 'start' && before.page.can_start
        ? findControl('start')
        : action === 'page' && before.page.navigation.includes(input)
          ? findControl(input)
          : null
    if (!btn) return { result: 'blocked' }
    btn.click()
    return { result: 'clicked' }
  }
  if (before.page.phase !== 'answering') return { result: 'blocked' }
  if (action === 'save') {
    const entries = Object.entries(input)
    if (
      !entries.length ||
      entries.some(([id]) => !before.fields.has(id) || before.fields.get(id).question.kind === 'unsupported')
    )
      return { result: 'blocked' }
    const savedBefore = saveText()
    let mutated = false
    const stop = () => ({ result: mutated ? 'uncertain' : 'stale' })
    async function settled() {
      await delay(650)
      for (let i = 0; i < 24 && saving(); i++) await delay(150)
      return !blocked() && !saving()
    }
    const deadline = Date.now() + 19500
    for (const [id, value] of entries) {
      if (blocked() || Date.now() > deadline) return stop()
      const original = before.fields.get(id).question
      const current = () => snapshot()?.fields.get(id)
      const live = current()
      if (!live || !unchanged(live.question, original)) return stop()
      if (unchanged(original.answer, value)) continue
      const wants = Array.isArray(value) ? value : [value]
      if (['single', 'multiple', 'judge'].includes(original.kind)) {
        for (const option of live.mapping) {
          const was = Array.isArray(original.answer)
            ? original.answer.includes(option.label)
            : original.answer === option.label
          const want = wants.includes(option.label)
          if (original.kind === 'multiple' ? was === want : !want) continue
          const active = current()
          const matching = active?.mapping.find(
            (r) => r.label === option.label && r.underlying === option.underlying,
          )
          if (
            !matching ||
            !unchanged(active.question.options, original.options) ||
            active.question.stem !== original.stem ||
            blocked() ||
            !matching.el.isConnected ||
            Date.now() > deadline
          )
            return stop()
          matching.el.click()
          mutated = true
          if (!(await settled())) return stop()
        }
      } else {
        if (wants.length !== live.rich.length) return stop()
        for (let i = 0; i < wants.length; i++) {
          const field = live.rich[i]
          if (!field.isConnected || blocked() || Date.now() > deadline) return stop()
          field.focus()
          if ('value' in field) field.value = wants[i]
          else field.textContent = wants[i]
          mutated = true
          const EventType = field.ownerDocument.defaultView.Event
          for (const event of ['input', 'change'])
            field.dispatchEvent(new EventType(event, { bubbles: true }))
          field.blur()
          if (!(await settled()) || readInput(field) !== wants[i]) return stop()
        }
      }
      const check = current()
      if (!check || !unchanged(check.question.answer, value)) return stop()
    }
    if (blocked()) return stop()
    const save = findControl('save')
    if (save && mutated) {
      save.click()
      if (!(await settled())) return stop()
    }
    const saved = saveText()
    return { result: saved !== savedBefore && /已保存|保存成功|暂存成功/.test(saved) ? 'saved' : 'filled' }
  }
  if (action === 'submit' && before.page.can_submit) {
    const target = findControl('submit')
    if (!target || blocked() || pick(document, dialogSel)) return { result: 'blocked' }
    target.click()
    for (let j = 0; j < 25; j++) {
      await delay(100)
      if (blocked() || saving()) return { result: 'uncertain' }
      const overlays = all(document, dialogSel).filter((n) => visible(n) && outside(n))
      if (!overlays.length) continue
      const candidates = overlays.filter(
        (el) =>
          !overlays.some((n) => n !== el && el.contains(n)) &&
          /确认交卷|确定交卷|确认提交试卷|确定提交试卷/.test(txt(el)),
      )
      if (candidates.length !== 1) return { result: 'uncertain' }
      const popup = candidates[0]
      if (
        (!input.allow_incomplete && /未作答|未完成|未答题/.test(txt(popup))) ||
        popup.querySelector('input,textarea,select,iframe')
      )
        return { result: 'uncertain' }
      const choices = all(popup, clickables).filter(
        (el) => trustedButton(el) && ['确认交卷', '确定', '确认', '提交试卷'].includes(buttonLabel(el)),
      )
      if (choices.length !== 1) return { result: 'uncertain' }
      choices[0].click()
      return { result: 'clicked' }
    }
    return { result: 'clicked' }
  }
  return { result: 'blocked' }
}
