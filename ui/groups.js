// Confirmation, permission checks and independent readback stay in Rust on every host.
export function createGroupUI({
  $,
  args,
  modal,
  close,
  busy,
  pick,
  stage,
  changed,
  call,
  available,
  state,
  esc,
  btn,
  hint,
  note,
  details,
  showBool,
  preview,
  toast,
}) {
  return function group(a, d) {
    const shared = d.grouped === true
    const demo = !!state.info.demo
    const data = { ...args(a), revision: d.revision }
    const summary = details([
      ['作答方式', showBool(d.grouped, '小组共同提交', '个人提交')],
      ...(shared
        ? [
            ['小组', d.unassigned ? '尚未分组' : d.group_name || '待核实'],
            ['我的身份', d.unassigned ? '' : showBool(d.is_leader, '组长', '组员')],
            ['提交权限', d.unassigned ? '' : showBool(d.leader_only, '仅组长', '组员也可提交')],
            ['小组提交', d.unassigned ? '' : showBool(d.team_submission, '已提交', '尚未提交')],
          ]
        : []),
      ['本人提交', d.unassigned ? '' : showBool(d.my_submission, '已提交', '尚未提交')],
      ['批阅', d.unassigned ? '' : showBool(d.graded, '已批阅', '未批阅')],
    ])
    const offer = (op) => available('prepare_group_' + op)
    const home =
      !demo && d.can_open && offer('open')
        ? btn('打开官方任务页', () => preview('group_open', data, '打开任务页'), 'text', 'next')
        : ''
    const intro = `<p class="cl-prompt details">${esc(d.description || '请在官方任务页核对老师的要求。')}</p>${summary}`
    if (d.unassigned) {
      const team = (op, name) => {
        const value = name.trim()
        if (!value) return toast('请填写准确的小组名。')
        return preview(
          'group_' + op,
          { ...data, group_name: value },
          op === 'create' ? '新建分组' : '加入小组',
        )
      }
      let choices = ''
      if (d.can_join && offer('join')) {
        const rows = d.group_choices || []
        choices = rows.length
          ? '<div class="list">' +
            rows
              .map((g) => {
                const number =
                  g.members == null
                    ? ''
                    : String(g.members) + (g.capacity ? ' / ' + g.capacity : '') + ' 人'
                const button = g.available
                  ? btn('加入', () => team('join', g.name), 'btn-outline')
                  : note('暂不可加入')
                return (
                  '<div class="lineitem between"><div class="grow stack tight"><strong class="details">' +
                  esc(g.name) +
                  '</strong>' +
                  note(number) +
                  '</div>' +
                  button +
                  '</div>'
                )
              })
              .join('') +
            '</div>'
          : '<label>要加入的小组<input id="group-join" maxlength="60" placeholder="填写官方页面上的完整组名"></label>' +
            btn('核对加入小组', () => team('join', $('#group-join').value), 'btn-outline')
      }
      const create =
        d.can_create && offer('create')
          ? '<label>新建分组<input id="group-create" maxlength="60" placeholder="填写新组名"></label>' +
            note('请先按老师要求确认你是建组人。仅创建本人的小组，不会代选组员。') +
            '<div class="row">' +
            btn('核对新建分组', () => team('create', $('#group-create').value), 'btn-outline', 'add') +
            '</div>'
          : ''
      return (
        intro +
        hint(
          choices || create ? '请先完成分组。加入小组后可能无法退出。' : '请先在官方页面核对分组安排。',
          'info',
        ) +
        choices +
        create +
        home
      )
    }
    if (!d.can_edit || !(offer('submit') || (!demo && offer('fill')))) {
      const status =
        d.participated === true
          ? shared
            ? '小组已有提交记录，修改前请先与组员核对。'
            : '已有提交记录，请在官方任务页查看。'
          : d.edit_reason || '请在官方任务页核对提交权限。'
      return intro + hint(status, 'info') + home
    }
    let selected = null
    const seq = state.seq
    const allowed = (f) =>
      /\.(pdf|txt|docx|xlsx|pptx|png|jpe?g)$/i.test(f.name) &&
      (f.size ?? f.bytes) > 0 &&
      (f.size ?? f.bytes) <= 8 * 1024 * 1024
    const fileCaption = (f) =>
      f.name +
      ' · ' +
      (f.bytes >= 1024 * 1024
        ? +(f.bytes / (1024 * 1024)).toFixed(2) + ' MiB'
        : Math.ceil(f.bytes / 1024) + ' KiB')
    const choose = (f) => {
      if (seq !== state.seq) return
      selected = f
      changed()
      const field = $('#group-file')
      if (field) field.textContent = f ? fileCaption(f) : '未选择附件'
    }
    const local = () =>
      pick(async (f) => {
        if (seq !== state.seq) return
        if (!allowed(f)) return toast('仅支持 8 MiB 以内的图片、PDF、TXT 或 Office 文档。')
        const file = await stage(f)
        if (seq === state.seq) choose(file)
      })
    const inbox = async () => {
      const n = modal('选择分组附件', busy())
      const files = await call('inbox')
      if (n !== state.dialog || seq !== state.seq) return
      const buttons = files.files
        .filter(allowed)
        .map((f) =>
          btn(
            fileCaption(f),
            () => {
              close()
              choose(f)
            },
            'notice details',
            'doc',
          ),
        )
        .join('')
      modal(
        '选择分组附件',
        '<div class="list">' + (buttons || note('当前账号没有符合条件的待交文件。')) + '</div>',
      )
    }
    const send = (op, label) => {
      const field = $('#group-text')
      const text = field.value
      if (!text.trim()) {
        field.focus()
        return toast('请先写下任务正文。')
      }
      if (selected && op === 'draft') return toast('草稿只保存正文。请先移除附件或改用提交。')
      return preview('group_' + op, { ...data, text, ...(selected ? { file: selected.name } : {}) }, label)
    }
    const label = shared ? '提交小组任务' : '提交个人任务'
    const submit = offer('submit') ? btn('核对' + label, () => send('submit', label)) : ''
    const fill =
      !demo && offer('fill') ? btn('只填入官方页面', () => send('fill', '填入正文'), 'btn-outline') : ''
    const draft = offer('draft')
      ? btn('保存本人草稿', () => send('draft', '保存本人草稿'), 'btn-outline')
      : ''
    const attachment = available('inbox')
      ? '<div class="stack tight"><div class="row between wrap"><strong>附件</strong>' +
        note('可选 · 1 个 · 8 MiB 内') +
        '</div>' +
        '<div class="row wrap">' +
        btn('选择文件', local, 'btn-outline', 'upload') +
        btn('待交文件', inbox, 'btn-outline', 'inbox') +
        btn('移除附件', () => choose(null), 'text') +
        '</div><small id="group-file" class="details">未选择附件</small>' +
        note(
          '支持 PNG、JPEG、PDF、TXT、DOCX、XLSX、PPTX。选择文件会先存入本账号的待交目录，移除不会删除该副本。',
        ) +
        '</div>'
      : ''
    return (
      intro +
      (shared ? hint('这份作答会影响全组，请先和组员确认内容。', 'info') : '') +
      '<div class="row wrap between"><label for="group-text"><strong>任务正文</strong></label>' +
      note('纯文本 · 最多 3000 字') +
      '</div>' +
      (d.my_draft ? note('已载入本人未提交的草稿。修改前请核对内容。') : '') +
      '<textarea id="group-text" rows="5" maxlength="3000" placeholder="写下这次任务的作答内容">' +
      esc(d.my_draft || '') +
      '</textarea>' +
      attachment +
      note(
        demo
          ? '这是离线演示，提交只会更新模拟记录。'
          : '官方编辑区可能自动暂存。确认带附件的操作后，页面可能立即上传文件。',
      ) +
      '<div class="row wrap between">' +
      home +
      '<div class="row wrap">' +
      fill +
      draft +
      submit +
      '</div></div>'
    )
  }
}
