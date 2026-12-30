// Historical views intentionally have no links that start an attempt or submit work.
export function createSnapshotUI(ctx) {
  const {
    state,
    currentId,
    available,
    call,
    go,
    panel,
    esc,
    btn,
    empty,
    hint,
    pill,
    modal,
    close,
    busy,
    sheet,
    toast,
  } = ctx
  const sources = {
    courses: '课程目录',
    schedule: '周课表',
    exams: '考试安排',
    chapters: '章节',
    homework: '作业列表',
    deadlines: '作业截止',
  }
  const stamp = (t) => new Date(t * 1000).toLocaleString('zh-CN', { hour12: false })
  const label = (r) =>
    [sources[r.source], r.course_name, r.source === 'schedule' ? '第 ' + r.week + ' 周' : '']
      .filter(Boolean)
      .join(' · ')
  const text = (r) =>
    '<div class="sn-row"><strong class="details">' +
    esc(r.title) +
    '</strong><p class="quiet details">' +
    esc(
      [
        label(r),
        r.number,
        r.teacher,
        r.room,
        r.day,
        r.start,
        r.end,
        r.deadline ||
          (r.source === 'deadlines' ? (r.deadline_status === 'none' ? '无截止时间' : '截止时间待核实') : ''),
        r.year_estimated ? '年份推算' : '',
        r.status,
        r.locked ? '未开放' : '',
      ]
        .filter(Boolean)
        .join(' · '),
    ) +
    '</p><small>' +
    esc(stamp(r.captured_at)) +
    ' 保存</small></div>'
  const valid = (d, id) => state.dialog === d && currentId() === id && sheet.open
  async function browse(id, revision, filter, offset = 0) {
    const d = modal('快照内容', busy())
    const r = await call('snapshot_search', { ...filter, revision, offset, limit: 25 }, id)
    if (!valid(d, id)) return
    modal(
      '快照内容',
      hint(r.warning, 'info') +
        (r.errors?.length ? hint('部分内容还需联网核对。') : '') +
        '<div class="sn-results">' +
        (r.items.map(text).join('') || empty('没有匹配的历史记录')) +
        '</div><footer>' +
        (offset
          ? btn('上一页', () => browse(id, revision, filter, Math.max(0, offset - 25)), 'btn-outline')
          : '') +
        (r.next_offset != null ? btn('下一页', () => browse(id, revision, filter, r.next_offset)) : '') +
        '</footer>',
    )
  }
  async function update(id) {
    const settings = Object.entries(sources)
      .map(
        ([key, name]) =>
          '<label class="row"><input type="checkbox" value="' +
          key +
          '" name="sn-source">' +
          name +
          '</label>',
      )
      .join('')
    const d = modal(
      '更新课程快照',
      hint('按所选范围联网读取并保存到本机。退出后仍保留，重新登录同一账号可查看。') +
        '<div class="sn-choices">' +
        settings +
        '</div><div class="sn-courses"></div><footer>' +
        btn('取消', close, 'btn-outline') +
        btn('保存所选', save) +
        '</footer>',
    )
    const chosen = (s) => [...sheet.querySelectorAll('input[name="' + s + '"]:checked')].map((el) => el.value)
    const needs = () => chosen('sn-source').some((k) => ['homework', 'chapters', 'deadlines'].includes(k))
    const box = sheet.querySelector('.sn-courses')
    let generation = 0
    sheet.querySelector('.sn-choices').onchange = async () => {
      if (!needs()) {
        generation++
        box.replaceChildren()
        return
      }
      if (box.querySelector('input') || box.querySelector('.loading')) return
      const seq = ++generation
      box.innerHTML = busy()
      try {
        const rows = await call('courses', {}, id)
        if (valid(d, id) && seq === generation)
          box.innerHTML =
            '<h3>选择课程 · 最多 12 门</h3>' +
            rows
              .map(
                (c) =>
                  '<label class="row"><input type="checkbox" name="sn-course" value="' +
                  esc(c.key) +
                  '"><span class="details">' +
                  esc(c.name) +
                  ' · ' +
                  esc(c.key) +
                  '</span></label>',
              )
              .join('')
      } catch (e) {
        if (valid(d, id) && seq === generation) box.innerHTML = hint(e.message, 'error')
      }
    }
    async function save() {
      const selected = chosen('sn-source'),
        courses = needs() ? chosen('sn-course') : []
      if (!selected.length) throw Error('请先选择保存范围。')
      if (needs() && (!courses.length || courses.length > 12)) throw Error('请选择 1 至 12 门课程。')
      const n = modal('正在更新', busy('正在读取所选范围，关闭此窗口不会中断更新。'))
      const r = await call('snapshot_update', { sources: selected, courses }, id)
      if (!valid(n, id)) return
      const status = {
        saved: '已保存',
        retained: '更新失败，已保留原记录',
        partial: '部分保存',
        failed: '未保存',
      }
      modal(
        '更新结果',
        '<p>本次保存 ' +
          esc(r.captured) +
          ' 项范围</p>' +
          r.items
            .map(
              (item) =>
                '<p class="details">' +
                esc(label(item)) +
                ' · ' +
                esc(status[item.state] || item.state) +
                '</p>',
            )
            .join('') +
          btn('完成', () => go('snapshot')),
      )
    }
  }
  async function remove(id, revision, part) {
    const args = part ? { part_ids: [part], revision } : { all: true, revision }
    const d = modal('移除快照', busy())
    const r = await call('snapshot_remove', args, id)
    if (!valid(d, id) || r.state !== 'awaiting_confirmation') return
    const confirm = async () => {
      const result = await call(
        'snapshot_remove',
        { ...args, issued_at: r.issued_at, confirmation: r.confirmation },
        id,
      )
      if (result.state === 'removed' && currentId() === id) {
        toast('已移除本机快照')
        await go('snapshot')
      }
    }
    modal(
      '移除本机快照',
      hint('将从 ' + r.account_name + ' 移除 ' + r.count + ' 条历史记录。此操作无法撤销，不影响平台。') +
        r.items.map((p) => '<p class="details">' + esc(label(p)) + '</p>').join('') +
        '<footer>' +
        btn('取消', close, 'btn-outline') +
        btn('确认移除', confirm, 'btn danger') +
        '</footer>',
    )
  }
  async function page() {
    const id = currentId(),
      r = await call('snapshot_status', {}, id)
    const read = (part) => browse(id, r.revision, { part_id: part })
    const find = () => browse(id, r.revision, { query: ctx.$('#sn-query').value.trim() })
    const list = r.items
      .map(
        (p) =>
          '<div class="sn-row row wrap"><div class="grow"><h3 class="details">' +
          esc(label(p)) +
          '</h3><small>' +
          esc(stamp(p.captured_at)) +
          ' · ' +
          p.count +
          ' 条</small></div>' +
          (!p.complete ? pill('有缺项', 'warn') : p.stale ? pill('需要更新', 'warn') : '') +
          btn('查看', () => read(p.part_id), 'btn-outline') +
          (available('snapshot_remove') ? btn('移除', () => remove(id, r.revision, p.part_id), 'text') : '') +
          '</div>',
      )
      .join('')
    return (
      '<div class="deck">' +
      hint(r.warning, 'info') +
      panel(
        '已存 ' + r.count + ' 条历史记录',
        (r.stored
          ? '<div class="row"><input id="sn-query" type="search" maxlength="160" aria-label="搜索快照" placeholder="搜索已保存的内容">' +
            btn('搜索', find, 'btn-outline', 'search') +
            '</div>'
          : '') + (list || empty('尚未保存。联网时可选择课程、课表、考试或作业。')),
        available('snapshot_update') ? btn('更新快照', () => update(id), 'btn', 'sync') : '',
      ) +
      (r.stored && available('snapshot_remove')
        ? btn('清空本机快照', () => remove(id, r.revision), 'text')
        : '') +
      '</div>'
    )
  }
  return { page, open: () => go('snapshot') }
}
