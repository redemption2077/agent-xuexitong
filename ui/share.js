// Local-only destinations. The server resolves the original record again when
// saving. This module never accepts a URL, HTML, or a recipient as a target.
export function createShareUI({
  $,
  state,
  sheet,
  esc,
  btn,
  pill,
  hint,
  empty,
  busy,
  modal,
  close,
  call,
  available,
  go,
  currentId,
  explain,
}) {
  const can = (tool) => !state.info.read_only && state.info.status.data?.stored_session && available(tool)
  const active = (n, id) => state.dialog === n && sheet.open && currentId() === id
  const meta = (s) => `<small class="details">${esc(s)}</small>`
  const text = (s) => `<p class="details">${esc(s)}</p>`
  const foot = (...items) => `<footer class="sh-row">${items.join('')}</footer>`
  const cancel = () => btn('取消', close, 'btn-outline')
  const title = (s) => `<h3 class="details">${esc(s)}</h3>`
  const opt = (value, name, checked = false) =>
    `<option value="${esc(value)}" ${checked ? 'selected' : ''}>${esc(name)}</option>`
  const action = (source, label = '摘录与引用') =>
    can('save_share') && available('share_preview')
      ? btn(label, () => open(source), 'btn-outline sh-launch', 'notes')
      : ''
  const failure = (err) =>
    err.code === 'STALE' ? '来源或笔记已更新。原有内容没有被覆盖，请重新打开核对。' : err.message
  async function open(source) {
    if (!can('save_share')) return
    const id = currentId(),
      n = modal('摘录与引用', busy('正在核对选中的来源…'))
    try {
      const clip = await call('share_preview', { source }, id)
      if (!active(n, id)) return
      if (clip.account_id !== id) throw new Error('返回的账号不符，请重新选择。')
      const data = await call('notes', { limit: 20 }, id)
      if (!active(n, id)) return
      composer(source, clip, data, id)
    } catch (e) {
      if (active(n, id)) modal('暂时无法引用', hint(failure(e), 'error') + btn('关闭窗口', close))
    }
  }

  function composer(source, clip, data, id, draft = {}) {
    let targets = data.items.slice()
    const selected = clip.text
    const use = (value) => {
      $('#sh-excerpt').value = value
      $('#sh-count').textContent = `${Array.from(value).length} 字`
    }
    const trim = () => {
      const el = $('#sh-excerpt')
      const excerpt = el.value.substring(el.selectionStart, el.selectionEnd).trim()
      if (!excerpt) throw new Error('请先在原文中选中一段文字。')
      if ([...excerpt].length > 12000) throw new Error('请选择 12000 字以内的连续片段。')
      use(excerpt)
    }
    const search = async () => {
      const n = state.dialog
      const result = await call('notes', { query: $('#sh-query').value.trim(), limit: 50 }, id)
      if (!active(n, id) || !$('#sh-target')) return
      targets = result.items
      $('#sh-target').innerHTML = targetOptions('')
      $('#sh-target-count').textContent = `找到 ${result.total} 条，当前显示 ${targets.length} 条`
    }
    const targetOptions = (current) =>
      opt('', targets.length ? '请选择要追加的笔记' : '未找到可用笔记') +
      targets
        .map((v) =>
          opt(v.id, `${v.notebook_name} · ${v.title} · ${v.excerpt.slice(0, 32)}`, v.id === current),
        )
        .join('')
    const review = () => {
      const append = $('#sh-mode').value === 'append'
      const target = targets.find((v) => v.id === $('#sh-target').value)
      if (append && !target) throw new Error('请先选定要追加的笔记。')
      const book = data.notebooks.find((v) => v.id === $('#sh-notebook').value)
      const excerpt = $('#sh-excerpt').value.trim()
      const label = $('#sh-title').value.trim()
      if (!append && !label) throw new Error('请填写新笔记标题。')
      if (!excerpt || !clip.text.includes(excerpt) || [...excerpt].length > 12000)
        throw new Error('请选择一段不超过 12000 字的连续原文。')
      const draft = {
        append,
        target,
        book,
        label,
        excerpt,
        tags: $('#sh-tags').value.trim(),
        comment: $('#sh-comment').value.trim(),
        favorite: $('#sh-fav').checked,
      }
      const params = {
        source,
        revision: clip.revision,
        excerpt,
        comment: draft.comment,
        favorite: draft.favorite,
        tags: draft.tags
          .split(/[,，]/)
          .map((t) => t.trim())
          .filter(Boolean),
        ...(append
          ? { append_to: target.id, append_revision: target.revision }
          : { title: label, notebook_id: book.id }),
      }
      const dest = append
        ? `追加到「${target.notebook_name}」的「${target.title}」`
        : `在「${book.name}」新建「${label}」`
      const back = () => composer(source, clip, { ...data, items: targets }, id, draft)
      modal(
        '核对本机引用',
        pill('仅保存到本机', 'good') +
          title(dest) +
          meta(clip.source_line) +
          `<blockquote class="sh-quote details">${esc(excerpt)}</blockquote>` +
          (draft.comment ? text('我的批注\n' + draft.comment) : '') +
          meta([clip.label, ...params.tags, ...(params.favorite ? ['加入收藏'] : [])].join(' · ')) +
          foot(
            btn('返回修改', back, 'btn-outline'),
            btn(append ? '确认追加' : '确认保存', async () => {
              const stamp = modal('保存引用', busy('正在复核来源与版本…'))
              try {
                const saved = await call('save_share', params, id)
                if (!active(stamp, id)) return
                modal(
                  saved.appended ? '已追加到本机笔记' : '已保存本机摘录',
                  title(saved.title) +
                    meta(saved.notebook_name + ' · ' + saved.tags.join('、')) +
                    (saved.appended
                      ? hint('生成待交文件时会显示目标笔记的完整内容，请在创建前核对。', 'info')
                      : '') +
                    foot(
                      btn('查看笔记与收藏', () => go('notes'), 'btn-outline', 'notes'),
                      can('stage_notes') ? btn('生成待交文件', () => stage([saved]), 'btn', 'inbox') : '',
                    ),
                )
              } catch (e) {
                if (active(stamp, id))
                  modal(
                    '未保存本机引用',
                    hint(failure(e), 'error') +
                      foot(
                        btn('返回修改', back, 'btn-outline'),
                        btn('重新读取来源', () => open(source)),
                      ),
                  )
              }
            }),
          ),
      )
    }
    const who = state.info.status.data?.account_name || '当前账号'
    modal(
      '摘录与引用',
      `<div class="sh-editor stack">${meta(who + ' · ' + clip.source_line)}
      ${clip.filtered ? hint('链接或敏感字段已经省略。请核对以下文字。', 'info') : ''}
      ${source.kind === 'message' ? hint('只摘录选中消息的可见文字。不会附带发送人或会话编号，请留意正文中的隐私。') : ''}
      <label>原文<textarea id="sh-excerpt" readonly aria-describedby="sh-tip"></textarea></label>
      <div class="sh-row">${btn('仅保留选中段落', trim, 'text')}${btn('还原原文', () => use(clip.text), 'text', 'sync')}<small id="sh-count"></small></div>
      <small id="sh-tip">可直接保留整段，或先选中原文中的连续片段再截取。最多 12000 字。</small>
      <label>保存方式<select id="sh-mode">${opt('new', '新建本机笔记', !draft.append)}${opt('append', '追加到已有笔记', draft.append)}</select></label>
      <div id="sh-new" class="stack"><label>新笔记标题<input id="sh-title" maxlength="160" value="${esc(draft.label || clip.title)}" autocomplete="off"></label>
        <label>目标笔记本<select id="sh-notebook">${data.notebooks.map((v) => opt(v.id, v.name, v.id === (draft.book?.id || 'unfiled'))).join('')}</select></label></div>
      <div id="sh-existing" class="stack"><div class="sh-row"><input type="search" aria-label="查找本机笔记" placeholder="按标题、正文或标签查找" id="sh-query">
        ${btn('查找笔记', search, 'btn-outline')}</div><label>追加到<select id="sh-target">${targetOptions(draft.target?.id)}</select></label>
        <small id="sh-target-count">显示最近 ${targets.length} 条笔记，可再搜索。原有正文会保留。</small></div>
      <label>我的批注（可选）<textarea id="sh-comment" maxlength="3000" placeholder="记录自己的想法">${esc(draft.comment)}</textarea></label>
      <label>补充标签<input id="sh-tags" placeholder="用逗号分隔" autocomplete="off" value="${esc(draft.tags)}"></label>
      <div class="sh-row">${pill(clip.label)}<label class="row"><input type="checkbox" id="sh-fav" ${draft.favorite ? 'checked' : ''}>加入本机收藏</label></div>
      ${foot(cancel(), btn('核对引用', review, 'btn', 'check'))}</div>`,
    )
    use(draft.excerpt || selected)
    const toggle = () => {
      const append = $('#sh-mode').value === 'append'
      $('#sh-new').hidden = append
      $('#sh-existing').hidden = !append
    }
    $('#sh-mode').addEventListener('change', toggle)
    $('#sh-query').addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) search().catch(explain)
    })
    toggle()
  }

  // One explicit ordered set. Search and pagination never add an item.
  async function stage(seed = [], initial = {}) {
    if (!can('stage_notes')) return
    const id = currentId()
    const selected = seed.map((v) => ({ id: v.id, title: v.title, revision: v.revision }))
    let offset = 0,
      filter = { ...initial, trash: false },
      fileName =
        '学习摘录-' +
        new Date()
          .toISOString()
          .slice(0, 19)
          .replace(/[^0-9]/g, '') +
        '.md'
    const showPicker = async () => {
      const n = modal('选择本机笔记', busy())
      const data = await call('notes', { ...filter, offset, limit: 20 }, id)
      if (!active(n, id)) return
      const nav = (value) => {
        offset = value
        return showPicker()
      }
      const search = () => {
        filter = { query: $('#sh-find').value.trim() }
        return nav(0)
      }
      const select = () => (selected.length ? order() : Promise.reject(new Error('请先选择笔记。')))
      const rows = data.items
        .map(
          (
            r,
            i,
          ) => `<label class="sh-choice"><input type="checkbox" autocomplete="off" data-sh-pick="${i}" ${selected.some((v) => v.id === r.id) ? 'checked' : ''}>
        <span class="grow"><strong>${esc(r.title)}</strong>${meta(joinDescription(r))}</span></label>`,
        )
        .join('')
      modal(
        '选择本机笔记',
        meta('按选择顺序合并为一份 Markdown。每次最多 20 条，不会上传。') +
          `<div class="sh-row"><input type="search" id="sh-find" value="${esc(filter.query)}" placeholder="搜索本机笔记" aria-label="搜索待合并的笔记">${btn('查找', search, 'btn-outline')}</div>
        <div id="sh-picks" class="stack tight">${rows || empty('没有匹配的本机笔记。')}</div>` +
          foot(
            offset ? btn('上一页', () => nav(Math.max(0, offset - 20)), 'text', 'back') : '',
            data.next_offset != null ? btn('下一页', () => nav(data.next_offset), 'text', 'next') : '',
            `<small id="sh-chosen">已选 ${selected.length} 条</small>`,
            btn('核对顺序', select),
          ),
      )
      $('#sh-picks').addEventListener('change', (e) => {
        const v = data.items[Number(e.target.dataset.shPick)]
        if (!v) return
        if (e.target.checked) {
          if (selected.length >= 20) {
            e.target.checked = false
            explain(new Error('最多选择 20 条。'))
            return
          }
          selected.push({ id: v.id, title: v.title, revision: v.revision })
        } else {
          const i = selected.findIndex((r) => r.id === v.id)
          if (i >= 0) selected.splice(i, 1)
        }
        $('#sh-chosen').textContent = '已选 ' + selected.length + ' 条'
      })
    }
    const joinDescription = (r) => [r.notebook_name, r.excerpt?.slice(0, 45)].filter(Boolean).join(' · ')
    const order = () => {
      if (!selected.length) return showPicker()
      const move = (i, j) => {
        const [v] = selected.splice(i, 1)
        if (j !== null) selected.splice(j, 0, v)
        return order()
      }
      const list = selected
        .map(
          (
            r,
            i,
          ) => `<div class="sh-item"><span class="grow details">${i + 1}. ${esc(r.title)}</span><div class="sh-row">
        ${i ? btn('上移', () => move(i, i - 1), 'text') : ''}
        ${i + 1 < selected.length ? btn('下移', () => move(i, i + 1), 'text') : ''}
        ${btn('移除', () => move(i, null), 'text')}</div></div>`,
        )
        .join('')
      modal(
        '核对顺序与文件名',
        `<div class="list">${list}</div>` +
          btn(
            '继续选择',
            () => {
              offset = 0
              filter = {}
              return showPicker()
            },
            'text',
            'add',
          ) +
          `<label>待交文件名<input id="sh-filename" autocomplete="off" required value="${esc(fileName)}"></label>` +
          meta('仅保留标题和正文，省略原链接、账号、标签及笔记本信息。同名文件不会被覆盖。') +
          foot(cancel(), btn('预览待交文件', preview)),
      )
      $('#sh-filename').addEventListener('input', (e) => (fileName = e.target.value.trim()))
    }
    const preview = async () => {
      const params = { name: fileName, items: selected.map((r) => ({ note_id: r.id, revision: r.revision })) }
      const n = state.dialog
      const data = await call('stage_notes', params, id)
      if (!active(n, id)) return
      if (data.state !== 'awaiting_confirmation' || !data.confirmation || !data.markdown)
        throw new Error('无法获取完整待交内容。')
      const save = async () => {
        const v = state.dialog
        const result = await call('stage_notes', { ...params, confirmation: data.confirmation }, id)
        if (!active(v, id)) return
        if (!result.created || result.uploaded !== false) throw new Error('请到待交目录核对文件。')
        modal(
          '已创建待交文件',
          title(result.name) +
            meta(`${result.bytes} 字节 · ${result.count} 条笔记`) +
            hint('仅创建本机副本。尚未提交作业或发送消息。', 'info') +
            foot(
              btn('完成', close, 'btn-outline'),
              btn('查看待交文件', () => go('file')),
            ),
        )
      }
      modal(
        '待交文件预览',
        title(data.name) +
          meta(`${data.count} 条笔记 · ${data.bytes} 字节`) +
          (data.filtered ? hint('链接或敏感字段已省略。请核对实际生成的文字。') : '') +
          `<pre class="sh-markdown">${esc(data.markdown)}</pre>` +
          meta(data.instruction) +
          foot(btn('返回调整', order, 'btn-outline'), btn('确认创建', save)),
      )
    }
    return selected.length ? order() : showPicker()
  }
  return { action, open, stage }
}
