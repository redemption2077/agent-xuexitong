// Shared on every host. All permissions, target checks and write data live in Rust.
import { createGroupUI } from './groups.js'
import { createPositionUI } from './map.js'
export function createClassroomUI({
  $,
  act,
  api,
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
  toast,
  courseList,
  icon,
  pick,
  fileHeader,
  follow,
  liveDetail,
  courseWindow,
}) {
  const sections = [
    ['all', '全部'],
    ['attendance', '考勤'],
    ['interaction', '互动'],
    ['practice', '练习'],
    ['groups', '分组'],
  ]
  const icons = {
    2: ['check', 0],
    4: ['clock', 2],
    5: ['message', 3],
    11: ['person', 5],
    14: ['doc', 2],
    23: ['star', 1],
    35: ['book', 3],
    42: ['exam', 1],
    43: ['stats', 2],
    45: ['bell', 5],
    46: ['message', 4],
    68: ['exam', 2],
    54: ['clock', 0],
    74: ['exit', 0],
  }
  const qnames = {
    single: '单选',
    multiple: '多选',
    blanks: '填空',
    judgement: '判断',
    text: '简答',
    vote: '投票',
    unsupported: '其他题型',
  }
  const method = {
    normal: '普通',
    photo: '拍照',
    qr: '扫码',
    location: '位置',
    code: '签到码',
    gesture: '手势',
    unknown: '其他方式',
  }
  const read = {
    2: 'checkin_info',
    54: 'checkin_info',
    74: 'checkin_info',
    4: 'buzz',
    5: 'discussion',
    11: 'pick',
    14: 'poll',
    43: 'poll',
    42: 'class_quiz',
    46: 'class_form',
    68: 'class_form',
    23: 'rating',
    35: 'group_task',
  }
  const args = (a) => ({ course: a.course.key, activity_id: a.id })
  const note = (s) => `<small class="details">${esc(s)}</small>`
  const status = (r) => (r.status_code === 1 ? pill('进行中', 'good') : pill(r.status || '待核实', 'neutral'))
  const action = (title, fn, ic = 'check') => `<div class="cl-action">${btn(title, fn, 'btn', ic)}</div>`
  const showBool = (value, yes, no, fallback = '待核实') =>
    value === true ? yes : value === false ? no : fallback
  const details = (rows) =>
    `<dl class="cl-info">${rows
      .filter(([, v]) => v !== null && v !== undefined && v !== '')
      .map(([k, v]) => `<div><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`)
      .join('')}</dl>`
  const currentTime = (stamp) =>
    new Date(stamp).toLocaleTimeString('zh-CN', {
      hour: '2-digit',
      minute: '2-digit',
      timeZone: 'Asia/Shanghai',
      hour12: false,
    })
  const sameDay = (a, b) => Math.floor((a + 28800000) / 86400000) === Math.floor((b + 28800000) / 86400000)
  let selected = null,
    course = '',
    category = 'all',
    history = false,
    span = 0,
    dirty = false,
    limit = 30,
    locked = false
  let cache = null,
    include = false,
    reply = null,
    staged = null,
    scanSource = null,
    cloud = null,
    deferred = null
  function reset() {
    dirty = false
    include = false
    reply = null
    staged = null
    scanSource = null
    cloud = null
    deferred = null
    positionUI.clear()
  }
  function discard(fn) {
    if (locked) {
      toast('正在核对平台结果，请稍候。')
      return true
    }
    if (!dirty) return false
    modal(
      '保留当前内容？',
      `<p>离开会丢失这次尚未确认的输入。</p><footer>${btn(
        '放弃修改',
        () => {
          reset()
          return fn()
        },
        'btn-outline',
      )}${btn('留在本页', close)}</footer>`,
    )
    return true
  }
  function navigate(fn) {
    if (discard(() => navigate(fn))) return
    reset()
    fn()
    return go('classroom')
  }
  const open = (a) =>
    a.detail_tool === 'ax_live_class' && available('live_class')
      ? liveDetail(args(a))
      : navigate(() => {
          selected = a
        })
  const back = () =>
    navigate(() => {
      selected = null
    })
  function filter(c, all) {
    return navigate(() => {
      course = c
      history = all
      limit = 30
      span = 0
      selected = null
      cache = null
    })
  }
  function listRow(a) {
    const [ic, i] =
      a.type_id === 2
        ? { 2: ['scan', 3], 3: ['grid', 0], 4: ['place', 2], 5: ['agent', 4] }[a.subtype] || ['check', 0]
        : icons[a.type_id] || ['doc', 4]
    const sub = [a.type_name !== a.title ? a.type_name : '', a.course.name].filter(Boolean).join(' · ')
    const date =
      a.end_time && a.status_code === 1
        ? (sameDay(a.ends_at, Date.now()) ? currentTime(a.ends_at) : a.end_time.slice(5)) + ' 截止'
        : (a.time || a.start_time || '').replace(/^\d{4}-/, '')
    return item(
      `${badge(ic, i)}<span class="grow"><strong class="cl-name">${esc(a.title)}</strong><small class="cl-sub">${esc(sub)}</small></span><span class="cl-schedule">${status(a)}<small>${esc(date)}</small></span>${icon('next')}`,
      () => open(a),
      'cl-item',
    )
  }
  function renderList() {
    const records = cache.rows,
      all = records.filter((r) => category === 'all' || r.category === category)
    const count = records.filter((r) => r.status_code === 1).length
    const tabs = sections
      .map(([key, title]) =>
        item(
          esc(title),
          () => {
            category = key
            limit = 30
            return go('classroom')
          },
          'cl-tab' + (category === key ? ' active' : ''),
        ),
      )
      .join('')
    const picker = `<select id="class-course" aria-label="选择课堂的课程"><option value="">本学期课程</option>${cache.courses.map((c) => `<option value="${esc(c.key)}" ${course === c.key ? 'selected' : ''}>${esc(c.name)} · ${esc(c.key)}</option>`).join('')}</select>`
    const errs = cache.errors.length
      ? hint(`有 ${cache.errors.length} 门课暂时无法读取，请刷新或切换到单门课程。`)
      : ''
    const more =
      all.length > limit
        ? btn(
            '展开更多活动',
            () => {
              limit += 30
              return go('classroom')
            },
            'text',
            'add',
          )
        : cache.next != null
          ? btn(
              '读取下一批课程',
              () => {
                span = cache.next
                return go('classroom')
              },
              'btn-outline',
              'add',
            )
          : ''
    const rows =
      all.slice(0, limit).map(listRow).join('') ||
      empty(history ? '当前筛选下没有活动' : '暂时没有进行中的活动')
    const title = history ? '全部时段' : '正在上课'
    return `<div class="deck classroom">
        <section class="cl-filter"><div class="cl-course">${icon('book')}${picker}</div>
        <div class="cl-switch">${btn('进行中', () => filter(course, false), history ? '' : 'active')}${btn('全部时段', () => filter(course, true), history ? 'active' : '')}</div></section>
        ${errs}
        <section class="panel cl-board"><header><div><h2>${title}</h2><p class="quiet">${cache.scanned} 门课程 · ${count} 项进行中</p></div>
        <div class="cl-header-actions">${available('places') ? btn('常用地点', positionUI.manage, 'text', 'place') : ''}${btn('考勤记录', () => attendance(course), 'btn-outline', 'cal')}</div></header>
        <div class="cl-tabs">${tabs}</div>
        <div class="cl-list">${rows}</div>
        ${more ? `<div class="cl-more">${more}</div>` : ''}</section></div>`
  }
  async function list() {
    const seq = state.seq
    if (!cache || span) {
      const courses = await courseList()
      if (seq !== state.seq) return ''
      const data = await call('classroom', { course, ongoing: !history, offset: span, limit: 20 })
      if (seq !== state.seq) return ''
      const rows = span ? [...cache.rows, ...data.items] : data.items
      cache = {
        courses,
        rows,
        errors: span ? [...cache.errors, ...data.errors] : data.errors,
        next: data.next_offset,
        scanned: Math.min(span + 20, data.total_courses),
      }
      span = 0
    }
    // The delegated listener is installed once, even if the list changes mid-frame.
    return renderList()
  }
  async function attendance(key) {
    const n = modal('考勤记录', busy())
    const courses = await courseList()
    if (n !== state.dialog) return
    if (!key)
      return modal(
        '选择课程',
        courses
          .map((c) =>
            item(`<div class="grow"><h3>${esc(c.name)}</h3>${note(c.key)}</div>${icon('next')}`, () =>
              attendance(c.key),
            ),
          )
          .join('') || empty('暂无课程'),
      )
    const info = await call('attendance', { course: key })
    if (n !== state.dialog) return
    const c = courses.find((c) => c.key === key) || { key, name: key }
    const tags = Object.entries(info.counts || {})
      .map(([k, v]) => pill(`${k} ${v}`, k === '已签到' ? 'good' : 'neutral'))
      .join('')
    modal(
      '考勤记录',
      `<div class="row wrap between"><strong>${esc(c.name)}</strong>${btn('切换课程', () => attendance(''), 'text', 'sync')}</div>
    <div class="row wrap">${tags}</div>${info.complete ? '' : hint('未能确认记录是否齐全。')}
    <div class="cl-list">${info.items.map((r) => item(`<span class="grow"><strong>${esc(r.title || '考勤记录')}</strong>${note(r.submitted_at || r.started || '时间未公布')}</span>${pill(r.status, r.participated ? 'good' : 'neutral')}${icon('next')}`, () => open({ course: c, id: r.activity_id, title: r.title, type_id: r.type_id === 74 ? 74 : 2, type_name: r.type_id === 74 ? '签退' : '签到' }), 'cl-item')).join('') || empty('暂无考勤记录')}</div>`,
    )
  }
  function aside(a, d) {
    const now = Date.now()
    const ends = a.ends_at || d.ends_at || d.ends
    const left = typeof ends === 'number' && ends > now ? (ends - now) / 60000 : null
    const here = a.type_id === 35 ? '' : d.record?.status || showBool(d.participated, '已参与', '未参与', '')
    const expired = typeof ends === 'number' && d.status_code === 1 && ends <= now
    return `<div class="deck cl-side">${panel(
      '本次活动',
      `${details([
        ['课程', a.course.name],
        ['类型', a.type_name],
        ['开始', a.start_time || (d.starts && typeof d.starts === 'string' && d.starts) || ''],
        ['截止', a.end_time || (typeof d.ends === 'string' && d.ends) || ''],
        ['参与', a.attend_num != null ? String(a.attend_num) + ' 人' : ''],
        ['本人', here],
      ])}
    ${left && left <= 60 && a.status_code === 1 ? hint(`约剩 ${Math.ceil(left)} 分钟，以课堂实际时间为准。`, 'info') : ''}
    ${expired ? hint('已到显示的截止时间，请重新核对。') : ''}
    <div class="cl-aside-btn">${btn('刷新状态', () => go('classroom'), 'btn-outline', 'sync')}
    ${a.category === 'attendance' || d.mode ? btn('我的考勤', () => attendance(a.course.key), 'text', 'cal') : ''}</div>`,
      status(d.status ? d : a),
    )}
    ${available('prepare_window') && !state.info.demo && !(a.type_id === 35 && d.can_open) ? btn('打开官方课程窗口', () => courseWindow(a.course, a.id), 'text', 'next') : ''}</div>`
  }
  function detailBox(a, d, body) {
    return `<div class="deck classroom"><div class="row between wrap">${btn('课堂活动', back, 'text', 'back')}${note(a.course.name + ' · ' + a.course.key)}</div><div class="cl-layout">
    <div class="deck"><section class="panel cl-detail"><header><div class="row">${badge(...(icons[a.type_id] || ['doc', 0]))}<div class="grow"><small>${esc(a.type_name)}</small><h2>${esc(a.title)}</h2></div></div></header>
    <div class="stack cl-form">${body}</div></section></div>${aside(a, d)}</div></div>`
  }
  function review(data) {
    const p = data.preview
    if (p.form)
      return `${privacy(p.form)}<div class="cl-review">${p.form.questions
        .map((q, i) => {
          const values = p.answers[q.id] || []
          const v = values.map((x) => {
            const opt = q.options.find((o) => o.value === x)
            return opt ? opt.value + ' · ' + opt.content : x
          })
          return `<div><small>${i + 1}. ${esc(q.title || qnames[q.kind])}</small><p class="details">${esc(v.join('、') || '选答题未填')}</p></div>`
        })
        .join('')}</div>`
    if (data.action === 'discussion')
      return `${hint(p.visibility, 'info')}${p.reply_to ? `<blockquote>${esc(p.reply_to.content)}</blockquote>` : ''}<p class="details">${esc(p.message)}</p>`
    if (data.action === 'rating')
      return (
        privacy(p.activity) +
        details([
          ...p.activity.rubric.items.map((r, i) => [r.title, `${p.scores[i]} / ${r.max}`]),
          ['总分', p.total],
          ['评语', p.comment],
        ])
      )
    if (data.action === 'checkin')
      return `${details([
        ['方式', method[p.mode]],
        ['输入', p.code_length ? String(p.code_length) + ' 位，已隐藏' : ''],
        ['本人照片', p.photo?.name || p.photo],
        ['二维码', p.qr_scanned ? '已匹配' : ''],
        ['位置来源', p.location_source],
        ['核对坐标', p.location && positionUI.summary(p.location)],
      ])}${p.upload ? hint(p.upload) : ''}${p.qr_notice ? hint(p.qr_notice, 'info') : ''}`
    return `<p class="details">${esc(p.effect || p.message || '')}</p>`
  }
  async function preview(tool, input, label) {
    const seq = state.seq,
      epoch = state.dialog
    const submitted = () => seq === state.seq && epoch === state.dialog
    const p = await call('prepare_' + tool, input)
    if (!submitted()) {
      await call('cancel', { ticket: p.ticket })
      return
    }
    let used = false
    const cancel = async () => {
      if (used) return
      used = true
      await call('cancel', { ticket: p.ticket })
    }
    const confirm = async () => {
      if (used) return
      used = true
      locked = true
      const n = modal('正在提交', busy('正在核对活动和本人记录…'))
      try {
        const result = await call('confirm', { ticket: p.ticket, target: p.target })
        dirty = false
        cache = null
        if (state.seq !== seq) return
        const verified = result.state === 'verified'
        const done = verified ? '已核实' : result.state === 'opened' ? '已打开' : '待核实'
        if (state.dialog !== n) {
          toast(done + ' · ' + result.message)
          return
        }
        modal(
          label + ' · ' + done,
          `<h3 class="details">${esc(p.target)}</h3><p class="details">${esc(result.message)}</p>
           ${result.record?.status ? pill(result.record.status, 'good') : ''}<footer>${btn('回到课堂', back, 'btn-outline')}${btn('查看最新记录', () => go('classroom'))}</footer>`,
        )
      } catch (e) {
        if (e.code === 'UNCERTAIN') {
          dirty = false
          cache = null
        }
        if (state.seq !== seq || state.dialog !== n) {
          toast(e.message)
          return
        }
        modal(
          e.code === 'STALE' ? '请重新核对' : e.code === 'REJECTED' ? '平台拒绝了操作' : '尚未核实',
          `${hint(e.message, 'error')}${e.code === 'UNCERTAIN' ? note('请先查看本人最新记录，勿重新提交。') : ''}<footer>${btn('关闭', close, 'btn-outline')}${btn('查看最新记录', () => go('classroom'))}</footer>`,
        )
      } finally {
        locked = false
      }
    }
    const n = modal(
      '核对' + label,
      `<strong class="details">${esc(p.target)}</strong>${note('当前账号 · ' + (p.account_name && p.account_name !== p.account ? p.account_name + ' / ' : '') + p.account + '　有效期 ' + p.valid_seconds + ' 秒')}${review(p)}
      <footer>${btn(
        '返回修改',
        async () => {
          close()
          await cancel()
        },
        'btn-outline',
      )}${btn('确认' + label, confirm)}</footer>`,
    )
    const el = $('#sheet')
    const onClose = () => {
      if (!used && state.dialog !== n) cancel().catch(() => {})
    }
    el.addEventListener('close', onClose, { once: true })
  }

  function media(q, entry) {
    return (entry.images || [])
      .map((v) =>
        v.downloadable
          ? btn(
              v.name || '查看题图',
              async (b) => {
                const key = selected
                const result = await call('classroom_image', {
                  ...args(key),
                  revision: q.revision,
                  ref: v.ref,
                  form: ['feedback', 'interactive_practice', 'questionnaire'].includes(q.kind),
                })
                if (!b.isConnected || selected !== key) return
                const img = document.createElement('img')
                img.className = 'cl-image'
                img.alt = v.name || '题图'
                img.src = 'data:image/png;base64,' + result.base64
                b.replaceWith(img)
              },
              'text',
              'down',
            )
          : note('此图需在官方课堂页面查看'),
      )
      .join('')
  }
  function privacy(d) {
    if (d.kind === 'class_quiz') return ''
    const text = {
      anonymous: '平台标记匿名，仍使用本人账号提交。',
      named: '平台标记为实名。',
      unknown: '平台未注明是否匿名。',
    }[d.anonymity]
    return text ? note(text) : ''
  }
  function quiz(a, d) {
    const isQuiz = d.kind === 'class_quiz'
    const form = ['feedback', 'interactive_practice', 'questionnaire'].includes(d.kind)
    const tool = form ? 'class_form' : isQuiz ? 'class_quiz' : 'poll'
    const label = {
      feedback: '提交课堂反馈',
      interactive_practice: '提交互动练习',
      questionnaire: '提交问卷',
      class_quiz: '提交练习',
      survey: '提交问卷',
      poll: '投票',
    }[d.kind]
    const pages = form ? [...new Set(d.questions.map((q) => q.page))] : []
    const jump = (i) => {
      const target = $('[data-q="' + i + '"]')
      target?.scrollIntoView({ block: 'center' })
      target?.querySelector('input:not(:disabled),textarea:not(:disabled)')?.focus({ preventScroll: true })
    }
    const writable = d.writable && available('prepare_' + tool)
    const editable = writable ? '' : 'disabled'
    const choose = (q, i) => {
      const mine = q.my_answer || []
      const body =
        q.kind === 'text'
          ? `<textarea aria-label="第 ${i + 1} 题回答" maxlength="3000" placeholder="写下你的回答" ${editable}>${esc(mine[0])}</textarea>`
          : q.kind === 'blanks'
            ? q.blanks
                .map(
                  (_, j) =>
                    `<input aria-label="第 ${i + 1} 题第 ${j + 1} 空" type="text" maxlength="3000" value="${esc(mine[j])}" placeholder="第 ${j + 1} 空" autocomplete="off" ${editable}>`,
                )
                .join('')
            : q.options
                .map(
                  (o) =>
                    `<div class="cl-opt"><label><input name="answer-${i}" value="${esc(o.value)}" ${mine.includes(o.value) ? 'checked' : ''} type="${q.kind === 'multiple' ? 'checkbox' : 'radio'}" ${editable}><span>${esc(o.value)}</span><span>${esc(o.content)}</span></label>${media(d, o)}</div>`,
                )
                .join('')
      const heading =
        pages.length > 1 && d.questions[i - 1]?.page !== q.page
          ? '<h3 class="cl-form-page">第 ' + (pages.indexOf(q.page) + 1) + ' 页</h3>'
          : ''
      return `${heading}<fieldset class="cl-question" data-q="${i}"><legend><b>${i + 1}</b> ${q.scale ? '量表 · 单选' : esc(qnames[q.kind])} ${!q.required ? ' · 选答' : ''}${q.kind === 'multiple' && q.min_choices > 0 && q.max_choices > 0 ? ' · 选 ' + q.min_choices + (q.max_choices === q.min_choices ? '' : ' 至 ' + q.max_choices) + ' 项' : ''}</legend>
            <h3 class="details">${esc(q.title || a.title)}</h3>${media(d, q)}${q.unrendered_media ? hint('题目还包含未显示的媒体，请核对原题。') : ''}
            ${q.supported ? (q.scale ? '<div class="cl-scale">' + body + '</div>' : body) : hint('此题需要在官方课堂页面完成。')}</fieldset>`
    }
    const collect = (checkOnly) => {
      const answers = {}
      for (const [i, q] of d.questions.entries()) {
        const el = $('[data-q="' + i + '"]')
        if (!q.supported) continue
        const values = Array.from(el.querySelectorAll('input:checked,input[type=text],textarea')).map(
          (e) => e.value,
        )
        if (!values.some((v) => v.trim()) && (!q.required || checkOnly)) continue
        if (!checkOnly && (!values.length || values.some((v) => !v.trim()))) {
          jump(i)
          throw new Error(`请完成第 ${i + 1} 题。`)
        }
        if (
          !checkOnly &&
          q.kind === 'multiple' &&
          (values.length < q.min_choices || values.length > q.max_choices)
        ) {
          jump(i)
          throw new Error(`第 ${i + 1} 题的选项数量不符合要求。`)
        }
        answers[q.id] = ['multiple', 'blanks'].includes(q.kind) ? values : values[0]
      }
      return { ...args(a), revision: d.revision, answers }
    }
    const check = async () => {
      const epoch = state.dialog
      const result = await call('check_class_answers', { ...collect(true), form })
      if (selected !== a || state.dialog !== epoch || state.page !== 'classroom') return
      const links = result.issues
        .map((v) =>
          v.number
            ? btn(
                '第 ' + v.number + ' 题 · ' + v.message,
                () => {
                  close()
                  jump(v.number - 1)
                },
                'btn-outline',
              )
            : hint(v.message),
        )
        .join('')
      modal(
        '检查填写',
        note('已填写 ' + result.answered + ' / ' + result.checked + ' 题。只核对格式，不评分、不保存。') +
          (result.ready
            ? pill('填写完整，可核对提交', 'good')
            : links || hint('请至少填写一题，并核对活动状态。')) +
          btn('返回答卷', close, 'subtle'),
      )
    }
    const nav =
      pages.length > 1
        ? '<div class="row wrap">' +
          pages
            .map((p, i) =>
              btn(
                '第 ' + (i + 1) + ' 页',
                () => jump(d.questions.findIndex((q) => q.page === p)),
                'btn-outline',
              ),
            )
            .join('') +
          '</div>'
        : ''
    const prepare = () => preview(tool, collect(false), label)
    return `<div class="row wrap between">${pill(d.questions_hidden ? '平台未回显原题' : '共 ' + d.questions.length + ' 题')}${privacy(d)}</div>
       ${d.description ? '<p class="details">' + esc(d.description) + '</p>' : ''}${d.block_message ? hint(d.block_message) : ''}${nav}
       ${d.has_draft ? hint('已有个人草稿或附件，暂不覆盖。请先在原课堂核对。') : d.participated ? hint(d.answer_visibility === 'not_returned' ? '已有本人参与记录。平台本次没有返回本人答案。' : '已有本人参与记录。只有平台实际回显的答案会显示在这里。', 'info') : d.participated === null ? hint('暂时无法核实本人参与记录。') : ''}
       ${d.questions.map(choose).join('')}${writable && available('check_class_answers') ? btn('检查填写', check, 'btn-outline', 'check') : ''}${writable ? action('核对' + label, prepare) : ''}`
  }
  function rating(a, d) {
    const write = available('prepare_rating') && d.writable === true
    const quick = (r, i) => {
      if (!write || r.max > 10) return ''
      return (
        '<div class="row wrap cl-quick-score">' +
        Array.from({ length: r.max + 1 }, (_, score) =>
          btn(
            score + ' 分',
            () => {
              const input = $('#score-' + i)
              input.value = String(score)
              input.dispatchEvent(new Event('input', { bubbles: true }))
            },
            'btn-outline',
          ),
        ).join('') +
        '</div>'
      )
    }
    const send = () => {
      const scores = d.rubric.items.map((r, i) => {
        const el = $('#score-' + i)
        if (!el.reportValidity() || !Number.isInteger(el.valueAsNumber))
          throw new Error(`请填写 0 至 ${r.max} 分的整数。`)
        return el.valueAsNumber
      })
      return preview(
        'rating',
        { ...args(a), revision: d.revision, scores, comment: $('#rating-comment').value.trim() },
        '评分',
      )
    }
    return `<p class="details">${esc(d.description)}</p>${privacy(d)}
   ${d.participated ? hint(d.recorded_score != null ? '已评分 · ' + d.recorded_score + ' 分' : '平台已记录评分。', 'info') : d.participated === null ? hint('暂未核实本人的评分状态。') : ''}
   ${d.rubric.items
     .map(
       (r, i) => `<label class="cl-score"><span class="grow">${esc(r.title)}</span>
     ${write ? `<input type="number" min="0" max="${r.max}" step="1" inputmode="numeric" required id="score-${i}" placeholder="分数">` : d.recorded_parts?.[i] != null ? pill(d.recorded_parts[i] + ' 分', 'good') : ''}<small>满分 ${r.max}</small></label>${quick(r, i)}`,
     )
     .join('')}
   ${
     write
       ? `<label>评语${d.comment_required ? '' : '（选填）'}<textarea id="rating-comment" maxlength="1000" placeholder="写下你的评价"></textarea></label>
      <div class="row between wrap"><small>合计 <strong id="rating-sum">0</strong> / ${d.rubric.maximum} 分</small>${btn('核对评分', send)}</div>`
       : ''
   }`
  }
  function discussion(a, d) {
    const write = d.writable && available('prepare_discussion')
    const target = () => {
      if (!write) return
      $('#reply-target').textContent = reply ? '回复发言 #' + reply.id + ' · ' + reply.content : '回复主题'
      $('#reply-reset').hidden = !reply
      $('#discussion').focus()
    }
    const send = () => {
      const message = $('#discussion').value.trim()
      if ([...message].length < d.minimum) throw new Error(`回复至少需要 ${d.minimum} 个字。`)
      return preview(
        'discussion',
        { ...args(a), message, revision: d.revision, reply_id: reply?.id || '' },
        '公开发言',
      )
    }
    const replies = d.replies
      .map(
        (
          r,
        ) => `<article class="cl-reply"><header><strong>${r.mine ? '我的发言' : '课堂发言'} #${esc(r.id)}</strong>
      ${r.parent_id ? note('回复 #' + r.parent_id) : ''}${r.time ? note(r.time) : ''}
      ${
        write && !r.mine && !r.parent_id
          ? btn(
              '回复',
              () => {
                reply = r
                target()
              },
              'text',
            )
          : ''
      }</header>
      <p class="details">${esc(r.content)}</p>${r.has_attachment ? note('含附件') : ''}</article>`,
      )
      .join('')
    return `<p class="cl-prompt details">${esc(d.content || d.topic || '请参照课堂讨论要求。')}</p>
     ${media(d, d)}${d.unrendered_media || (d.has_attachment && !d.images?.length) ? hint('本主题另有附件，请对照原文。') : ''}
     <div class="row wrap between"><h3>${include ? '公开回复' : '我的回复'}</h3>${
       d.class_visible
         ? btn(
             include ? '只看我的' : '查看同学回复',
             () => {
               const toggle = () => {
                 dirty = false
                 reply = null
                 include = !include
                 return go('classroom')
               }
               if (!discard(toggle)) return toggle()
             },
             'text',
           )
         : note('同学回复尚未公开')
     }</div>
     <div class="cl-replies">${replies || empty('暂无可见回复')}${d.replies_complete ? '' : note('部分回复尚未载入。')}</div>
     ${
       write
         ? `<div class="row wrap"><small id="reply-target">回复主题</small><div hidden id="reply-reset">${btn(
             '取消回复',
             () => {
               reply = null
               target()
             },
             'text',
           )}</div></div>
     <textarea aria-label="讨论正文" id="discussion" maxlength="3000" placeholder="写下你的观点，至少 ${d.minimum} 个字"></textarea>
     <div class="row between wrap">${note('实名发言，课程讨论区可见')}${btn('核对公开发言', send)}</div>`
         : ''
     }`
  }
  function interaction(a, d) {
    if (a.type_id === 11) {
      const picked = {
        picked: '你被选中了',
        not_picked: '本轮未被选中',
        waiting: '等待老师选人',
        unknown: '结果待核实',
      }
      return `<div class="cl-center">${badge('person', 3)}<h2>${esc(picked[d.state])}</h2>${note(d.selected_count != null ? '本轮选中 ' + d.selected_count + ' 人' : '请核对课堂投屏')}</div>${action('刷新选人结果', () => go('classroom'), 'sync')}`
    }
    if (a.type_id === 4) {
      return `<p class="cl-prompt details">${esc(d.question || a.title)}</p>${d.participant_count != null ? note('已参与 ' + d.participant_count + ' 人' + (d.participant_limit ? '，名额 ' + d.participant_limit + ' 人' : '')) : ''}${d.participated === true ? hint(d.picked ? '已参与，老师已选中你。' : '你已参与抢答，请留意老师公布的结果。', 'info') : d.participated === null ? hint('未能核实抢答记录。') : ''}
           ${d.open && available('prepare_buzz') && d.participated === false ? action('参与抢答', () => preview('buzz', args(a), '抢答'), 'clock') : ''}`
    }
    if (a.type_id === 35) return group(a, d)
    return `<p class="details">${esc(a.description || '请核对老师在课堂中公布的活动说明。')}</p>`
  }
  const group = createGroupUI({
    $,
    args,
    modal,
    close,
    busy,
    pick,
    stage: (file) => api('stage', file, fileHeader(file.name)),
    changed: () => { dirty = true },
    available,
    state,
    go,
    esc,
    btn,
    hint,
    note,
    details,
    showBool,
    action,
    preview,
    call,
    toast,
  })
  const positionUI = createPositionUI({
    $,
    api,
    call,
    state,
    available,
    btn,
    item,
    badge,
    hint,
    icon,
    esc,
    modal,
    close,
    toast,
    empty,
    note,
    onChange: () => {
      dirty = true
    },
  })
  function photoName() {
    scanSource = null
    const s = $('#cl-photo-name')
    if (s) s.textContent = staged?.name || cloud?.name || '尚未选择图片'
    dirty = !!(staged || cloud)
  }
  function useFile(file) {
    staged = file
    cloud = null
    deferred = null
    photoName()
    close()
  }
  async function inbox() {
    const n = modal('从待交文件选择', busy())
    const d = await call('inbox')
    if (n !== state.dialog) return
    const choices = d.files
      .filter((f) => /\.(png|jpe?g)$/i.test(f.name))
      .map((f) =>
        item(`${badge('file', 0)}<span class="grow details">${esc(f.name)}</span>${icon('next')}`, () =>
          useFile(f),
        ),
      )
      .join('')
    modal('从待交文件选择', choices || empty('待交目录里还没有照片。'))
  }
  async function drive(folder = '', stack = []) {
    const n = modal('从本人云盘选择', busy())
    const d = await call('drive', { folder })
    if (n !== state.dialog) return
    const list = d.items
      .filter((f) => f.kind === 'folder' || /\.(png|jpe?g)$/i.test(f.name))
      .map((f) =>
        item(
          `${badge(f.kind === 'folder' ? 'file' : 'doc', 0)}<span class="grow details">${esc(f.name)}</span>${icon('next')}`,
          () => {
            if (f.kind === 'folder') return drive(f.id, [...stack, folder])
            cloud = { ...f, folder }
            staged = null
            photoName()
            close()
          },
        ),
      )
      .join('')
    modal(
      '从本人云盘选择',
      (stack.length ? btn('上一级', () => drive(stack.at(-1), stack.slice(0, -1)), 'text', 'back') : '') +
        (list || empty('这个目录没有图片。')),
    )
  }
  async function request(a, d) {
    const n = modal('用手机提供图片', busy())
    const devices = await call('devices')
    if (n !== state.dialog) return
    const choose = async (device) => {
      const res = await call('request_file', {
        device_id: device.id,
        kind: 'photo',
        reason:
          `${a.course.name} · ${a.title} · ${d.mode === 'qr' ? '当前现场二维码' : '本人现场照片'}`.slice(
            0,
            200,
          ),
      })
      deferred = res.request_id
      return checkRequest()
    }
    if (deferred) return checkRequest()
    modal(
      '用手机提供图片',
      devices.items
        .map((d) => item(`${badge('phone', 0)}<strong>${esc(d.name)}</strong>`, () => choose(d)))
        .join('') || empty('请先在设备协作页配对一部手机。'),
    )
  }
  async function checkRequest() {
    const rid = deferred
    const n = modal('手机协作', busy())
    const r = await call('transfer_status', { request_id: rid })
    if (n !== state.dialog || deferred !== rid) return
    if (r.state === 'received' && r.file) return useFile(r.file)
    if (r.state !== 'waiting') {
      deferred = null
      return modal('手机协作', hint('请求被拒绝、已过期或已取消。'))
    }
    modal(
      '手机协作',
      `<p>请在已配对手机的设备协作页刷新，核对请求后选择图片或拍照。</p><footer>${btn(
        '取消请求',
        async () => {
          await call('cancel_transfer', { request_id: rid })
          deferred = null
          close()
        },
        'btn-outline',
      )}${btn('查看回传', checkRequest)}</footer>`,
    )
  }
  function checkin(a, d) {
    const name = d.action
    const demo = state.info.demo
    if (scanSource && d.mode !== 'qr') {
      scanSource = null
      return (
        hint('该活动当前不接受现场二维码，请返回课堂核对最新要求。') +
        btn('返回课堂', back, 'btn-outline', 'back')
      )
    }
    const send = () => {
      const req = args(a)
      if (d.mode === 'code' || d.mode === 'gesture') req.code = $('#check-code').value.trim()
      if (d.mode === 'qr') {
        const raw = $('#check-link').value.trim()
        if (raw && staged) throw new Error('二维码链接和图片请选择一种。')
        if (raw) req.qr_link = raw
        else if (staged) req.qr_file = staged.name
        else if (scanSource?.scan_ref) req.scan_ref = scanSource.scan_ref
        else if (scanSource?.text) req.qr_link = scanSource.text
        else if (scanSource?.qr_file) req.qr_file = scanSource.qr_file
        else throw new Error('请拍下现场二维码或粘贴完整内容。')
      } else if (d.mode === 'photo') {
        if (staged) req.photo_file = staged.name
        else if (cloud) {
          req.photo_id = cloud.id
          req.folder = cloud.folder
        } else throw new Error('请先选择现场照片。')
      }
      if (d.location_required) Object.assign(req, positionUI.selected())
      return preview('checkin', req, name)
    }
    const participation = d.record?.status || (!d.record_checked ? '考勤待核实' : '暂无本人记录')
    let top = `<div class="cl-sign-head">${badge(d.mode === 'qr' ? 'scan' : d.mode === 'location' ? 'place' : 'check', d.participated ? 1 : 0)}
       <div><h2>${esc(participation)}</h2>${note((method[d.mode] || '现场') + ' · ' + name + (d.record?.submitted_at ? '　' + d.record.submitted_at : ''))}</div></div>`
    if (d.follow_up)
      top += hint(
        '本次课还需签退' +
          (d.follow_up.time ? '，计划于 ' + d.follow_up.time + ' 发布。' : '，请留意另一条签退活动。'),
        'info',
      )
    if (d.official_required)
      top += hint('需要' + d.requirements.join('、') + '，请在本人设备按官方要求完成。')
    if (!d.record_checked) top += hint('没有取得完整考勤记录，请先核实状态。')
    if (d.block_message && !d.official_required && d.status_code === 1 && !d.participated)
      top += hint(d.block_message)
    if (!d.can_prepare || !available('prepare_checkin')) return top
    if (d.location_required) top += positionUI.form(args(a))
    if (['code', 'gesture'].includes(d.mode)) {
      const gesture = d.mode === 'gesture'
      top += `<label>${gesture ? '手势顺序' : '现场签到码'}<input id="check-code" maxlength="20" autocomplete="off" ${gesture ? 'inputmode="numeric"' : ''} placeholder="${gesture ? '在九宫格上滑动，或直接输入序列' : '请输入老师公布的签到码'}"></label>`
      if (gesture)
        top += `<div class="cl-pad" role="group" aria-label="九宫格手势"><svg aria-hidden="true"><polyline points=""/></svg>${Array.from(
          { length: 9 },
          (_, i) =>
            btn(
              String(i + 1),
              (b) => {
                const el = $('#check-code')
                if (el.value.length < 20 && !el.value.includes(b.textContent)) {
                  el.value += b.textContent
                  el.dispatchEvent(new Event('input', { bubbles: true }))
                }
              },
              'cl-key',
            ),
        ).join('')}</div><div class="row wrap between">${note('按顺序滑动或点选数字。')}${btn(
          '重画',
          () => {
            $('#check-code').value = ''
            $('#check-code').dispatchEvent(new Event('input', { bubbles: true }))
          },
          'text',
          'sync',
        )}</div>`
      if (demo) top += note(gesture ? '演示手势为 12589' : '演示签到码为 2468')
    }
    if (d.mode === 'qr' || d.mode === 'photo') {
      const select = () =>
        pick(async (file) => {
          const n = state.seq
          if (file.size > 12 * 1024 * 1024) throw new Error('请选取 12 MiB 以内的图片。')
          const stagedFile = await api('stage', file, fileHeader(file.name))
          if (state.seq === n) useFile(stagedFile)
        }, 'photo')
      top += `<div class="cl-photo stack"><strong id="cl-photo-name" class="details">${d.mode === 'qr' && scanSource ? '已带入本次扫码内容，尚未提交' : '尚未选择图片'}</strong><div class="row wrap">
         ${btn('拍照或选图', select, 'btn-outline', 'scan')}${btn('待交文件', inbox, 'btn-outline', 'inbox')}
         ${d.mode === 'photo' ? btn('本人云盘', () => drive(), 'btn-outline', 'file') : ''}
         ${available('request_file') && !demo ? btn('手机回传', () => request(a, d), 'btn-outline', 'phone') : ''}
         ${btn(
           '清除选择',
           () => {
             cloud = null
             staged = null
             if ($('#check-link')) $('#check-link').value = ''
             photoName()
           },
           'text',
         )}</div>
         ${note(
           scanSource?.scan_ref
             ? '刚才扫码的图片未保存到待交箱。若在此另选图片，会保留副本。'
             : '选图会在当前主机的待交目录保留副本。确认前不会上传到学习通。',
         )}</div>`
      if (d.mode === 'qr') {
        top += `<label>或粘贴完整扫码内容<input type="password" id="check-link" autocomplete="off" placeholder="SIGNIN:… 或现场链接"></label>`
        if (d.rotating) top += hint('二维码会刷新，请使用当前现场码并及时确认。', 'info')
        if (demo)
          top += btn(
            '填入演示二维码内容',
            () => {
              $('#check-link').value = 'SIGNIN:aid=53&enc=testvalue'
              dirty = true
            },
            'text',
          )
      }
    }
    return top + action('核对' + name, send)
  }
  // Mouse, touch and keyboard all update the same editable numeric sequence.
  let stroke = null
  function padChanged() {
    const pad = $('.cl-pad'),
      input = $('#check-code')
    if (!pad || !input) return
    const keys = [...pad.querySelectorAll('.cl-key')]
    const points = []
    for (const key of keys) {
      const chosen = input.value.includes(key.textContent)
      key.classList.toggle('chosen', chosen)
      key.setAttribute('aria-pressed', String(chosen))
    }
    for (const digit of input.value) {
      const key = keys.find((n) => n.textContent === digit)
      if (key)
        points.push([key.offsetLeft + key.offsetWidth / 2, key.offsetTop + key.offsetHeight / 2].join(','))
    }
    pad.querySelector('polyline').setAttribute('points', points.join(' '))
  }
  function padPoint(event) {
    const pad = stroke?.pad
    if (!pad?.isConnected || event.pointerId !== stroke?.id) return
    const button = document.elementFromPoint(event.clientX, event.clientY)?.closest('.cl-key')
    if (!button || !pad.contains(button)) return
    const field = $('#check-code'),
      digit = button.textContent
    if (field.value.includes(digit) || field.value.length >= 20) return
    field.value += digit
    field.dispatchEvent(new Event('input', { bubbles: true }))
  }
  document.addEventListener('pointerdown', (e) => {
    const pad = e.target.closest('.cl-pad')
    if (!pad || stroke || e.button !== 0 || !e.isPrimary) return
    stroke = { id: e.pointerId, pad }
    pad.setPointerCapture(e.pointerId)
    padPoint(e)
  })
  document.addEventListener('pointermove', (e) => {
    if (!stroke || stroke.id !== e.pointerId) return
    for (const sample of e.getCoalescedEvents?.() || []) padPoint(sample)
    padPoint(e)
  })
  for (const name of ['pointercancel', 'pointerup', 'lostpointercapture'])
    document.addEventListener(name, (e) => {
      if (stroke && stroke.id === e.pointerId) {
        if (name === 'pointerup') padPoint(e)
        stroke = null
      }
    })
  function onInput(e) {
    if (!e.target.closest('.cl-form')) return
    dirty = true
    const sum = $('#rating-sum')
    if (sum)
      sum.textContent = String(
        [...document.querySelectorAll('.cl-score input')].reduce((v, f) => v + (f.valueAsNumber || 0), 0),
      )
    if (e.target.id === 'check-code') padChanged()
    if (e.target.id === 'check-link' && scanSource) {
      scanSource = null
      $('#cl-photo-name').textContent = '尚未选择图片'
    }
  }
  document.addEventListener('input', onInput)
  document.addEventListener('change', (e) => {
    if (state.page === 'classroom' && e.target.id === 'class-course' && e.target.isConnected)
      filter(e.target.value, history)
  })
  async function detail(a) {
    let kind = read[a.type_id]
    let d
    try {
      d = kind
        ? await call(kind, { ...args(a), ...(kind === 'discussion' ? { include_class: include } : {}) })
        : a
      if (kind === 'poll' && d.form_tool === 'ax_class_form' && available('class_form')) {
        kind = 'class_form'
        d = await call(kind, args(a))
      }
    } catch (e) {
      return detailBox(a, {}, hint(e.message, 'error'))
    }
    const render =
      { checkin_info: checkin, discussion, rating, class_quiz: quiz, class_form: quiz, poll: quiz }[kind] ||
      interaction
    return detailBox(a, d, render(a, d))
  }
  return {
    openActivity: open,
    fromScan: (row, source) => {
      if (!row?.course?.key || ![2, 54, 74].includes(row.type_id)) {
        throw new Error('当前课程无法核对这项签到或签退。')
      }
      return navigate(() => {
        selected = row
        course = row.course.key
        cache = null
        category = 'attendance'
        scanSource = source
      })
    },
    forCourse: (c) => {
      category = 'all'
      return filter(c.key, true)
    },
    guard: (page) => {
      if (state.page !== 'classroom') return false
      if (
        discard(() => {
          if (page === 'classroom') selected = null
          return go(page)
        })
      )
        return true
      if (page !== 'classroom') {
        selected = null
        cache = null
        category = 'all'
        course = ''
        history = false
        span = 0
        reset()
      }
      return false
    },
    refresh: () => {
      cache = null
      span = 0
    },
    route: () => (selected ? detail(selected) : list()),
  }
}
