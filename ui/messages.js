// Local view state lasts only for this account and this page. Networking and
// all effects (including marking a conversation read) are handled by Rust.
export function createMessagesUI(ctx) {
  const {
    $,
    state,
    sheet,
    esc,
    btn,
    item,
    panel,
    icon,
    badge,
    pill,
    hint,
    empty,
    busy,
    modal,
    close,
    call,
    available,
    toast,
    currentId,
    go,
    pick,
    stage,
    showResult,
  } = ctx
  let selected = '',
    owner = '',
    draft = '',
    query = '',
    nameFilter = '',
    type = '',
    mode = 'all',
    before = 0,
    offset = 0
  let locked = false,
    timeline = [],
    allQuery = '',
    seek = 0,
    anchor = '',
    cache = null,
    leaving = false
  const mediaNames = {
    image: '图片',
    video: '视频',
    audio: '语音',
    file: '文件',
    card: '卡片',
    text: '文字',
    system: '系统消息',
    location: '位置',
    other: '其他消息',
  }
  const stamp = (value) => {
    if (!value) return ''
    const date = new Date(value < 1e11 ? value * 1000 : value)
    return Number.isNaN(date.valueOf())
      ? ''
      : date.toLocaleString('zh-CN', {
          month: '2-digit',
          day: '2-digit',
          hour: '2-digit',
          minute: '2-digit',
          timeZone: 'Asia/Shanghai',
          hour12: false,
        })
  }
  const safe = (seq, id) => state.page === 'message' && state.seq === seq && id === currentId()
  const bytes = (n) => (n ? Math.ceil(n / 1024) + ' KiB' : '大小未知')
  const note = (s) => `<small class="im-note">${esc(s)}</small>`
  const here = () => go('message')
  const field = (id, label, value = '', length = 180) =>
    `<input id="${id}" maxlength="${length}" type="search" autocomplete="off" aria-label="${label}" placeholder="${label}" value="${esc(value)}">`
  const lookup = (id, label, value, fn) =>
    `<div class="im-find">${field(id, label, value)}${btn('搜索', () => fn($('#' + id).value.trim()), 'btn-outline', 'search')}</div>`
  const clearHistory = () => {
    query = ''
    type = ''
    before = 0
    timeline = []
    anchor = ''
  }
  function clear() {
    selected = ''
    draft = ''
    mode = 'all'
    cache = null
    nameFilter = ''
    offset = 0
    allQuery = ''
    seek = 0
    clearHistory()
  }
  const hasText = () => ($('#im-compose')?.value || draft).trim().length > 0
  function protect(change) {
    if (locked) {
      toast('正在核对消息记录，请稍候。')
      return false
    }
    if (!hasText()) return change()
    modal(
      '离开当前会话？',
      `<p>尚未发送的正文仅保留在当前页面。</p><footer>${btn(
        '放弃正文',
        () => {
          draft = ''
          const box = $('#im-compose')
          if (box) box.value = ''
          close()
          return change()
        },
        'btn-outline',
      )}${btn('继续编辑', close)}</footer>`,
    )
    return false
  }

  let speaker = null
  const voice = () => {
    try {
      return window.speechSynthesis
        ?.getVoices?.()
        .find((v) => v.localService === true && /^zh(?:-|_|$)/i.test(v.lang))
    } catch {
      return null
    }
  }
  function stopSpeech() {
    if (speaker) {
      window.speechSynthesis.cancel()
      speaker = null
    }
  }
  function speak(m) {
    const local = voice()
    if (!local) return toast('未找到本机中文朗读语音。')
    stopSpeech()
    const utterance = new SpeechSynthesisUtterance(m.text)
    speaker = utterance
    utterance.voice = local
    utterance.lang = local.lang
    utterance.onend = utterance.onerror = () => {
      if (speaker === utterance) speaker = null
    }
    window.speechSynthesis.speak(utterance)
  }
  sheet.addEventListener('close', stopSpeech)
  window.addEventListener('pagehide', stopSpeech)
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) stopSpeech()
  })
  function reply(c, m) {
    const send = () => {
      const message = $('#im-reply').value
      if (!message.trim()) return toast('请输入回复。')
      return approve('prepare_message_reply', { ...args(c), message_id: m.id, message }, '引用回复')
    }
    modal(
      '引用回复',
      `<blockquote class="im-review details">${esc(m.text)}</blockquote>
      <textarea id="im-reply" maxlength="1500" aria-label="回复正文" placeholder="写下回复"></textarea>
      <footer>${btn('取消', close, 'btn-outline')}${btn('核对回复', send)}</footer>`,
    )
  }
  async function messageOptions(c, m) {
    const seq = state.seq,
      id = currentId(),
      n = modal('消息操作', busy())
    const saved = available('message_bookmarks')
      ? (await call('message_bookmarks', {}, id)).items.some(
          (v) => v.chat_id === c.id && v.message_id === m.id,
        )
      : false
    if (n !== state.dialog || !safe(seq, id)) return
    const save = async () => {
      await call('message_bookmark', { chat_id: c.id, message_id: m.id, before, enabled: !saved }, id)
      if (!safe(seq, id)) return
      close()
      toast(saved ? '已移除本机收藏' : '已收藏消息位置')
    }
    const controls = []
    if (available('message_bookmark'))
      controls.push(btn(saved ? '取消收藏' : '收藏位置', save, 'btn-outline', 'star'))
    if (m.kind === 'text' && m.text) {
      const excerpt = ctx.shareAction?.(
        { kind: 'message', chat_id: c.id, message_id: m.id, before },
        '摘录到笔记',
      )
      if (excerpt) controls.push(excerpt)
      if (available('prepare_message_reply'))
        controls.push(btn('引用回复', () => reply(c, m), 'btn-outline', 'message'))
      if (voice() && typeof SpeechSynthesisUtterance === 'function') {
        controls.push(btn('本机朗读', () => speak(m), 'btn-outline'))
        controls.push(btn('停止朗读', stopSpeech, 'text'))
      }
      if (m.mine && available('prepare_message_recall'))
        controls.push(
          btn(
            '撤回消息',
            () => approve('prepare_message_recall', { chat_id: c.id, message_id: m.id }, '撤回消息'),
            'btn-outline',
          ),
        )
    }
    modal(
      '消息操作',
      `<strong class="details">${esc(c.name)}</strong>${note('消息 ' + m.id + ' · ' + stamp(m.ts))}
      <p class="im-review details">${esc(summary(m))}</p>
      <div class="row wrap">${controls.join('') || note('当前消息暂无其他操作。')}</div>`,
    )
  }
  async function savedList() {
    const id = currentId(),
      seq = state.seq,
      n = modal('本机收藏', busy())
    const records = await call('message_bookmarks', {}, id)
    if (n !== state.dialog || !safe(seq, id)) return
    const rows = records.items
      .map((r) => {
        const c = cache?.items.find((v) => v.id === r.chat_id)
        const remove = async () => {
          await call('message_bookmark', { chat_id: r.chat_id, message_id: r.message_id, enabled: false }, id)
          if (safe(seq, id)) return savedList()
        }
        return `<div class="row im-member">${item(`<div class="grow"><strong>${esc(c?.name || '会话 ' + r.chat_id)}</strong>${note(stamp(r.ts) + ' · ' + (mediaNames[r.kind] || '消息') + ' ' + r.message_id)}</div>`, () => openChat(r.chat_id, r.message_id, r.before), 'lineitem grow')}${available('message_bookmark') ? btn('移除', remove, 'text') : ''}</div>`
      })
      .join('')
    modal(
      '本机收藏',
      `${hint(records.scope, 'info')}<div class="list">${rows || empty('尚未收藏任何消息位置。')}</div>`,
    )
  }
  async function settings(c) {
    const id = currentId(),
      seq = state.seq,
      n = modal('会话设置', busy())
    const options = await call('chat_settings', { chat_id: c.id }, id)
    if (n !== state.dialog || !safe(seq, id)) return
    const option = (label, op, value, on, off) => {
      const verb = value ? off : on
      const action = typeof value === 'boolean' && available(op) && options.chat.can_send
      return `<div class="row between wrap im-member"><div class="grow"><strong>${label}</strong>${note(value === true ? '已开启' : value === false ? '未开启' : '当前策略未知')}</div>
        ${action ? btn(verb, () => approve(op, { chat_id: c.id, enabled: !value }, verb), 'btn-outline') : ''}</div>`
    }
    modal(
      '会话设置',
      `<h3 class="details">${esc(options.chat.name)}</h3>
       <div class="list">${option('会话置顶', 'prepare_chat_pin', options.pinned, '置顶会话', '取消置顶')}
       ${option('消息免打扰', 'prepare_chat_mute', options.muted, '开启免打扰', '关闭免打扰')}</div>
       ${note('修改会同步到当前账号的官方会话。未识别的通知策略请在官方客户端设置。')}`,
    )
  }
  async function contacts(directory = false, query = '', page = 0, invite = null) {
    const id = currentId(),
      seq = state.seq,
      title = invite ? '邀请成员' : '通讯录'
    const n = modal(title, busy())
    const request = { page, query, directory }
    const data = directory && !query ? null : await call('chat_contacts', request, id)
    if (n !== state.dialog || !safe(seq, id)) return
    const rows = (data?.items || [])
      .filter((p) => !invite || p.mutual)
      .map((p) => {
        const rel = p.mutual
          ? '互相关注'
          : p.followed === true
            ? '已关注'
            : p.follows_me === true
              ? '关注了我'
              : p.followed === false
                ? '未关注'
                : '关系未知'
        const verb = invite ? '邀请成员' : p.followed ? '取消关注' : '关注联系人'
        const trigger = () => {
          const args = { ...request, contact_ref: p.contact_ref }
          return invite
            ? approve('prepare_chat_invite', { ...args, chat_id: invite.id }, verb)
            : approve('prepare_chat_follow', { ...args, followed: !p.followed }, verb)
        }
        const allowed = invite
          ? available('prepare_chat_invite')
          : available('prepare_chat_follow') && typeof p.followed === 'boolean'
        return `<div class="row between im-member">${badge('person', 3)}<div class="grow"><strong>${esc(p.name)}</strong>
        ${note('编号 ' + p.im_id + ' · ' + rel)}</div>${allowed ? btn(invite ? '邀请' : p.followed ? '取消关注' : '关注', trigger, 'text') : ''}</div>`
      })
      .join('')
    const top = invite
      ? hint('仅可邀请互相关注的联系人加入「' + invite.name + '」。', 'info')
      : `<div class="row wrap">${btn('我的联系人', () => contacts(), directory ? 'text' : 'btn-outline')}${btn('单位通讯录', () => contacts(true), directory ? 'btn-outline' : 'text')}</div>`
    modal(
      title,
      `${top}${lookup('im-contact', directory ? '请输入姓名关键词' : '搜索本页联系人', query, (text) => contacts(directory, text, 0, invite))}
      ${data ? note(data.scope) : hint('仅在本人单位可见的通讯录中按关键词查找，不会查询其他学校。', 'info')}
      <div class="list">${rows || (data ? empty('本页没有匹配的联系人') : '')}</div>
      ${data?.skipped ? hint('有部分记录无法核对。') : ''}
      <div class="row wrap between">${page ? btn('上一页', () => contacts(false, query, page - 1, invite), 'text', 'back') : ''}
        ${data?.next_page ? btn('下一页', () => contacts(false, query, data.next_page, invite), 'text', 'next') : ''}</div>`,
    )
  }

  function guard(next) {
    stopSpeech()
    if (locked) {
      toast('正在核对消息记录，请稍候。')
      return false
    }
    if (next === 'message') return true
    if (!leaving && hasText()) {
      protect(async () => {
        leaving = true
        try {
          await go(next)
        } finally {
          leaving = false
        }
      })
      return false
    }
    clear()
    return true
  }
  const openChat = (id, focus = '', time = 0) =>
    protect(() => {
      draft = ''
      selected = id
      clearHistory()
      anchor = focus
      before = time
      return here()
    })
  const back = () =>
    protect(() => {
      selected = ''
      draft = ''
      clearHistory()
      return here()
    })
  const resetPage = () => {
    cache = null
    offset = 0
    return here()
  }
  const args = (c) => ({ chat_id: c.id, revision: c.chat_revision })
  const kind = (c) => (c.group ? '群聊' : '私聊')
  const tabs = () =>
    `<div class="im-tabs">${[
      ['all', '全部'],
      ['unread', '未读'],
      ['group', '群聊'],
      ['person', '私聊'],
    ]
      .map(([key, label]) =>
        btn(
          label,
          () => {
            mode = key
            return resetPage()
          },
          'im-tab' + (mode === key ? ' im-active' : ''),
        ),
      )
      .join('')}</div>`
  function inbox(list) {
    const rows = list.items.filter((c) => (mode === 'group' ? c.group : mode === 'person' ? !c.group : true))
    const start = available('prepare_chat_create')
      ? btn('新建群聊', () => groupName(null), 'text', 'add')
      : ''
    const pager = `<div class="row wrap between">${
      offset
        ? btn(
            '上一页',
            () => {
              offset = Math.max(0, offset - 50)
              cache = null
              return here()
            },
            'text',
            'back',
          )
        : ''
    }${
      list.next_offset != null
        ? btn(
            '下一页',
            () => {
              offset = list.next_offset
              cache = null
              return here()
            },
            'text',
            'next',
          )
        : ''
    }</div>`
    const lines = rows
      .map((c) =>
        item(
          `${badge(c.group ? 'message' : 'person', c.group ? 0 : 3)}
      <div class="grow"><h3 class="trunc">${esc(c.name)}</h3>${note([c.pinned ? '置顶' : '', kind(c), stamp(c.timestamp)].filter(Boolean).join(' · '))}</div>
      ${c.unread > 0 ? pill(String(c.unread) + ' 未读') : icon('next')}`,
          () => openChat(c.id),
          'lineitem im-line' + (selected === c.id ? ' im-chosen' : ''),
        ),
      )
      .join('')
    return panel(
      '会话',
      `<div class="stack">${lookup('im-name', '会话名称或编号', nameFilter, (text) => {
        nameFilter = text
        return resetPage()
      })}${tabs()}
      <div class="row wrap between">${available('chat_contacts') ? btn('通讯录', () => contacts(), 'text', 'person') : ''}${available('message_bookmarks') ? btn('本机收藏', savedList, 'text', 'star') : ''}</div>
      <div class="list im-rows">${lines || empty(nameFilter || mode !== 'all' ? '当前页没有匹配的会话' : '暂时没有会话')}</div>
      ${list.list_complete === false ? hint('部分会话尚未读取，请在官方端核对。') : ''}${pager}</div>`,
      start,
    )
  }
  async function globalSearch(account) {
    let results = ''
    if (allQuery) {
      const data = await call('message_search', { query: allQuery, offset: seek }, account)
      const rows = data.items
        .map(({ chat: c, message: m }) =>
          item(
            `<div class="grow"><div class="row between"><strong class="trunc">${esc(c.name)}</strong><small>${esc(stamp(m.ts))}</small></div>
        <p class="im-snippet">${esc(summary(m))}</p></div>${icon('next')}`,
            () => openChat(c.id, m.id),
            'lineitem im-line',
          ),
        )
        .join('')
      results = `${note('本批检查 ' + data.scanned + ' 个会话，每个最多 50 条消息')}
        ${data.errors.length || data.truncated || data.undecoded || !data.list_complete ? hint('部分消息无法读取或结果已截断，请分会话检索。') : ''}
        <div class="list">${rows || empty('本批没有匹配消息')}</div><div class="row wrap between">
        ${
          seek
            ? btn(
                '上一批',
                () => {
                  seek = Math.max(0, seek - 5)
                  return here()
                },
                'text',
                'back',
              )
            : ''
        }
        ${
          data.next_offset != null
            ? btn(
                '下一批',
                () => {
                  seek = data.next_offset
                  return here()
                },
                'text',
                'next',
              )
            : ''
        }</div>`
    } else {
      results = `<div class="im-empty">${badge('message', 0)}<strong>从会话开始</strong><p>选择群聊或私聊，查看最新消息和附件。查看历史不会主动清除未读数。</p></div>`
    }
    return panel(
      '跨会话搜索',
      `<div class="stack">${lookup('im-wide', '搜索正文、发送人编号、卡片或文件名', allQuery, (text) => {
        allQuery = text
        seek = 0
        return here()
      })}${results}</div>`,
    )
  }
  function summary(m) {
    return (
      [m.text, ...m.cards.map((v) => v.title || v.type), ...m.media.map((v) => v.name || mediaNames[v.kind])]
        .filter(Boolean)
        .join(' · ') ||
      mediaNames[m.kind] ||
      '非文本消息'
    )
  }
  async function asset(c, m, attachment, view) {
    if (!view && ctx.offlineDownload)
      return ctx.offlineDownload('message_download', {
        chat_id: c.id,
        message_id: m.id,
        ref: attachment.ref,
        before,
      })
    const id = currentId(),
      seq = state.seq
    const n = modal(view ? '查看图片' : '下载附件', busy('正在核对原消息…'))
    const response = await call(
      view ? 'message_image' : 'message_download',
      { chat_id: c.id, message_id: m.id, ref: attachment.ref, before },
      id,
    )
    if (n !== state.dialog || !safe(seq, id)) return
    if (view) {
      if (response.mime !== 'image/png' || !/^[a-zA-Z0-9+/=]+$/.test(response.base64))
        throw new Error('无法安全显示该图片。')
      modal(
        attachment.name || '图片',
        `<img class="im-image" alt="消息图片" src="data:image/png;base64,${response.base64}">${note(response.width + ' × ' + response.height + ' · 已移除图片元数据')}`,
      )
    } else showResult('消息附件', response)
  }
  async function receipt(c, m) {
    const n = modal('消息回执', busy())
    const r = await call('message_receipt', { chat_id: c.id, message_id: m.id, before })
    if (n !== state.dialog) return
    modal(
      '消息回执',
      `${pill('平台有记录', 'good')}<h3 class="details">${esc(c.name)}</h3>${note('消息编号 ' + m.id + ' · ' + stamp(m.ts))}${hint(r.notice, 'info')}`,
    )
  }
  function bubble(c, m) {
    const who = m.mine ? '我' : c.group ? '成员 ' + m.sender_id : c.name
    const cards = m.cards
      .map(
        (v) =>
          `<div class="im-resource">${icon('book')}<div class="grow">${note(v.type)}<strong>${esc(v.title || '未命名卡片')}</strong>
          ${v.lesson_ref && available('prepare_shared_lesson') && ctx.sharedLesson ? btn('核对' + v.lesson_type + '入口', () => ctx.sharedLesson({ chat_id: c.id, message_id: m.id, before, ref: v.lesson_ref }), 'text', 'next') : ''}</div></div>`,
      )
      .join('')
    const files = m.media
      .map(
        (
          v,
        ) => `<div class="im-resource">${icon('file')}<div class="grow">${note((mediaNames[v.kind] || '附件') + ' · ' + bytes(v.bytes))}<strong>${esc(v.name || '未命名附件')}</strong>
      <div class="row wrap">${v.downloadable ? (v.kind === 'image' && available('message_image') ? btn('查看图片', () => asset(c, m, v, true), 'text', 'image') : '') + (available('message_download') ? btn('下载', () => asset(c, m, v, false), 'text', 'down') : '') : note('请在官方客户端查看')}</div>
      </div></div>`,
      )
      .join('')
    return `<article class="im-post${m.mine ? ' im-mine' : ''}${anchor === m.id ? ' im-match' : ''}"><header><strong>${esc(who)}</strong>${note(stamp(m.ts))}
      ${btn('更多操作', () => messageOptions(c, m), 'text')}
      ${m.mine && available('message_receipt') ? btn('回执', () => receipt(c, m), 'text') : ''}</header>
      <div class="im-bubble">${m.reply_to ? note('引用消息 ' + m.reply_to) : ''}${m.text || (!cards && !files) ? `<p class="details">${esc(m.text || summary(m))}</p>` : ''}${cards}${files}</div></article>`
  }
  function history(page) {
    const c = page.chat
    const filters = Object.entries({
      all: '全部类型',
      text: '文字',
      image: '图片',
      file: '文件',
      audio: '语音',
      video: '视频',
      card: '卡片',
    })
      .map(([key, value]) => `<option value="${key}" ${type === key ? 'selected' : ''}>${value}</option>`)
      .join('')
    const commands = `<div class="row wrap">${available('chat_settings') ? btn('会话设置', () => settings(c), 'text', 'grid') : ''}${c.group && available('chat_group') ? btn('群资料', () => groupDetail(c), 'text', 'person') : ''}
      ${available('prepare_chat_read') && c.can_send && c.unread > 0 ? btn('标为已读', () => approve('prepare_chat_read', args(c), '标为已读'), 'text', 'check') : ''}</div>`
    const search = () => {
      query = $('#im-content').value.trim()
      type = $('#im-filter').value
      anchor = ''
      return here()
    }
    const messages = page.items.map((m) => bubble(c, m)).join('')
    const earlier =
      page.next_before && (!before || page.next_before < before)
        ? btn(
            '更早消息',
            () => {
              timeline.push(before)
              before = page.next_before
              anchor = ''
              return here()
            },
            'text',
            'back',
          )
        : ''
    const later = timeline.length
      ? btn(
          '返回较新消息',
          () => {
            before = timeline.pop()
            anchor = ''
            return here()
          },
          'text',
          'next',
        )
      : ''
    const submit = () => {
      const message = $('#im-compose').value
      if (!message.trim()) return toast('请输入消息正文。')
      return approve('prepare_message', { ...args(c), message }, '发送消息')
    }
    const compose =
      available('prepare_message') && c.can_send
        ? `<div class="im-compose"><textarea id="im-compose" aria-label="消息正文" rows="3" maxlength="1500" placeholder="输入消息，核对后再发送">${esc(draft)}</textarea>
      <div class="row between wrap">${available('prepare_message_file') ? btn('发送文件', () => pickFile(c), 'text', 'upload') : ''}
      ${btn('核对发送', submit, 'btn', 'message')}</div></div>`
        : !c.can_send
          ? hint('会话名称或发送权限无法核实，暂时只能查看历史。')
          : ''
    return `<section class="panel im-history"><header class="row wrap between"><div class="grow"><h2 class="details">${esc(c.name)}</h2>${note([kind(c), c.id, c.unread > 0 ? c.unread + ' 条未读' : ''].filter(Boolean).join(' · '))}</div>${commands}</header>
      <div class="stack"><div class="im-find im-narrow">${field('im-content', '搜索当前会话', query)}<select id="im-filter" aria-label="消息类型">${filters}</select>${btn('筛选', search, 'btn-outline')}</div>
      <div class="row wrap between">${earlier}${
        query || anchor || (type && type !== 'all')
          ? btn(
              '显示全部消息',
              () => {
                clearHistory()
                return here()
              },
              'text',
            )
          : ''
      }${later}</div>
      ${page.undecoded ? hint('有 ' + page.undecoded + ' 条记录未能识别，请在官方端核对。') : ''}
      <div class="im-thread">${messages || empty(query || type ? '本页没有匹配的消息' : '此时段暂无可见消息')}</div>${compose}</div></section>`
  }

  async function approve(tool, input, verb) {
    if (locked) return
    const seq = state.seq,
      id = currentId(),
      n = modal('准备核对', busy('正在核实会话和账号…'))
    const plan = await call(tool, input, id)
    let used = false
    const cancel = async () => {
      if (used) return
      used = true
      await call('cancel', { ticket: plan.ticket }, id)
    }
    if (!safe(seq, id) || state.dialog !== n) {
      await cancel()
      return
    }
    const preview = plan.preview
    const send = async () => {
      if (used || locked) return
      if (!safe(seq, id)) {
        await cancel()
        return
      }
      used = true
      locked = true
      const active = modal('正在核实', busy('正在检查本次操作的回执…'))
      try {
        const result = await call('confirm', { ticket: plan.ticket, target: plan.target }, id)
        cache = null
        if (!safe(seq, id)) return
        if (tool === 'prepare_message') {
          draft = ''
          if ($('#im-compose')) $('#im-compose').value = ''
        }
        clearHistory()
        if (result.chat_id && tool === 'prepare_chat_create') {
          selected = result.chat_id
          draft = ''
        }
        if (active !== state.dialog) {
          toast(result.message)
          return
        }
        const done = result.state === 'verified'
        modal(
          done ? '已核实' : '待核实',
          `<strong class="details">${esc(plan.target)}</strong>
          ${result.message_id ? note('消息编号 ' + result.message_id) : ''}
          ${hint(result.message || '请在原会话核对。', done ? 'info' : '')}
          ${result.window_notice ? note(result.window_notice) : ''}
          <footer>${btn('查看最新记录', here)}</footer>`,
        )
      } catch (e) {
        cache = null
        if (!safe(seq, id)) return
        if (active !== state.dialog) return toast(e.message)
        modal(
          e.code === 'STALE' ? '请重新核对' : '操作未核实',
          `${hint(e.message, 'error')}${e.code === 'UNCERTAIN' ? note('请先核对原会话，不要重新发送。') : ''}
           <footer>${btn('关闭', close, 'btn-outline')}${btn('刷新记录', here)}</footer>`,
        )
      } finally {
        locked = false
      }
    }
    modal(
      '核对' + verb,
      `<strong class="details">${esc(plan.target)}</strong>${note('当前账号 · ' + plan.account + '　有效期 ' + plan.valid_seconds + ' 秒')}
      ${preview.demo ? hint('离线演示，不会对外发送消息。', 'info') : ''}
      ${preview.person ? `<strong class="details">${esc(preview.person)} · ${esc(preview.member_id || preview.im_id)}</strong>` : ''}
      ${preview.original ? `<blockquote class="im-review details">${note('原消息 ' + preview.original.id + ' · 发送人 ' + preview.original.sender_id)}${esc(preview.original.text)}</blockquote>` : ''}
      ${preview.message ? `<p class="im-review details">${esc(preview.message)}</p>` : ''}
      ${preview.file ? `<div class="im-resource">${icon('file')}<div class="grow"><strong>${esc(preview.file.name)}</strong>${note(bytes(preview.file.bytes))}${note('SHA-256 · ' + preview.file.sha256)}</div></div>` : ''}
      ${preview.group_name ? `<p class="details">${preview.old_name ? esc(preview.old_name) + ' → ' : ''}<strong>${esc(preview.group_name)}</strong></p>` : ''}
      ${hint(preview.notice)}
      <footer>${btn(
        '取消',
        async () => {
          close()
          await cancel()
        },
        'btn-outline',
      )}${btn('确认' + verb, send)}</footer>`,
    )
    sheet.addEventListener(
      'close',
      () => {
        if (!used) cancel().catch(() => {})
      },
      { once: true },
    )
  }
  async function pickFile(c) {
    const id = currentId(),
      seq = state.seq
    const n = modal('发送文件', busy())
    const data = await call('inbox', {}, id)
    if (!safe(seq, id) || n !== state.dialog) return
    const choose = (name) => approve('prepare_message_file', { ...args(c), file: name }, '发送附件')
    const upload = () =>
      pick(async (file) => {
        if (!safe(seq, id)) return
        if (!file.size || file.size > 8 * 1024 * 1024) throw new Error('请选择不超过 8 MiB 的非空文件。')
        const saved = await stage(file)
        if (safe(seq, id)) return choose(saved.name)
      })
    const files = data.files
      .filter((f) => f.bytes > 0 && f.bytes <= 8 * 1024 * 1024)
      .map((f) =>
        item(
          `${badge('file', 2)}<div class="grow"><strong class="details">${esc(f.name)}</strong>${note(bytes(f.bytes))}</div>${icon('next')}`,
          () => choose(f.name),
        ),
      )
      .join('')
    modal(
      '发送文件',
      `<strong class="details">${esc(c.name)}</strong>${note('选择后先暂存在当前账号，仅在确认后发送。单个文件最大 8 MiB。')}
      ${btn('选择本机文件', upload, 'btn-outline', 'upload')}
      <div class="list">${files || empty('待交目录中没有可发送的文件')}</div>`,
    )
  }
  function groupName(c) {
    const verb = c ? '修改群名' : '创建群聊'
    const send = () => {
      const name = $('#im-group-name').value.trim()
      if (!name) return toast('请先输入群名。')
      return c
        ? approve('prepare_chat_rename', { chat_id: c.id, name, revision: c.revision }, verb)
        : approve('prepare_chat_create', { name }, verb)
    }
    const show = () =>
      modal(
        verb,
        `<label>群聊名称<input id="im-group-name" maxlength="64" value="${esc(c?.name || '')}" autocomplete="off"></label>
      ${note(c ? '修改后所有群成员都能看到新群名。' : '仅创建本人拥有的群聊，暂不添加成员。')}
      <footer>${btn('取消', close, 'btn-outline')}${btn('核对' + verb, send)}</footer>`,
      )
    return c ? show() : protect(show)
  }
  async function groupDetail(c, page = 1, query = '') {
    const id = currentId(),
      seq = state.seq,
      n = modal('群资料', busy())
    const g = await call('chat_group', { chat_id: c.id, page, query }, id)
    if (n !== state.dialog || !safe(seq, id)) return
    const names = g.items
      .map(
        (m) => `<div class="row between im-member">${badge('person', m.mine ? 0 : 3)}<div class="grow">
        <strong>${esc(m.name || '成员 ' + m.id)}</strong>${note('编号 ' + m.id)}</div>${pill((m.mine ? '我 · ' : '') + m.role, 'neutral')}${g.chat.can_rename && !m.mine && m.role === '成员' && available('prepare_chat_remove') ? btn('移除', () => approve('prepare_chat_remove', { chat_id: c.id, member_id: m.id }, '移除成员'), 'text') : ''}</div>`,
      )
      .join('')
    modal(
      '群资料',
      `<div class="row wrap between"><div class="grow"><strong class="details">${esc(g.chat.name)}</strong>
        ${note([g.chat.course_group ? '课程群' : '普通群', '编号 ' + c.id, g.chat.is_owner === true ? '我是群主' : ''].filter(Boolean).join(' · '))}</div>
        ${g.chat.can_rename && available('prepare_chat_rename') ? btn('修改群名', () => groupName(g.chat), 'text') : ''}</div>
        ${g.chat.can_rename && available('prepare_chat_invite') ? btn('邀请成员', () => contacts(false, '', 0, g.chat), 'btn-outline', 'add') : ''}
        ${lookup('im-member', '搜索本页成员或编号', query, (text) => groupDetail(c, page, text))}
        <div class="list">${names || empty('本页没有匹配成员')}</div>${note('第 ' + page + ' 页 · 仅显示当前账号可见的群成员')}
        ${g.skipped ? hint('有部分成员信息未能识别。') : ''}
        <div class="row between wrap">${page > 1 ? btn('上一页', () => groupDetail(c, page - 1, query), 'text', 'back') : ''}
        ${g.next_page ? btn('下一页', () => groupDetail(c, g.next_page, query), 'text', 'next') : ''}</div>`,
    )
  }
  document.addEventListener('input', (e) => {
    if (e.target.id === 'im-compose' && e.target.isConnected && owner === currentId()) draft = e.target.value
  })
  document.addEventListener('keydown', (e) => {
    if (state.page !== 'message' || e.key !== 'Enter' || e.isComposing) return
    const form = e.target.closest('.im-find')
    if (form && e.target.tagName === 'INPUT') {
      e.preventDefault()
      form.querySelector('button')?.click()
    }
  })
  async function page() {
    const account = currentId(),
      seq = state.seq
    if (owner !== account) {
      clear()
      owner = account
    }
    const list =
      cache ||
      (await call('chats', { query: nameFilter, unread: mode === 'unread', limit: 50, offset }, account))
    if (!safe(seq, account)) return ''
    cache = list
    let content
    if (selected) {
      const data = await call(
        'messages',
        { chat_id: selected, query, filter: type, before, anchor, limit: 50, radius: 5 },
        account,
      )
      if (!safe(seq, account)) return ''
      content = history(data)
      requestAnimationFrame(() => {
        if (!safe(seq, account)) return
        const thread = $('.im-thread')
        if (!thread) return
        const highlight = thread.querySelector('.im-match')
        if (highlight) thread.scrollTop = highlight.offsetTop - 60
        else thread.scrollTop = thread.scrollHeight
      })
    } else content = await globalSearch(account)
    return `<div class="im-shell${selected ? ' im-open' : ''}">
      <div class="im-inbox">${inbox(list)}</div>
      <div class="im-chat">${selected ? `<div class="im-back">${btn('全部会话', back, 'text', 'back')}</div>` : ''}${content}</div>
    </div>`
  }
  return {
    page,
    guard,
    openById: (chatId) => {
      if (typeof chatId !== 'string' || !/^[A-Za-z0-9_-]{1,100}$/.test(chatId))
        return toast('无法定位这个会话，请重新搜索。')
      if (owner !== currentId()) {
        clear()
        owner = currentId()
      }
      cache = null
      return openChat(chatId)
    },
    refresh: () => {
      cache = null
    },
  }
}
