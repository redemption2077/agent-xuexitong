// Mixed-account drafts stay in this tab. Only explicit read templates go to the host.
function labels() {
  const groups = {
    课程与进度: {
      courses: '课程列表',
      term: '本学期选课',
      schedule: '周课表',
      agenda: '综合日程',
      brief: '今日概览',
      course_info: '课程详情',
      course_library: '课程库',
      chapters: '章节目录',
      tasks: '章节任务',
      progress: '课程进度',
      materials: '课程资料',
      announcements: '课程公告',
      course_bulletins: '跨课公告',
      course_graph: '课程知识图谱',
      study_plans: '学习计划',
      study_plan_chapter: '学习计划对应章节',
      course_forum: '课程讨论区',
    },
    课堂与考勤: {
      classroom: '课堂活动',
      activities: '单课活动',
      attendance: '考勤记录',
      checkin_info: '签到要求',
      pick: '课堂选人',
      buzz: '抢答详情',
      rating: '评分标准',
      discussion: '课堂讨论',
      group_task: '分组任务',
      class_quiz: '随堂练习',
      class_form: '课堂反馈与练习',
      poll: '投票与问卷',
      live_classes: '直播与回放',
      live_class: '直播详情',
    },
    作业与成绩: {
      homework: '作业列表',
      deadlines: '待交作业与截止时间',
      grades: '作业成绩',
      mistakes: '课程错题',
      exams: '考试安排',
      exam_result: '考试成绩',
      course_insights: '课程学情',
      learning_records: '学习记录',
      class_points: '课堂积分',
      score_distribution: '成绩分布',
      work_review: '作业批阅',
      peer_reviews: '互评任务',
      review_set: '错题复习清单',
      ai_practice: 'AI 实践记录',
    },
    通知与消息: {
      notices: '近期通知',
      notice_inbox: '通知收件箱',
      notice_reminders: '通知提醒',
      chats: '聊天会话',
      messages: '聊天记录',
      chat_group: '群组详情',
      message_search: '跨会话搜索',
      message_receipt: '消息回执',
      message_bookmarks: '消息收藏',
    },
    文件与笔记: {
      drive: '云盘目录',
      drive_search: '云盘搜索',
      drive_trash: '云盘回收站',
      drive_quota: '云盘容量',
      offline_files: '离线资料',
      offline_bookmarks: '离线资料书签',
      inbox: '待交文件',
      bookshelf: '我的书架',
      notes: '本机笔记',
      cloud_notebooks: '云端笔记本',
      cloud_notes: '云端笔记',
    },
    账号与本机: {
      profile: '在线核对账号',
      status: '本机登录状态',
      places: '收藏地点',
      planner_events: '本机日程',
      planner_reminders: '日程提醒',
      planner_alerts: '系统提醒时刻',
    },
    课堂参与: {
      prepare_checkin: '签到与签退',
      prepare_poll: '投票与问卷',
      prepare_class_quiz: '随堂练习',
      prepare_class_form: '课堂反馈与互动练习',
      prepare_rating: '提交评分',
      prepare_buzz: '参与抢答',
      prepare_discussion: '公开讨论',
      prepare_group_submit: '分组任务提交',
    },
    作业与测验: { prepare_homework: '作业草稿与提交', prepare_quiz: '章节测验草稿与提交' },
  }
  const all = Object.assign({}, ...Object.values(groups))
  const fields = {
    query: '关键词',
    keyword: '关键词',
    course: '课程编号',
    week: '周次（0 为本周）',
    view: '查看范围',
    limit: '每批数量',
    offset: '跳过数量',
    unread: '只看未读',
    question_type: '题型',
    category: '类型',
    ongoing: '只看进行中',
    activity_id: '活动编号',
    include_class: '包含同学公开回复',
    pending: '只看未完成',
    folder: '文件夹编号或分类名',
    search: '文件名关键词',
    chapter_id: '章节编号',
    chat_id: '会话编号',
    anchor: '定位消息编号',
    before: '更早记录的时间戳',
    filter: '筛选',
    radius: '上下文条数',
    page: '页码',
    chat_ids: '会话编号（每行一个）',
    message_id: '消息编号',
    folder_id: '文件夹编号',
    card_index: '卡片序号',
    from: '起始日期',
    to: '结束日期',
    sources: '日程来源',
    include_done: '包含已完成',
    hours: '未来小时数',
    attachment: '附件类型',
    cursor: '翻页游标',
    sender: '发送人',
    from_day: '起始日期',
    through_day: '结束日期',
    status: '状态',
    exam_key: '考试编号',
    details: '读取详情',
    favorites: '只看收藏',
    notebook_id: '笔记本编号',
    tag: '标签',
    trash: '查看回收站',
    folder_path: '文件夹路径',
    include_coordinates: '显示精确坐标',
    work_id: '作业编号',
    job_id: '任务编号',
    task_id: '学习任务编号',
    ref: '计划项目编号',
    offline_id: '离线资料编号',
    starred: '只看星标',
    mine: '仅本人发布',
    following: '只看关注',
    user: '账号',
    usage: '已用容量',
    capacity: '总容量',
    pages: '总页数',
    next_page: '下一页',
    complete_count: '已完成数量',
    completed: '已完成',
    pending_count: '待办数量',
    lesson: '课表',
    homework: '作业',
    exam: '考试',
    activity: '课堂',
    local: '本机',
    name: '名称',
    title: '标题',
    teacher: '教师',
    key: '编号',
    id: '编号',
    items: '项目',
    time: '时间',
    date: '日期',
    start: '开始',
    end: '结束',
    deadline: '截止时间',
    complete: '是否完整',
    errors: '未核实范围',
    reason: '原因',
    next_offset: '下一批位置',
    total_courses: '课程数量',
    description: '说明',
    type_name: '类型',
    start_time: '开始时间',
    end_time: '结束时间',
    room: '地点',
    body: '内容',
    lessons: '课程',
    day: '日期',
    profile: '资料',
    school: '学校',
    account: '账号',
    account_name: '别名',
    answers: '答案',
    files: '附件',
    visibility: '可见范围',
    counts: '统计',
    message: '说明',
    reply_to: '回复对象',
    topic: '主题',
    content: '正文',
    comment: '评语',
    scores: '分项评分',
    total: '合计',
    score: '分数',
    mode: '操作',
    text: '正文',
    effect: '影响',
    group_name: '小组',
    upload: '上传提示',
    location_source: '位置来源',
    location: '地点',
    notes: '备注',
    record: '记录',
    label: '对象',
    questions: '题数',
    unanswered: '未答题数',
    partial: '部分暂存',
    verified: '已核实',
    first: '开始节次',
    last: '结束节次',
    next_cursor: '下一页游标',
  }
  const values = {
    week: '整周',
    today: '今天',
    next: '下一节',
    all: '全部',
    attendance: '考勤',
    interaction: '互动',
    practice: '练习',
    groups: '分组',
    lesson: '课表',
    homework: '作业',
    exam: '考试',
    activity: '课堂',
    local: '本机',
    image: '图片',
    other: '其他',
    file: '文件',
    task: '任务',
    web: '网页',
    work: '作业',
    quiz: '测验',
    any: '任意附件',
    read: '已读',
    unread: '未读',
    unknown: '状态未知',
    starred: '星标',
    local_read: '本机已读',
    local_unread: '本机未读',
    reminders: '已设提醒',
    due: '已到期',
    awaiting_receipt: '待回执',
    new: '未复习',
    learning: '复习中',
    mastered: '已掌握',
    trash: '回收站',
  }
  return { groups, all, fields, values }
}

