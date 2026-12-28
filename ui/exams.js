// The GUI and the tools use the exact same revision-bound action protocol.
export function createExamUI({
  call,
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
    exam_start: '确认开考',
    exam_page: '确认切页',
    exam_save: '确认暂存',
    exam_submit: '确认交卷',
  }
  let current = '',
    dirty = false
  const subject = (p) => ({ window_id: p.window_id, revision: p.revision })
  const formatTime = (s) => s?.replace('T', ' ').slice(0, 16) || '时间未公布'
  const markHTML = (rows) =>
    `<div class="exam-marks">${rows.map((m) => `<span class="${m.answered ? 'answered' : ''}" aria-label="第 ${m.number} 题${m.answered ? '已答' : '未答'}">${m.number}</span>`).join('')}</div>`
  const markSummary = (p) =>
    p.missing?.length ? `未答题号 · ${p.missing.join('、')}` : '答题卡显示所有题目均已作答'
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
  function details(r) {
    const openAllowed =
      available('prepare_exam_open') &&
      !/未开始|已结束|已交卷|已提交|已完成|已批阅|待批阅|已截止/.test(r.status + ' ' + r.answer)
    modal(
      r.name,
      `<div class="row wrap">${pill(r.status)}${pill(r.answer || '未公布', 'neutral')}</div>
      <p>${esc(formatTime(r.start))} 至 ${esc(formatTime(r.end))}</p>
      <p>时长 · ${esc(r.durationMin)}　方式 · ${esc(r.mode)}　成绩 · ${esc(r.score || '未公布')}</p>
      ${openAllowed ? btn('预览进入考试', () => preview('prepare_exam_open', { exam_key: r.exam_key }), 'btn', 'doc') : ''}`,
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
      `<div class="list">${content || empty(result.unparsed ? '未能完整解析列表' : '暂无考试安排')}</div>` +
        (result.unparsed ? hint('有 ' + result.unparsed + ' 条记录未能识别。') : ''),
      available('exam_paper')
        ? btn(
            '继续当前考试',
            async () => {
              const p = await call('exam_paper')
              current = p.window_id
              return go('exam')
            },
            'text',
            'next',
          )
        : '',
    )
  }
  function fields(q, i) {
    const picked = Array.isArray(q.answer) ? q.answer : [q.answer]
    let control = ''
    if (['single', 'multiple', 'judge'].includes(q.kind)) {
      control = q.options
        .map(
          (o) => `<label class="exam-option">
          <input type="${q.kind === 'multiple' ? 'checkbox' : 'radio'}" name="answer-${i}" value="${esc(o.label)}" ${picked.includes(o.label) ? 'checked' : ''}>
          ${q.kind !== 'judge' ? `<b>${esc(o.label)}</b>` : ''}<span class="details">${esc(o.text)}</span></label>`,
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
    return `<fieldset class="exam-question stack" data-question="${i}"><legend>${esc(title[q.kind])} · 题号 ${esc(q.id)}</legend><h3 class="details">${esc(q.stem)}</h3>
      ${q.has_media ? hint('本题含图片或音视频，请核对官方窗口中的完整题目。') : ''}${control}</fieldset>`
  }
  function changes(p) {
    const answers = {}
    p.questions.forEach((q, i) => {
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
    })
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
    const form = p.questions.map(fields).join('')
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
    if (!current) return exams()
    const paper = await call('exam_paper', { window_id: current })
    return render(paper)
  }
  return {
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
