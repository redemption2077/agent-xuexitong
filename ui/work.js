// Assignment, chapter quiz and marked-paper views. All platform text is inert.
export function createWorkUI(ctx) {
  const {
    sheet,
    state,
    esc,
    btn,
    line,
    hint,
    empty,
    pill,
    modal,
    close,
    toast,
    call,
    api,
    available,
    courseCard,
    currentId,
    pick,
    fileHeader,
    busy,
    refresh,
  } = ctx
  const isCurrent = (dialog, account) => sheet.open && dialog === state.dialog && currentId() === account
  const finished = (item) =>
    item.finished ?? /^(已提交|已完成|已交|已批阅|待批阅|已批改|待批改)$/.test(item.status)
  const text = (value) => (Array.isArray(value) ? value.join(' ／ ') : String(value ?? ''))
  const pair = (label, value, className = '') =>
    value != null && text(value).trim()
      ? '<div class="wk-pair ' +
        className +
        '"><small>' +
        esc(label) +
        '</small><p class="details">' +
        esc(text(value)) +
        '</p></div>'
      : ''
  const feedback = (q) => {
    const body =
      pair('我的答案', q.my_answer) +
      pair('平台公布的答案', q.correct_answer, 'wk-key') +
      pair('教师评语', q.comment) +
      pair('解析', q.analysis)
    return body ? '<div class="wk-feedback">' + body + '</div>' : ''
  }
  const score = (s, max) =>
    s == null || s === '' ? '未公布' : s + (max == null ? ' 分' : ' / ' + max + ' 分')
  const backCourse = (c) => btn(c.name, () => courseCard(c), 'text', 'back')
  const reviewButton = (q) =>
    q.review_material && ctx.saveReview && available('review_add')
      ? btn('加入本机错题本', () => ctx.saveReview(q.review_material), 'text', 'review')
      : ''
  async function courseSection(c, name, title, more = {}) {
    const account = currentId(),
      dialog = modal(title, busy())
    try {
      const data = await call(name, { course: c.key, ...more }, account)
      if (!isCurrent(dialog, account)) return
      const back = backCourse(c)
      if (name === 'mistakes') {
        const items = Array.isArray(data) ? data : data.items
        const find = () =>
          courseSection(c, name, title, { query: sheet.querySelector('#wk-query').value.trim() })
        const list = items
          .map(
            (q, i) =>
              '<section class="wk-question"><small>第 ' +
              (i + 1) +
              ' 题 · ' +
              esc(q.type || '错题') +
              '</small><h3 class="details">' +
              esc(q.stem) +
              '</h3>' +
              (q.options || []).map((o) => '<p>' + esc(o) + '</p>').join('') +
              '<details><summary>查看答案与解析</summary>' +
              feedback({ ...q, correct_answer: q.correct_answer || q.answer }) +
              '</details>' +
              reviewButton(q) +
              '</section>',
          )
          .join('')
        modal(
          title,
          back +
            '<div class="row"><input type="search" id="wk-query" placeholder="搜索题干" aria-label="错题关键词" value="' +
            esc(more.query) +
            '">' +
            btn('搜索', find, 'btn-outline', 'search') +
            '</div>' +
            (list || empty('没有匹配的错题')),
        )
        return
      }
      if (name === 'grades') {
        const rows = data.items
          .map((w, i) =>
            line(
              'stats',
              w.title,
              score(w.score, w.maximum),
              () => openQuestions('work_review', { course: c.key, work_id: w.work_id }),
              i,
            ),
          )
          .join('')
        modal(
          title,
          back +
            '<div class="list">' +
            (rows || empty('暂无已批阅的作业')) +
            '</div>' +
            (data.next_offset != null
              ? btn(
                  '下一页',
                  () => courseSection(c, name, title, { offset: data.next_offset }),
                  'btn-outline',
                )
              : ''),
        )
        return
      }
      const assignments = data.items
        .map((w, i) => line('doc', w.title, w.status, () => showWork({ ...w, course: c }), i))
        .join('')
      const groups = (data.group_tasks || [])
        .map((w, i) => line('classroom', w.title, w.status, () => ctx.openGroup(c, w), i + 1))
        .join('')
      const peers = (data.peer_reviews || [])
        .map((w, i) => line('person', w.title, w.status, () => peerList(c, w, account), i + 3))
        .join('')
      modal(
        title,
        back +
          '<div class="list">' +
          (assignments || (groups || peers ? '' : empty('暂无课程作业'))) +
          '</div>' +
          (groups ? '<h3>分组与课堂任务</h3><div class="list">' + groups + '</div>' : '') +
          (peers ? '<h3>作业互评</h3><div class="list">' + peers + '</div>' : ''),
      )
    } catch (e) {
      if (isCurrent(dialog, account)) modal(title, backCourse(c) + hint(e.message, 'error'))
    }
  }
  async function peerList(c, work, account) {
    if (currentId() !== account) return
    const n = modal('作业互评', busy())
    const peer = await call('peer_reviews', { course: c.key, work_id: work.work_id }, account)
    if (!isCurrent(n, account)) return
    const rows = peer.items
      .map((item, i) =>
        line('doc', '答卷 ' + item.number, item.status, () => peerPaper(c, work, item, account), i),
      )
      .join('')
    modal(
      '作业互评',
      btn('课程作业', () => courseSection(c, 'homework', '课程作业'), 'text', 'back') +
        '<h3>' +
        esc(work.title) +
        '</h3>' +
        pill(peer.status) +
        pair('互评时间', peer.window || '平台未显示') +
        (peer.complete ? '' : hint(peer.reason || '分配的答卷可能未全部显示，请核对原页面。')) +
        (rows
          ? hint('仅查看分配给你的答卷，请勿转发同学的作品。', 'info') +
            '<div class="list">' +
            rows +
            '</div>'
          : empty(peer.complete ? '当前没有分配给你的答卷' : '当前没有可核实的答卷')),
    )
  }
  async function peerPaper(c, work, item, account) {
    if (currentId() !== account) return
    const n = modal('读取答卷', busy())
    const raw = { course: c.key, work_id: work.work_id, review_ref: item.review_ref }
    const data = await call('peer_review', raw, account)
    if (!isCurrent(n, account)) return
    const editable = data.writable && available('prepare_peer_review')
    const back = () => peerList(c, work, account)
    const scores = data.criteria.map(() => ''),
      notes = data.criteria.map(() => '')
    const question = (entry, i, confirm = false) => {
      const limit = entry.maximum == null ? '分值未核实' : '满分 ' + entry.maximum + ' 分'
      return (
        '<section class="wk-question"><div class="row between"><small>评分项 ' +
        entry.number +
        '</small>' +
        pill(limit, 'neutral') +
        '</div><h3 class="details">' +
        esc(entry.question) +
        '</h3>' +
        (confirm
          ? ''
          : '<div class="wk-material">' +
            pair('同学作答', entry.work || '原页面未提供文字答案') +
            '</div>' +
            (entry.has_media ? hint('这份答卷另含图片或附件，请在原页面查看完整材料。') : '') +
            pair('评分标准', entry.rubric)) +
        (confirm
          ? pair('待提交的评分', scores[i] + ' 分') + pair('待提交的评语', notes[i] || '未填写')
          : editable
            ? '<label>第 ' +
              entry.number +
              ' 项评分<input id="wk-score-' +
              i +
              '" inputmode="decimal" type="number" min="' +
              entry.minimum +
              '" max="' +
              entry.maximum +
              '" step="' +
              entry.step +
              '" required value="' +
              esc(scores[i]) +
              '" placeholder="请根据原文评分"></label>' +
              (entry.can_comment
                ? '<label>第 ' +
                  entry.number +
                  ' 项评语' +
                  (entry.comment_required ? '（必填）' : '') +
                  '<textarea id="wk-comment-' +
                  i +
                  '" maxlength="' +
                  entry.comment_limit +
                  '">' +
                  esc(notes[i]) +
                  '</textarea></label>'
                : '')
            : pair('我的评分', entry.my_score == null ? '未显示' : entry.my_score + ' 分') +
              pair('我的评语', entry.my_comment)) +
        '</section>'
      )
    }
    function render() {
      modal(
        data.label,
        btn('返回互评列表', back, 'text', 'back') +
          '<h3>' +
          esc(data.title) +
          '</h3>' +
          pill(data.status, data.status === '已评' ? 'good' : 'neutral') +
          (!editable && data.status !== '已评'
            ? hint('当前评分条件不完整，或答卷已有未提交的评价，请在官方页面核对。')
            : '') +
          data.criteria.map((row, i) => question(row, i)).join('') +
          (editable ? '<footer class="wk-actions">' + btn('核对互评', preview) + '</footer>' : ''),
      )
    }
    async function preview() {
      const seq = state.dialog
      if (!isCurrent(seq, account)) return
      data.criteria.forEach((entry, i) => {
        const field = sheet.querySelector('#wk-score-' + i)
        if (!field.reportValidity()) throw new Error('请核对第 ' + entry.number + ' 项分数。')
        scores[i] = field.value
        notes[i] = sheet.querySelector('#wk-comment-' + i)?.value.trim() || ''
        if (entry.comment_required && !notes[i]) throw new Error('请填写第 ' + entry.number + ' 项评语。')
      })
      const plan = await call(
        'prepare_peer_review',
        { ...raw, revision: data.revision, scores: scores.map(Number), comments: notes },
        account,
      )
      if (!isCurrent(seq, account)) {
        await call('cancel', { ticket: plan.ticket }, account)
        return
      }
      const cancel = async (button) => {
        await call('cancel', { ticket: plan.ticket }, account)
        if (button.isConnected && currentId() === account) render()
      }
      const commit = async () => {
        if (currentId() !== account) return
        const resultDialog = modal('提交互评', busy('正在回查评分和评语…'))
        try {
          const r = await call('confirm', { ticket: plan.ticket, target: plan.target }, account)
          if (isCurrent(resultDialog, account))
            modal(
              '互评结果',
              pill(r.evaluation_matched ? '已核实' : '待核实', r.evaluation_matched ? 'good' : 'neutral') +
                '<p>' +
                esc(r.message) +
                '</p>' +
                btn('返回互评列表', back),
            )
        } catch (e) {
          if (isCurrent(resultDialog, account))
            modal('互评结果', hint(e.message, 'error') + btn('返回互评列表', back, 'btn-outline'))
        }
      }
      modal(
        '核对互评',
        '<strong class="details">' +
          esc(plan.target) +
          '</strong>' +
          pair('当前账号', plan.account) +
          hint(plan.preview.message) +
          data.criteria.map((row, i) => question(row, i, true)).join('') +
          '<footer class="wk-actions">' +
          btn('返回修改', cancel, 'btn-outline') +
          btn('确认提交互评', commit) +
          '</footer>',
      )
    }
    render()
  }
  function showWork(row) {
    const args = { course: row.course.key, work_id: row.work_id }
    const done = finished(row)
    const info =
      '<div class="row wrap">' +
      pill(row.status) +
      '<small>' +
      esc(row.course.name) +
      ' · #' +
      esc(row.work_id) +
      '</small></div>' +
      (row.deadline
        ? pair('截止时间', row.deadline.replace('T', ' ') + (row.year_estimated ? '（年份推算）' : ''))
        : pair('截止时间', row.deadline_status === 'none' ? '无截止时间' : '时间待核实'))
    const view = () => openQuestions('assignment', args)
    const read =
      done && available('work_review')
        ? btn('查看答卷与批阅', () => openQuestions('work_review', args))
        : available('assignment')
          ? btn(done ? '查看答卷与批阅' : '只看作业要求', view, done ? 'btn' : 'btn-outline', 'doc')
          : empty('当前服务未启用作答页')
    const start =
      !done && row.active !== false && available('assignment')
        ? hint('进入作答页后，平台可能开始计时。') +
          btn('进入作答页', () => openQuestions('assignment', { ...args, open_form: true }))
        : ''
    const quote =
      ctx.shareAction?.(
        { kind: 'homework', course: row.course.key, work_id: row.work_id },
        '引用任务到笔记',
      ) || ''
    modal(row.title, info + read + start + quote)
  }

  function openQuestions(type, args) {
    const account = currentId(),
      dialog = modal('读取题目', busy())
    return call(type, args, account)
      .then((form) => {
        if (isCurrent(dialog, account)) worksheet(type, args, form, account)
      })
      .catch((e) => {
        if (isCurrent(dialog, account)) modal('无法查看', hint(e.message, 'error'))
      })
  }
  function worksheet(type, args, form, account) {
    const quiz = type === 'quiz',
      prepareName = quiz ? 'prepare_quiz' : 'prepare_homework'
    const writable = form.writable && form.revision && available(prepareName)
    const base = { ...args }
    delete base.open_form
    const questions = form.questions
    const answers = Object.create(null),
      files = Object.create(null)
    for (const q of questions) answers[q.id] = q.my_answer ?? (q.type === 2 || q.type === 11 ? [] : '')
    const assertOwner = () => {
      if (currentId() !== account) throw new Error('账号已变化，请重新打开作业。')
    }
    // Keep the visible answers and the upload selection together. In
    // particular, a slow file copy must finish before we capture a preview.
    let editingLocked = false
    async function withWorksheetLock(message, action) {
      if (editingLocked) return
      assertOwner()
      const dialog = state.dialog
      const body = sheet.querySelector('.body')
      const setBusy = (busy) => {
        body.querySelectorAll('[data-work-item]').forEach((node) => {
          node.inert = busy
        })
        body.querySelectorAll('.wk-actions button').forEach((button) => {
          button.disabled = busy
        })
        body.querySelector('#wk-busy').textContent = busy ? message : ''
      }
      editingLocked = true
      try {
        setBusy(true)
        await action()
      } finally {
        editingLocked = false
        if (isCurrent(dialog, account) && body.isConnected) setBusy(false)
      }
    }
    const readInput = () => {
      if (!writable) return
      for (const [i, q] of questions.entries()) {
        const block = sheet.querySelector('[data-work-item="' + i + '"]')
        if (!block) continue
        let value
        if ([0, 1, 3].includes(q.type))
          value = [...block.querySelectorAll('input:checked')].map((x) => x.value).join('')
        else if (q.type === 2 || q.type === 11)
          value = [...block.querySelectorAll('[data-part]')].map((x) => x.value)
        else value = block.querySelector('textarea')?.value ?? ''
        answers[q.id] = value
      }
    }
    const answered = (q) =>
      files[q.id] ||
      q.retained_files?.length ||
      (Array.isArray(answers[q.id])
        ? answers[q.id].length === q.blanks && answers[q.id].every((v) => v.trim())
        : String(answers[q.id]).trim())
    function update() {
      readInput()
      const meter = sheet.querySelector('#wk-progress')
      if (meter) meter.textContent = '已答 ' + questions.filter(answered).length + ' / ' + questions.length
    }
    function media(index) {
      const resource = form.resources[index - 1]
      if (!resource) return ''
      const label = '附件 ' + index + ' · ' + resource.name
      if (!resource.downloadable) return '<small>' + esc(label) + '，请在原页面查看</small>'
      const open = async (button) => {
        assertOwner()
        const result = await call(
          'work_image',
          { ...args, ref: resource.ref, revision: form.revision },
          account,
        )
        if (!button.isConnected || currentId() !== account) return
        const img = document.createElement('img')
        img.className = 'wk-image'
        img.alt = resource.name
        img.src = 'data:image/png;base64,' + result.base64
        button.replaceWith(img)
      }
      const save = async (button) => {
        assertOwner()
        const result = await call(
          quiz ? 'quiz_file' : 'assignment_file',
          { ...args, ref: resource.ref, revision: form.revision },
          account,
        )
        if (button.isConnected && currentId() === account)
          toast('已保存到运行主机 · ' + (result.name || resource.name))
      }
      return (
        '<div class="wk-media">' +
        (resource.image && available('work_image') ? btn('查看题图 ' + index, open, 'text', 'search') : '') +
        (available(quiz ? 'quiz_file' : 'assignment_file')
          ? btn('下载 ' + label, save, 'text', 'down')
          : esc(label)) +
        '</div>'
      )
    }
    function control(q, i) {
      if (!writable)
        return q.options.map((o) => '<p class="details">' + esc(o) + '</p>').join('') + feedback(q)
      const answer = answers[q.id]
      if ([0, 1, 3].includes(q.type)) {
        const options = q.type === 3 ? ['正确', '错误'] : q.options
        return options
          .map((label, j) => {
            const value = q.type === 3 ? (j === 0 ? 'true' : 'false') : String.fromCharCode(65 + j)
            return (
              '<label class="wk-option"><input type="' +
              (q.type === 1 ? 'checkbox' : 'radio') +
              '" name="wk-' +
              i +
              '" value="' +
              value +
              '" ' +
              (String(answer).includes(value) ? 'checked' : '') +
              '><span>' +
              esc(label) +
              '</span></label>'
            )
          })
          .join('')
      }
      if (q.type === 2)
        return Array.from(
          { length: q.blanks },
          (_, j) =>
            '<label><small>第 ' +
            (j + 1) +
            ' 空</small><input data-part="' +
            i +
            '" aria-label="第 ' +
            (i + 1) +
            ' 题第 ' +
            (j + 1) +
            ' 空" value="' +
            esc(answer[j]) +
            '"></label>',
        ).join('')
      if (q.type === 11)
        return (q.left || [])
          .map(
            (left, j) =>
              '<label>' +
              esc(left) +
              '<select data-part="' +
              i +
              '" aria-label="第 ' +
              (i + 1) +
              ' 题第 ' +
              (j + 1) +
              ' 个连线"><option value="">选择对应项</option>' +
              q.options
                .map((o, k) => {
                  const v = String.fromCharCode(k + 65)
                  return (
                    '<option value="' +
                    v +
                    '" ' +
                    (answer[j] === v ? 'selected' : '') +
                    '>' +
                    esc(o) +
                    '</option>'
                  )
                })
                .join('') +
              '</select></label>',
          )
          .join('')
      return (
        '<textarea maxlength="60000" data-answer="' +
        i +
        '" aria-label="第 ' +
        (i + 1) +
        ' 题答案" placeholder="填写答案">' +
        esc(answer) +
        '</textarea>' +
        (q.retained_files?.length
          ? pair(
              '将保留原有附件',
              q.retained_files.map((f) => f.name),
            )
          : '') +
        (q.can_attach ? attachment(q, i) : '')
      )
    }
    function attachment(q, i) {
      const set = (name) => {
        if (name) files[q.id] = name
        else delete files[q.id]
        const container = sheet.querySelector('#wk-file-' + i)
        if (container) container.innerHTML = attachmentBody()
        update()
      }
      const stage = () => {
        const n = state.dialog
        pick(async (f) => {
          if (!isCurrent(n, account)) return
          await withWorksheetLock('正在保存待交文件…', async () => {
            const file = await api('stage', f, fileHeader(f.name))
            if (isCurrent(n, account)) set(file.name)
          })
        })
      }
      let requestNumber = 0
      async function list(button, source = 'inbox', folder = '', offset = 0) {
        assertOwner()
        const node = sheet.querySelector('#wk-choices-' + i)
        const request = ++requestNumber
        const valid = () => node.isConnected && request === requestNumber && currentId() === account
        const draw = (rows, extra = '') => {
          const tabs = [
            ['待交目录', 'inbox'],
            ['云盘', 'drive'],
            ['离线资料', 'offline_files'],
          ].filter(
            ([, t]) =>
              available(t) && (t === 'inbox' || available(t === 'drive' ? 'drive_stage' : 'offline_stage')),
          )
          node.innerHTML =
            '<div class="row wrap wk-files">' +
            tabs
              .map(([label, tool]) => btn(label, (b) => list(b, tool), tool === source ? 'subtle' : 'text'))
              .join('') +
            '</div>' +
            extra +
            '<div class="list">' +
            (rows || empty('没有可用文件')) +
            '</div>'
        }
        const copy = (file) =>
          withWorksheetLock('正在准备所选附件…', async () => {
            if (!valid()) return
            const saved =
              source === 'inbox'
                ? file
                : source === 'drive'
                  ? await call(
                      'drive_stage',
                      { folder: file.folder, file_id: file.id, revision: file.revision },
                      account,
                    )
                  : await call('offline_stage', { offline_id: file.offline_id }, account)
            if (!valid()) return
            set(saved.name)
            if (source !== 'inbox') toast('已保存待交副本，尚未上传到作业。')
          })
        const data = await call(
          source,
          source === 'drive'
            ? { folder }
            : source === 'offline_files'
              ? { filter: 'ready', limit: 20, offset }
              : {},
          account,
        )
        if (!valid()) return
        const rows = (data.files || data.items || [])
          .map((file, j) => {
            if (source === 'drive' && file.open_folder && !file.restricted) {
              return line('file', file.name, '打开文件夹', (b) => list(b, source, file.open_folder), j)
            }
            if (source !== 'inbox' && (!file.can_stage || file.restricted)) return ''
            return line(
              'doc',
              file.name,
              file.size || Math.ceil(file.bytes / 1024) + ' KiB',
              () => copy(file),
              j,
            )
          })
          .join('')
        const extra =
          source === 'inbox'
            ? ''
            : '<small>选中文件后，会在当前账号的待交目录保存副本。</small>' +
              (folder ? btn('云盘根目录', (b) => list(b, source), 'text', 'back') : '') +
              (offset > 0
                ? btn('上一页', (b) => list(b, source, '', Math.max(0, offset - 20)), 'text', 'back')
                : '') +
              (data.next_offset != null
                ? btn('下一页', (b) => list(b, source, '', data.next_offset), 'text', 'next')
                : '')
        draw(rows, extra)
      }
      function attachmentBody() {
        return files[q.id]
          ? '<div class="row wrap"><strong class="details">' +
              esc(files[q.id]) +
              '</strong>' +
              btn('移除附件', () => set(''), 'text') +
              '</div>'
          : '<div class="row wrap">' +
              btn('添加附件', stage, 'btn-outline', 'upload') +
              (available('inbox') ? btn('选择已有文件', list, 'text', 'inbox') : '') +
              '</div><div id="wk-choices-' +
              i +
              '" class="wk-picker"></div>'
      }
      return '<div class="wk-attach" id="wk-file-' + i + '">' + attachmentBody() + '</div>'
    }
    function render() {
      const header =
        '<div class="wk-head"><div class="row between wrap">' +
        pill(form.status || (writable ? '作答中' : '只读')) +
        '<small id="wk-progress" aria-live="polite">' +
        questions.length +
        ' 题</small></div>' +
        pair(
          '作答期限',
          form.detail.deadline || (form.detail.deadline_status === 'none' ? '无截止时间' : '时间待核实'),
        ) +
        pair(
          '作业成绩',
          form.detail.score != null ? score(form.detail.score, form.detail.full_score) : null,
        ) +
        pair('教师总评', form.detail.comment) +
        pair('作业要求', form.detail.instructions) +
        '</div>'
      const used = new Set()
      const questionList = questions
        .map((q, i) => {
          const refs = (q.resources || []).filter((n) => {
            if (used.has(n)) return false
            used.add(n)
            return true
          })
          const material = q.material && (i === 0 || questions[i - 1].material !== q.material)
          return (
            (material
              ? '<section class="wk-material"><small>阅读材料</small><p class="details">' +
                esc(q.material) +
                '</p></section>'
              : '') +
            '<section class="wk-question" data-work-item="' +
            i +
            '"><div class="row between wrap"><small>第 ' +
            (i + 1) +
            ' 题 · ' +
            esc(q.kind) +
            '</small>' +
            (q.score != null ? pill(q.score + ' 分', 'neutral') : '') +
            (q.verdict ? pill(q.verdict, q.verdict === '正确' ? 'good' : 'neutral') : '') +
            '</div>' +
            '<h3 class="details">' +
            esc(q.stem) +
            '</h3>' +
            refs.map(media).join('') +
            control(q, i) +
            reviewButton(q) +
            '</section>'
          )
        })
        .join('')
      const extra = form.resources.map((_, i) => (used.has(i + 1) ? '' : media(i + 1))).join('')
      const issues = (form.issues || []).map((m) => hint(m)).join('')
      const buttons = writable
        ? '<div role="status" id="wk-busy"></div><footer class="wk-actions">' +
          (form.can_draft
            ? btn('预览草稿', () => withWorksheetLock('正在核对答卷…', () => prepare('draft')), 'btn-outline')
            : '') +
          btn('预览提交', () => withWorksheetLock('正在核对答卷…', () => prepare('submit'))) +
          '</footer>'
        : ''
      const start =
        form.can_start && available('assignment')
          ? hint('进入作答页后，平台可能开始计时。') +
            btn('进入作答页', () => openQuestions('assignment', { ...base, open_form: true }))
          : ''
      modal(form.title, header + issues + questionList + extra + buttons + start)
      if (writable) {
        sheet.querySelector('.body').addEventListener('input', update)
        update()
      }
    }
    async function prepare(mode) {
      assertOwner()
      readInput()
      const n = state.dialog
      const selected = Object.create(null)
      const draft = mode === 'draft'
      for (const [i, q] of questions.entries()) {
        const value = answers[q.id]
        if (!answered(q) && !draft) {
          sheet.querySelector('[data-work-item="' + i + '"]')?.scrollIntoView({ block: 'center' })
          throw new Error('第 ' + (i + 1) + ' 题还没有答完整。')
        }
        if (answered(q) || (Array.isArray(value) && value.some((t) => t.trim()))) selected[q.id] = value
        else if (q.my_answer != null && text(q.my_answer).trim())
          throw new Error('第 ' + (i + 1) + ' 题原有答案已清空，请核对。')
      }
      if (!Object.keys(selected).length) throw new Error('请先填写答案或添加附件。')
      const plan = await call(
        prepareName,
        { ...base, answers: selected, mode, files, partial: draft, revision: form.revision },
        account,
      )
      if (!isCurrent(n, account)) {
        await call('cancel', { ticket: plan.ticket }, account)
        return
      }
      const review = questions
        .map((q, i) => {
          const value = plan.preview.answers[q.id],
            file = plan.preview.files?.[q.id]
          const display =
            q.type === 3 && value
              ? value === 'true'
                ? '正确'
                : '错误'
              : (q.type === 0 || q.type === 1) && value
                ? [...value].map((v) => q.options[v.charCodeAt(0) - 65]).join(' ／ ')
                : value
          return (
            '<section class="wk-question"><small>第 ' +
            (i + 1) +
            ' 题 · ' +
            esc(q.kind) +
            '</small><h3 class="details">' +
            esc(q.stem) +
            '</h3>' +
            (pair('答案', display) || (file || q.retained_files?.length ? '' : '<small>本次不填写</small>')) +
            (q.retained_files?.length
              ? pair(
                  '保留附件',
                  q.retained_files.map((f) => f.name),
                )
              : '') +
            (file ? pair('附件', file.name + ' · ' + file.bytes + ' 字节') : '') +
            '</section>'
          )
        })
        .join('')
      const cancel = async (button) => {
        await call('cancel', { ticket: plan.ticket }, account)
        if (button.isConnected && currentId() === account) render()
      }
      const confirm = async (button) => {
        assertOwner()
        const r = modal(draft ? '暂存草稿' : '正式提交', busy('正在核对平台记录…'))
        try {
          const result = await call('confirm', { ticket: plan.ticket, target: plan.target }, account)
          if (!isCurrent(r, account)) return
          const exact =
            result.verification === 'matched' && result.answers_matched === true && result.verified === true
          const label = exact
            ? '已核实，逐项一致'
            : result.submission_recorded === true
              ? '平台已记录提交，答案未核实'
              : result.response === 'accepted'
                ? '平台已受理'
                : '无法核实'
          modal(
            draft ? '草稿结果' : '提交结果',
            pill(label, exact ? 'good' : 'neutral') +
              '<p>' +
              esc(result.message) +
              '</p>' +
              pair('状态', result.platform_status) +
              '<footer class="wk-actions">' +
              btn(
                '完成',
                async () => {
                  close()
                  await refresh()
                },
                'btn-outline',
              ) +
              btn(draft ? '继续作答' : '查看答卷', () => openQuestions(type, draft || quiz ? args : base)) +
              '</footer>',
          )
        } catch (e) {
          if (isCurrent(r, account)) {
            const info = e.data
            const label =
              e.code === 'STALE'
                ? '版本已变化，未提交'
                : e.code === 'REJECTED'
                  ? '平台拒绝请求'
                  : info?.verification === 'mismatch'
                    ? '核对失败'
                    : info?.verification === 'accepted'
                      ? '请求已受理，交卷记录未核实'
                      : '无法核实'
            modal(
              '操作结果',
              pill(label, 'warn') +
                (info?.submission_recorded === true ? '<p>平台已记录提交。</p>' : '') +
                hint(e.message, 'error') +
                (e.code === 'UNCERTAIN' ? hint('请先核实平台记录，避免重复提交。') : '') +
                btn('关闭', close, 'btn-outline'),
            )
          }
        }
      }
      modal(
        draft ? '核对草稿' : '核对提交',
        '<strong class="details">' +
          esc(plan.target) +
          '</strong>' +
          pair('当前账号', plan.account) +
          hint(
            draft ? '暂存本次填写的答案，不会正式交卷。' : '确认后将正式提交一次，提交后可能无法修改。',
            draft ? 'info' : '',
          ) +
          review +
          '<footer class="wk-actions">' +
          btn('返回修改', cancel, 'btn-outline') +
          btn(draft ? '确认暂存' : '确认提交', confirm) +
          '</footer>',
      )
    }
    render()
  }
  function fraction(done, total) {
    if (done == null || total == null) return '<small>完成项数待核实</small>'
    return (
      '<div class="wk-track"><span>' +
      esc(done) +
      ' / ' +
      esc(total) +
      ' 项</span>' +
      (total > 0 ? '<progress max="' + Number(total) + '" value="' + Number(done) + '"></progress>' : '') +
      '</div>'
    )
  }
  async function studyPlans(c, taskId = '') {
    const owner = currentId()
    const n = modal('学习任务', busy())
    try {
      const d = await call('study_plans', { course: c.key, task_id: taskId }, owner)
      if (!isCurrent(n, owner)) return
      if (!taskId) {
        const list = d.items
          .map((t, i) =>
            line(
              'work',
              t.title,
              (t.finished_count != null && t.plan_count != null
                ? '已完成 ' + t.finished_count + ' / ' + t.plan_count + ' 项'
                : '进度待核实') + (t.qualification ? ' · ' + t.qualification : ''),
              () => studyPlans(c, t.task_id),
              i,
            ),
          )
          .join('')
        modal(
          '学习任务',
          backCourse(c) + '<div class="list">' + (list || empty('平台未列出学习任务')) + '</div>',
        )
        return
      }
      const chapter = async (p) => {
        const seq = state.dialog
        const linked = await call('study_plan_chapter', { course: c.key, task_id: taskId, ref: p.ref }, owner)
        if (isCurrent(seq, owner)) await ctx.showTasks(c, linked.chapter)
      }
      const items = d.items
        .map(
          (p) =>
            '<section class="wk-question"><div class="row between wrap"><small>第 ' +
            p.number +
            ' 项 · ' +
            (p.kind === 'homework' ? '作业' : p.kind === 'topic' ? '学习主题' : '计划内容') +
            '</small>' +
            pill(
              p.finished === true ? '已完成' : p.finished === false ? '未完成' : '待核实',
              p.finished ? 'good' : 'neutral',
            ) +
            '</div>' +
            '<h3>' +
            esc(p.title) +
            '</h3>' +
            (p.description ? '<p class="details">' + esc(p.description) + '</p>' : '') +
            pair('开始时间', p.starts) +
            pair('截止时间', p.ends) +
            (p.can_locate_chapter && available('study_plan_chapter')
              ? btn('核对关联章节', () => chapter(p), 'btn-outline', 'book')
              : '') +
            '</section>',
        )
        .join('')
      modal(
        d.task.title,
        btn('学习任务', () => studyPlans(c), 'text', 'back') +
          fraction(d.task.finished_count, d.task.plan_count) +
          (d.task.progress_percent == null ? '' : pair('平台进度', d.task.progress_percent + '%')) +
          pair('任务达标', d.task.qualification || '平台未显示明确结论') +
          (d.complete ? '' : hint('部分计划项目暂未读取，进度以平台展示为准。')) +
          (items || empty('暂未提供可见项目')),
      )
    } catch (e) {
      if (isCurrent(n, owner)) modal('学习任务', backCourse(c) + hint(e.message, 'error'))
    }
  }
  async function courseGraph(c) {
    const owner = currentId(),
      n = modal('课程图谱', busy())
    try {
      const data = await call('course_graph', { course: c.key }, owner)
      if (!isCurrent(n, owner)) return
      const measure = (name, value) =>
        '<div class="wk-track"><span>' +
        esc(name) +
        '</span>' +
        (value == null
          ? '<small>未显示</small>'
          : '<progress max="100" value="' +
            Number(value) +
            '" aria-label="' +
            esc(name) +
            '"></progress><strong>' +
            esc(value) +
            '%</strong>') +
        '</div>'
      const card = (label, key) =>
        '<section class="wk-material"><h3>' +
        esc(label) +
        '</h3>' +
        measure('本人', data.mine[key]) +
        measure('班级', data.class[key]) +
        '</section>'
      const chips = data.tags.map((t) => pill(t, 'neutral')).join('')
      modal(
        '课程图谱',
        backCourse(c) +
          '<div class="row wrap between"><h3>知识点概览</h3>' +
          pill(data.point_count == null ? '总数未公布' : '共 ' + data.point_count + ' 个知识点') +
          '</div>' +
          card('掌握率', 'mastery_percent') +
          card('完成率', 'completion_percent') +
          (chips ? '<div class="row wrap"><small>课程标签</small>' + chips + '</div>' : '') +
          '<h3>一级知识点</h3><input aria-label="搜索一级知识点" type="search" id="wk-graph-query" placeholder="按名称筛选">' +
          '<div class="wk-points" id="wk-graph-points"></div>',
      )
      const search = sheet.querySelector('#wk-graph-query')
      search.oninput = () => {
        const query = search.value.trim().toLowerCase()
        sheet.querySelector('#wk-graph-points').innerHTML =
          data.items
            .map((p, i) =>
              p.name.toLowerCase().includes(query)
                ? '<div class="row"><small>' +
                  String(i + 1).padStart(2, '0') +
                  '</small><strong>' +
                  esc(p.name) +
                  '</strong></div>'
                : '',
            )
            .join('') || empty('没有匹配的一级知识点')
      }
      search.oninput()
    } catch (e) {
      if (isCurrent(n, owner)) modal('课程图谱', backCourse(c) + hint(e.message, 'error'))
    }
  }
  async function aiPractice(c, activityId = '') {
    const owner = currentId()
    const n = modal('AI 实践', busy())
    try {
      const data = await call('ai_practice', { course: c.key, activity_id: activityId }, owner)
      if (!isCurrent(n, owner)) return
      if (!activityId) {
        const rows = data.items
          .map((entry, i) =>
            line(
              'work',
              entry.title,
              [entry.mode, entry.status, entry.end_time ? '截止 ' + entry.end_time : '']
                .filter(Boolean)
                .join(' · '),
              () => aiPractice(c, entry.activity_id),
              i,
            ),
          )
          .join('')
        modal(
          'AI 实践',
          backCourse(c) + '<div class="list">' + (rows || empty('平台未列出 AI 实践活动')) + '</div>',
        )
        return
      }
      const r = data.record
      const record = r
        ? '<section class="wk-material"><h3>我的作答</h3>' +
          pair('已作答次数', r.answer_count ?? (r.attempted ? '有作答记录' : '未显示')) +
          pair('剩余次数', r.remaining ?? '未显示') +
          pair('平台分数', r.score == null ? '未公布' : r.score + ' 分') +
          pair('分数要求', r.threshold == null ? '未公布' : r.threshold + ' 分') +
          (r.meets_score == null
            ? ''
            : pill(r.meets_score ? '已达到分数要求' : '未达到分数要求', r.meets_score ? 'good' : 'neutral')) +
          '</section>' +
          pair('接受的文件格式', r.extensions.join('、')) +
          (r.attempts.length
            ? '<details><summary>逐次成绩</summary>' +
              r.attempts.map((t) => pair('记录 ' + t.number, score(t.score))).join('') +
              '</details>'
            : '')
        : ''
      const start =
        data.can_open && available('prepare_window')
          ? btn('核对官方实践入口', () => ctx.courseWindow(c, activityId), 'btn', 'study')
          : ''
      modal(
        data.title,
        btn('AI 实践', () => aiPractice(c), 'text', 'back') +
          '<div class="row wrap">' +
          pill(data.mode) +
          pill(data.status, 'neutral') +
          '</div>' +
          pair('开始时间', data.start_time) +
          pair('截止时间', data.end_time) +
          record +
          (data.reason ? hint(data.reason) : '') +
          hint('请在官方实践页面完成练习。是否通过以平台最终记录为准。', 'info') +
          '<footer class="wk-actions">' +
          btn('刷新记录', () => aiPractice(c, activityId), 'btn-outline', 'sync') +
          start +
          '</footer>',
      )
    } catch (e) {
      if (isCurrent(n, owner)) modal('AI 实践', backCourse(c) + hint(e.message, 'error'))
    }
  }
  return { showWork, openQuestions, courseSection, studyPlans, courseGraph, aiPractice }
}