function forms(ctx) {
  const { $, btn, esc, note, hint, sheet, batchRead, available, call } = ctx
  const { fields, values } = labels()
  const option = (v, t, sel) => `<option value="${esc(v)}" ${sel === v ? 'selected' : ''}>${esc(t)}</option>`
  const lookup = {
    course: ['courses', '选择课程'],
    activity_id: ['activities', '选择活动'],
    chapter_id: ['chapters', '选择章节'],
    job_id: ['tasks', '选择任务'],
    work_id: ['homework', '选择作业'],
    exam_key: ['exams', '选择考试'],
    chat_id: ['chats', '选择会话'],
    message_id: ['messages', '选择消息'],
    notebook_id: ['notes', '选择笔记本'],
    offline_id: ['offline_files', '选择资料'],
    task_id: ['study_plans', '选择学习任务'],
    ref: ['study_plans', '选择计划项目'],
  }
  const types = {
    checkin_info: [2, 54, 74],
    poll: [14, 43],
    class_form: [14, 46, 68],
    class_quiz: [42],
    discussion: [5],
    rating: [23],
    buzz: [4],
    group_task: [35],
    pick: [11],
    live_class: [17, 51, 56, 64],
  }
  function textValue(v) {
    return Array.isArray(v) ? v.join('\n') : (v ?? '')
  }
  function field(key, def, value, required, tool, actor) {
    const title = (fields[key] || key) + (required ? ' · 必填' : '')
    const attr = `id="bp-field-${esc(key)}" data-bp-field="${esc(key)}" ${required ? 'required' : ''} autocomplete="off"`
    const type = Array.isArray(def.type) ? def.type.find((t) => t !== 'null') : def.type
    const v = value ?? def.default ?? ''
    if (type === 'boolean')
      return `<label class="ac-option"><input ${attr} type="checkbox" ${v === true ? 'checked' : ''}>${esc(title)}</label>`
    if (def.enum)
      return `<label>${esc(title)}<select ${attr}>${!required && v === '' ? option('', '按默认值', '') : ''}${def.enum
        .filter((k) => k !== null)
        .map((k) => option(k, values[k] || k, v))
        .join('')}</select></label>`
    if (type === 'array' && def.items?.enum)
      return `<fieldset class="bp-values"><legend>${esc(title)}</legend>${def.items.enum.map((k) => `<label><input type="checkbox" data-bp-many="${esc(key)}" value="${esc(k)}" ${Array.isArray(v) && v.includes(k) ? 'checked' : ''}>${esc(values[k] || k)}</label>`).join('')}</fieldset>`
    if (type === 'array')
      return `<label>${esc(title)}<textarea ${attr}>${esc(textValue(v))}</textarea></label>`
    const number = type === 'integer'
    const inputType = number
      ? 'number'
      : ['from', 'to', 'from_day', 'through_day'].includes(key)
        ? 'date'
        : 'text'
    const bounds = number
      ? `step="1" min="${esc(def.minimum ?? 0)}" ${def.maximum !== undefined ? `max="${esc(def.maximum)}"` : ''}`
      : ''
    const suggested = lookup[key]
    const picker =
      suggested && available(suggested[0])
        ? btn(suggested[1], (button) => pick(key, tool, actor, button), 'btn-outline', 'search')
        : ''
    return `<div class="stack tight"><div class="bp-pick"><label>${esc(title)}<input type="${inputType}" ${attr} ${bounds} value="${esc(v)}" ${key === 'course' ? 'placeholder="例如 11:21"' : ''}></label>${picker}</div><div id="bp-options-${esc(key)}"></div></div>`
  }
  const control = (k) => $('#bp-field-' + k)
  const val = (k) => control(k)?.value.trim()
  async function pick(key, tool, actor, button) {
    const source = lookup[key][0]
    const args = {}
    if (['activity_id', 'chapter_id', 'job_id', 'work_id', 'task_id', 'ref'].includes(key)) {
      if (!val('course')) throw new Error('请先指定课程。')
      args.course = val('course')
    }
    if (key === 'job_id') {
      if (!val('chapter_id')) throw new Error('请先指定章节。')
      args.chapter_id = val('chapter_id')
    }
    if (key === 'ref') {
      if (!val('task_id')) throw new Error('请先指定学习任务。')
      args.task_id = val('task_id')
    }
    if (key === 'message_id') {
      if (!val('chat_id')) throw new Error('请先指定会话。')
      args.chat_id = val('chat_id')
    }
    const response = await batchRead(actor.id, source, args)
    if (!button.isConnected || !control(key)) return
    if (
      (args.course && args.course !== val('course')) ||
      (args.chapter_id && args.chapter_id !== val('chapter_id')) ||
      (args.task_id && args.task_id !== val('task_id')) ||
      (args.chat_id && args.chat_id !== val('chat_id'))
    )
      return
    const rows = Array.isArray(response)
      ? response
      : key === 'notebook_id'
        ? response.notebooks
        : response.items || response.chapters || response.tasks || response.chats || response.messages
    const sub =
      tool === 'prepare_checkin'
        ? 'checkin_info'
        : tool === 'prepare_group_submit'
          ? 'group_task'
          : tool.replace(/^prepare_/, '')
    const suggestions = (rows || []).flatMap((r) => {
      if (key === 'activity_id' && types[sub] && !types[sub].includes(r.type_id)) return []
      if (key === 'ref' && tool === 'study_plan_chapter' && !r.can_locate_chapter) return []
      if (key === 'job_id' && tool === 'prepare_quiz' && r.kind !== 'quiz') return []
      const value = {
        course: r.key,
        chapter_id: r.chapter_id || r.id,
        activity_id: r.id,
        job_id: r.job_id || r.id,
        work_id: r.work_id,
        exam_key: r.exam_key,
        chat_id: r.chat_id || r.id,
        message_id: r.message_id || r.id,
        notebook_id: r.notebook_id || r.id,
        offline_id: r.offline_id,
        task_id: r.task_id,
        ref: r.ref,
      }[key]
      if (value == null || !String(value)) return []
      const caption = [
        r.name || r.title || r.sender || r.text || r.content,
        r.teacher,
        r.status,
        r.time,
        `编号 ${value}`,
      ]
        .filter(Boolean)
        .join(' · ')
      return [{ value: String(value), caption }]
    })
    const host = $('#bp-options-' + key)
    host.innerHTML = suggestions.length
      ? `<select aria-label="${esc(lookup[key][1])}"><option value="">请选择，不会自动代入</option>${suggestions.map((r) => option(r.value, r.caption, '')).join('')}</select>`
      : hint('没有匹配项。请核对账号、课程或手动填写编号。')
    if (host.firstElementChild?.tagName === 'SELECT') {
      const select = host.firstElementChild
      select.addEventListener('change', () => {
        const input = control(key)
        input.value = select.value
        input.dispatchEvent(new Event('input', { bubbles: true }))
      })
      select.focus()
    }
  }
  function readFields(spec, actor, seed, keys) {
    const fields = spec.schema.properties
    const order = [
      'course',
      'chapter_id',
      'job_id',
      'work_id',
      'activity_id',
      'chat_id',
      'message_id',
      'task_id',
      'ref',
    ]
    const names = [
      ...order.filter((k) => fields[k]),
      ...Object.keys(fields).filter((k) => !order.includes(k) && k !== 'account_id'),
    ]
    return (
      names
        .filter((k) => !keys || keys.includes(k))
        .map((k) => field(k, fields[k], seed[k], spec.schema.required?.includes(k), spec.name, actor))
        .join('') || note('此项无需其他参数。')
    )
  }
  function collect(node, spec) {
    const out = {}
    for (const el of node.querySelectorAll('[data-bp-field]')) {
      if (!el.reportValidity()) return
      const k = el.dataset.bpField,
        def = spec.schema.properties[k]
      if (el.type === 'checkbox') {
        if (el.checked !== Boolean(def.default) || spec.schema.required?.includes(k)) out[k] = el.checked
        continue
      }
      const v = el.value.trim()
      if (!v) {
        if (el.required) throw new Error(`请填写${fields[k] || k}。`)
        continue
      }
      const parsed =
        el.type === 'number' ? Number(v) : def.type === 'array' ? v.split(/\s+/).filter(Boolean) : v
      if (parsed !== def.default || spec.schema.required?.includes(k)) out[k] = parsed
    }
    for (const el of node.querySelectorAll('[data-bp-many]:checked')) {
      const key = el.dataset.bpMany
      ;(out[key] ??= []).push(el.value)
    }
    return out
  }
  return { readFields, collect, option }
}

