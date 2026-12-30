// A finite set of user-visible operations. Values passed from Rust are data, never script.
async (request) => {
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
  const rendered = (el) =>
    !!(
      el &&
      el.getClientRects().length &&
      !el.closest('[hidden],template') &&
      getComputedStyle(el).visibility === 'visible' &&
      (!el.checkVisibility || el.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
    )
  const visible = (el) => rendered(el) && !el.closest('[aria-hidden=true]')
  const singleRoute = location.pathname === '/exam-ans/exam/test/reVersionTestStartNew'
  const overviewRoute = location.pathname === '/exam-ans/mooc2/exam/preview'
  const detailRoute = location.pathname === '/exam-ans/exam/test/reVersionPaperMarkContentNew'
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
      .filter(
        (n) =>
          (n.name === name || n.id === name) &&
          (outside(n) ||
            (singleRoute &&
              n.matches('.singleQuesId > .noSplitBx > .splitS-right > form#submitTest > input'))),
      )
      .map((n) => n.value.trim())
      .filter(Boolean)
  const unique = (values) => {
    const set = new Set(values.filter(Boolean))
    return set.size > 1 ? '!' : Array.from(set)[0] || ''
  }
  const cover = location.pathname === '/exam-ans/exam/test/examcode/examnotes'
  const coverRows = () =>
    cover ? all(document, 'tr').filter((row) => outside(row) && visible(row) && row.cells.length === 2) : []
  const coverNames = () =>
    coverRows()
      .filter((row) => /^考试名称[：:]?$/.test(txt(row.cells[0])))
      .map((row) => txt(row.cells[1]))
  function identity() {
    const url = new URL(location.href)
    const user = unique([
      ...get('userId'),
      ...get('uid'),
      ...get('puid'),
      ...url.searchParams.getAll('userId'),
      ...url.searchParams.getAll('uid'),
    ])
    const expected = request.target
    if (expected?.course && expected?.exam) {
      const [course, group] = expected.course.split(':')
      const values = (keys) =>
        keys.flatMap((key) => [...get(key), ...url.searchParams.getAll(key)]).filter(Boolean)
      if (
        values(['courseId', 'courseid']).some((v) => v !== course) ||
        values(['classId', 'clazzId', 'clazzid']).some((v) => v !== group) ||
        values(['examId', 'testPaperId', 'tId', 'examRelationId']).some((v) => v !== expected.exam)
      )
        return null
    }
    const paper = unique([
      ...get('testPaperId'),
      ...get('examRelationId'),
      ...get('examId'),
      ...url.searchParams.getAll('tId'),
      ...url.searchParams.getAll('examId'),
      ...url.searchParams.getAll('examRelationId'),
    ])
    const attempt = unique([
      ...get('testUserRelationId'),
      ...get('examAnswerId'),
      ...url.searchParams.getAll('examAnswerId'),
      ...url.searchParams.getAll('examRelationAnswerId'),
      ...(singleRoute || detailRoute ? url.searchParams.getAll('id') : []),
    ])
    const label = unique([
      txt(pick(document, '.examTitle,.exam-title,.paperTitle,.testPaperName,[data-exam-name]')),
      txt(pick(document, '#fanyaMarking .padlr24 > .h2_subject')),
      detailRoute && txt(pick(document, '.detailsHead .mark_title')),
      ...coverNames(),
    ])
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
  // A visible Start link does not mean that the learner accepted the notice.
  // Read the state; only the person using the official window can change it.
  const needsAcknowledgement = () => {
    const words = /同意|承诺|已阅读|已知晓/
    let confirmed = false
    for (const e of all(document, 'input[type=checkbox],input[type=radio],[role=radio],[role=checkbox]')) {
      if (!outside(e)) continue
      const labels = Array.from(e.labels || [])
      const label = [e.getAttribute('aria-label'), txt(e), ...labels.map(txt), txt(e.closest('label'))]
      if (e.parentElement && txt(e.parentElement).length <= 180) label.push(txt(e.parentElement))
      if (!e.required && e.getAttribute('aria-required') !== 'true' && !words.test(label.join(''))) continue
      const indicator =
        cover &&
        e.matches('.face_agreement[role=radio]') &&
        !e.hasAttribute('aria-checked') &&
        pick(e, ':scope > i.agree_check.agree_checked')
      if (e.matches('input') ? !e.checked : e.getAttribute('aria-checked') !== 'true' && !indicator)
        return true
      if (visible(e) || labels.some(visible)) confirmed = true
    }
    return cover && !confirmed && /我已阅读|我承诺|阅读并同意/.test(txt(document.body).replace(/\s/g, ''))
  }
  const coverPrompt = () => {
    if (!cover) return ''
    const content = txt(document.body)
    if (/请完成安全验证|拖动滑块|请完成验证/.test(content)) return '请在官方窗口完成安全验证。'
    if (/确认进入考试[？?]/.test(content)) return '请在官方窗口核对并确认进入考试。'
    return ''
  }
  const verification = () =>
    !!coverPrompt() ||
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
    needsAcknowledgement()
  const trustedButton = (node, action) => {
    // A desktop question owns its navigation strip, outside its title,
    // answer form, annotations and rich content. Never promote inline links.
    const nav =
      singleRoute &&
      ['next', 'previous'].includes(action) &&
      node.matches(
        '#fanyaMarking .marking_content .mark_table > .questionLi.singleQuesId > .nextDiv > a.examQuestionNav',
      ) &&
      !node.closest('.mark_name,.stemText,.stem_answer,form,.notice-content,[contenteditable=true]') &&
      !node.parentElement.parentElement.parentElement.closest(nodes)
    if (!enabled(node) || (!outside(node) && !nav)) return false
    const href = node.getAttribute('href')
    if (!href || href === '#' || /^javascript:\s*(?:void\s*\(\s*0\s*\))?\s*;?$/i.test(href)) return true
    try {
      const u = new URL(href, location.href)
      return u.origin === location.origin && u.pathname.startsWith('/exam-ans/')
    } catch {
      return false
    }
  }
  const dialogSel =
    '[role=dialog],[role=alertdialog],.maskDiv,.modal,.popDiv,.popDivBox,.layui-layer,.alertDiv,.popConfirm,.dialog'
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
        trustedButton(el, action) &&
        (names[action].includes(buttonLabel(el)) ||
          (overviewRoute &&
            action === 'back' &&
            el.matches('.subNav.top-subNav > a.subBack') &&
            buttonLabel(el) === '返回')) &&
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
        '#fanyaMarking .padlr24 > .mark_timeDiv,#remainTime,.remainTime,#timeRemain,.countDown,.countdown,.timeCount,[data-countdown],#countDown',
      ),
    )
  const expired = () =>
    /^(?:剩余时间[：: ]*)?0{1,2}:00(?::00)?$/.test(readTimer()) ||
    /^0+['′]\s*0{1,2}(?:''|[″"])/.test(readTimer()) ||
    get('timeOver').includes('true') ||
    (!readTimer() &&
      !document.querySelector('#fanyaMarking .mark_timeDiv') &&
      get('remainTime').some((v) => v === '0'))
  const blocked = () => !valid() || verification() || (!reviewRoute && expired()) || identity() !== binding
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
  const reviewRoute = [
    '/exam-ans/exam/test/look',
    '/exam-ans/mooc2/exam/look',
    '/exam-ans/exam/test/reVersionPaperMarkContentNew',
  ].includes(location.pathname)
  const released = () =>
    reviewRoute && binding && !verification() && !get('isTeacher').some((v) => ['true', '1'].includes(v))
  const controlForReview = () => {
    const controls = all(document, clickables).filter((el) => {
      if (
        !trustedButton(el) ||
        el.closest(dialogSel) ||
        !['查看试卷详情', '试卷详情', '查看试卷', '查看答卷'].includes(buttonLabel(el))
      )
        return false
      const href = el.getAttribute('href')
      if (!href || href === '#' || /^javascript:\s*(?:void\s*\(\s*0\s*\))?\s*;?$/i.test(href)) return true
      const source = new URL(location.href)
      const one = (u, name) => {
        const matches = Array.from(u.searchParams).filter(([k]) => k.toLowerCase() === name.toLowerCase())
        return matches.length === 1 ? matches[0][1] : null
      }
      const safe = (u) => u.origin === location.origin && !u.username && !u.password && !u.hash
      const has = (u, name) =>
        Array.from(u.searchParams.keys()).some((k) => k.toLowerCase() === name.toLowerCase())
      let dest
      try {
        dest = new URL(href, location.href)
      } catch {
        return false
      }
      if (!safe(dest)) return false
      const course = one(source, 'courseId'),
        group = one(source, 'classId'),
        attempt = one(source, 'examAnswerId')
      if (dest.pathname === '/exam-ans/mycourse/transfer') {
        if (!course || !group || !attempt || one(dest, 'moocId') !== course || one(dest, 'clazzid') !== group)
          return false
        const refer = one(dest, 'refer')
        if (!refer) return false
        try {
          dest = new URL(refer, location.href)
        } catch {
          return false
        }
        if (
          !safe(dest) ||
          one(dest, 'courseId') !== course ||
          one(dest, 'classId') !== group ||
          one(dest, 'id') !== attempt
        )
          return false
      }
      if (dest.pathname !== '/exam-ans/exam/test/reVersionPaperMarkContentNew') return false
      if (has(dest, 'id') && (!attempt || one(dest, 'id') !== attempt)) return false
      return ['examId', 'examAnswerId', 'courseId', 'classId', 'cpi'].every((k) => {
        if (!has(dest, k)) return true
        return !!one(dest, k) && (!has(source, k) || one(dest, k) === one(source, k))
      })
    })
    return controls.length === 1 ? controls[0] : null
  }
  const titleSelector =
    '.mark_name,.tit,.qtContent,.question-title,.questionStem,.stem,.Zy_TItle,.sub_title,.question_title'
  const childSelector =
    '.clozeTextNewQuesItem[data-itemid],.swiper-slide[data-itemid],.reading_answer,.sub_que,.sub_question,.child_question,.clozeText'
  const pictureList = (scope, slot) => {
    if (!scope) return []
    const list = []
    for (const img of all(scope, 'img').filter(visible)) {
      const src = img.currentSrc || img.src
      if (!src || src.length > 16384 || img.closest('[hidden],[aria-hidden=true],.font-cxsecret')) continue
      let url
      try {
        url = new URL(src, location.href)
      } catch {
        continue
      }
      if (
        !['https:', 'http:'].includes(url.protocol) ||
        url.username ||
        url.password ||
        url.port ||
        url.hash ||
        !['image.chaoxing.com', 'p.chaoxing.com', 'p.ananas.chaoxing.com', 'p.cldisk.com'].includes(
          url.hostname,
        ) ||
        !/^\/(?:star[34]|pic)\/[a-zA-Z0-9._/-]+$/.test(url.pathname)
      )
        continue
      const alt = norm(img.alt)
      list.push({ slot, name: alt && !alt.includes('//') ? alt.slice(0, 96) : '题图', _source: url.href })
    }
    return list
  }
  // innerText alone includes opacity:0 and aria-hidden descendants. Never
  // return those fragments as marks, comments or released answers.
  const publishedText = (root) => {
    if (!visible(root)) return ''
    if (all(root, '*').every(visible)) return txt(root)
    const visit = (el) =>
      Array.from(el.childNodes, (child) => {
        if (child.nodeType === 3) return child.nodeValue
        if (child.nodeType !== 1 || !visible(child)) return ''
        if (child.tagName === 'BR') return ' '
        return visit(child) + (getComputedStyle(child).display === 'block' ? ' ' : '')
      }).join('')
    return norm(visit(root))
  }
  const readReport = () => {
    const headerText = (selectors) => {
      const values = all(document, selectors).filter((n) => visible(n) && outside(n))
      return values.length === 1 ? publishedText(values[0]) : ''
    }
    const report = {
      score: headerText(
        '.examScore,.exam-score,.totalScore,.total-score,.examGrade,.mark_score,.markingScore',
      ),
      comment: headerText('.examComment,.exam-comment,.totalComment,.teacherRemark,.teacherComment'),
      can_review: !!controlForReview(),
    }
    // A previous best may differ from the current paper. Never infer a
    // final result from a partial score, individual marks or a retake link.
    const current = headerText('.result_Main .result_number,.detailsHead .AnswerCard .achievement')
    const objective = current.match(/^本次客观题成绩\s*[：:]?\s*(\d+(?:\.\d+)?)\s*分$/)
    const attempt = current.match(/^本次成绩\s*[：:]?\s*(\d+(?:\.\d+)?)\s*分$/)
    const final = headerText('.result_Main .last_number,.detailsHead .Finalresult').match(
      /^最终成绩\s*[：:]?\s*(\d+(?:\.\d+)?)\s*分$/,
    )
    if (objective) report.objective_score = objective[1]
    if (attempt) report.attempt_score = attempt[1]
    if (final) {
      report.final_score = final[1]
      if (!report.score) report.score = final[1] + ' 分'
    }
    const retakes = headerText('.result_Main .Retake')
      .replace(/\s+/g, '')
      .match(/^本次考试允许重考(\d{1,4})次[，,]已重考(\d{1,4})次(?:重考)?$/)
    if (retakes && Number(retakes[2]) <= Number(retakes[1])) {
      report.retakes_allowed = Number(retakes[1])
      report.retakes_used = Number(retakes[2])
    }
    const recordLines = all(document, '.result_Main .result_gray_div > p')
      .filter((n) => visible(n) && outside(n))
      .map(publishedText)
    const record = (pattern) => {
      const matches = recordLines.map((line) => line.match(pattern)?.[1]).filter(Boolean)
      return matches.length === 1 ? matches[0] : null
    }
    const submitted = record(/^提交时间\s*[:：]\s*(\d{4}-\d{2}-\d{2} \d{1,2}:\d{2}(?::\d{2})?)$/)
    const duration = record(/^考试用时\s*[:：]\s*(\d{1,7})\s*分钟$/)
    const method = record(/^提交方式\s*[:：]\s*(学生交卷|自动交卷|系统交卷|系统自动交卷|强制交卷)$/)
    if (submitted) report.submitted_at = submitted
    if (duration) report.duration_minutes = Number(duration)
    if (method) report.submission_method = method
    const grade = headerText('.detailsHead .resultNum')
    if (['待批阅', '未批阅', '待批改'].includes(grade)) report.grading = 'pending'
    return report
  }
  const fieldText = (root, sel) => {
    const nodes = all(root, sel).filter(visible)
    return nodes.length === 1 ? publishedText(nodes[0]) : ''
  }
  function feedback(node, images) {
    // Only selectors within a rendered marking panel. Never read data attributes or scripts for a solution.
    const value = (sel, slot) => {
      const hits = all(node, sel).filter(visible)
      if (hits.length !== 1) return ''
      images.push(...pictureList(hits[0], slot))
      return publishedText(hits[0])
    }
    const mineSelector = '.mark_answer .stuAnswerContent,.newAnswerBx .myAnswer .answerCon'
    const refSelector = '.mark_answer .rightAnswerContent,.newAnswerBx .correctAnswer .answerCon'
    const parts = (selector, slot) => {
      const list = all(node, selector).filter(visible)
      if (
        list.length < 2 ||
        list.length > 128 ||
        !list.every((el) => el.closest('.mark_answer dl.mark_fill'))
      )
        return []
      for (const el of list) images.push(...pictureList(el, slot))
      return list.map(publishedText)
    }
    const mineParts = parts(mineSelector, 'mine')
    const referenceParts = parts(refSelector, 'reference')
    const mine = mineParts.length ? mineParts.join(' / ') : value(mineSelector, 'mine')
    const reference = referenceParts.length ? referenceParts.join(' / ') : value(refSelector, 'reference')
    const score = fieldText(
      node,
      '.mark_answer .mark_score,.mark_answer .stuScore,.newAnswerBx .answerScore,.mark_answer .score',
    )
    const comment = value(
      '.mark_answer .teacherComment,.mark_answer .teacherRemark,.newAnswerBx .teacherComment',
      'comment',
    )
    let analysis = value(
      '.mark_answer .analysisContent,.mark_answer .answerAnalysis,.newAnswerBx .answerAnalysis .answerCon,.analysisDiv .qtAnalysis',
      'analysis',
    )
    if (!analysis) {
      const rows = all(node, '.eye_over .same,.mark_answer .same').filter(
        (el) => visible(el) && /^答案解析\s*[:：]?/.test(txt(el)),
      )
      if (rows.length === 1) {
        const el = pick(rows[0], '.status3')
        if (el) {
          analysis = publishedText(el)
          images.push(...pictureList(el, 'analysis'))
        }
      }
    }
    return {
      mine,
      reference,
      score,
      comment,
      analysis,
      ...(mineParts.length ? { mine_parts: mineParts } : {}),
      ...(referenceParts.length ? { reference_parts: referenceParts } : {}),
    }
  }
  function photoControl(node, kind) {
    if (kind !== 'text' && kind !== 'blanks') return { upload: [], answer_media: false, file: null }
    const regions = all(
      node,
      '.stem_answer,.answerFile,.fileUpload,.uploadPic,.uploadImage,.answer-upload,.answerContent,[contenteditable=true]',
    )
    const attached =
      regions.some((area) =>
        all(area, 'img,video,audio,.attachment,.file-item,.upload-item').some(visible),
      ) || editors(node).some((el) => el.querySelector('img,video,audio,.attachment'))
    const none = { upload: [], answer_media: attached, file: null }
    if (
      kind !== 'text' ||
      attached ||
      typeof DataTransfer !== 'function' ||
      all(node, 'input[type=file]').some((el) => el.files?.length)
    )
      return none
    const files = all(node, 'input[type=file]').filter((el) => {
      if (
        !regions.some((parent) => parent.contains(el)) ||
        el.disabled ||
        el.matches(':disabled') ||
        el.hasAttribute('capture') ||
        el.getAttribute('aria-disabled') === 'true' ||
        el.closest(titleSelector + ',.mark_answer,.disabled')
      )
        return false
      if (el.form?.action && new URL(el.form.action, location.href).origin !== location.origin) return false
      const labels = Array.from(el.labels || []).filter(visible)
      const described = [el.getAttribute('aria-label'), ...labels.map(txt)].join(' ')
      return (
        (visible(el) || labels.length > 0) &&
        (/image\/|\.(?:jpe?g|png)/i.test(el.accept) || /上传图片|添加图片|上传照片/.test(described))
      )
    })
    if (files.length !== 1) return none
    const file = files[0]
    const values = file.accept
      .toLowerCase()
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    const any = !values.length || values.includes('image/*')
    const upload = ['image/png', 'image/jpeg'].filter(
      (mime) =>
        any ||
        values.includes(mime) ||
        (mime === 'image/png' ? values.includes('.png') : values.some((s) => ['.jpeg', '.jpg'].includes(s))),
    )
    return { upload, answer_media: false, file }
  }
  function inspectQuestion(node, childId = '', review = false) {
    const id =
      childId ||
      String(
        node.getAttribute('data') ||
          node.dataset.questionId ||
          node.id.match(/(?:sigleQuestionDiv_|question)([0-9]+)$/)?.[1] ||
          (review && node.className.match(/(?:^|\s)scroll_(\d+)(?:\s|$)/)?.[1]) ||
          '',
      )
    if (!/^[0-9]{1,24}(?:\.\d{1,3})?$/.test(id)) return null
    const desktop =
      !review && !childId && node.matches('.questionLi.singleQuesId') && (singleRoute || overviewRoute)
    const heading =
      desktop &&
      node.querySelector(
        singleRoute ? ':scope > .noSplitBx > .splitS-left > h3.mark_name' : ':scope > h3.mark_name',
      )
    // In the single-question layout the *rendered* heading is aria-hidden.
    // Limit this exception to the visible stem and type in that exact heading.
    const headingPart = (selector) => {
      if (!heading || !rendered(heading) || heading.parentElement.closest('[aria-hidden=true]')) return null
      const parts = all(heading, ':scope > ' + selector).filter(
        (n) => rendered(n) && !n.matches('[aria-hidden=true]'),
      )
      return parts.length === 1 ? parts[0] : null
    }
    if (
      desktop &&
      singleRoute &&
      all(node, 'form#submitTest > input[name=questionId]').some((n) => n.value !== id)
    )
      return null
    const title = heading
      ? headingPart('.stemText')
      : (review && pick(node, '.mark_name .qtContent')) || pick(node, titleSelector)
    const stem =
      txt(title) ||
      (childId && node.matches('.clozeTextNewQuesItem,.clozeText')
        ? '第 ' + childId.split('.')[1] + ' 空'
        : '')
    const fields = all(node, 'input[type=hidden]')
    const hidden = (prefix) => fields.find((n) => n.id === prefix + id || n.name === prefix + id)?.value
    const info = norm(
      node.getAttribute('typename') ||
        txt(headingPart('.colorShallow')) ||
        txt(pick(node, '.colorShallow,.questionType')) ||
        (!review && (hidden('typeName') || hidden('type'))) ||
        '',
    )
    const children = []
    const images = pictureList(title, 'stem')
    let kind =
      [
        ['compound', /阅读理解|完形|完型|复合|材料题|^1[459]$/],
        ['single', /单选|^0$/],
        ['multiple', /多选|^1$/],
        ['judge', /判断|^3$/],
        ['blanks', /填空|^2$/],
        ['text', /简答|论述|计算|作文|名词解释|^([4-8]|26)$/],
      ].find(([, re]) => re.test(info))?.[0] || 'unsupported'
    const media = all(node, 'img,audio,video,math,svg').some(
      (el) => !el.closest('.asFlagBtn,.nextDiv,.edui-toolbar,.edui-toolbarbox') && visible(el),
    )
    const parts = all(node, childSelector)
    const sub = parts.filter((n) => !parts.some((p) => p !== n && p.contains(n)))
    const secret = !!node.querySelector('.font-cxsecret') || /[\uE000-\uF8FF]/.test(stem)
    if (!childId && (kind === 'compound' || sub.length > 1)) {
      const valid =
        sub.length > 0 &&
        sub.length <= 100 &&
        sub.every(
          (part) =>
            visible(part) &&
            (!part.matches('.swiper-slide') ||
              !part.parentElement.querySelector('.swiper-slide-active') ||
              part.matches('.swiper-slide-active')),
        ) &&
        (!title || !sub.some((el) => el.contains(title))) &&
        (stem || images.length) &&
        !secret
      if (valid) {
        for (const [i, el] of sub.entries()) {
          const item = inspectQuestion(el, id + '.' + (i + 1), review)
          if (!item) return null
          children.push(item)
        }
      }
      return {
        question: {
          id,
          kind: children.length ? 'compound' : 'unsupported',
          stem,
          images,
          children: children.map((e) => e.question),
          options: [],
          blanks: 0,
          answer: null,
          has_media: media,
          upload: [],
          answer_media: false,
          feedback: null,
        },
        children,
        mapping: [],
        rich: [],
      }
    }
    if (childId && (kind === 'unsupported' || kind === 'compound')) {
      if (pick(node, '.child-mulChoice,input[type=checkbox]')) kind = 'multiple'
      else if (pick(node, '.child-singleChoice,.clozeTextNew.answerList,input[type=radio]')) kind = 'single'
      else kind = 'unsupported'
    }
    const rich = review ? [] : editors(node)
    let rows = all(
      node,
      '.stem_answer .answerBg,.stem_answer .hoverDiv,.radioList,.qtDetail li,.child-singleChoice.answerList,.child-mulChoice.answerList,.clozeTextNew.answerList,label:has(input[type=radio]),label:has(input[type=checkbox])',
    ).filter(visible)
    rows = rows.filter((n) => !rows.some((p) => p !== n && p.contains(n)))
    const picked = [],
      renderedPicks = [],
      mapping = []
    const options = rows.map((row, i) => {
      const labelEl = pick(row, '[class*="num_option"],[data-option-label],.optionLabel')
      const input = pick(row, 'input[type=radio],input[type=checkbox]')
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
      const body = pick(row, '.answer_p,.option-content,.optionContent,cc')
      let text = review ? publishedText(body || row) : txt(body) || txt(row)
      // Marking lists print the label inline. Do not strip a second
      // label-looking prefix inside the option's own content.
      if (
        review &&
        !body &&
        row.matches('.qtDetail li') &&
        /^[A-Z]$/.test(label) &&
        text[0]?.toUpperCase() === label
      )
        text = text.replace(/^[a-z][.、．]\s*/i, '')
      const display = review && !label ? String(i + 1) : label
      images.push(...pictureList(row, 'option:' + display))
      if (!review) {
        const saved = norm(hidden(kind === 'multiple' ? 'answers' : 'answer') || hidden('answer'))
        // Desktop marks are updated on click; aria and the saved answer
        // can still describe the previous selection until the next page.
        if (
          desktop &&
          row.matches('.stem_answer .answerBg') &&
          labelEl?.matches('.check_answer,.check_answer_dx')
        ) {
          renderedPicks.push(label)
        }
        const checked =
          input?.checked ||
          labelEl?.classList.contains('check_answer') ||
          row.classList.contains('selected') ||
          row.getAttribute('aria-checked') === 'true' ||
          (saved &&
            underlying &&
            (kind === 'multiple'
              ? /^[A-Za-z,，\s]+$/.test(saved) && saved.split(/[,，\s]*/).includes(underlying)
              : saved === underlying))
        if (checked) picked.push(label)
        mapping.push({ el: input || row, label, underlying })
      }
      return { label: display, text }
    })
    if (renderedPicks.length) picked.splice(0, picked.length, ...renderedPicks)
    let answer = null
    if (!review) {
      if (['single', 'multiple', 'judge'].includes(kind)) {
        if (
          rows.length < 2 ||
          rows.length > 26 ||
          options.some(
            (o) => !o.label || (!o.text && !images.some((im) => im.slot === 'option:' + o.label)),
          ) ||
          new Set(options.map((o) => o.label)).size !== options.length ||
          new Set(mapping.map((v) => v.underlying)).size !== mapping.length ||
          (kind !== 'multiple' && picked.length > 1) ||
          mapping.some((r) => !enabled(r.el))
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
    }
    if (
      (!stem && !images.some((img) => img.slot === 'stem')) ||
      secret ||
      (!review && all(node, '.stem_answer').length > 1)
    )
      kind = 'unsupported'
    const photo = review ? { upload: [], answer_media: false, file: null } : photoControl(node, kind)
    const releasedFeedback = review && !secret ? feedback(node, images) : null
    return {
      question: {
        id,
        kind,
        stem,
        options,
        blanks: kind === 'blanks' ? releasedFeedback?.mine_parts?.length || rich.length : 0,
        answer,
        has_media: media,
        images,
        children: [],
        feedback: releasedFeedback,
        upload: photo.upload,
        answer_media: photo.answer_media,
      },
      mapping,
      rich,
      file: photo.file,
      children,
    }
  }
  // The official preview has visually rendered lists underneath two
  // aria-hidden layout wrappers. This does not apply to hidden list items,
  // marks, instructions, solutions or user controls.
  const sheetVisible = (li) => {
    if (visible(li)) return true
    if (
      !overviewRoute ||
      !rendered(li) ||
      !li.matches('#fanyaMarking #rightHeight #topicNumberScroll ul.topicNumber_list > li')
    )
      return false
    for (let n = li; n; n = n.parentElement) {
      if (n.getAttribute('aria-hidden') === 'true' && !n.matches('#rightHeight,#topicNumberScroll'))
        return false
    }
    return true
  }
  const currentAnswer = (li, q) => {
    if (
      !singleRoute ||
      !li.classList.contains('current') ||
      !q ||
      ['unsupported', 'compound'].includes(q.kind)
    )
      return false
    return Array.isArray(q.answer)
      ? q.answer.length > 0 && q.answer.every((v) => !!norm(v))
      : !!norm(q.answer)
  }
  let reason = 'question'
  const malformed = (value) => {
    reason = value
    return null
  }
  function snapshot() {
    const totalText = txt(pick(document, '.questionCount,.question-count,.totalCount,[data-question-total]'))
    const info = txt(pick(document, '#fanyaMarking .padlr24 > .mark_info'))
    const counts = [
      ...get('questionCount'),
      ...get('totalNum'),
      document.querySelector('[data-question-total]')?.dataset.questionTotal,
      totalText.match(/\d+/)?.[0],
      info.match(/题量\s*[:：]\s*(\d+)/)?.[1],
    ]
      .filter(Boolean)
      .map(Number)
      .filter((n) => Number.isInteger(n) && n > 0 && n <= 500)
    if (new Set(counts).size > 1) return malformed('total')
    const total = counts[0] ?? null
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
      report: null,
    }
    const fields = new Map()
    if (coverPrompt()) page.notice = coverPrompt()
    else if (needsAcknowledgement())
      page.notice = '请本人在官方页面阅读说明并确认。客户端不会代为同意或开考。'
    else if (verification()) page.notice = '当前需要本人阅读、确认或完成平台验证。'
    else if (reviewRoute && !released()) {
      page.notice = '无法从当前页面核实本人的交卷记录，请核对考试列表。'
    } else if (reviewRoute) {
      page.phase = 'submitted'
      page.remaining = ''
      page.notice = '当前显示交卷结果。分数、试卷和解析以平台分别公布的内容为准。'
      page.report = readReport()
      const items = all(document, nodes).filter(visible)
      if (items.length > 1000) return null
      for (const el of items.filter((n) => !items.some((parent) => parent !== n && parent.contains(n)))) {
        const entry = inspectQuestion(el, '', true)
        if (!entry || fields.has(entry.question.id)) return null
        fields.set(entry.question.id, entry)
        page.questions.push(entry.question)
      }
    } else if (request.review_only) {
      page.notice = '当前窗口仅支持回看。未找到可核实的官方结果页。'
    } else if (expired()) {
      page.phase = 'closed'
      page.notice = '本次作答时间已结束。'
    } else if (pick(document, '.exam-success,.submit-success,[data-exam-submitted]')) {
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
        for (const sub of entry.children) {
          if (fields.has(sub.question.id)) return null
          fields.set(sub.question.id, sub)
        }
        page.questions.push(entry.question)
      }
      if (page.questions.length) {
        page.phase = 'answering'
        page.notice = ''
        const sheetEls = all(
          document,
          '.answerCard li[data],.answerSheet li[data],.answer-card [data],.answerCard li[data-index],.answerCard [data-question-number],.answerList li[data],#answerCard li[data],.cardList li[data]',
        ).filter((n) => outside(n))
        const sections = all(document, '#rightHeight ul.topicNumber_list').filter(outside)
        if (sections.length) {
          if (sections.length > 500) return null
          const ids = new Set()
          for (const [index, group] of sections.entries()) {
            const entries = all(group, ':scope > li')
            if (!entries.length || entries.length + page.sheet.length > 500) return malformed('section')
            for (const [local, li] of entries.entries()) {
              const key = li.getAttribute('data-asq') || li.id.match(/^answerSheet(\d+)$/)?.[1]
              const ordinal = Number(txt(li).trim().match(/^\d+$/)?.[0])
              if (!sheetVisible(li)) return malformed('sheet_visibility')
              if (!/^\d{1,24}$/.test(key) || ids.has(key)) return malformed('sheet_key')
              if (ordinal !== local + 1) return malformed('sheet_number')
              ids.add(key)
              page.sheet.push({
                number: page.sheet.length + 1,
                answered: li.classList.contains('active') || currentAnswer(li, fields.get(key)?.question),
                position: { question_id: key, section: index + 1, ordinal },
              })
            }
          }
          if (total && total !== ids.size) return malformed('sheet_count')
          if (page.questions.some((q) => !ids.has(q.id))) return malformed('sheet_question')
          if (
            page.questions.length === ids.size &&
            page.questions.some((q, i) => q.id !== page.sheet[i].position.question_id)
          )
            return malformed('sheet_order')
          // With no independent total we can show the observed rows, not certify a whole paper.
        } else if (sheetEls.length && sheetEls.length <= 500) {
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
  if (document.readyState === 'loading') return { code: 'EXAM_BUSY' }
  const before = snapshot()
  if (!before)
    return {
      code: 'EXAM_STRUCTURE',
      reason,
      questions: all(document, nodes).length,
      marks: all(document, '#rightHeight ul.topicNumber_list > li').length,
      sections: all(document, '#rightHeight ul.topicNumber_list').length,
    }
  if (
    (overviewRoute || singleRoute) &&
    before.page.phase !== 'submitted' &&
    !verification() &&
    document.querySelector('#fanyaMarking .mark_timeDiv') &&
    !readTimer()
  )
    return { code: 'EXAM_BUSY' }
  if (request.op === 'inspect') return { page: before.page, identity: binding || 'unbound' }
  const same = (x, y) => unchanged({ ...x, remaining: '' }, { ...y, remaining: '' })
  const partSize = 256 * 1024
  const limit = 5 * 1024 * 1024
  const uploadKey = () =>
    /^[a-zA-Z0-9_-]{32}$/.test(request.transfer || '')
      ? Symbol.for('axxt-exam-image-' + request.transfer)
      : null
  const unpack = (encoded) => Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0))
  if (request.op === 'image_part') {
    const meta = request.input
    const entry = before.fields.get(meta?.question_id)
    const field = entry?.file
    const key = uploadKey()
    if (
      request.review_only ||
      reviewRoute ||
      !key ||
      !binding ||
      binding !== request.identity ||
      !window.crypto?.subtle ||
      blocked() ||
      saving() ||
      pick(document, dialogSel) ||
      before.page.phase !== 'answering' ||
      !field?.isConnected ||
      !entry.question.upload.includes(meta.mime) ||
      !unchanged(request.expected, entry.question) ||
      !Number.isInteger(meta.bytes) ||
      meta.bytes <= partSize ||
      meta.bytes > limit ||
      meta.encoded ||
      !Number.isInteger(request.offset) ||
      request.offset < 0 ||
      request.offset % partSize !== 0 ||
      !/^[a-f0-9]{64}$/.test(meta.sha256)
    )
      return { result: 'blocked' }
    if (request.offset === 0 && !field[key]) {
      Object.defineProperty(field, key, {
        configurable: true,
        value: {
          bytes: new Uint8Array(meta.bytes),
          meta,
          at: Date.now(),
          offset: 0,
        },
      })
      setTimeout(() => {
        delete field[key]
      }, 90000)
    }
    const state = field[key]
    const chunk = unpack(request.content)
    if (
      !state ||
      state.offset !== request.offset ||
      !unchanged(state.meta, meta) ||
      Date.now() - state.at > 90000 ||
      chunk.length !== Math.min(partSize, meta.bytes - state.offset) ||
      !chunk.length
    ) {
      delete field[key]
      return { result: 'stale' }
    }
    state.bytes.set(chunk, state.offset)
    state.offset += chunk.length
    return { result: 'staged' }
  }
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
  if (action === 'review') {
    const button = before.page.report?.can_review && released() && controlForReview()
    if (!button || pick(document, dialogSel)) return { result: 'blocked' }
    button.click()
    return { result: 'clicked' }
  }
  if (request.review_only || reviewRoute) return { result: 'blocked' }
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
  if (action === 'image') {
    const id = input.question_id
    const entry = before.fields.get(id)
    const field = entry?.file
    if (
      !field ||
      !field.isConnected ||
      !entry.question.upload.includes(input.mime) ||
      entry.question.answer_media ||
      !Number.isInteger(input.bytes) ||
      input.bytes < 1 ||
      input.bytes > limit ||
      pick(document, dialogSel)
    )
      return { result: 'blocked' }
    let bytes
    if (request.transfer) {
      const key = uploadKey()
      if (!key || !window.crypto?.subtle || input.encoded) return { result: 'blocked' }
      const state = field[key]
      delete field[key]
      if (
        !state ||
        state.offset !== input.bytes ||
        Date.now() - state.at > 90000 ||
        !unchanged(state.meta, input)
      )
        return { result: 'stale' }
      bytes = state.bytes
    } else {
      if (!input.encoded || input.bytes > partSize) return { result: 'blocked' }
      bytes = unpack(input.encoded)
    }
    if (bytes.length !== input.bytes) return { result: 'stale' }
    if (input.sha256 && window.crypto?.subtle) {
      const digest = await crypto.subtle.digest('SHA-256', bytes)
      const actual = Array.from(new Uint8Array(digest), (x) => x.toString(16).padStart(2, '0')).join('')
      if (actual !== input.sha256) return { result: 'stale' }
    }
    const file = new File([bytes], input.name, { type: input.mime })
    const selection = new DataTransfer()
    selection.items.add(file)
    const check = snapshot()
    if (!check || !same(check.page, before.page) || check.fields.get(id)?.file !== field || blocked())
      return { result: 'stale' }
    field.files = selection.files
    if (field.files.length !== 1 || field.files[0].size !== input.bytes || !field.isConnected || blocked())
      return { result: 'uncertain' }
    field.dispatchEvent(new Event('change', { bubbles: true }))
    for (let i = 0; i < 50; i++) {
      await delay(200)
      if (blocked()) return { result: 'uncertain' }
      const updated = snapshot()
      if (updated && !updated.page.busy && updated.fields.get(id)?.question.answer_media)
        return { result: 'image_selected' }
    }
    return { result: 'uncertain' }
  }
  if (action === 'save') {
    const entries = Object.entries(input)
    if (
      !entries.length ||
      entries.some(
        ([id]) =>
          !before.fields.has(id) ||
          before.fields.get(id).question.answer_media ||
          ['unsupported', 'compound'].includes(before.fields.get(id).question.kind),
      )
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
