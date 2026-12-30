// Profile fields, settings and images are fetched only for the account pinned to this page.
export function createProfileUI(ctx) {
  const {
    $,
    state,
    sheet,
    esc,
    btn,
    badge,
    pill,
    panel,
    hint,
    busy,
    modal,
    close,
    toast,
    call,
    available,
    go,
    currentId,
    stage,
  } = ctx
  const can = (operation) => !state.info.read_only && available('prepare_profile_' + operation)
  const current = (n, id) => state.dialog === n && sheet.open && currentId() === id
  const footer = (...actions) => '<footer class="pf-footer">' + actions.join('') + '</footer>'
  const cancel = () => btn('取消', close, 'btn-outline')
  const toggle = (value) => (value ? '开启' : '关闭')
  const rows = (items) =>
    '<dl class="pf-facts">' +
    items
      .map(([label, value]) => '<dt>' + esc(label) + '</dt><dd>' + esc(value || '未显示') + '</dd>')
      .join('') +
    '</dl>'
  const photoSrc = (base64) => {
    if (typeof base64 !== 'string' || !base64.startsWith('iVBOR') || !/^[A-Za-z0-9+/]+=*$/.test(base64))
      throw new Error('未能核实头像格式。')
    return 'data:image/png;base64,' + base64
  }
  function validText(value, maximum) {
    return (
      value &&
      [...value].length <= maximum &&
      !/https?:\/\/|cookie|token|bearer\s+|password|authorization|验证码|口令|密码|密钥|证件号|身份证|手机号|[<>@\r\n]/i.test(
        value,
      ) &&
      (value.match(/[0-9０-９]/g) || []).length < 5
    )
  }

  async function picture() {
    const id = currentId()
    const n = modal('本人头像', busy('正在读取本人头像…'))
    try {
      const value = await call('profile_avatar', {}, id)
      if (!current(n, id)) return
      modal(
        '本人头像',
        '<img class="pf-original" alt="本人当前平台头像" src="' +
          photoSrc(value.base64) +
          '">' +
          '<small>仅显示重新编码后的头像，不包含原图元数据。</small>' +
          footer(btn('完成', close)),
      )
    } catch (e) {
      if (current(n, id)) modal('本人头像', hint(e.message, 'error') + footer(btn('返回', close)))
    }
  }

  function receipt(plan, result) {
    const opened = result.state === 'opened'
    const summary = opened
      ? pill(result.demo ? '模拟窗口已打开' : '已打开本人窗口', 'good')
      : pill(result.verified ? '平台已核实' : '请核对实际状态', result.verified ? 'good' : 'warn')
    modal(
      '操作结果',
      summary +
        '<h3 class="details">' +
        esc(plan.target) +
        '</h3><p class="details">' +
        esc(result.message) +
        '</p>' +
        (opened ? hint('账号管理请在官方窗口内由本人完成。请勿把验证码和密码发给任何人。', 'info') : '') +
        footer(btn('完成', () => go('profile'))),
    )
  }

  function review(plan, id) {
    const data = plan.preview
    let pending = true
    const abandon = () => {
      if (pending) {
        pending = false
        call('cancel', { ticket: plan.ticket }, id).catch(() => {})
      }
    }
    const finish = async (confirm) => {
      if (!pending || currentId() !== id) return
      pending = false
      sheet.removeEventListener('close', abandon)
      const n = modal('本人资料', busy(confirm ? '正在执行并核对状态…' : '正在取消…'))
      try {
        if (!confirm) {
          await call('cancel', { ticket: plan.ticket }, id)
          if (current(n, id)) {
            close()
            toast('已放弃本次预览')
          }
          return
        }
        const result = await call('confirm', { ticket: plan.ticket, target: plan.target }, id)
        if (current(n, id)) receipt(plan, result)
      } catch (e) {
        if (!current(n, id)) return
        const uncertain = confirm && !['NOT_PENDING', 'STALE', 'REJECTED'].includes(e.code)
        modal(
          '请核对本人资料',
          hint(e.message, 'error') +
            (uncertain ? hint('请先查看平台实际状态和本机操作记录。不要重复切换隐私项或重新上传。') : '') +
            '<small class="details">操作编号 · ' +
            esc(plan.ticket) +
            '</small>' +
            footer(btn('重新核对资料', () => go('profile'))),
        )
      }
    }
    let change = ''
    if (plan.action === 'profile_avatar')
      change =
        '<div class="pf-crop"><img alt="裁剪后的头像预览" src="' +
        photoSrc(data.preview_png) +
        '"><div><h3>头像预览</h3><small>' +
        esc(data.width) +
        ' × ' +
        esc(data.height) +
        ' 像素 · PNG</small></div></div>'
    else if (plan.action === 'profile_bio')
      change = rows([
        ['原简介', data.before || '空'],
        ['新简介', data.after],
      ])
    else if (plan.action === 'profile_privacy')
      change = rows([
        ['平台选项', data.label],
        ['当前状态', toggle(data.before)],
        ['目标状态', toggle(data.after)],
      ])
    modal(
      '核对操作',
      '<div class="stack tight"><h3 class="details">' +
        esc(plan.target) +
        '</h3><small class="details">' +
        esc([plan.account_name, plan.account].filter((v, i, a) => v && a.indexOf(v) === i).join(' · ')) +
        ' · ' +
        esc(plan.valid_seconds) +
        ' 秒内有效</small></div>' +
        change +
        hint(data.message, plan.action === 'profile_window' ? 'info' : '') +
        footer(
          btn('放弃', () => finish(false), 'btn-outline'),
          btn('确认执行一次', () => finish(true)),
        ),
    )
    sheet.addEventListener('close', abandon, { once: true })
  }
  async function preview(type, args) {
    const id = currentId()
    const n = modal('本人资料', busy('正在核对登录身份和目标…'))
    try {
      const plan = await call('prepare_profile_' + type, args, id)
      if (!current(n, id)) {
        await call('cancel', { ticket: plan.ticket }, id).catch(() => {})
        return
      }
      if (plan.state !== 'preview' || plan.action !== 'profile_' + type || plan.account_id !== id)
        throw new Error('预览的账号或操作与本页不一致。')
      review(plan, id)
    } catch (e) {
      if (current(n, id)) modal('本次未能预览', hint(e.message, 'error') + footer(btn('返回', close)))
    }
  }

  function editAlias(data) {
    modal(
      '修改本机别名',
      '<label>本机别名<input id="pf-alias" autocomplete="off" value="' +
        esc(data.local_alias) +
        '"></label>' +
        '<small>只修改此客户端使用的别名。平台姓名、机构和登录状态均保留。</small>' +
        footer(
          cancel(),
          btn('保存本机别名', async () => {
            const name = $('#pf-alias').value.trim()
            if (!validText(name, 40)) throw new Error('请使用简短别名，避免个人号码和敏感信息。')
            const n = state.dialog
            await call('account_rename', { account_id: data.account_id, name })
            if (current(n, data.account_id)) {
              state.info.status.data.account_name = name
              await go('profile')
              toast('已更新本机别名')
            }
          }),
        ),
    )
    $('#pf-alias').focus()
    $('#pf-alias').select()
  }
  function editBio(platform) {
    modal(
      '修改个人简介',
      '<label>学习通个人简介<input id="pf-bio" autocomplete="off" value="' +
        esc(platform.bio) +
        '" placeholder="一句话介绍自己"></label>' +
        '<small>1 到 120 个字符，可能对他人可见。不要填写联系方式、证件号码、密码或验证码。</small>' +
        footer(
          cancel(),
          btn('生成预览', () => {
            const bio = $('#pf-bio').value.trim()
            if (!validText(bio, 120)) throw new Error('请核对简介长度，移除敏感信息或链接。')
            return preview('bio', { bio, revision: platform.bio_revision })
          }),
        ),
    )
    $('#pf-bio').focus()
  }
  function editPhoto() {
    modal(
      '更换学习通头像',
      '<label>选择头像图片<input id="pf-image" type="file" accept="image/jpeg,image/png"></label>' +
        '<small>短边至少 32 像素，最大 8 MiB。图片会先保存到当前账号的待交文件，放弃预览也会保留这份原图。确认后才会上传到学习通。</small>' +
        footer(
          cancel(),
          btn('暂存并预览', async () => {
            const file = $('#pf-image').files[0]
            if (
              !file ||
              !['image/png', 'image/jpeg'].includes(file.type) ||
              file.size > 8 * 1024 * 1024 ||
              !file.size
            )
              throw new Error('请选择不超过 8 MiB 的有效 JPEG 或 PNG 图片。')
            const id = currentId()
            const n = state.dialog
            const saved = await stage(
              new File([file], file.type === 'image/png' ? '本人头像.png' : '本人头像.jpg', {
                type: file.type,
              }),
            )
            if (current(n, id)) return preview('avatar', { file: saved.name })
          }),
        ),
    )
  }
  function privacyPanel(privacy, visible) {
    const projection = [
      ['姓名', visible?.name_hidden],
      ['简介', visible?.bio_hidden],
      ['学校', visible?.school_hidden],
    ]
      .filter(([, hidden]) => typeof hidden === 'boolean')
      .map(([title, hidden]) => title + (hidden ? '已隐藏' : '未隐藏'))
      .join(' · ')
    const settings = privacy?.items
      ?.map(
        (p) =>
          '<div class="pf-row"><div class="grow"><h3 class="details">' +
          esc(p.label) +
          '</h3><small>当前' +
          toggle(p.enabled) +
          '</small></div>' +
          (can('privacy')
            ? btn(
                p.enabled ? '预览关闭' : '预览开启',
                () => preview('privacy', { code: p.code, enabled: !p.enabled, revision: p.revision }),
                'btn-outline',
              )
            : pill(toggle(p.enabled), p.enabled ? 'good' : 'neutral')) +
          '</div>',
      )
      .join('')
    return panel(
      '平台隐私设置',
      (projection ? '<p class="pf-visibility">' + esc(projection) + '</p>' : '') +
        (settings || '<p class="quiet">本次没有可核对的独立隐私开关，请在官方账号设置中查看。</p>') +
        (state.info.demo ? '<small>演示选项为虚构示例，真实名称和状态以平台回显为准。</small>' : ''),
    )
  }

  function closeWindow(window) {
    modal(
      '关闭本人账号窗口',
      hint('请先在官方页面保存所需修改。关闭窗口不会自动保存，也不会退出其他设备。') +
        footer(
          cancel(),
          btn('确认关闭', async () => {
            const stateNow = await call('stop_window', { window_id: window.window_id })
            await go('profile')
            toast(stateNow.status === 'stopped' ? '本人账号窗口已关闭' : '已请求关闭，请重新核对窗口状态')
          }),
        ),
    )
  }
  async function page() {
    const request = state.seq
    const id = currentId()
    const data = await call('profile_center', {}, id)
    if (request !== state.seq || data.account_id !== id) return ''
    const profile = data.platform
    let privacy
    if (data.can_prepare_avatar && available('profile_privacy')) {
      try {
        privacy = await call('profile_privacy', {}, id)
      } catch (e) {
        if (['ACCOUNT_UNVERIFIED', 'ACCOUNT_CHANGED', 'LOGIN_REQUIRED', 'VERIFICATION'].includes(e.code))
          throw e
      }
    }
    if (request !== state.seq || currentId() !== id) return ''
    const title = profile.name || '姓名未显示'
    const institution = data.institutions.length
      ? data.institutions
          .map(
            (unit) =>
              '<div class="pf-row">' +
              badge('book', 1) +
              '<div class="grow"><h3 class="details">' +
              esc(unit.name) +
              '</h3>' +
              (unit.role ? '<small>' + esc(unit.role) + '</small>' : '') +
              '</div>' +
              (unit.current ? pill('当前单位', 'good') : '') +
              '</div>',
          )
          .join('')
      : '<p class="quiet">本次未显示绑定单位。请在官方页面核对。</p>'
    const devices = data.platform_logins?.length
      ? data.platform_logins
          .map(
            (v) =>
              '<div class="pf-row">' +
              badge('devices', 2) +
              '<span class="grow">' +
              esc(v.device) +
              '</span><small>' +
              esc(v.date) +
              '</small></div>',
          )
          .join('')
      : '<p class="quiet">账号管理页未显示可核对的登录设备记录，无法据此判断哪些设备在线。</p>'
    const protection = data.local_session.protection === 'aes_256_gcm' ? '已加密' : '本机私有文件'
    const status = data.official_window
    const controls = can('window')
      ? status
        ? btn('关闭账号窗口', () => closeWindow(status), 'btn-outline')
        : btn('打开官方账号管理', () => preview('window', {}), 'btn-outline', 'person')
      : ''
    const hero =
      '<section class="panel pf-heading"><div class="pf-monogram" aria-hidden="true">' +
      esc([...(profile.name || '我')][0]) +
      '</div>' +
      '<div class="grow"><div class="row wrap"><h2 class="details">' +
      esc(title) +
      '</h2>' +
      pill('已在线核对', 'good') +
      '</div><p class="quiet details">' +
      esc(profile.school || '当前单位待核对') +
      '</p></div><div class="pf-actions">' +
      (available('profile_avatar') ? btn('查看头像', picture, 'btn-outline', 'person') : '') +
      (can('avatar') && data.can_prepare_avatar ? btn('更换头像', editPhoto, 'btn-outline') : '') +
      '</div></section>'
    return (
      '<div class="deck pf-center"><div class="row between wrap">' +
      btn('返回账户', () => go('account'), 'text', 'back') +
      btn('重新核对', () => go('profile'), 'text', 'sync') +
      '</div>' +
      hero +
      '<div class="cols"><div class="deck">' +
      panel(
        '学习通资料',
        rows([
          ['平台姓名', profile.name],
          ['昵称', profile.nickname],
          ...(profile.gender ? [['性别', profile.gender]] : []),
          ['个人简介', profile.bio === '' ? '暂未填写' : profile.bio],
        ]) + (data.issues?.length ? '<small>部分资料暂时无法核对，相关操作已收起。</small>' : ''),
        can('bio') && profile.bio_revision ? btn('修改简介', () => editBio(profile), 'text') : '',
      ) +
      panel(
        '已绑定单位',
        institution +
          (!data.institutions_complete && data.institutions.length
            ? '<small>部分单位信息未能安全显示。</small>'
            : ''),
      ) +
      privacyPanel(privacy, profile.visibility) +
      '</div><div class="deck">' +
      panel(
        '本机账号',
        rows([
          ['本机别名', data.local_alias],
          ['会话保护', protection],
        ]) + '<small>别名仅用于在本机区分账号，修改后不影响学习通资料。</small>',
        available('account_rename') && !state.info.read_only
          ? btn('修改别名', () => editAlias(data), 'text')
          : '',
      ) +
      panel(
        '账号安全',
        '<div class="stack"><p class="quiet">机构绑定、联系方式与安全验证请在官方页面由本人操作，无需向客户端提供密码或验证码。</p>' +
          (status ? pill('官方窗口已打开', 'good') : '') +
          controls +
          '</div>',
      ) +
      panel(
        '平台登录记录',
        devices + '<small>本页仅显示能核实的设备类型和日期。与本机的辅助设备配对分开管理。</small>',
      ) +
      '</div></div></div>'
    )
  }
  return { page }
}