function writeForms(ctx) {
  const {
    $,
    sheet,
    esc,
    note,
    btn,
    modal,
    close,
    state,
    hint,
    available,
    call,
    batchRead,
    signFields,
    option,
    title,
    footer,
    editTask,
  } = ctx
  const readers = {
    prepare_checkin: 'checkin_info',
    prepare_poll: 'poll',
    prepare_buzz: 'buzz',
    prepare_rating: 'rating',
    prepare_discussion: 'discussion',
    prepare_class_form: 'class_form',
    prepare_class_quiz: 'class_quiz',
    prepare_group_submit: 'group_task',
    prepare_homework: 'assignment',
    prepare_quiz: 'quiz',
  }
  const paper = (tool) => ['prepare_homework', 'prepare_quiz'].includes(tool)
  const baseKeys = ['course', 'work_id', 'chapter_id', 'job_id', 'activity_id']
  const base = (args) => Object.fromEntries(Object.entries(args).filter(([k]) => baseKeys.includes(k)))
  async function details(a, tool, args, old, set, include) {
    const stage = state.dialog,
      reader = readers[tool]
    if (!reader || !available(reader)) throw new Error('此客户端未提供相应的查询入口。')
    if (!/^\d{1,24}:\d{1,24}$/.test(args.course)) throw new Error('请选择完整课程编号，格式如 11:21。')
    const work = paper(tool)
    const query = {
      ...args,
      ...(reader === 'assignment' ? { open_form: true } : {}),
      ...(reader === 'discussion' ? { include_class: include } : {}),
    }
    // Opening an assignment or chapter quiz requires its own explicit click.
    const d = work ? await call(reader, query, a.id) : await batchRead(a.id, reader, query)
    if (stage !== state.dialog) return
    if (
      !d ||
      (work
        ? d.id !== (args.work_id || args.job_id)
        : d.course !== args.course || String(d.activity ?? d.id) !== args.activity_id)
    )
      throw new Error('返回内容与所选目标不一致。')
    const last =
      old?.a.id === a.id &&
      old.tool === tool &&
      baseKeys.every((k) => old.args[k] === args[k]) &&
      ((!work && !d.revision) || (d.revision && old.args.revision === d.revision))
        ? old.args
        : {}
    const needed = d.location_required || false
    const inbox =
      d.mode === 'photo' || reader === 'group_task' || (work && d.questions?.some((q) => q.can_attach))
    const places = needed ? (await batchRead(a.id, 'places', {})).items : []
    const files = inbox ? (await batchRead(a.id, 'inbox', {})).files : []
    if (stage !== state.dialog) return
    const fileOptions = (rows, v) =>
      option('', '不附文件', v) + rows.map((r) => option(r.name, r.name, v)).join('')
    let render = '',
      collect,
      stopped = ''
    const heading = `<div class="stack tight">${note(`${a.name} · ${args.course} · ${args.activity_id || args.work_id || args.job_id}`)}<strong class="details">${esc(d.title || d.question || title(tool))}</strong></div>`
    if (reader === 'checkin_info') {
      if (
        !d.can_prepare ||
        d.official_required ||
        !['normal', 'code', 'gesture', 'location', 'photo', 'qr'].includes(d.mode)
      )
        stopped = '此活动需现场核验、已有记录或状态未核实，请进入本人课堂核对。'
      const photos = files.filter((r) => /\.(?:png|jpe?g)$/i.test(r.name))
      if (needed && !places.length) stopped = '请先在此账号保存本人选定的地点。'
      if (d.mode === 'photo' && !photos.length) stopped = '请先在该账号的待交目录选择本人现场照片。'
      render = signFields({ detail: d, places, files: photos })
      collect = () =>
        Object.fromEntries(
          [...sheet.querySelectorAll('[data-field]')].map((el) => [el.dataset.field, el.value.trim()]),
        )
    } else if (reader === 'rating') {
      if (d.participated !== false || !d.rubric?.items?.length) stopped = '已有评分记录或计分标准未核实。'
      render =
        note(d.description || '请按页面给出的分项上限评分。') +
        (d.rubric?.items || [])
          .map(
            (r, i) =>
              `<label>${esc(r.title)} · 满分 ${r.max}<input type="number" data-bp-score min="0" max="${r.max}" step="1" value="${esc(last.scores?.[i])}" required></label>`,
          )
          .join('') +
        `<label>评语${d.comment_required ? ' · 必填' : ''}<textarea id="bp-comment" maxlength="1000" ${d.comment_required ? 'required' : ''}>${esc(last.comment)}</textarea></label>`
      collect = () => ({
        revision: d.revision,
        scores: [...sheet.querySelectorAll('[data-bp-score]')].map((e) => Number(e.value)),
        comment: $('#bp-comment').value.trim(),
      })
    } else if (reader === 'buzz') {
      if (!d.open || d.participated !== false) stopped = '抢答未开放、已参与或无法核实参与状态。'
      render =
        `<p class="details">${esc(d.question)}</p>` + hint('确认时仅申请一次抢答，是否被选中由课堂决定。')
      collect = () => ({})
    } else if (reader === 'discussion') {
      if (!d.writable) stopped = '当前讨论暂不能发言。'
      const choices = (d.replies || []).map((r) =>
        option(r.id, `${r.author || r.name || '回复'} · ${r.content || ''}`, last.reply_id),
      )
      render =
        hint('实名发言，课程讨论区可见。') +
        `<p class="details">${esc(d.topic?.content || d.topic?.title || d.topic)}</p>
       <label>回复对象<select id="bp-parent">${option('', '讨论主题', last.reply_id)}${choices.join('')}</select></label>
       <label>讨论正文<textarea id="bp-text" minlength="${Number(d.minimum) || 1}" maxlength="3000" required>${esc(last.message)}</textarea></label>`
      collect = () => ({
        revision: d.revision,
        reply_id: $('#bp-parent').value,
        message: $('#bp-text').value.trim(),
      })
    } else if (reader === 'group_task') {
      if (!d.can_edit || d.unassigned) stopped = d.edit_reason || '当前账号没有提交权限或已有提交记录。'
      const allowed = files.filter(
        (r) => /\.(pdf|txt|docx|xlsx|pptx|png|jpe?g)$/i.test(r.name) && r.bytes <= 384 * 1024,
      )
      render =
        hint(d.grouped ? `将影响「${d.group_name}」所有成员，请先与组员核对。` : '这是个人提交。') +
        note(d.description || '请先核实任务要求。') +
        `<label>任务正文<textarea id="bp-text" required maxlength="3000">${esc(last.text ?? d.my_draft)}</textarea></label>
       <label>本账号待交附件<select id="bp-file">${fileOptions(allowed, last.file)}</select></label>`
      collect = () => ({ revision: d.revision, text: $('#bp-text').value.trim(), file: $('#bp-file').value })
    } else {
      if (!d.writable || !d.questions?.length || (work && !d.revision))
        stopped = d.issues?.join('、') || '当前内容不可提交，请核对参与记录或官方页面。'
      if (!work && d.questions?.some((q) => !q.supported || q.unrendered_media))
        stopped = '存在不支持的题型或未展示的媒体，请先在课堂核对。'
      if (!work && d.form_tool === 'ax_class_form' && reader === 'poll')
        stopped = '请改选「课堂反馈与互动练习」读取此问卷。'
      if (!stopped) {
        const result = questions({ work, reader, a, d, args, query, last, files, fileOptions })
        render = result.html
        collect = result.collect
      }
    }
    const save = () => {
      for (const field of sheet.querySelectorAll('input,textarea,select')) if (!field.reportValidity()) return
      const payload = { ...args, ...collect() }
      return set({ a, tool, args: payload, caption: d.title || d.question || title(tool) })
    }
    const back = () => editTask(old, { a, tool, args }, set)
    modal(
      title(tool),
      `<div class="stack bp-form">${heading}${stopped ? hint(stopped, 'error') : render}
       ${footer(btn('返回选目标', back, 'btn-outline'), stopped ? '' : btn('加入清单', save, 'btn', 'check'))}</div>`,
    )
  }
  function questions({ work, reader, a, d, args, query, last, files, fileOptions }) {
    function picture(image) {
      const tool = work ? 'work_image' : 'classroom_image'
      if (!image?.downloadable || !available(tool)) return hint('有材料需在单项页面查看。')
      const load = async (button) => {
        const imageArgs = {
          ...(work ? query : args),
          revision: d.revision,
          ref: image.ref,
          ...(!work ? { form: reader === 'class_form' } : {}),
        }
        const data = await call(tool, imageArgs, a.id)
        if (!button.isConnected) return
        const img = document.createElement('img')
        img.alt = image.name || '题图'
        img.className = 'bp-image'
        img.src = 'data:image/png;base64,' + data.base64
        button.replaceWith(img)
      }
      return btn(image.name || '查看题图', load, 'text', 'down')
    }
    const html = d.questions
      .map((q, i) => {
        const prior = last.answers?.[q.id] ?? q.my_answer ?? ''
        const parts = Array.isArray(prior) ? prior : [prior]
        const multiple = work ? q.type === 1 : q.kind === 'multiple'
        const binary = work && q.type === 3
        const fixed = work ? [0, 1, 3].includes(q.type) : !['blanks', 'text'].includes(q.kind)
        const blanks = work ? [2, 11].includes(q.type) : q.kind === 'blanks'
        const media = work
          ? (q.resources || []).map((j) => d.resources?.[j - 1]).filter((v) => v?.image)
          : q.images || []
        const heading = `<legend>${i + 1}. ${esc(q.stem || q.title || d.title)}</legend>${q.material ? note(q.material) : ''}${media.map(picture).join('')}`
        let body = ''
        if (fixed) {
          const options = binary ? ['正确', '错误'] : q.options || []
          body = options
            .map((o, k) => {
              const value = work ? (binary ? String(k === 0) : String.fromCharCode(65 + k)) : String(o.value)
              const text = work ? String(o) : `${value} · ${o.content}`
              const selected = work && multiple ? String(prior).includes(value) : parts.includes(value)
              return (
                `<label class="ac-option"><input type="${multiple ? 'checkbox' : 'radio'}" name="bp-q-${i}" value="${esc(value)}" ${selected ? 'checked' : ''}><span class="details">${esc(text)}</span></label>` +
                (o.images || []).map(picture).join('')
              )
            })
            .join('')
        } else if (blanks) {
          body = Array.from({ length: work ? q.blanks : q.blanks?.length || 0 }, (_, k) => {
            const name = `第 ${i + 1} 题第 ${k + 1} 空`
            if (work && q.type === 11)
              return `<label>${esc(q.left?.[k])}<select aria-label="${name}" data-part><option value="">请选择</option>${q.options.map((v, n) => option(String.fromCharCode(65 + n), v, parts[k])).join('')}</select></label>`
            return `<input aria-label="${name}" placeholder="第 ${k + 1} 空" data-part value="${esc(parts[k])}">`
          }).join('')
        } else {
          body = `<textarea aria-label="第 ${i + 1} 题回答" maxlength="${work ? 60000 : 3000}">${esc(parts[0])}</textarea>`
          if (work && q.can_attach)
            body += `<label>待交附件<select data-attachment>${fileOptions(files, last.files?.[q.id])}</select></label>`
        }
        return `<fieldset data-bp-q="${i}">${heading}<div class="stack tight">${note((!work && !q.required ? '选答 · ' : '') + (multiple ? '多选' : fixed ? '单选' : blanks ? '分项填写' : '文字回答'))}${body}</div></fieldset>`
      })
      .join('')
    const mode = work
      ? `<label>保存方式<select id="bp-mode">${d.can_draft ? option('draft', '暂存草稿', last.mode) : ''}${option('submit', '正式提交', last.mode)}</select></label>` +
        (d.can_draft
          ? `<label class="ac-option"><input id="bp-partial" type="checkbox" ${last.partial ? 'checked' : ''}>允许暂存未答完的草稿</label>`
          : '')
      : note(d.anonymity === 'anonymous' ? '平台标记匿名，仍以本人账号提交。' : '请核对平台的可见范围。')
    function collect() {
      const answers = Object.create(null),
        attachments = Object.create(null)
      const partial = work && $('#bp-partial')?.checked === true
      if (partial && $('#bp-mode').value !== 'draft') throw new Error('只有暂存草稿时可以保留未答题。')
      d.questions.forEach((q, i) => {
        const block = sheet.querySelector(`[data-bp-q="${i}"]`)
        const values = [...block.querySelectorAll('input:checked,[data-part],textarea')].map((el) =>
          el.value.trim(),
        )
        const file = block.querySelector('[data-attachment]')?.value
        if (file) attachments[q.id] = file
        if (!values.some(Boolean) && (partial || file || (!work && !q.required))) return
        if (
          !values.length ||
          (values.some((v) => !v) && !(partial && [2, 11].includes(q.type))) ||
          (!work && q.kind === 'multiple' && (values.length < q.min_choices || values.length > q.max_choices))
        ) {
          block.querySelector('input,select,textarea')?.focus()
          throw new Error(`请核对第 ${i + 1} 题的填写内容。`)
        }
        answers[q.id] = work
          ? [2, 11].includes(q.type)
            ? values
            : values.join('')
          : ['multiple', 'blanks'].includes(q.kind)
            ? values
            : values[0]
      })
      const out = { answers, revision: d.revision }
      if (work) {
        out.mode = $('#bp-mode').value
        if (partial) out.partial = true
        if (Object.keys(attachments).length) out.files = attachments
      }
      return out
    }
    return { html: mode + html, collect }
  }
  return { details, paper, baseKeys, base, readers }
}

