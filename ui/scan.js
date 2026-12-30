// QR content is never rendered back to a user, copied into navigation state,
// logs or browser storage. Only explicit user clicks may start an account read.
export function createScanUI(ctx) {
  const {
    $,
    state,
    sheet,
    call,
    api,
    available,
    currentId,
    modal,
    btn,
    item,
    line,
    busy,
    empty,
    esc,
    icon,
    hint,
    pill,
    go,
    scanBook,
    scanClass,
    scanJoin,
    courseCard,
    courseSection,
    liveDetail,
  } = ctx
  const MAX = 12 * 1024 * 1024
  const signed = () => Boolean(state.info?.status?.data?.stored_session)
  const here = (n, id) => n === state.dialog && sheet.open && currentId() === id
  const back = () => btn('重新识别', () => open(), 'btn-outline', 'back')
  const notice = (text) => '<p class="quiet details">' + esc(text) + '</p>'
  const row = (content) => '<div class="row wrap">' + content + '</div>'
  const panel = (name, text, actions) =>
    '<div class="scan-result">' + icon(name) + notice(text) + '</div>' + row(actions + back())
  function shield(source) {
    // The surrounding SPA stores button callbacks until the next navigation.
    // Drop raw text as soon as the scan sheet closes, even without navigation.
    let local = source
    sheet.addEventListener(
      'close',
      () => {
        local = null
      },
      { once: true },
    )
    return () => {
      if (!local) throw new Error('本次扫码已关闭，请重新识别。')
      return { ...local }
    }
  }
  async function step(title, request, render) {
    const id = currentId(),
      n = modal(title, busy())
    try {
      const value = await request(id)
      if (!here(n, id)) {
        if (value?.state === 'preview') await call('cancel', { ticket: value.ticket }, id).catch(() => {})
        return
      }
      return await render(value, id)
    } catch (e) {
      if (here(n, id)) modal(title, hint(e.message || '无法识别，请重新选择。', 'error') + back())
    }
  }
  function chooseCourse(view, r, source) {
    if (view === 'checkin') return scanClass(r, source())
    if (view === 'live') return liveDetail({ course: r.course.key, activity_id: r.id })
    if (view === 'course') return courseCard(r.course)
    const label = {
      materials: '课程资料',
      homework: '课程作业',
      chapters: '课程章节',
      announcements: '课程公告',
      activities: '课堂活动',
    }[view]
    if (!label) throw new Error('无法核实课程类型。')
    return courseSection(r.course, view, label)
  }
  function match(source, offset = 0) {
    return step(
      '匹配本人课程',
      (id) => call('scan_matches', { ...source(), offset, limit: 10 }, id),
      (data) => {
        const action =
          data.view === 'checkin' ? '核对现场活动' : data.view === 'live' ? '核对直播场次' : '选择课程与班级'
        const rows = data.items
          .map((r, i) =>
            line(
              data.view === 'checkin' ? 'scan' : data.view === 'live' ? 'liveclass' : 'book',
              r.title || r.course.name,
              [r.title ? r.course.name : '', r.course.key, r.status].filter(Boolean).join(' · '),
              () => chooseCourse(data.view, r, source),
              i,
            ),
          )
          .join('')
        modal(
          action,
          notice('仅显示当前账号内匹配的记录。选择后进入详情，不会自动提交或播放。') +
            (data.errors.length ? hint(data.errors.length + ' 门课未能读取，结果不完整。') : '') +
            '<div class="list">' +
            (rows || empty('这批课程没有对应记录')) +
            '</div>' +
            row(
              (offset ? btn('上一批', () => match(source, Math.max(0, offset - 10)), 'subtle') : '') +
                (data.next_offset != null
                  ? btn('继续匹配', () => match(source, data.next_offset), 'btn')
                  : '') +
                back(),
            ),
        )
      },
    )
  }
  function invitation(source) {
    return step(
      '核对班级邀请',
      (id) => call('scan_invitation', source(), id),
      (info) => {
        const card =
          '<div class="scan-invite"><strong class="details">' +
          esc(info.name) +
          '</strong>' +
          notice([info.teacher, info.class_name, info.key].filter(Boolean).join(' · ')) +
          '</div>'
        const check = () =>
          step(
            '准备加课预览',
            (id) => call('prepare_scan_join', { ...source(), revision: info.revision }, id),
            (plan) => scanJoin(plan),
          )
        modal(
          '核对班级邀请',
          card +
            (info.already_joined
              ? pill('已加入该班级', 'good')
              : !info.complete
                ? hint('课程清单不完整，请稍后重新核对。')
                : notice('请核对课程和班级。下一步只创建预览。')) +
            row(
              (info.already_joined
                ? btn('查看课程', () => courseCard(info))
                : info.complete && available('prepare_scan_join')
                  ? btn('预览加入班级', check)
                  : '') + back(),
            ),
        )
      },
    )
  }
  function result(data, input) {
    const kind = data.kind
    const source = shield(
      ['checkin', 'course', 'live', 'invitation', 'invitation_candidate'].includes(kind) ? input : {},
    )
    let actions = ''
    if (kind === 'book' && available('book_detail'))
      actions = btn('查看公开书目', () => scanBook(data.book_id), 'btn', 'book')
    else if (kind === 'pair') actions = btn('设备协作', () => go('devices'), 'btn-outline', 'devices')
    else if (kind === 'login') actions = btn('账户设置', () => go('account'), 'btn-outline', 'account')
    else if (kind !== 'unknown' && !signed())
      actions = btn('账户设置', () => go('account'), 'btn-outline', 'account')
    else if (['checkin', 'live', 'course'].includes(kind) && available('scan_matches'))
      actions = btn('匹配我的课程', () => match(source), 'btn', 'book')
    else if (['invitation', 'invitation_candidate'].includes(kind) && available('scan_invitation'))
      actions = btn(
        kind === 'invitation' ? '核对课程和班级' : '这是班级邀请码，继续核对',
        () => invitation(source),
        'btn',
        'book',
      )
    else if (kind === 'drive' && available('drive'))
      actions = btn('查看本人云盘', () => go('cloud'), 'btn', 'file')
    if ((kind === 'live' || data.sync_candidate) && signed() && available('prepare_scan_lesson')) {
      const preview = () =>
        step(
          '核对分享入口',
          (id) => call('prepare_scan_lesson', source(), id),
          (plan, id) => {
            if (plan.account_id !== id || plan.state !== 'preview' || plan.action !== 'liveclass')
              throw new Error('听讲预览与账号不匹配。')
            const s = plan.preview.session
            ctx.showResult('核对听讲入口', {
              ...plan,
              preview: { ...plan.preview, message: [s.title, s.guide, plan.preview.effect].join('\n') },
            })
          },
        )
      actions += btn(
        data.sync_candidate ? '这是听讲码，核对同步课堂' : '核对老师分享的入口',
        preview,
        'btn-outline',
      )
    }
    modal(
      data.label,
      panel(kind === 'book' ? 'book' : kind === 'unknown' ? 'alert' : 'scan', data.hint, actions) +
        (data.valid_seconds
          ? notice('仅在内存中短时保留扫码结果。新的图片会替换它，动态码可能更早失效。')
          : ''),
    )
  }
  function read(source) {
    return step(
      '识别扫码内容',
      (id) => call('scan', source, id),
      (data) => result(data, source),
    )
  }
  function inbox() {
    return step(
      '选择待交图片',
      (id) => call('inbox', {}, id),
      (data) => {
        const files = data.files.filter((f) => /\.(png|jpe?g)$/i.test(f.name))
        const rows = files
          .map((f, i) => line('file', f.name, '仅识别这张图片', () => read({ qr_file: f.name }), i))
          .join('')
        modal(
          '选择待交图片',
          '<div class="list">' + (rows || empty('当前账号没有待交图片')) + '</div>' + back(),
        )
      },
    )
  }
  async function selected(file, n, id) {
    if (!file || !here(n, id)) return
    if (!file.size || file.size > MAX || !/\.(png|jpe?g)$/i.test(file.name))
      throw new Error('请选择不超过 12 MiB 的 PNG 或 JPEG 图片。')
    if (state.info.local && !state.info.read_only) {
      return step(
        '本机识别图片',
        () => api('scan/image', file),
        (data) => result(data, data.scan_ref ? { scan_ref: data.scan_ref } : {}),
      )
    }
    if ('BarcodeDetector' in window) {
      let codes
      try {
        codes = await new BarcodeDetector({ formats: ['qr_code'] }).detect(file)
      } catch {}
      if (!here(n, id)) return
      if (codes?.length > 1) throw new Error('图片中有多个二维码，请重新选择。')
      if (codes?.length === 1) {
        const value = shield({ text: codes[0].rawValue })
        return modal(
          '已在浏览器中识别',
          hint('继续会把扫码内容发给当前运行主机分类。登录码和配对码请勿发送。') +
            row(btn('继续识别', () => read(value())) + back()),
        )
      }
    }
    if (state.info.read_only)
      return modal('图片未能识别', hint('此服务为只读，请改用粘贴或已有待交图片。') + back())
    const upload = () =>
      step(
        '暂存并识别图片',
        () => ctx.stage(file),
        (saved) => read({ qr_file: saved.name }),
      )
    modal(
      '确认图片去向',
      hint(
        '浏览器未能在本地识别。继续会把图片上传到当前运行主机的待交文件夹，保留副本。请勿上传登录码、配对码或个人证件。',
      ) + row(btn('暂存并识别', upload) + back()),
    )
  }
  function pick(camera) {
    const input = document.createElement('input')
    input.type = 'file'
    input.accept = 'image/png,image/jpeg'
    if (camera) input.setAttribute('capture', 'environment')
    const n = state.dialog,
      id = currentId()
    input.onchange = () =>
      selected(input.files?.[0], n, id).catch((e) => {
        if (here(n, id)) modal('未能识别', hint(e.message, 'error') + back())
      })
    input.click()
  }
  function open() {
    const local = state.info.local && !state.info.read_only
    const demo = state.info.demo
      ? '<details><summary>体验演示码</summary>' +
        row(
          [
            ['公开图书', 'https://book.chaoxing.com/ebook/detail_8' + '0'.repeat(39) + '1.html'],
            ['课堂签到', 'SIGNIN:aid=53&enc=testvalue'],
            ['直播场次', 'https://zhibo.chaoxing.com/80000001'],
            ['班级邀请', 'https://mooc1.chaoxing.com/addcourse/pcqrcodemiddleview?inviteCode=24681357'],
          ]
            .map(([name, text]) => btn(name, () => read({ text }), 'subtle'))
            .join(''),
        ) +
        '</details>'
      : ''
    const submit = () => {
      const field = $('#scan-text')
      const text = field.value.trim()
      if (!text) throw new Error('请先粘贴内容或选择图片。')
      field.value = ''
      return read({ text })
    }
    modal(
      '扫一扫',
      '<div class="scan-pick">' +
        item(icon('scan') + '拍照识别', () => pick(true), 'scan-tile') +
        item(icon('file') + '选择图片', () => pick(false), 'scan-tile') +
        item(icon('inbox') + '待交图片', inbox, 'scan-tile') +
        '</div>' +
        notice(
          local
            ? '图片在本机内存中识别，不会保存到待交箱。仅支持一张含单个二维码的 PNG 或 JPEG 图片，最大 12 MiB。'
            : '粘贴内容会发送到当前运行主机。图片上传前会再次确认。请不要提供私密票据。',
        ) +
        '<label>扫码内容或班级邀请码<input type="password" id="scan-text" maxlength="4096" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="粘贴完整内容"></label>' +
        btn('识别内容', submit) +
        notice('识别本身不会访问码中网址、提交签到、加入班级或登录。') +
        demo,
    )
    $('#scan-text').addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault()
        try {
          submit()
        } catch (e) {
          ctx.explain(e)
        }
      }
    })
  }
  return { open }
}
