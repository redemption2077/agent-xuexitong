import { createCourseSquareUI } from './course-square.js'
// All writes, including personal display preferences, go through the same single-use preview.
export function createEnrollmentUI(ctx) {
  const {
    $,
    sheet,
    state,
    esc,
    btn,
    item,
    line,
    hint,
    empty,
    badge,
    pill,
    busy,
    icon,
    pretty,
    modal,
    close,
    toast,
    call,
    available,
    go,
    currentId,
    courseCard,
  } = ctx
  const can = (name) => !state.info.read_only && available('prepare_course_' + name)
  let showSquare = false
  const changeSection = (open) => {
    showSquare = open
    return go('enrollment')
  }
  const square = createCourseSquareUI(ctx, () => changeSection(false))
  const cancel = () => btn('取消', close, 'btn-outline')
  const footer = (...items) => '<footer class="en-footer">' + items.join('') + '</footer>'
  const owner = () =>
    [state.info.status.data?.account_name, state.info.status.data?.account?.name]
      .filter((v, i, a) => v && a.indexOf(v) === i)
      .join(' · ')
  const known = (v, fallback = '未提供') => (v === '' || v == null ? fallback : String(v))
  const identity = (c) =>
    '<div class="en-identity">' +
    badge('book') +
    '<div class="grow"><h3>' +
    esc(c.name) +
    '</h3><p>' +
    esc([c.class_name, c.teacher, c.key].filter(Boolean).join(' · ')) +
    '</p></div></div>'
  const facts = (pairs) =>
    '<dl class="en-facts">' +
    pairs.map(([title, value]) => '<dt>' + esc(title) + '</dt><dd>' + esc(known(value)) + '</dd>').join('') +
    '</dl>'
  const match = (version, id) => sheet.open && version === state.dialog && id === currentId()
  const classes = [
    ['visible', '我的课程', (r) => !r.archived],
    ['pinned', '已置顶', (r) => r.pinned && !r.archived],
    ['archive', '本机归档', (r) => r.archived],
  ]
  let tab = 'visible'

  function receipt(plan, result) {
    state.courses = null
    const local = result.scope === 'local'
    if (plan.action === 'course_archive') tab = result.archived ? 'archive' : 'visible'
    if (plan.action === 'course_join') tab = 'visible'
    const summary = result.verified
      ? pill(local ? '本机已核实' : '平台已核实', 'good')
      : pill('请核对课程状态', 'warn')
    const done = async () => {
      close()
      if (state.page === 'enrollment' || state.page === 'book') await go(state.page)
    }
    modal(
      '操作结果',
      summary +
        '<strong class="details">' +
        esc(plan.target) +
        '</strong><p>' +
        esc(result.message) +
        '</p>' +
        '<details><summary>查看操作记录</summary>' +
        pretty(result) +
        '</details>' +
        footer(btn('完成', done)),
    )
  }

  function review(plan, id) {
    const row = plan.preview
    const leaving = plan.action === 'course_leave'
    const local = row.scope === 'local'
    let pending = true
    const abandon = () => {
      if (pending) {
        pending = false
        call('cancel', { ticket: plan.ticket }, id).catch(() => {})
      }
    }
    const consume = async (apply) => {
      if (!pending || id !== currentId()) return
      pending = false
      sheet.removeEventListener('close', abandon)
      const n = modal('课程管理', busy(apply ? '正在执行并核对结果…' : '正在取消预览…'))
      try {
        if (!apply) {
          await call('cancel', { ticket: plan.ticket }, id)
          if (match(n, id)) {
            close()
            toast('已取消')
          }
          return
        }
        const result = await call('confirm', { ticket: plan.ticket, target: plan.target }, id)
        state.courses = null
        if (match(n, id)) receipt(plan, result)
      } catch (e) {
        state.courses = null
        if (!match(n, id)) return
        const uncertain = apply && !['STALE', 'REJECTED', 'NOT_PENDING'].includes(e.code)
        modal(
          '请核对操作',
          hint(e.message, 'error') +
            (uncertain ? hint('结果尚未核实。请先查看本人课程和操作记录，勿重复执行。') : '') +
            '<small class="details">操作编号 ' +
            esc(plan.ticket) +
            '</small>' +
            footer(btn('查看课程管理', () => go('enrollment'), 'btn-outline')),
        )
      }
    }
    modal(
      '核对操作',
      '<div class="row wrap">' +
        pill(local ? '仅本机' : '学习通') +
        '<span class="quiet">' +
        esc([plan.account_name, plan.account].filter((v, i, a) => v && a.indexOf(v) === i).join(' · ')) +
        '</span></div><strong class="details">' +
        esc(plan.target) +
        '</strong>' +
        (row.key ? identity(row) : '') +
        hint(row.message, leaving ? 'error' : 'info') +
        (row.in_selected_term ? hint('该课程在当前学期范围中，退出后请重新选择本学期。') : '') +
        '<small>本次预览在 ' +
        esc(plan.valid_seconds) +
        ' 秒内有效。确认后只执行一次。</small>' +
        footer(
          btn('放弃', () => consume(false), 'btn-outline'),
          btn(leaving ? '确认退出课程' : '确认执行一次', () => consume(true), leaving ? 'btn danger' : 'btn'),
        ),
    )
    sheet.addEventListener('close', abandon, { once: true })
  }

  async function preview(action, args, invitation = false) {
    const id = currentId()
    const n = modal('课程管理', busy(invitation ? '正在核对邀请码和班级…' : '正在核对课程…'))
    try {
      if (invitation) {
        const resolved = await call('course_invitation', args, id)
        if (!match(n, id)) return
        if (resolved.already_joined) {
          modal('已加入该班级', identity(resolved) + footer(btn('查看课程', () => details(resolved))))
          return
        }
        if (!resolved.complete) throw new Error('个人课程清单不完整，暂时无法加入。')
        args.revision = resolved.revision
      }
      const plan = await call('prepare_course_' + action, args, id)
      if (!match(n, id)) {
        await call('cancel', { ticket: plan.ticket }, id).catch(() => {})
        return
      }
      if (plan.account_id !== id || plan.state !== 'preview')
        throw new Error('未核对当前账号，请刷新后再试。')
      review(plan, id)
    } catch (e) {
      if (match(n, id)) {
        modal(
          '暂时无法预览',
          hint(e.message, 'error') +
            footer(
              btn('返回课程管理', () => go('enrollment'), 'btn-outline'),
              invitation ? btn('重新填写', join) : '',
            ),
        )
      }
    }
  }

  function join() {
    if (!can('join')) return
    const submit = () => {
      const field = $('#en-code')
      const code = field.value.trim()
      if (!/^[0-9A-Za-z]{4,24}$/.test(code)) throw new Error('请填写 4 到 24 位字母或数字邀请码。')
      field.value = ''
      return preview('join', { code }, true)
    }
    modal(
      '邀请码加课',
      '<small class="details">当前账号 · ' +
        esc(owner()) +
        '</small><label>班级邀请码<input id="en-code" autocomplete="off" autocapitalize="off" spellcheck="false" maxlength="24" placeholder="输入本人收到的邀请码"></label>' +
        (state.info.demo ? hint('离线演示可使用 24681357 加入「摄影基础」。', 'info') : '') +
        '<p class="quiet">先查看课程和班级信息，确认后才会加入。请勿转发邀请码。</p>' +
        footer(cancel(), btn('核对课程', submit)),
    )
    $('#en-code').focus()
    $('#en-code').addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) sheet.querySelector('.en-footer .btn').click()
    })
  }

  function folderForm(folder) {
    const submit = () => {
      const name = $('#en-folder-name').value.trim()
      if (!name || [...name].length > 32) throw new Error('文件夹名称须为 1 到 32 个字符。')
      return preview('folder', { name, folder_id: folder?.id || '' })
    }
    modal(
      folder ? '重命名文件夹' : '新建文件夹',
      '<label>课程文件夹名称<input id="en-folder-name" autocomplete="off" value="' +
        esc(folder?.name) +
        '" placeholder="例如 本学期选修"></label><small>保存至当前账号的学习通课程列表。</small>' +
        footer(cancel(), btn('生成预览', submit)),
    )
    $('#en-folder-name').focus()
  }

  function folders(list) {
    modal(
      '管理文件夹',
      '<div class="list">' +
        (list
          .filter((f) => f.id !== '-1')
          .map((f, i) =>
            line(
              'file',
              f.name,
              f.count + ' 门课程',
              () => folderForm(f),
              i,
              '<span class="text">重命名</span>',
            ),
          )
          .join('') || empty('暂无文件夹')) +
        '</div>' +
        footer(btn('新建文件夹', () => folderForm(), 'btn', 'add')),
    )
  }

  async function move(c) {
    const id = currentId()
    const n = modal('移动到文件夹', busy())
    const data = await call('course_library', {}, id)
    if (!match(n, id)) return
    const destinations = data.folders.filter((f) => f.id !== c.folder_id)
    modal(
      '移动到文件夹',
      identity(c) +
        '<small>当前位置 · ' +
        esc(c.folder) +
        '</small><div class="list">' +
        (destinations
          .map((f, i) =>
            line(
              'file',
              f.name,
              f.count + ' 门课程',
              () => preview('move', { course: c.key, folder_id: f.id, revision: c.revision }),
              i,
            ),
          )
          .join('') || empty('暂无其他文件夹')) +
        '</div>' +
        (can('folder') ? footer(btn('新建文件夹', () => folderForm(), 'btn-outline', 'add')) : ''),
    )
  }

  function leave(c) {
    const next = () => {
      if (!$('#en-loss').checked) throw new Error('请先核对退课风险。')
      return preview('leave', { course: c.key, revision: c.revision, acknowledge_loss: true })
    }
    modal(
      '退出课程前请核对',
      identity(c) +
        hint(
          '退课可能清除本班学习记录和成绩。重新加课未必能恢复。如只想隐藏课程，请使用本机归档。',
          'error',
        ) +
        '<label class="en-check"><input type="checkbox" id="en-loss">我已核对班级，并了解学习记录和成绩可能被删除</label>' +
        footer(cancel(), btn('预览退课', next, 'btn danger')),
    )
    const proceed = sheet.querySelector('.en-footer .danger')
    proceed.disabled = true
    $('#en-loss').addEventListener('change', (e) => {
      proceed.disabled = !e.target.checked
    })
  }

  async function details(course) {
    const id = currentId()
    const n = modal('课程信息与管理', busy())
    const c = await call('course_info', { course: course.key }, id)
    if (!match(n, id)) return
    const args = { course: c.key, revision: c.revision }
    const operations = [
      btn('进入课程', () => courseCard(c), 'btn', 'book'),
      can('pin') && c.can_pin
        ? btn(
            c.pinned ? '取消置顶' : '置顶课程',
            () => preview('pin', { ...args, pinned: !c.pinned }),
            'btn-outline',
          )
        : '',
      can('move') && c.can_move ? btn('移动到文件夹', () => move(c), 'btn-outline', 'file') : '',
      can('archive')
        ? btn(
            c.archived ? '从归档恢复' : '本机归档',
            () => preview('archive', { ...args, archived: !c.archived }),
            'btn-outline',
          )
        : '',
    ]
    const status = [
      c.archived ? pill('本机归档', 'neutral') : '',
      c.pinned ? pill('已置顶') : '',
      c.ended ? pill('已结束', 'warn') : '',
      c.platform_filed ? pill('平台已归档', 'neutral') : '',
      c.in_term ? pill('本学期范围', 'good') : '',
    ].join('')
    modal(
      '课程信息与管理',
      identity(c) +
        (status ? '<div class="row wrap">' + status + '</div>' : '') +
        facts([
          ['授课学校', c.school],
          ['班级人数', c.student_count == null ? null : c.student_count + ' 人'],
          ['任务点进度', c.progress ? c.progress.finished + ' / ' + c.progress.total : '暂未核实'],
          ['课程时间', [c.begin_date, c.end_date].filter(Boolean).join(' 至 ')],
          ['文件夹', c.folder],
          ['当前账号', owner()],
        ]) +
        (c.warning ? hint(c.warning) : '') +
        '<div class="en-actions">' +
        operations.join('') +
        '</div>' +
        (can('leave')
          ? '<div class="en-withdraw">' +
            (c.can_leave
              ? btn('退出课程', () => leave(c), 'text')
              : '<small>此课程未开放退课，或平台未返回明确权限。</small>') +
            '</div>'
          : ''),
    )
  }

  function row(c, index) {
    return item(
      badge('book', index) +
        '<div class="en-title grow"><h3 class="trunc">' +
        esc(c.name) +
        '</h3><small class="trunc">' +
        esc([c.teacher, c.class_name, c.key].filter(Boolean).join(' · ')) +
        '</small></div><div class="en-tags">' +
        (c.pinned ? pill('置顶') : '') +
        (c.ended ? pill('已结束', 'neutral') : '') +
        (c.platform_filed ? pill('平台已归档', 'neutral') : '') +
        (c.folder && c.folder_id !== '-1'
          ? '<span class="en-location trunc">' + icon('file') + esc(c.folder) + '</span>'
          : '') +
        '</div>' +
        icon('next'),
      () => details(c),
      'en-row',
    )
  }

  async function page() {
    if (showSquare || !state.info.status.data?.stored_session) return square.page()
    const request = state.seq
    const data = await call('course_library')
    const items = data.items
    const folderOptions = data.folders
      .map((f) => '<option value="' + esc(f.id) + '">' + esc(f.name) + ' · ' + esc(f.count) + '</option>')
      .join('')
    function filter() {
      const root = $('#en-library')
      if (!root || request !== state.seq) return
      const query = $('#en-search').value.trim().toLowerCase()
      const folder = $('#en-folder')?.value || ''
      const show = classes.find(([key]) => key === tab)[2]
      let count = 0
      root.querySelectorAll('.en-row').forEach((el, i) => {
        const c = items[i]
        const matches =
          !query ||
          [c.name, c.class_name, c.key, c.teacher, c.school, c.folder].some((s) =>
            s?.toLowerCase().includes(query),
          )
        const visible = show(c) && (!folder || c.folder_id === folder) && matches
        el.hidden = !visible
        if (visible) count++
      })
      root
        .querySelectorAll('.en-tab')
        .forEach((el, i) => el.setAttribute('aria-pressed', String(classes[i][0] === tab)))
      $('#en-count').textContent = count + ' 门'
      $('#en-none').hidden = count > 0
      $('#en-note').hidden = tab !== 'archive'
    }
    function mount() {
      if (request !== state.seq || !$('#en-library')) return
      $('#en-search').addEventListener('input', filter)
      $('#en-folder')?.addEventListener('change', filter)
      filter()
    }
    const toolbar =
      '<div class="en-toolbar"><label class="en-search">' +
      icon('search') +
      '<input type="search" id="en-search" aria-label="搜索课程" placeholder="搜课程、班级、教师或学校"></label>' +
      (folderOptions
        ? '<select id="en-folder" aria-label="课程文件夹"><option value="">全部文件夹</option>' +
          folderOptions +
          '</select>'
        : '') +
      (can('folder') && data.complete
        ? btn('管理文件夹', () => folders(data.folders), 'btn-outline', 'file')
        : '') +
      (can('join') ? btn('邀请码加课', join, 'btn', 'add') : '') +
      (available('course_square')
        ? btn('课程广场', () => changeSection(true), 'btn-outline en-discover', 'book')
        : '') +
      '</div>'
    const tabs =
      '<div class="en-tabs">' +
      classes
        .map(([key, label, matches]) =>
          btn(
            label + ' ' + items.filter(matches).length,
            () => {
              tab = key
              filter()
            },
            'en-tab',
          ),
        )
        .join('') +
      '</div>'
    const html =
      '<div id="en-library" class="deck">' +
      toolbar +
      (data.warning ? hint(data.warning) : '') +
      '<section class="panel en-panel"><div class="row between">' +
      tabs +
      '<small id="en-count" aria-live="polite"></small></div>' +
      '<p id="en-note" class="quiet" hidden>仅从本机「我的课程」收起，待办和学习通原课程保持不变。退出本机登录时清除归档设置。</p>' +
      '<div class="en-rows">' +
      items.map(row).join('') +
      '</div><p id="en-none" class="empty" hidden>此范围内暂无匹配课程</p></section></div>'
    return { html, mount }
  }
  function reviewScan(plan) {
    if (plan?.action !== 'course_join' || plan.state !== 'preview' || plan.account_id !== currentId()) {
      throw new Error('扫码预览与本机账号不一致，请重新核对。')
    }
    review(plan, currentId())
  }
  return { page, details, join, reviewScan }
}