export function createBatchPlanner(ctx) {
  const {
    $,
    sheet,
    state,
    esc,
    note,
    hint,
    empty,
    btn,
    item,
    icon,
    pill,
    busy,
    modal,
    close,
    toast,
    panel,
    footer,
    available,
    can,
    writeEnabled,
    ready,
    run,
    redraw,
    call,
    batchCall,
    validateRows,
    status,
    readPreview,
    signFields,
    startOver,
  } = ctx
  const get = ctx.getBatch
  const { groups, all, fields, values } = labels()
  const title = (k) => (Object.hasOwn(all, k) ? all[k] : k)
  const spec = (name) => state.info.tools.find((s) => s.name === name)
  const allowed = (write) =>
    (
      spec(write ? 'batch_prepare' : 'batch_read')?.schema.properties.items.items.properties.tool.enum || []
    ).filter((name) => {
      const t = spec(name)
      return t && t.access === (write ? 'preview' : 'read') && (!write || Object.hasOwn(writer.readers, name))
    })
  const validAccount = (a, tool) =>
    !!a && !a.error && !a.missing && (ready(a) || ['status', 'inbox'].includes(tool))
  const idName = (a) => a.name + (a.account?.name && a.name !== a.account.name ? ' · ' + a.account.name : '')
  const display = (v) =>
    typeof v === 'boolean'
      ? v
        ? '是'
        : '否'
      : v == null
        ? '—'
        : Array.isArray(v)
          ? v.map(display).join('、')
          : Object.hasOwn(values, v)
            ? values[v]
            : String(v)
  const label = (k) => (Object.hasOwn(fields, k) ? fields[k] : k)
  const payload = (e) => ({ account_id: e.a.id, tool: e.tool, args: e.args })
  async function batchRead(id, tool, args) {
    const items = [{ account_id: id, tool, args }]
    const reply = await batchCall('batch_read', { items })
    validateRows(reply, items)
    const row = reply.items[0]
    if (row.status !== 'ok' && row.status !== 'partial')
      throw new Error(row.error?.message || '未读到所选账号的目标。')
    return row.result
  }
  const form = forms({ ...ctx, batchRead })
  const writer = writeForms({ ...ctx, batchRead, option: form.option, title, editTask })
  function start(write = false, template = null) {
    if (write && !writeEnabled()) return
    const b = get()
    const list = allowed(write)
    const entries = (template?.items || []).map((v) => {
      const a = b.accounts.find((e) => e.id === v.account_id) || {
        id: v.account_id,
        name: '账号已移除',
        missing: true,
      }
      return {
        a,
        tool: v.tool,
        args: v.args,
        ...(!list.includes(v.tool) || !validAccount(a, v.tool)
          ? { needs: '账号不可用或工具已变化，请重新指定。' }
          : {}),
      }
    })
    b.custom = {
      write,
      template: template
        ? { template_id: template.template_id, name: template.name, revision: template.revision }
        : null,
      dirty: false,
    }
    b.mode = { key: write ? 'custom_write' : 'custom_read', label: write ? '自定义提交' : '自定义查询' }
    b.entries = entries
    b.receipt = null
    return redraw('compose')
  }
  function fromQuick() {
    const b = get()
    const tool = b.mode.key
    if (b.phase !== 'read' || !['courses', 'classroom', 'attendance'].includes(tool)) return
    b.entries = b.entries.map((e) => ({
      a: e.a,
      tool,
      args:
        tool === 'attendance'
          ? { course: e.target.key }
          : tool === 'classroom'
            ? { ongoing: true, limit: 20 }
            : {},
    }))
    b.custom = { write: false, template: null, dirty: true }
    b.mode = { key: 'custom_read', label: '自定义查询' }
    b.receipt = null
    return redraw('compose')
  }
  function launcher() {
    const card = (name, read, ic, fn) =>
      item(
        `${icon(ic)}<div class="grow"><h3>${esc(name)}</h3>${note(read)}</div>${icon('next')}`,
        fn,
        'bp-card',
      )
    return `<div class="bp-launch">${card('自定义查询', `${allowed(false).length} 种查询，逐项编排`, 'search', () => start(false))}
      ${writeEnabled() ? card('自定义提交', `${allowed(true).length} 种操作，统一核对`, 'check', () => start(true)) : ''}
      ${available('batch_templates') ? card('常用查询', '读取已保存的条件', 'star', templates) : ''}</div>`
  }
  function modify(fn) {
    const b = get()
    fn(b.entries)
    b.custom.dirty = true
    b.receipt = null
    b.problem = ''
    return redraw('compose')
  }
  function editTask(old = null, preset = null, save = null) {
    const b = get(),
      w = b.custom.write
    const entry = preset || old
    const choices = allowed(w)
    if (!choices.length) return
    const apply =
      save ||
      ((task) => {
        if (get() !== b || state.page !== 'batch') return
        if (!old && b.entries.length >= 20) throw new Error('每批最多 20 项。')
        if (!validAccount(task.a, task.tool)) throw new Error('请核对账号登录状态。')
        const i = b.entries.indexOf(old)
        if (old && i < 0) throw new Error('任务已经变化，请重新选择。')
        close()
        if (w) sheet.replaceChildren()
        return modify((list) => (i < 0 ? list.push(task) : list.splice(i, 1, task)))
      })
    const actorOptions = b.accounts
      .map(
        (a) =>
          `<option value="${esc(a.id)}" ${a.id === entry?.a.id ? 'selected' : ''} ${a.error || (w && !ready(a)) ? 'disabled' : ''}>${esc(idName(a))}${ready(a) ? '' : ' · 未登录'}</option>`,
      )
      .join('')
    const choicesFor = (keyword, active) => {
      const opts = []
      const extra = choices.filter((k) => !Object.hasOwn(all, k))
      for (const [group, keys] of [
        ...Object.entries(groups).map(([key, v]) => [key, Object.keys(v)]),
        ['其他', extra],
      ]) {
        const hits = keys.filter(
          (k) =>
            choices.includes(k) &&
            (k + ' ' + title(k) + ' ' + group).toLowerCase().includes(keyword.toLowerCase()),
        )
        if (hits.length)
          opts.push(
            `<optgroup label="${esc(group)}">${hits.map((k) => form.option(k, title(k), active)).join('')}</optgroup>`,
          )
      }
      return `<option value="">${opts.length ? '请选择操作' : '没有匹配的操作'}</option>` + opts.join('')
    }
    const n = modal(
      old ? '修改任务' : w ? '添加提交任务' : '添加查询任务',
      `<div class="stack bp-form">
      <label>执行账号<select id="bp-account" required><option value="">请选择账号</option>${actorOptions}</select></label>
      <label>搜索操作<input id="bp-find" type="search" autocomplete="off" placeholder="${w ? '例如，作业、评分' : '例如，课表、成绩、通知'}"></label>
      <label>操作<select id="bp-tool" required>${choicesFor('', entry?.tool)}</select></label>
      <div id="bp-fields" class="stack"></div><div id="bp-editor-actions"></div></div>`,
    )
    function update() {
      const actor = b.accounts.find((a) => a.id === $('#bp-account').value),
        tool = $('#bp-tool').value
      const area = $('#bp-fields'),
        actions = $('#bp-editor-actions')
      area.innerHTML = ''
      actions.innerHTML = footer(btn('取消', close, 'btn-outline'), '')
      if (!tool || !actor) return
      const toolSpec = spec(tool)
      if (!validAccount(actor, tool)) {
        area.innerHTML = hint('该账号未登录或暂不可用，请重新选择。')
        return
      }
      const same = actor.id === entry?.a.id && tool === entry?.tool
      const seed = same ? entry.args : {}
      area.innerHTML =
        note(toolSpec.description) +
        form.readFields(toolSpec, actor, seed, w ? writer.baseKeys : null) +
        (tool === 'prepare_discussion'
          ? `<label class="ac-option"><input type="checkbox" id="bp-replies"${same && seed.reply_id ? ' checked' : ''}>读取同学公开回复以指定回复对象</label>`
          : '') +
        (w && writer.paper(tool) ? hint('打开作答页可能开始计时或留下记录。仅在本人确认后继续。') : '')
      const next = async () => {
        if (n !== state.dialog || get() !== b) return
        const args = form.collect(area, toolSpec)
        if (!args) return
        if (!w) return apply({ a: actor, tool, args })
        const locked = [...sheet.querySelectorAll('input,select,button')].filter((el) => !el.disabled)
        locked.forEach((el) => (el.disabled = true))
        try {
          await writer.details(actor, tool, args, old, apply, $('#bp-replies')?.checked === true)
        } finally {
          locked.forEach((el) => (el.disabled = false))
        }
      }
      actions.innerHTML = footer(
        btn('取消', close, 'btn-outline'),
        btn(
          w ? (writer.paper(tool) ? '打开作答页并读取题目' : '读取本项要求') : old ? '保存任务' : '加入清单',
          next,
        ),
      )
    }
    $('#bp-tool').addEventListener('change', update)
    $('#bp-account').addEventListener('change', update)
    $('#bp-find').addEventListener('input', (e) => {
      const results = $('#bp-tool')
      results.innerHTML = choicesFor(e.target.value.trim(), results.value)
      update()
    })
    $('#bp-fields').addEventListener('input', (e) => {
      const k = e.target.dataset.bpField
      const next =
        k === 'course'
          ? ['activity_id', 'chapter_id', 'work_id', 'job_id', 'task_id', 'ref']
          : k === 'task_id'
            ? ['ref']
            : k === 'chapter_id'
              ? ['job_id']
              : k === 'chat_id'
                ? ['message_id']
                : []
      for (const name of next) {
        const f = $('#bp-field-' + name)
        if (f) {
          f.value = ''
          $('#bp-options-' + name).innerHTML = ''
        }
      }
    })
    update()
  }
  function copy(e) {
    const b = get(),
      write = b.custom.write
    const others = b.accounts.filter((a) => a.id !== e.a.id && validAccount(a, e.tool))
    const list = others
      .map(
        (a, i) =>
          `<label class="ac-option"><input type="checkbox" data-bp-copy="${i}"><span>${esc(idName(a))}</span></label>`,
      )
      .join('')
    const confirm = () => {
      const selected = [...sheet.querySelectorAll('[data-bp-copy]:checked')].map(
        (el) => others[Number(el.dataset.bpCopy)],
      )
      if (!selected.length) throw new Error('请明确选择接收任务的账号。')
      if (b.entries.length + selected.length > 20) throw new Error(`还可添加 ${20 - b.entries.length} 项。`)
      const copies = selected.map((a) => {
        const args = write ? writer.base(e.args) : JSON.parse(JSON.stringify(e.args))
        let needs = write ? '请按此账号重新读取要求并填写内容。' : ''
        if (!write)
          for (const k of [
            'cursor',
            'anchor',
            'message_id',
            'chat_id',
            'chat_ids',
            'exam_key',
            'notebook_id',
            'ref',
            'offline_id',
            'folder_path',
            'folder_id',
            'folder',
            'include_coordinates',
          ]) {
            if (args[k] != null && args[k] !== '' && args[k] !== false) {
              delete args[k]
              needs = '已清除原账号的专属条件，请逐项核对并保存。'
            }
          }
        return { a, tool: e.tool, args, needs }
      })
      close()
      return modify((rows) => rows.push(...copies))
    }
    modal(
      '复制到其他账号',
      `<div class="stack">${note(`${e.a.name} · ${title(e.tool)}`)}
      ${hint(write ? '仅复制操作与目标编号。每个账号要重新核对目标，签到材料、答卷、附件和正文都不会复制。' : '仅复制查询条件，不复制查询结果、精确坐标开关和原账号的会话定位信息。', 'info')}
      ${list || empty('没有其他可用账号。')}${footer(btn('取消', close, 'btn-outline'), list ? btn('复制所选', confirm) : '')}</div>`,
    )
  }
  function describe(e) {
    const part = Object.entries(get().custom.write ? writer.base(e.args) : e.args)
      .map(([k, v]) => `${label(k)} ${['cursor', 'exam_key', 'ref'].includes(k) ? '已指定' : display(v)}`)
      .join(' · ')
    return [e.caption, part].filter(Boolean).join(' · ') || '使用默认参数'
  }
  function showValues(value, depth = 0) {
    if (value == null || typeof value !== 'object')
      return `<span class="details">${esc(display(value))}</span>`
    const array = Array.isArray(value)
    const list = Object.entries(value)
    if (!list.length) return note('无记录')
    const chunk = (i) => {
      const part = list
        .slice(i, i + 32)
        .map(([k, v]) => {
          const name = array ? String(Number(k) + 1) : label(k)
          if (v && typeof v === 'object') {
            const headline = [
              v.title || v.name || v.course_name || v.sender || v.day || v.time,
              v.status,
              v.key,
            ]
              .filter((s) => typeof s === 'string')
              .join(' · ')
            return `<details class="bp-sub"><summary>${esc(name)} · ${esc(headline || Object.keys(v).length + ' 项')}</summary>${showValues(v, depth + 1)}</details>`
          }
          return `<div class="bp-detail"><small>${esc(name)}</small>${showValues(v, depth + 1)}</div>`
        })
        .join('')
      return (
        part +
        (i + 32 < list.length ? btn('继续显示', (el) => (el.outerHTML = chunk(i + 32)), 'text', 'next') : '')
      )
    }
    return `<div class="stack tight bp-data">${chunk(0)}</div>`
  }
  function summary(row) {
    const data = row.result
    if (!data) return ''
    const list = Array.isArray(data)
      ? data
      : data.items || data.lessons || data.files || data.messages || data.chats
    const titles = Array.isArray(list)
      ? list
          .slice(0, 3)
          .map((v) => v?.title || v?.name || v?.course?.name || v?.sender || v?.day || v?.time)
          .filter(Boolean)
      : []
    const caption = Array.isArray(list)
      ? `${list.length} 条${titles.length ? ' · ' + titles.join('、') : ''}`
      : data.name ||
        data.account?.name ||
        data.status ||
        (data.complete === false ? '存在未核实范围' : '已读取结果')
    return (
      `<p class="trunc">${esc(caption)}</p>` +
      (row.status === 'partial' ? note('本次结果不完整，请查看漏查范围和分页信息。') : '')
    )
  }
  const info = (e) =>
    modal(
      `${e.a.name} · ${title(e.tool)}`,
      `<div class="stack">${note(describe(e))}${showValues(e.row.result)}</div>`,
    )
  function nextPage(e) {
    const result = e.row?.result
    if (!result) return null
    const fields = spec(e.tool).schema.properties
    for (const [k, v] of [
      ['offset', result.next_offset],
      ['cursor', result.next_cursor],
      ['page', result.next_page],
    ]) {
      if (!Object.hasOwn(fields, k)) continue
      if (
        k === 'cursor'
          ? typeof v !== 'string' || !v || v === e.args.cursor
          : !Number.isSafeInteger(v) || v <= (e.args[k] || 0)
      )
        continue
      return { ...e.args, [k]: v }
    }
    return null
  }
  function task(e, i, b) {
    const write = b.custom.write
    const row = e.row
    const problem = e.needs || e.problem || row?.error?.message || row?.error?.code
    const remove = () => {
      const discard = () => {
        close()
        return modify((rows) => rows.splice(i, 1))
      }
      if (!write || e.needs) return discard()
      modal(
        '移除提交任务',
        note(`${idName(e.a)} · ${title(e.tool)} · ${describe(e)}`) +
          hint('当前填写的内容会清空。此操作不会提交到平台。') +
          footer(btn('取消', close, 'btn-outline'), btn('确认移除', discard, 'btn danger')),
      )
    }
    const move = (n) =>
      modify((rows) => {
        const [entry] = rows.splice(i, 1)
        rows.splice(i + n, 0, entry)
      })
    const canRun = !e.needs && validAccount(e.a, e.tool)
    const after = !write && canRun && b.entries.length < 20 ? nextPage(e) : null
    return `<article class="panel stack bp-task" data-bp-row="${i}">
      <div class="row between wrap"><div class="row"><span class="bp-index">${i + 1}</span><div class="grow"><small>${esc(idName(e.a))}</small><h3>${esc(title(e.tool))}</h3></div></div>
      ${e.needs ? pill('待核对', 'warn') : row ? status(row.status) : pill(write ? '待预览' : '待查询', 'neutral')}</div>
      ${note(describe(e))}
      ${problem ? hint(problem, 'error') : ''}
      ${row?.result && !write ? `<div class="bp-result">${summary(row)}${btn('查看结果', () => info(e), 'text', 'next')}</div>` : ''}
      <div class="bp-controls">${btn(e.needs ? '核对并填写' : '编辑', () => editTask(e), 'text')}
        ${b.entries.length < 20 ? btn('复制到其他账号', () => copy(e), 'text') : ''}
        ${!write && canRun ? btn(row ? '重查此项' : '查询此项', () => query([e]), 'text', 'sync') : ''}
        ${after ? btn('追加下一页', () => modify((rows) => rows.splice(i + 1, 0, { a: e.a, tool: e.tool, args: after })), 'text', 'next') : ''}
        ${i ? btn('上移', () => move(-1), 'text') : ''}
        ${i + 1 < b.entries.length ? btn('下移', () => move(1), 'text') : ''}
        ${btn('移除', remove, 'text ac-remove')}</div>
      </article>`
  }
  function moves(steps) {
    if (steps.length < 1 || steps.length > 20) throw new Error('每批需要 1–20 项。')
    for (const e of steps)
      if (e.needs || !validAccount(e.a, e.tool) || !allowed(get().custom.write).includes(e.tool))
        throw new Error('请先核对清单中待补充的项目。')
    return steps.map(payload)
  }
  function query(steps) {
    const items = moves(steps)
    return run('正在逐项查询…', async () => {
      const data = await batchCall('batch_read', { items })
      validateRows(data, items)
      steps.forEach((e, i) => {
        e.row = data.items[i]
      })
      return 'compose'
    })
  }
  async function prepare() {
    const b = get()
    if (!b.custom.write || !writeEnabled()) return
    const items = moves(b.entries)
    return run('正在生成整批预览，尚未提交…', async () => {
      b.receipt = null
      for (const entry of b.entries) {
        delete entry.row
        delete entry.problem
      }
      try {
        const data = await batchCall('batch_prepare', { items })
        b.receipt = { batch_id: data.batch_id }
        validateRows(data, items)
        if (data.status !== 'pending') {
          b.entries.forEach((e, i) => {
            const { error, status } = data.items[i]
            e.row = { error, status }
          })
          b.problem = '未能生成完整预览，整批没有提交。修改失败项后可重新预览。'
          b.receipt = null
          return 'compose'
        }
        if (
          !data.batch_id ||
          !data.target ||
          !Number.isFinite(data.expires_at) ||
          data.items.some((r, i) => !validPreview(r, b.entries[i]))
        )
          throw new Error('预览缺少账号、目标或内容，请取消这份预览。')
        b.receipt = data
        b.problem = ''
        return 'review'
      } catch (e) {
        b.problem = e instanceof TypeError ? '未收到主机的完整答复，请检查批次记录。' : e.message
        b.receipt = { batch_id: b.receipt?.batch_id }
        return 'interrupted'
      }
    })
  }
  function validPreview(r, e) {
    const p = r.preview,
      v = p?.preview
    if (
      r.status !== 'pending' ||
      !p?.account ||
      p.account_id !== e.a.id ||
      p.account_name !== e.a.name ||
      !p.target ||
      !v
    )
      return false
    const action = writer.paper(e.tool)
      ? e.args.mode === 'draft'
        ? 'draft'
        : e.tool === 'prepare_homework'
          ? 'submit'
          : 'quiz'
      : e.tool.slice(8)
    if (p.action !== action || !p.target.includes(`[${e.args.course}]`)) return false
    const id = e.args.activity_id || e.args.work_id || e.args.job_id
    if (!p.target.includes(`[${id}]`)) return false
    if (e.tool === 'prepare_discussion' && v.message !== e.args.message) return false
    if (e.tool === 'prepare_group_submit' && v.text !== e.args.text) return false
    if (e.tool === 'prepare_rating' && JSON.stringify(v.scores) !== JSON.stringify(e.args.scores))
      return false
    if (e.args.answers && !v.answers) return false
    const target = v.form || (v.activity && typeof v.activity === 'object' ? v.activity : v)
    if (target.course != null && target.course !== e.args.course) return false
    if (target.activity != null && typeof target.activity === 'string' && target.activity !== id) return false
    return true
  }
  function preview(p) {
    const v = p.preview
    if (v.form?.questions && v.answers)
      return (
        (v.form.anonymity === 'anonymous'
          ? note('平台标记匿名，仍使用本人账号提交。')
          : v.form.anonymity === 'named'
            ? note('平台标记实名。')
            : '') + readPreview({ ...p, action: 'poll' })
      )
    if (p.action === 'checkin')
      return (
        readPreview(p) +
        (v.qr_notice ? hint(v.qr_notice) : '') +
        (v.location?.name ? note(v.location.name) : '')
      )
    if (p.action === 'discussion')
      return (
        hint(v.visibility, 'info') +
        (v.reply_to ? note(`回复对象 · ${v.reply_to.content || v.reply_to.id}`) : '') +
        `<p class="details">${esc(v.message)}</p>`
      )
    if (p.action === 'rating')
      return (
        v.activity.rubric.items
          .map(
            (item, i) => `<p class="details">${esc(item.title)} · ${esc(v.scores[i])} / ${esc(item.max)}</p>`,
          )
          .join('') +
        note(`总分 ${v.total}`) +
        (v.comment ? `<p class="details">${esc(v.comment)}</p>` : '')
      )
    if (p.action === 'buzz')
      return `<p class="details">${esc(v.activity.question || '')}\n${esc(v.effect)}</p>`
    if (p.action === 'group_submit')
      return (
        hint(v.grouped ? `将影响小组「${v.group_name}」。` : '个人任务') +
        `<p class="details">${esc(v.effect)}</p>` +
        (v.file ? showValues(v.file) : '')
      )
    return (
      `<strong>${esc(v.mode)}</strong>${v.unanswered ? hint('未答 ' + v.unanswered + ' 题') : ''}` +
      Object.entries(v.answers || {})
        .map(
          ([k, text]) =>
            `<div class="stack tight">${note('题号 ' + k)}<p class="details">${esc(display(text))}</p></div>`,
        )
        .join('') +
      Object.entries(v.files || {})
        .map(([id, f]) => note(`题号 ${id} · 附件 ${f.name || f}`))
        .join('')
    )
  }
  function clearContent() {
    const b = get()
    if (b?.custom?.write)
      for (const e of b.entries) {
        e.args = {}
        delete e.row
      }
  }
  function render() {
    const b = get(),
      cfg = b.custom,
      rows = b.entries,
      write = cfg.write
    const failed = rows.filter((e) => e.row?.status === 'failed' && !e.needs)
    const completed = rows.filter((e) => e.row?.status === 'ok').length
    const drafts = rows.filter((e) => e.needs || !validAccount(e.a, e.tool))
    const add =
      rows.length < 20 ? btn(write ? '添加提交任务' : '添加查询任务', () => editTask(), 'btn', 'add') : ''
    const save =
      !write && can('batch_template_save') && rows.length && !drafts.length
        ? btn('保存常用查询', () => saveTemplate(), 'btn-outline', 'star')
        : ''
    const body = rows.length
      ? rows.map((e, i) => task(e, i, b)).join('')
      : `<div class="panel bp-empty">${icon(write ? 'check' : 'search')}<h3>清单还是空的</h3>${note('先选择一个账号和一项任务，再按需复制到其他账号。')}</div>`
    const send =
      rows.length && !drafts.length
        ? btn(
            write ? '生成批量预览' : '查询全部',
            () => (write ? prepare() : query(rows)),
            'btn',
            write ? 'check' : 'search',
          )
        : ''
    const retry =
      !write && failed.length ? btn('只重查失败项', () => query(failed), 'btn-outline', 'sync') : ''
    const message = write
      ? '每个账号单独填写。只有全部预览成功，才能逐项核对并一次确认。'
      : '每项可以使用不同账号、课程和时间范围。只读模板仅保存查询条件。'
    return `<section class="deck bp-editor">
        <div class="panel stack"><div class="row between wrap"><h2>${esc(cfg.template?.name || '任务清单')}</h2>${pill(`${rows.length} / 20 项`)}</div>
        ${note(message)}<div class="row wrap">${add}${save}${btn('返回快捷模式', leave, 'text')}</div></div>
        ${b.problem ? hint(b.problem, 'error') : ''}
        ${drafts.length ? hint(`有 ${drafts.length} 项需要核对，补齐后才能继续。`) : ''}
        ${body}
        ${rows.length ? `<div class="panel row between wrap bp-footer"><strong>${write ? '待预览 ' + rows.length + ' 项' : `完整查询 ${completed} / ${rows.length} 项`}</strong><div class="row wrap">${retry}${send}</div></div>` : ''}
      </section>`
  }
  function leave() {
    if (!guard('batch')) return startOver()
  }
  function guard(destination) {
    const b = get()
    if (!b?.custom || b.phase !== 'compose' || !b.custom.dirty || !b.entries.length) return false
    modal(
      '放弃本次清单？',
      note('离开将清空本次编辑和查询结果，已保存的常用查询会保留。') +
        footer(
          btn('留在此页', close, 'btn-outline'),
          btn('放弃并离开', () => {
            b.custom.dirty = false
            close()
            return destination === 'batch' ? startOver() : ctx.go(destination)
          }),
        ),
    )
    return true
  }
  function saveTemplate() {
    const b = get(),
      prior = b.custom.template
    if (b.custom.write || !can('batch_template_save')) return
    const items = moves(b.entries)
    const save = async (replace) => {
      const name = $('#bp-template-name').value.trim()
      if (!name) throw new Error('请填写模板名称。')
      const n = state.dialog
      const out = await call('batch_template_save', {
        name,
        items,
        ...(replace ? { template_id: prior.template_id, revision: prior.revision } : {}),
      })
      if (n !== state.dialog || get() !== b) return
      b.custom.template = out
      b.custom.dirty = false
      close()
      toast('已保存本机常用查询')
      return redraw('compose')
    }
    modal(
      '保存常用查询',
      `<div class="stack"><label>模板名称<input id="bp-template-name" maxlength="40" autocomplete="off" value="${esc(prior?.name || '')}"></label>
        ${note('有权访问该主机的用户可查看账号编号、操作和筛选条件。请勿填写敏感关键词。查询结果不会保存。')}
        <div class="bp-template-items">${b.entries.map((e) => note(`${e.a.name} · ${title(e.tool)} · ${describe(e)}`)).join('')}</div>
        ${footer(btn('取消', close, 'btn-outline'), btn(prior ? '另存为新模板' : '确认保存', () => save(false), prior ? 'btn-outline' : 'btn') + (prior ? btn('更新原模板', () => save(true)) : ''))}</div>`,
    )
  }
  async function templates() {
    const n = modal('常用查询', busy())
    const result = await call('batch_templates', {})
    if (state.dialog !== n || !get()) return
    const open = async (t) => {
      const stamp = state.dialog,
        owner = get()
      const row = await call('batch_templates', { template_id: t.template_id })
      if (
        row.template_id !== t.template_id ||
        !Array.isArray(row.items) ||
        !row.items.length ||
        row.items.length > 20 ||
        row.items.some(
          (e) =>
            !e.account_id ||
            !allowed(false).includes(e.tool) ||
            !e.args ||
            Object.hasOwn(e.args, 'account_id'),
        )
      )
        throw new Error('模板中的工具或账号无法核对。')
      if (stamp !== state.dialog || owner !== get() || !sheet.open || row.revision !== t.revision) {
        if (stamp === state.dialog && row.revision !== t.revision)
          throw new Error('模板已更新，请重新打开常用查询。')
        return
      }
      close()
      return start(false, row)
    }
    const remove = (t) => {
      const erase = async () => {
        await call('batch_template_remove', {
          template_id: t.template_id,
          revision: t.revision,
          name: t.name,
        })
        return templates()
      }
      modal(
        '移除常用查询',
        `<p class="details">${esc(t.name)} · ${t.count} 项</p>` +
          footer(btn('取消', templates, 'btn-outline'), btn('确认移除', erase, 'btn danger')),
      )
    }
    modal(
      '常用查询',
      `<div class="stack">${note('点击模板只载入清单，核对后再查询。')}
       ${result.items.map((t) => `<div class="row between bp-saved">${item(`<div class="grow stack tight"><h3>${esc(t.name)}</h3>${note(`${t.accounts} 个账号 · ${t.count} 项`)}</div>${icon('next')}`, () => open(t), 'row grow')}${can('batch_template_remove') ? btn('移除', () => remove(t), 'text ac-remove') : ''}</div>`).join('') || empty('还没有保存的查询。')}
       ${btn(
         '自定义查询',
         () => {
           close()
           return start(false)
         },
         'btn-outline',
         'add',
       )}</div>`,
    )
  }
  return { launcher, render, guard, title, preview, clearContent, fromQuick }
}
