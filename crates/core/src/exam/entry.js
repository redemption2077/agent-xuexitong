(exam) => {
  const no = { clicked: false }
  if (
    location.origin !== 'https://mooc1-api.chaoxing.com' ||
    location.pathname !== '/exam-ans/exam/test/examcode/examlist'
  )
    return no
  const norm = (s) => String(s || '').replace(/\s+/g, '')
  // On the desktop site the default form excludes all submitted exams.
  // Only search the official list, once. After navigation, revalidate the
  // returned selection and every identity field before considering a click.
  if (exam._search) {
    const forms = document.querySelectorAll('form#formdata')
    if (!forms.length) return { ready: exam._search === 'apply' }
    const f = forms[0]
    if (forms.length !== 1 || f.method !== 'post' || (f.target && f.target !== '_self')) return no
    const action = new URL(f.getAttribute('action'), location.href)
    if (
      action.origin !== location.origin ||
      action.pathname !== location.pathname ||
      action.username ||
      action.password ||
      action.hash ||
      [...action.searchParams].some(
        ([k, v]) => !['edition', 'nohead', 'fid'].includes(k) || !/^\d{0,24}$/.test(v),
      )
    )
      return no
    const fields = Array.from(f.elements).filter((n) => n.name)
    const expected = ['clientexam', 'fid', 'nohead', 'start', 'status', 'sw']
    if (
      fields.some((n) => n.disabled) ||
      fields
        .map((n) => n.name)
        .sort()
        .join(',') !== expected.join(',')
    )
      return no
    const [client, , , start, status, words] = expected.map((k) => f.elements.namedItem(k))
    const supports = (select, label) =>
      select?.tagName === 'SELECT' &&
      Array.from(select.options).filter(
        (o) => o.value === '-1' && !o.disabled && norm(o.textContent) === label,
      ).length === 1
    if (
      !supports(status, '全部') ||
      !supports(client, '选择考试方式') ||
      !words?.matches('input[name=sw]') ||
      !start?.matches('input[name=start]') ||
      !exam.name
    )
      return no
    if (status.value === '-1' && client.value === '-1' && words.value === exam.name) {
      return { ready: document.readyState !== 'loading' }
    }
    if (exam._search !== 'apply' || typeof f.requestSubmit !== 'function') return { ready: false }
    words.value = exam.name
    start.value = '0'
    status.value = client.value = '-1'
    if (words.value !== exam.name || status.value !== '-1' || client.value !== '-1') return no
    f.requestSubmit()
    return { searching: true }
  }
  const stamp = (s) => {
    const m = String(s).match(/(\d{4}-\d\d-\d\d)\s+(\d{1,2}):(\d\d)/)
    return m ? m[1] + 'T' + m[2].padStart(2, '0') + ':' + m[3] + ':00' : ''
  }
  const columns = [
    '编号',
    '考试名称',
    '考试时间',
    '考试时长（分钟）',
    '考试倒计时',
    '考试状态',
    '作答状态',
    '分数',
    '考试方式',
    '操作',
  ]
  const reviewPaths = [
    '/exam-ans/exam/test/look',
    '/exam-ans/mooc2/exam/look',
    '/exam-ans/exam/test/reVersionPaperMarkContentNew',
  ]
  const url = (raw) => {
    if (!raw || /[\\\s]/.test(raw)) return null
    const u = new URL(raw, location.href)
    return ['https://mooc1-api.chaoxing.com', 'https://mooc1.chaoxing.com'].includes(u.origin) &&
      u.pathname.startsWith('/exam-ans/') &&
      !u.username &&
      !u.password &&
      !u.hash
      ? u
      : null
  }
  const param = (u, key) => {
    const pairs = Array.from(u.searchParams).filter(([k]) => k.toLowerCase() === key.toLowerCase())
    return pairs.length === 1 ? pairs[0][1] : null
  }
  // Compare only the checked identifiers. Navigating, timing and any
  // additional user verification remain entirely with the official control.
  const matchesLink = (node, timed) => {
    const link = (node.getAttribute('href') || '').trim()
    const onclick = (node.getAttribute('onclick') || '').trim()
    const inert = ['', '#', 'javascript:;', 'javascript:void(0)', 'javascript:void(0);'].includes(link)
    if (!exam._exam_id && !exam.course_key && !timed) {
      if (inert) return true
      const u = url(link)
      return u && (!exam.review_only || reviewPaths.includes(u.pathname))
    }
    const go = onclick.match(/^go\(\s*'([^'\\\s]+)'\s*,\s*'0'\s*\)\s*;?$/)
    if (onclick && (!go || !inert)) return false
    let u = url(go ? go[1] : link)
    if (!u || !exam._exam_id || !exam.course_key) return false
    const [course, group] = exam.course_key.split(':')
    if (u.pathname === '/exam-ans/mycourse/transfer') {
      if (param(u, 'moocId') !== course || param(u, 'clazzid') !== group) return false
      u = url(param(u, 'refer'))
    }
    return (
      u &&
      (exam.review_only
        ? reviewPaths.includes(u.pathname) ||
          (go && exam.can_review === true && u.pathname === '/exam-ans/exam/test/examcode/examnotes')
        : u.pathname === '/exam-ans/exam/test/examcode/examnotes') &&
      param(u, 'courseId') === course &&
      param(u, 'classId') === group &&
      param(u, 'examId') === exam._exam_id
    )
  }
  const name = exam.review_only
    ? /^(查看试卷|试卷详情|查看试卷详情|查看答卷|查看结果|查看成绩|查看)$/
    : /^(开始考试|进入考试|去考试|继续考试|参加考试|继续答题|开始答题|进入|开始|考试)$/
  const choices = []
  for (const row of document.querySelectorAll('tr.dataTr')) {
    const cols = Array.from(row.cells, (cell) => cell.innerText.trim())
    const headers = Array.from(row.closest('table').querySelectorAll('th'), (n) => norm(n.textContent))
    const timed = cols.length === columns.length
    if (cols.length < 8 || cols.length > columns.length || (timed && !headers.length)) continue
    const expected = columns.filter((_, i) => timed || i !== 4)
    if (headers.length && (headers.length !== cols.length || headers.some((k, i) => k !== expected[i])))
      continue
    const times = (cols[2] || '').match(/\d{4}-\d\d-\d\d\s+\d{1,2}:\d\d/g) || []
    const idx = timed ? 5 : 4
    if (
      norm(cols[1]) !== norm(exam.name) ||
      stamp(times[0]) !== exam.start ||
      (stamp(times[1]) || null) !== exam.end ||
      times.length > 2 ||
      [exam.durationMin, exam.status, exam.answer, exam.mode].some(
        (v, i) => norm(v) !== norm(cols[[3, idx, idx + 1, idx + 3][i]]),
      )
    )
      continue
    const hiddenRow =
      timed && row.getAttribute('tabindex') === '-1' && row.getAttribute('aria-hidden') === 'true'
    for (const node of row.cells[cols.length - 1].querySelectorAll(
      'a,button,input[type="button"],[role=button],span[onclick]',
    )) {
      if (!name.test(norm(node.innerText || node.value))) continue
      const hidden = node.closest('[aria-hidden="true"]')
      if (
        !node.getClientRects().length ||
        node.disabled ||
        node.getAttribute('aria-disabled') === 'true' ||
        node.classList.contains('disabled') ||
        node.closest('[hidden],.visually-hidden') ||
        (hidden && !(hiddenRow && hidden === row && !row.parentElement.closest('[aria-hidden="true"]'))) ||
        getComputedStyle(node).visibility !== 'visible' ||
        (node.checkVisibility && !node.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
      )
        continue
      try {
        if (matchesLink(node, timed)) choices.push(node)
      } catch {
        return no
      }
    }
  }
  if (choices.length !== 1) return no
  choices[0].click()
  return { clicked: true }
}
