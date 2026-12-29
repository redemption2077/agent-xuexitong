// Confirmation, permission checks and independent readback stay in Rust on every host.
export function createGroupUI({
  $,
  args,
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
            ['小组', d.group_name || '待核实'],
            ['我的身份', showBool(d.is_leader, '组长', '组员')],
            ['提交权限', showBool(d.leader_only, '仅组长', '组员也可提交')],
            ['小组提交', showBool(d.team_submission, '已提交', '尚未提交')],
          ]
        : []),
      ['本人提交', showBool(d.my_submission, '已提交', '尚未提交')],
      ['批阅', showBool(d.graded, '已批阅', '未批阅')],
    ])
    const offer = (op) => available('prepare_group_' + op)
    const home =
      !demo && d.can_open && offer('open')
        ? btn('打开官方任务页', () => preview('group_open', data, '打开任务页'), 'text', 'next')
        : ''
    const intro = `<p class="cl-prompt details">${esc(d.description || '请在官方任务页核对老师的要求。')}</p>${summary}`
    if (!d.can_edit || !(offer('submit') || (!demo && offer('fill')))) {
      const status =
        d.participated === true
          ? shared
            ? '小组已有提交记录，修改前请先与组员核对。'
            : '已有提交记录，请在官方任务页查看。'
          : d.edit_reason || '请在官方任务页核对提交权限。'
      return intro + hint(status, 'info') + home
    }
    const send = (op, label) => {
      const field = $('#group-text')
      const text = field.value
      if (!text.trim()) {
        field.focus()
        return toast('请先写下任务正文。')
      }
      return preview('group_' + op, { ...data, text }, label)
    }
    const label = shared ? '提交小组任务' : '提交个人任务'
    const submit = offer('submit') ? btn('核对' + label, () => send('submit', label)) : ''
    const fill =
      !demo && offer('fill') ? btn('只填入官方页面', () => send('fill', '填入正文'), 'btn-outline') : ''
    return `${intro}
      ${shared ? hint('这份作答会影响全组，请先和组员确认内容。', 'info') : ''}
      <div class="row wrap between"><label for="group-text"><strong>任务正文</strong></label>${note('纯文本 · 最多 3000 字')}</div>
      <textarea id="group-text" rows="5" maxlength="3000" placeholder="写下这次任务的作答内容"></textarea>
      ${note(demo ? '这是离线演示，提交只会更新模拟记录。' : '需要附件或富文本时，请在学习通官方客户端完成。填入文字可能触发平台暂存。')}
      <div class="row between wrap">${home}<div class="row wrap">${fill}${submit}</div></div>`
  }
}
