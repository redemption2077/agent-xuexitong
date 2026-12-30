// The GUI and the tools use the exact same revision-bound action protocol.
export function createExamUI({
  call,
  saveReview,
  currentId,
  stage,
  pick,
  available,
  state,
  go,
  modal,
  close,
  esc,
  btn,
  item,
  badge,
  pill,
  hint,
  busy,
  empty,
  panel,
  pretty,
  toast,
}) {
  const nav = { next: '下一题', previous: '上一题', overview: '整卷预览', back: '返回单题' }
  const title = {
    single: '单选题',
    multiple: '多选题',
    judge: '判断题',
    text: '简答题',
    blanks: '填空题',
    compound: '材料与小题',
    unsupported: '需本人处理',
  }
  const phase = {
    answering: '作答中',
    needs_user: '等待本人操作',
    instructions: '考试说明',
    closed: '考试已结束',
    submitted: '已交卷',
  }
  const actions = {
    exam_open: '确认进入',
    exam_review_open: '确认回看',
    exam_review_details: '确认查看详情',
    exam_image_upload: '确认上传图片',
    exam_start: '确认开考',
    exam_page: '确认切页',
    exam_save: '确认暂存',
    exam_submit: '确认交卷',
  }
  // Empty selects the list, null asks the server to locate the single
  // current window. A concrete ID is required for subsequent reloads.
  let current = '',
    dirty = false,
    owner = ''
  const subject = (p) => ({ window_id: p.window_id, revision: p.revision })
  const formatTime = (s) => s?.replace('T', ' ').slice(0, 16) || '时间未公布'
  const markLabel = (m) =>
    m.position ? `第 ${m.position.section} 部分第 ${m.position.ordinal} 题` : `第 ${m.number} 题`
  const markHTML = (rows) =>
    `<div class="exam-marks">${rows.map((m) => `<span class="${m.answered ? 'answered' : ''}" aria-label="${esc(markLabel(m))}${m.answered ? '已答' : '未答'}">${m.position ? m.position.section + '.' + m.position.ordinal : m.number}</span>`).join('')}</div>`
  const markSummary = (p) =>
    p.complete_sheet === false
      ? '答题卡不完整，尚不能确认是否答完'
      : p.missing?.length
        ? p.sheet?.some((m) => m.position)
          ? `未答 · ${p.sheet
              .filter((m) => !m.answered)
              .map((m) => m.position.section + '.' + m.position.ordinal)
              .join('、')}`
          : `未答题号 · ${p.missing.join('、')}`
        : '答题卡显示所有题目均已作答'
  function receipt(data) {
    const success = data.state === 'verified'
    modal(
      success ? '交卷已核实' : '请核对交卷结果',
      pill(success ? '已交卷' : '待核实', success ? 'good' : 'warn') +
        `<h3 class="details">${esc(data.record?.name || data.target)}</h3><p>${esc(data.message)}</p>` +
        (data.record
          ? `<small>平台记录 · ${esc(data.record.answer)}　${esc(data.record.status)}</small>`
          : '') +
        btn('返回考试列表', () => {
          current = ''
          return go('exam')
        }),
    )
  }
  async function preview(tool, args) {
    const seq = state.seq
    const data = await call(tool, args)
    if (seq !== state.seq) return
    const p = data.preview
    const final = data.action === 'exam_submit'
    const body =
      `<h3 class="details">${esc(data.target)}</h3><small>账号 · ${esc(data.account)}　预览有效期 ${data.valid_seconds} 秒</small>` +
      (p.notice ? hint(p.notice, final ? '' : 'info') : '') +
      (p.direction ? `<p>${esc(nav[p.direction])}</p>` : '') +
      (p.exam?.start ? `<p>${esc(formatTime(p.exam.start))} 至 ${esc(formatTime(p.exam.end))}</p>` : '') +
      (p.photo
        ? `<section class="stack"><h3 class="details">题号 ${esc(p.question.id)} · ${esc(p.question.stem)}</h3>
        <strong class="details">${esc(p.photo.name)}</strong><small>${p.photo.width} × ${p.photo.height} · ${Math.ceil(p.photo.bytes / 1024)} KiB</small></section>`
        : '') +
      (p.questions || [])
        .map((q) => {
          const a = p.answers[q.id]
          const v = Array.isArray(a) ? a : [a]
          const choice = v.map((x) => q.options.find((o) => o.label === x)).filter(Boolean)
          const answer = choice.length ? choice.map((o) => o.text).join('、') : v.join(' / ')
          return `<section class="stack tight"><small>题号 ${esc(q.id)} · ${esc(title[q.kind])}</small><p class="details">${esc(q.stem)}</p><strong class="details">${esc(answer)}</strong></section>`
        })
        .join('') +
      (final
        ? `<p>共 ${p.total} 题　已答 ${p.total - p.missing.length} 题</p>${markHTML(p.sheet)}${hint(markSummary(p), p.missing.length ? '' : 'info')}`
        : '') +
      `<details><summary>完整预览</summary>${pretty(p)}</details>`
    const confirm = async () => {
      const version = modal('正在执行', busy('请勿重复操作…'))
      try {
        const result = await call('confirm', { ticket: data.ticket, target: data.target })
        if (version !== state.dialog) return
        if (final) {
          dirty = false
          return receipt(result)
        }
        current = result.window_id || p.window_id || current
        dirty = false
        await go('exam')
        toast(result.message || '已更新考试页面')
      } catch (e) {
        if (version !== state.dialog) return
        if (final && e.data?.state === 'uncertain') return receipt(e.data)
        const missing = e.data?.unverified_ids
        const details = missing?.length
          ? '<p class="details">尚未核实的题号 · ' + esc(missing.join('、')) + '</p>'
          : ''
        modal(
          '操作未完成',
          hint(e.message, 'error') + details + btn('核对当前页面', () => go('exam'), 'btn-outline'),
        )
      }
    }
    modal(
      actions[data.action] || '核对操作',
      body +
        `<footer>${btn(
          '放弃',
          async () => {
            await call('cancel', { ticket: data.ticket })
            close()
          },
          'btn-outline',
        )}${btn(actions[data.action], confirm, final ? 'btn danger' : 'btn')}</footer>`,
    )
  }
  async function resultDetails(r) {
    const id = currentId()
    const n = modal('考试记录', busy('正在核对本人交卷状态…'))
    const record = await call('exam_result', { exam_key: r.exam_key, query: r.name })
    if (n !== state.dialog || id !== currentId()) return
    const states = { pending: '等待教师批阅', unreleased: '暂未公布成绩', unconfirmed: '暂未确认交卷' }
    modal(
      record.name,
      `<div class="stack"><div class="row wrap">${pill(record.answer || record.status, record.submitted ? 'good' : 'neutral')}${pill(record.status, 'neutral')}</div>
        <h2 class="details">${esc(record.score ?? states[record.state] ?? '暂未公布成绩')}</h2>
        ${record.grading === 'pending' && record.score != null ? hint('仍待批阅，当前分数可能仅覆盖部分题目。', 'info') : ''}
        <small>${esc(formatTime(r.start))} 至 ${esc(formatTime(r.end))}</small>
        ${record.submitted && !record.can_review ? hint('当前考试列表没有可核对的试卷回看入口。分数与试卷可分别开放。', 'info') : ''}
        ${reviewButton(record)}</div>`,
    )
  }
  function reviewButton(r) {
    return r.can_review && available('prepare_exam_review')
      ? btn(
          '预览回看试卷',
          () => preview('prepare_exam_review', { exam_key: r.exam_key, query: r.name }),
          'btn',
          'doc',
        )
      : ''
  }
  function pictures(p, q, slot) {
    if (!available('exam_image')) return ''
    return (q.images || [])
      .filter((im) => im.slot === slot)
      .map((im) =>
        btn(
          im.name || '题图',
          async (b) => {
            const account = currentId()
            const file = await call('exam_image', { ...subject(p), ref: im.ref })
            if (!b.isConnected || account !== currentId() || current !== p.window_id) return
            const image = document.createElement('img')
            image.className = 'cl-image'
            image.alt = im.name || '题图'
            image.src = 'data:image/png;base64,' + file.base64
            b.replaceWith(image)
          },
          'text',
          'down',
        ),
      )
      .join('')
  }
  async function photo(p, q) {
    check(p)
    const account = currentId()
    let n = modal('添加作答图片', busy())
    const availableFiles = await call('inbox')
    if (n !== state.dialog || account !== currentId()) return
    const isCurrent = () => n === state.dialog && p.window_id === current && account === currentId()
    const select = (file) => {
      if (!isCurrent()) return
      check(p)
      return preview('prepare_exam_image', { ...subject(p), question_id: q.id, file })
    }
    const images = availableFiles.files.filter((f) =>
      q.upload.includes(/\.png$/i.test(f.name) ? 'image/png' : /\.jpe?g$/i.test(f.name) ? 'image/jpeg' : ''),
    )
    const items = images
      .map((f) =>
        item(
          `<div class="grow"><strong class="details">${esc(f.name)}</strong><small>${Math.ceil(f.bytes / 1024)} KiB</small></div>`,
          () => select(f.name),
        ),
      )
      .join('')
    const open = () =>
      pick(async (f) => {
        if (!isCurrent()) return
        const staged = await stage(f)
        if (isCurrent()) await select(staged.name)
      }, 'photo')
    n = modal(
      '添加作答图片',
      `<strong class="details">题号 ${esc(q.id)} · ${esc(q.stem)}</strong>
        ${hint('选择一张本人图片。先存入本机待交目录，确认后才会交给官方页面。支持 ' + q.upload.map((m) => m.split('/')[1].toUpperCase()).join('、') + '，源文件最多 12 MiB。图片会校正方向、去除元数据，长边最多 4096 像素，重新编码后不超过 5 MiB。', 'info')}
        <div class="list">${items || empty('待交目录没有可用图片')}</div>
        <footer>${btn('从设备选择图片', open, 'btn', 'upload')}</footer>`,
    )
  }
  function releasedQuestion(p, q) {
    const f = q.feedback || {}
    const collect =
      q.review_material && saveReview && available('review_add')
        ? btn('加入本机错题本', () => saveReview(q.review_material), 'text', 'review')
        : ''
    const row = (label, name) => {
      const ims = pictures(p, q, name)
      return f[name] || ims
        ? `<section class="stack tight"><small>${label}</small><div class="details">${esc(f[name])}</div>${ims}</section>`
        : ''
    }
    const choices = q.options
      .map(
        (o) => `<div class="details">${esc(o.text || o.label)}${pictures(p, q, 'option:' + o.label)}</div>`,
      )
      .join('')
    const children = (q.children || []).map((child) => releasedQuestion(p, child)).join('')
    return `<section class="exam-question stack"><div class="row between wrap"><small>${esc(title[q.kind] || '题目')} · 题号 ${esc(q.id)}</small>
      ${f.score ? pill(f.score, 'neutral') : ''}</div><h3 class="details">${esc(q.stem)}</h3>${pictures(p, q, 'stem')}${choices}
      ${row('我的作答', 'mine')}${row('参考答案', 'reference')}${row('答案解析', 'analysis')}${row('教师评语', 'comment')}${collect}${children}</section>`
  }
  function review(p) {
    const r = p.report || {}
    const headline =
      r.final_score != null
        ? '最终成绩 · ' + r.final_score + ' 分'
        : r.score || (r.grading === 'pending' ? '待批阅' : '本页暂未显示总成绩')
    const detail =
      r.can_review && available('prepare_exam_review')
        ? btn(
            '预览试卷详情',
            () => preview('prepare_exam_review', { exam_key: p.exam_key, query: p.name, ...subject(p) }),
            'btn',
            'doc',
          )
        : ''
    const result = available('exam_result')
      ? btn('核对成绩', () => resultDetails(p), 'btn-outline', 'sync')
      : ''
    return panel(
      '批阅记录',
      `<div class="stack">
      <h3 class="details">${esc(headline)}</h3>
      ${r.attempt_score != null ? '<p>本次成绩 · ' + esc(r.attempt_score) + ' 分</p>' : ''}
      ${r.retakes_used != null && r.retakes_allowed != null ? '<p>已重考 ' + esc(r.retakes_used) + ' 次 · 允许重考 ' + esc(r.retakes_allowed) + ' 次</p>' : ''}
      ${r.objective_score ? `<p>本次客观题成绩 · ${esc(r.objective_score)} 分</p>` : ''}
      ${r.submitted_at ? `<p>提交时间 · ${esc(r.submitted_at)}</p>` : ''}
      ${r.duration_minutes != null ? `<p>考试用时 · ${esc(r.duration_minutes)} 分钟</p>` : ''}
      ${r.submission_method ? `<p>提交方式 · ${esc(r.submission_method)}</p>` : ''}${r.comment ? `<p class="details">${esc(r.comment)}</p>` : ''}
      <div class="row wrap">${detail}${result}</div>
      ${
        p.questions.length
          ? hint('仅展示当前页面已公布的内容。未显示的答案、解析和分项得分不作推断。', 'info') +
            p.questions.map((q) => releasedQuestion(p, q)).join('')
          : empty('当前页面没有显示试题。')
      }</div>`,
      p.questions.length ? pill('可见 ' + p.questions.length + ' 题', 'neutral') : '',
    )
  }
  function details(r) {
    const openAllowed =
      r.can_open !== false &&
      available('prepare_exam_open') &&
      !/未开始|已结束|已交卷|已提交|已完成|已批阅|待批阅|已截止/.test(r.status + ' ' + r.answer)
    modal(
      r.name,
      `<div class="row wrap">${pill(r.status)}${pill(r.answer || '未公布', 'neutral')}</div>
      <p>${esc(formatTime(r.start))} 至 ${esc(formatTime(r.end))}</p>
      ${r.course_key ? `<p>课程与班级 · ${esc(r.course_key)}</p>` : ''}
      <p>时长 · ${esc(r.durationMin)}　方式 · ${esc(r.mode)}　成绩 · ${esc(r.score || '未公布')}</p>
      <div class="row wrap">${available('exam_result') ? btn('核对成绩', () => resultDetails(r), 'btn-outline', 'sync') : ''}${reviewButton(r)}
      ${openAllowed ? btn('预览进入考试', () => preview('prepare_exam_open', { exam_key: r.exam_key, query: r.name }), 'btn', 'doc') : ''}</div>`,
    )
  }
  async function exams() {
    const result = await call('exams')
    const rows = result.items
    const content = rows
      .map((r, i) =>
        item(
          badge('doc', i) +
            `<div class="grow"><h3 class="details">${esc(r.name)}</h3><small>${esc(formatTime(r.start))} · ${esc(r.durationMin)} 分钟</small></div>` +
            pill(r.answer || r.status, /已交卷|已提交/.test(r.answer) ? 'good' : 'neutral'),
          () => details(r),
        ),
      )
      .join('')
    return panel(
      '我的考试',
      `<div class="list">${content || empty(result.complete === false || result.unparsed ? '未能完整解析列表' : '暂无考试安排')}</div>` +
        (result.unparsed ? hint('有 ' + result.unparsed + ' 条记录未能识别。') : '') +
        (result.more_pages ? hint('官方列表还有分页，当前仅显示已读取的考试。') : ''),
      available('exam_paper')
        ? btn(
            '继续当前考试',
            () => {
              current = null
              return go('exam')
            },
            'text',
            'next',
          )
        : '',
    )
  }
  function fields(q, i, p) {
    if (q.kind === 'compound') {
      return `<section class="exam-question stack"><small>材料 · 题号 ${esc(q.id)}</small><h3 class="details">${esc(q.stem)}</h3>${pictures(p, q, 'stem')}${q.children.map((child, j) => fields(child, i + '.' + j, p)).join('')}</section>`
    }
    const picked = Array.isArray(q.answer) ? q.answer : [q.answer]
    let control = ''
    if (q.answer_media)
      control = hint('本题已有图片或其他附件，请在官方窗口核对。为保护原内容，已停用覆盖编辑。', 'info')
    else if (q.single_view_required) {
      const answer = picked.filter(Boolean).map(esc).join(' / ')
      control =
        (answer ? `<p class="details">${answer}</p>` : '') +
        hint('请返回单题模式编辑本题。填写后切换题目，再读回核对。', 'info')
    } else if (['single', 'multiple', 'judge'].includes(q.kind)) {
      control = q.options
        .map(
          (o) => `<label class="exam-option">
          <input type="${q.kind === 'multiple' ? 'checkbox' : 'radio'}" name="answer-${i}" value="${esc(o.label)}" ${picked.includes(o.label) ? 'checked' : ''}>
          ${q.kind !== 'judge' ? `<b>${esc(o.label)}</b>` : ''}<span class="details">${esc(o.text)}</span></label>${pictures(p, q, 'option:' + o.label)}`,
        )
        .join('')
    } else if (q.kind === 'blanks') {
      control = Array.from(
        { length: q.blanks },
        (_, j) =>
          `<label>第 ${j + 1} 空<input type="text" value="${esc(picked[j] || '')}" autocomplete="off"></label>`,
      ).join('')
    } else if (q.kind === 'text') {
      control = `<textarea aria-label="题号 ${esc(q.id)} 的答案" placeholder="在这里作答" maxlength="16000">${esc(q.answer || '')}</textarea>`
    } else control = hint('本题控件需要在官方窗口中操作。')
    const mark = p.sheet?.find((m) => m.position?.question_id === q.id)
    const prefix = mark ? esc(markLabel(mark)) + ' · ' : ''
    return `<fieldset class="exam-question stack" data-question="${i}"><legend>${prefix}${esc(title[q.kind])} · 题号 ${esc(q.id)}</legend><h3 class="details">${esc(q.stem)}</h3>
      ${pictures(p, q, 'stem')}${q.has_media && !q.images?.length ? hint('本题含图片或音视频，请核对官方窗口中的完整题目。') : ''}${control}
      ${!q.answer_media && q.upload?.length && available('prepare_exam_image') ? btn('添加作答图片', () => photo(p, q), 'btn-outline', 'upload') : ''}</fieldset>`
  }
  function changes(p) {
    const answers = {}
    function visit(q, i) {
      if (q.kind === 'compound') return q.children.forEach((child, j) => visit(child, i + '.' + j))
      if (q.answer_media || q.single_view_required) return
      const box = document.querySelector('[data-question="' + i + '"]')
      if (!box || q.kind === 'unsupported') return
      const selected = [...box.querySelectorAll('input:checked')].map((x) => x.value)
      let answer = q.kind === 'multiple' ? selected.sort() : selected[0]
      if (q.kind === 'blanks') answer = [...box.querySelectorAll('input')].map((x) => x.value.trim())
      if (q.kind === 'text') answer = box.querySelector('textarea').value.trim()
      if (
        JSON.stringify(answer) === JSON.stringify(q.answer) ||
        (!q.answer && (!answer || (Array.isArray(answer) && !answer.some(Boolean))))
      )
        return
      if (!answer || (Array.isArray(answer) && (!answer.length || !answer.every(Boolean))))
        throw new Error('请补全已修改的题目，或重新读取当前页面。')
      answers[q.id] = answer
    }
    p.questions.forEach(visit)
    return answers
  }
  function save(p) {
    const answers = changes(p)
    if (!Object.keys(answers).length) {
      toast('当前页没有需要暂存的更改')
      return
    }
    return preview('prepare_exam_save', { ...subject(p), answers })
  }
  function check(p) {
    if (Object.keys(changes(p)).length) throw new Error('当前有新答案，请先暂存再继续。')
    dirty = false
  }
  function submit(p) {
    check(p)
    const finish = (allow) => preview('prepare_exam_submit', { ...subject(p), allow_incomplete: allow })
    if (!p.missing.length) return finish(false)
    modal(
      '还有未答题',
      hint(markSummary(p)) +
        `<p>请核对后继续作答。若确实要保留空题，可以单独预览带空题交卷。</p>
        <footer>${btn('保留空题并预览', () => finish(true), 'btn-outline')}${btn('继续作答', close)}</footer>`,
    )
  }
  function render(p) {
    const head = `<div class="row between wrap"><span class="row wrap">${pill(phase[p.phase] || '待核实', p.phase === 'submitted' ? 'good' : '')}<h2 class="details">${esc(p.name)}</h2></span>
      ${p.remaining ? `<small>上次读取剩余时间 · ${esc(p.remaining)}</small>` : ''}</div>`
    const buttons = p.navigation
      .map((direction) =>
        btn(
          nav[direction],
          () => {
            check(p)
            return preview('prepare_exam_page', { ...subject(p), direction })
          },
          'btn-outline',
        ),
      )
      .join('')
    const form = p.phase === 'answering' ? p.questions.map((q, i) => fields(q, i, p)).join('') : ''
    const score = p.complete_sheet
      ? markHTML(p.sheet) + `<small>${esc(markSummary(p))}</small>`
      : hint('本页没有完整答题卡。可切换整卷预览，或在官方窗口查看。', 'info')
    const leave = () => {
      if (!dirty) current = ''
      return go('exam')
    }
    return `<div class="deck"><section class="panel stack">${head}
        ${p.notice ? hint(p.notice, 'info') : ''}
        <div class="row wrap">${btn('考试列表', leave, 'text', 'back')}${btn('重新读取', () => go('exam'), 'text', 'sync')}</div>
        ${p.can_start && available('prepare_exam_start') ? btn('预览开考', () => preview('prepare_exam_start', subject(p))) : ''}</section>
        ${
          p.phase === 'answering'
            ? `<div class="exam-layout"><section class="panel stack"><form class="stack" id="exam-form">${form || empty('请查看官方窗口')}</form>
          <div class="row wrap">${buttons}${available('prepare_exam_save') ? btn('预览暂存', () => save(p), 'btn', 'check') : ''}</div></section>
          ${panel('答题卡', `<div class="stack">${score}${p.can_submit && p.complete_sheet && available('prepare_exam_submit') ? btn('核对交卷', () => submit(p), 'btn-outline', 'work') : ''}</div>`, p.total ? pill('共 ' + p.total + ' 题', 'neutral') : '')}</div>`
            : p.phase === 'submitted'
              ? review(p)
              : ''
        }
      </div>`
  }
  document.addEventListener('input', (e) => {
    if (e.target.closest('#exam-form')) dirty = true
  })
  document.addEventListener('submit', (e) => {
    if (e.target.id === 'exam-form') e.preventDefault()
  })
  const route = async () => {
    if (owner !== currentId()) {
      current = ''
      owner = currentId()
      dirty = false
    }
    if (current === '') return exams()
    const seq = state.seq
    const requested = current
    const account = owner
    const paper = await call('exam_paper', requested ? { window_id: requested } : {}, account)
    if (seq !== state.seq || currentId() !== account || current !== requested) return ''
    if (!paper.window_id || (requested && requested !== paper.window_id))
      throw new Error('考试窗口已经变化，请核对当前窗口。')
    current = paper.window_id
    return render(paper)
  }
  return {
    details,
    route: async () => {
      try {
        return await route()
      } catch (e) {
        return panel(
          '核对考试窗口',
          `<div class="stack">${hint(e.message, 'error')}<div class="row wrap">${btn('重新读取', () => go('exam'), 'btn-outline', 'sync')}${btn(
            '考试列表',
            () => {
              current = ''
              return go('exam')
            },
            'text',
            'back',
          )}</div></div>`,
        )
      }
    },
    guard: (page) => {
      if (state.page !== 'exam' || !dirty) return false
      modal(
        '还有未暂存的修改',
        `<p>离开会丢失本页尚未暂存的更改。</p><footer>${btn(
          '放弃修改',
          () => {
            dirty = false
            if (page === 'exam') current = ''
            return go(page)
          },
          'btn-outline',
        )}${btn('留在本页', close)}</footer>`,
      )
      return true
    },
  }
}
