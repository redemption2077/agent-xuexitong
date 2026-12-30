(exam) => {
  if (
    location.origin !== 'https://mooc1-api.chaoxing.com' ||
    location.pathname !== '/exam-ans/exam/test/examcode/examlist'
  )
    return { clicked: false }
  const norm = (s) =>
    String(s || '')
      .replace(/\s+/g, '')
      .trim()
  const stamp = (s) => {
    const m = String(s).match(/(\d{4}-\d\d-\d\d)\s+(\d{1,2}):(\d\d)/)
    return m ? m[1] + 'T' + m[2].padStart(2, '0') + ':' + m[3] + ':00' : ''
  }
  const matches = Array.from(document.querySelectorAll('tr.dataTr')).filter((row) => {
    const cols = Array.from(row.cells, (cell) => cell.textContent.trim())
    const times = (cols[2] || '').match(/\d{4}-\d\d-\d\d\s+\d{1,2}:\d\d/g) || []
    return (
      cols.length >= 8 &&
      norm(cols[1]) === norm(exam.name) &&
      stamp(times[0]) === exam.start &&
      (stamp(times[1]) || null) === exam.end &&
      [exam.durationMin, exam.status, exam.answer, exam.mode].every(
        (v, i) => norm(v) === norm(cols[[3, 4, 5, 7][i]]),
      )
    )
  })
  if (matches.length !== 1) return { clicked: false }
  const row = matches[0]
  const allowed = (node) => {
    if (!node.getClientRects().length || node.disabled || node.getAttribute('aria-disabled') === 'true')
      return false
    const link = node.getAttribute('href')
    if (
      node.classList.contains('disabled') ||
      node.closest('[hidden],[aria-hidden="true"]') ||
      getComputedStyle(node).visibility !== 'visible' ||
      (node.checkVisibility && !node.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
    )
      return false
    if (link && !/^(#|javascript:\s*;?\s*(?:void\s*\(\s*0\s*\))?;?)$/i.test(link)) {
      let u
      try {
        u = new URL(link, location.href)
      } catch {
        return false
      }
      if (
        !['https://mooc1-api.chaoxing.com', 'https://mooc1.chaoxing.com'].includes(u.origin) ||
        !u.pathname.startsWith('/exam-ans/') ||
        u.username ||
        u.password ||
        (exam.review_only &&
          ![
            '/exam-ans/exam/test/look',
            '/exam-ans/mooc2/exam/look',
            '/exam-ans/exam/test/reVersionPaperMarkContentNew',
          ].includes(u.pathname))
      )
        return false
    }
    return true
  }
  const name = exam.review_only
    ? /^(查看试卷|试卷详情|查看试卷详情|查看答卷|查看结果|查看成绩|查看)$/
    : /^(开始考试|进入考试|去考试|继续考试|参加考试|继续答题|开始答题|进入|开始|考试)$/
  const choices = Array.from(
    row.querySelectorAll('a,button,input[type="button"],[role=button],span[onclick]'),
  ).filter((n) => allowed(n) && name.test(norm(n.innerText || n.value)))
  if (choices.length !== 1) return { clicked: false }
  choices[0].click()
  return { clicked: true }
}
