import { createScanUI } from './scan.js'
import { createDeliveryUI } from './delivery.js'
import { createInboxUI } from './inbox.js'
import { createReviewUI } from './review.js'
import { createProfileUI } from './profile.js'
import { createShareUI } from './share.js'
import { createAppearanceUI } from './appearance.js'
import { createSearchUI } from './search.js'
import { createSnapshotUI } from './snapshot.js'
import { createForumUI } from './forum.js'
import { createCommunityUI } from './community.js'
import { createInsightsUI } from './insights.js'
import { createCloudUI } from './cloud.js'
import { createEnrollmentUI } from './enrollment.js'
import { createPlannerUI } from './planner.js'
import { createNotesUI } from './notes.js'
import { createStudyUI } from './study.js'
import { createMessagesUI } from './messages.js'
import { createWorkUI } from './work.js'
import { createOfflineUI } from './offline.js'
import { createLibraryUI } from './library.js'
import { createLiveClassUI } from './liveclass.js'
import { createNoticesUI } from './notices.js'
import { positionRequest } from './map.js'
import { createClassroomUI } from './classroom.js'
import { createExamUI } from './exams.js'
import { createAccountsUI } from './accounts.js'
// Agent Xuexitong. UI assets are bundled locally. No remote scripts, analytics or fonts.
const $ = (s) => document.querySelector(s)
const app = $('#app'),
  sheet = $('#sheet')
const esc = (v) =>
  String(v ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
  )
const path = {
  snapshot: 'M3 4h18v16H3zM6 8h12M6 12h5m1 4h6',
  appearance: 'M12 3V21M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18ZM15 8h2m-2 4h3m-3 4h2',
  review: 'M4 3h13v8M4 3v18h9M8 8h6M8 12h3M15 17l3 3 4-6',
  forum: 'M4 3h16v13H9l-5 4v-4H3V4ZM7 8h9M7 12h5',
  community: 'M11 8a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM2 20v-2a6 6 0 0 1 12 0v2m1-15a3 3 0 0 1 0 6m2 2q5 1 5 7',
  insights: 'M4 19V9m6 10V5m6 14v-6m5 6V7M2 21h20',
  cloud: 'M5 18h14a4 4 0 0 0 0-8 7 7 0 0 0-14-1 4.5 4.5 0 0 0 0 9Z',
  offline: 'M12 3v11m-4-4 4 4 4-4M4 14v6h16v-6',
  study: 'M3 4h18v14H3zM8 21h8m-6-7V8l5 3-5 3Z',
  notes: 'M5 3h14v18H5zM3 8h4m-4 5h4m-4 5h4m3-10h6m-6 5h4',
  liveclass: 'M3 6h12v12H3zM15 10l6-4v12l-6-4',
  library: 'M3 4h4v16H3zM7 4h5v16H7zM13 5l4-1 4 15-4 1zM3 8h9',
  enrollment: 'M3 5h12M3 11h8M3 17h8m6-6v9m-4-4.5h8',
  account: 'M15 7a3 3 0 1 1-6 0 3 3 0 1 1 6 0Zm-10 13a7 7 0 0 1 14 0',
  batch: 'M3 6l2 2 4-4m3 2h9M3 13l2 2 4-4m3 2h9M3 20l2 2 4-4m3 2h9',
  classroom: 'M3 4h18v12H3ZM8 21l4-5 4 5M7 9h2l2-2 2 5 2-3h2',
  home: 'M3 10 12 3l9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1Z',
  book: 'M12 6q-4-3-10-2v15q6-1 10 2 4-3 10-2V4q-6-1-10 2v15',
  cal: 'M7 2v4m10-4v4M3 9h18M5 4h14q2 0 2 2v13q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM7 13h2m4 0h4M7 17h2',
  exam: 'M5 3h11l3 3v15H5ZM9 8h4m-4 4h6m-6 4h4',
  work: 'M8 4H6q-2 0-2 2v13q0 2 2 2h12q2 0 2-2V6q0-2-2-2h-2M8 3h8v4H8ZM8 14l3 3 5-6',
  bell: 'M5 11c0-9 14-9 14 0 0 4 2 5 2 7H3c0-2 2-3 2-7Zm5 10h4M12 2v2',
  file: 'M3 5a1 1 0 0 1 1-1h5l3 3h8a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1ZM3 10h18',
  doc: 'M5 3h9l5 5v13H5ZM14 3v6h5M9 13h6m-6 4h4',
  message: 'M21 11c0 5-4 9-9 9a10 10 0 0 1-4-.9L3 21l1.4-5A9 9 0 1 1 21 11ZM8 11h.1m3.9 0h.1m3.9 0h.1',
  devices: 'M12 17H3V4h18v4M7 21h5m-3 0v-4m7-6h5v10h-5zm2.5 7.5h.1',
  agent: 'm7 8-4 4 4 4m10-8 4 4-4 4M14 4l-4 16',
  grid: 'M3 3h7v7H3zm11 0h7v7h-7zM3 14h7v7H3zm11 0h7v7h-7z',
  more: 'M5 12h.1m6.9 0h.1m6.9 0h.1',
  sync: 'M4 10a8 8 0 0 1 14-4l2 3m0-6v6h-6m6 5A8 8 0 0 1 6 18l-2-3m0 6v-6h6',
  next: 'm9 6 6 6-6 6',
  back: 'm15 6-6 6 6 6',
  close: 'M6 6l12 12M18 6 6 18',
  search: 'M18 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0Zm-2 6 5 5',
  place: 'M19 10c0 5-7 11-7 11s-7-6-7-11a7 7 0 1 1 14 0Zm-5 0a2 2 0 1 1-4 0 2 2 0 1 1 4 0Z',
  person: 'M16 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM4 21a8 7 0 0 1 16 0',
  stats: 'M4 21V3m0 18h17M9 16v-4m5 4V6m5 10V9',
  inbox: 'M4 13 7 4h10l3 9v7H4Zm0 0h5l1 3h4l1-3h5',
  upload: 'M12 15V3M6 9l6-6 6 6M4 15v6h16v-6',
  down: 'M12 3v12M6 9l6 6 6-6M4 15v6h16v-6',
  add: 'M12 5v14M5 12h14',
  check: 'm4 12 5 5L20 6',
  star: 'm12 2 2.6 7.4L22 12l-7.4 2.6L12 22l-2.6-7.4L2 12l7.4-2.6Z',
  clock: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v5l3 2',
  scan: 'M3 8V3h5m8 0h5v5m0 8v5h-5m-8 0H3v-5m1-4h16',
  alert: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v6m0 3h.1',
  phone: 'M6 3h12v18H6Zm5 15h2',
  exit: 'M10 3H4v18h6M9 12h12m-5-5 5 5-5 5',
}
const icon = (k) =>
  `<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${path[k] || path.doc}"/></svg>`
const brand = `<div class="logo"><img src="/brand.svg" alt=""><div><strong>Agent 学习通</strong><small>Xuexitong</small></div></div>`
const heroArt = `<svg class="art" viewBox="0 0 460 172" fill="none" preserveAspectRatio="xMaxYMid meet" aria-hidden="true">
 <defs><linearGradient id="edge" x2="1" y2="1"><stop stop-color="#f7fdff"/><stop offset="1" stop-color="#c6ebff"/></linearGradient>
 <linearGradient id="shade" x2="1" y2="1"><stop stop-color="#9ad2ff"/><stop offset="1" stop-color="#567ad5"/></linearGradient></defs>
 <circle cx="339" cy="107" r="140" fill="#fff" opacity=".055"/><circle cx="339" cy="107" r="109" fill="#fff" opacity=".052"/>
 <circle cx="339" cy="107" r="78" fill="#fff" opacity=".06"/>
 <path d="M1 150 Q127 109 165 139C224 184 95 197 115 136C128 96 200 137 271 90" stroke="#cbe6ff" stroke-dasharray="5 7" stroke-linecap="round" stroke-width="1.8" opacity=".8"/>
 <path d="m184 59 4 9 9 4-9 3-4 10-3-10-9-3 9-4Z" fill="#a4ffe2"/>
 <path d="m420 119 3 7 7 3-7 3-3 7-3-7-7-3 7-3Z" fill="#eaf8ff"/>
 <circle cx="243" cy="34" r="4" fill="#fbd168"/><circle cx="390" cy="98" r="2.5" fill="#b3d4ff"/>
 <path d="m232 93 147-48-57 111-22-47Z" fill="#1540b9" opacity=".25"/>
 <path d="m204 80 183-58-70 138-24-58Z" fill="url(#edge)"/>
 <path d="m204 80 183-58-117 77Z" fill="white"/>
 <path d="m270 99 117-77-94 80-23 31Z" fill="url(#shade)"/>
 <path d="m270 133 23-31 7 16Z" fill="#457fda"/>
 <path d="m293 102 94-80-70 138Z" fill="url(#edge)"/>
 <path d="m379 42-61 113" stroke="white" stroke-width="2" opacity=".55"/>
</svg>`
const pages = {
  review: '错题本',
  profile: '个人资料',
  appearance: '外观与阅读',
  snapshot: '课程快照',
  insights: '我的学情',
  forum: '课程讨论区',
  community: '学习小组',
  classroom: '课堂',
  home: '今天',
  exam: '考试',
  book: '我的课程',
  cal: '日程与课表',
  enrollment: '课程管理',
  cloud: '个人云盘',
  offline: '离线资料',
  notes: '笔记与收藏',
  library: '图书馆',
  liveclass: '直播与回放',
  study: '学习窗口',
  work: '作业',
  bell: '通知',
  file: '文件',
  message: '消息',
  devices: '设备协作',
  agent: 'Agent 接入',
  grid: '工具箱',
  account: '账户',
  batch: '批量操作',
}
const landing = history.state?.axxtReturn
const state = {
  page: landing?.page === 'account' ? 'account' : 'home',
  key: '',
  info: null,
  seq: 0,
  dialog: 0,
  courses: null,
  tab: 0,
}
const currentId = () => state.info?.account_id || state.info?.status.data?.account_id || landing?.id
let secret = location.hash.slice(1) || sessionStorage.getItem('axxt_key') || ''
if (location.hash || landing) history.replaceState(null, '', location.pathname)
let seq = 0,
  timeout
const actions = new Map()
const act = (fn) => {
  const id = String(++seq)
  actions.set(id, fn)
  return id
}
const btn = (label, fn, cls = 'btn', ic = '') =>
  `<button type="button" class="${cls}" data-act="${act(fn)}">${ic ? icon(ic) : ''}${esc(label)}</button>`
const item = (html, fn, cls = 'lineitem') =>
  `<button type="button" class="${cls}" data-act="${act(fn)}">${html}</button>`
const next = (label, fn) => item(esc(label) + icon('next'), fn, 'text')
const pill = (x, t = '') => `<span class="pill ${t}">${esc(x)}</span>`
const badge = (ic, i = 0) => `<span class="badge c${i % 6}">${icon(ic)}</span>`
const panel = (title, body, right = '') =>
  `<section class="panel"><header><h2>${esc(title)}</h2>${right}</header>${body}</section>`
const hint = (s, kind = '') => `<div class="hint ${kind}">${icon('alert')}<span>${esc(s)}</span></div>`
const empty = (s) => `<p class="empty">${esc(s)}</p>`
const busy = (s = '正在读取…') => `<div class="loading">${esc(s)}</div>`
const line = (ic, title, note, fn, color = 0, right = icon('next')) =>
  item(
    badge(ic, color) +
      `<div class="grow"><h3 class="trunc">${esc(title)}</h3><small class="trunc">${esc(note)}</small></div>` +
      right,
    fn,
  )
const pretty = (obj) => `<pre>${esc(JSON.stringify(obj, null, 2))}</pre>`
function toast(message) {
  const t = $('#toast')
  t.textContent = message
  t.hidden = false
  clearTimeout(timeout)
  timeout = setTimeout(() => (t.hidden = true), 3600)
}
function modal(title, body) {
  state.dialog++
  sheet.innerHTML = `<header><h2 id="title">${esc(title)}</h2><button type="button" class="square" aria-label="关闭" data-act="${act(close)}">${icon('close')}</button></header><div class="body">${body}</div>`
  if (!sheet.open) sheet.showModal()
  sheet.scrollTop = 0
  return state.dialog
}
function close() {
  if (sheet.open) sheet.close()
  state.dialog++
}
sheet.addEventListener('cancel', () => state.dialog++)
function explain(e) {
  if (sheet.open) {
    const el = sheet.querySelector('.error')
    if (el) el.remove()
    sheet.querySelector('.body').insertAdjacentHTML('beforeend', hint(e.message || '操作失败', 'error'))
  } else toast(e.message || '操作失败')
}
document.addEventListener('click', async (event) => {
  const b = event.target.closest('[data-act]')
  if (!b || b.disabled) return
  const fn = actions.get(b.dataset.act)
  if (!fn) return
  b.disabled = true
  try {
    await fn(b)
  } catch (e) {
    explain(e)
  } finally {
    b.disabled = false
  }
})
document.addEventListener('keydown', (e) => {
  if (
    (e.metaKey || e.ctrlKey) &&
    e.key.toLowerCase() === 'k' &&
    !sheet.open &&
    !app.inert &&
    state.info?.status.data?.stored_session
  ) {
    e.preventDefault()
    searchDialog().catch(explain)
  }
})
async function api(path, data = null, headers = {}, image = false) {
  const binary = data instanceof Blob
  const r = await fetch('/api/' + path, {
    method: data === null ? 'GET' : 'POST',
    headers: {
      Authorization: 'Bearer ' + secret,
      ...(currentId() && !path.startsWith('tool/') ? { 'X-Axxt-Account': currentId() } : {}),
      ...(!binary && data !== null ? { 'Content-Type': 'application/json' } : {}),
      ...headers,
    },
    body: data === null ? undefined : binary ? data : JSON.stringify(data),
    cache: 'no-store',
    redirect: 'error',
  })
  if (r.status === 401) {
    sessionStorage.removeItem('axxt_key')
    throw new Error('服务密钥无效，请重新连接。')
  }
  if (!r.ok) throw new Error(r.status === 413 ? '文件或请求过大。' : '请求未通过校验，请核对连接与操作范围。')
  if (image === 'response') return r
  if (image && r.headers.get('Content-Type')?.startsWith('image/')) return r.blob()
  const result = await r.json()
  if (!result.ok) {
    const e = new Error(result.error?.message || '操作未成功。')
    e.code = result.error?.code
    e.data = result.data
    throw e
  }
  return result.data
}
const globalTool = (name) =>
  name === 'guide' || name === 'accounts' || name.startsWith('account_') || name.startsWith('batch_')
const call = (tool, args = {}, accountId = currentId()) =>
  api('tool/' + tool, accountId && !globalTool(tool) ? { ...args, account_id: accountId } : args)
const available = (name) => state.info.tools.some((t) => t.name === name)
const follow = async (name, args = {}, title = '详情') => {
  const n = modal(title, busy())
  try {
    const result = await call(name, args)
    if (n === state.dialog) showResult(title, result)
  } catch (e) {
    if (n === state.dialog) modal(title, hint(e.message, 'error') + (e.data ? pretty(e.data) : ''))
  }
}
function review(p) {
  const text = p.answers
    ? Object.entries(p.answers)
        .map(
          ([k, v]) =>
            '<div class="notice"><small>题号 ' +
            esc(k) +
            '</small><p class="details">' +
            esc(Array.isArray(v) ? v.join(' / ') : v) +
            '</p></div>',
        )
        .join('')
    : ''
  const files = p.files
    ? Object.values(p.files)
        .map(
          (f) =>
            '<div class="row">' + badge('doc') + '<span class="details">' + esc(f.name) + '</span></div>',
        )
        .join('')
    : ''
  const message = p.message ? '<p class="details">' + esc(p.message) + '</p>' : ''
  const body = text + files + message
  return body
    ? '<section class="list">' +
        body +
        '</section><details><summary>核对完整参数</summary>' +
        pretty(p) +
        '</details>'
    : pretty(p)
}
function showResult(title, data) {
  if (data?.state === 'preview') {
    modal(
      '核对操作',
      `<strong>${esc(data.target)}</strong><p class="quiet">当前账号 · ${esc(data.account)}　有效时间 ${data.valid_seconds} 秒</p>${review(data.preview)}<footer>${btn(
        '放弃',
        async () => {
          await call('cancel', { ticket: data.ticket })
          close()
          toast('已取消')
        },
        'btn-outline',
      )}${btn('确认执行一次', () => follow('confirm', { ticket: data.ticket, target: data.target }, '执行结果'))}</footer>`,
    )
  } else if (data?.state) {
    const stateLabels = {
      verified: '平台已核实',
      recorded: '平台已记录提交，答案未核实',
      accepted: '请求已受理',
      opened: '窗口已打开',
      cancelled: '已取消',
      waiting: '正在等待设备',
    }
    modal(
      title,
      pill(stateLabels[data.state] || data.state, data.state === 'verified' ? 'good' : '') +
        (data.target ? '<strong class="details">' + esc(data.target) + '</strong>' : '') +
        (data.message ? '<p>' + esc(data.message) + '</p>' : '') +
        '<details><summary>查看操作记录</summary>' +
        pretty(data) +
        '</details>' +
        btn('完成', async () => {
          close()
          await refresh()
        }),
    )
  } else if (data?.path) {
    modal(
      title,
      '<strong>已保存到运行主机</strong><p class="details">' +
        esc(data.path) +
        '</p><small>' +
        Math.ceil(data.bytes / 1024) +
        ' KiB</small><details><summary>文件详情</summary>' +
        pretty(data) +
        '</details>',
    )
  } else modal(title, pretty(data))
}
function navigation(key, small = false) {
  const name = key === 'more' ? '更多' : pages[key]
  const selected =
    state.page === key || (key === 'more' && !['home', 'book', 'classroom', 'work'].includes(state.page))
  return item(
    icon(key) + `<span>${esc(name)}</span>`,
    () => (key === 'more' ? more() : go(key)),
    `${small ? '' : 'navbtn'} ${selected ? 'selected' : ''}`,
  )
}
const studyPages = ['home', 'book', 'classroom', 'cal', 'work', 'exam', 'insights', 'bell', 'message']
const resourcePages = ['notes', 'file', 'library', 'liveclass', 'forum', 'community', 'review', 'snapshot']
const workspacePages = ['batch', 'devices', 'agent', 'grid', 'appearance']
function visiblePage(k) {
  if (k === 'snapshot') return available('snapshot_status') && Boolean(snapshotUI.page)
  const requires = {
    message: 'chats',
    batch: 'batch_read',
    cloud: 'drive',
    offline: 'offline_files',
    study: 'window_list',
  }
  return !requires[k] || available(requires[k])
}
function more() {
  const groups = [
    ['学习', ['exam', 'cal', 'insights', 'bell', 'message', 'enrollment', 'study']],
    ['资源', [...resourcePages, 'cloud', 'offline']],
    ['协作与工具', [...workspacePages, 'account']],
  ]
  modal(
    '更多',
    groups
      .map(
        ([label, keys]) =>
          `<section class="hub-group"><h3>${esc(label)}</h3><div class="hub-grid">${keys
            .filter(visiblePage)
            .map((k) => navigation(k))
            .join('')}</div></section>`,
      )
      .join(''),
  )
}
function frame() {
  const account = state.info.status.data?.account,
    who = state.info.status.data?.account_name || account?.name || '未登录'
  const offset = $('.nav-sections')?.scrollTop ?? 0
  const group = (list) =>
    list
      .filter(visiblePage)
      .map((k) => navigation(k))
      .join('')
  app.innerHTML = `<div class="layout"><aside class="sidebar">${brand}
    <nav class="nav-sections" aria-label="主导航">${group(studyPages)}<div class="section-title">资源</div>
    ${group(resourcePages)}<div class="section-title">协作与工具</div>${group(workspacePages)}</nav>
    ${item(`<span class="avatar">${esc([...who][0])}</span><span class="grow"><b>${esc(who)}</b><small>管理账户<span> · ${esc(account?.name === who ? account.school || '已登录' : account?.name || '未登录')}</span></small></span>${icon('next')}`, () => go('account'), 'who')}</aside>
    <div class="workspace"><header class="bar"><h1>${pages[state.page]}</h1>${state.info.read_only ? pill(state.info.demo ? '只读演示' : '只读') : state.info.demo ? pill('离线演示') : ''}<div class="grow"></div>
    <button class="avatar ac-mobile" aria-label="管理账户 · ${esc(who)}" data-act="${act(() => go('account'))}">${esc([...who][0])}</button>
    <button class="search" aria-label="全局搜索" data-act="${act(searchDialog)}">${icon('search')}<span>搜索</span><kbd>⌘ K</kbd></button>
    ${scanUI.open && !state.info.read_only ? item(icon('scan') + '<span class="ac-sr">扫一扫</span>', () => scanUI.open(), 'square') : ''}
    <button class="square" aria-label="刷新" data-act="${act(refresh)}">${icon('sync')}</button></header>
    <main class="page" id="content">${busy()}</main></div>
    <nav class="mobile-nav">${['home', 'book', 'classroom', 'work', 'more'].map((k) => navigation(k, true)).join('')}</nav></div>`
  const nav = $('.nav-sections')
  nav.scrollTop = offset
  const chosen = nav.querySelector('.selected')
  if (
    chosen &&
    (chosen.offsetTop - nav.offsetTop < nav.scrollTop ||
      chosen.offsetTop - nav.offsetTop + chosen.offsetHeight > nav.scrollTop + nav.clientHeight)
  )
    chosen.scrollIntoView({ block: 'nearest' })
}
async function refresh() {
  classroomUI.refresh()
  messagesUI.refresh?.()
  state.courses = null
  await boot()
}
async function go(page) {
  if (state.page === 'notes' && (await notesUI.guard?.(page)) === false) return
  if (state.page === 'message' && (await messagesUI.guard?.(page)) === false) return
  if (accountsUI.guard(page) || examUI.guard(page) || classroomUI.guard(page)) return
  close()
  actions.clear()
  state.page = page
  const request = ++state.seq
  window.scrollTo(0, 0)
  const signed = state.info.status.data?.stored_session
  if (
    !signed &&
    !['devices', 'account', 'batch', 'agent', 'grid', 'library', 'enrollment', 'file', 'appearance'].includes(
      page,
    )
  )
    return signIn()
  frame()
  try {
    const f = {
      home,
      insights: insightsUI.page,
      snapshot: snapshotUI.page,
      appearance: appearanceUI.page,
      profile: profileUI.page,
      review: reviewUI.page,
      forum: forumUI.page,
      community: communityUI.page,
      book: coursesView,
      cal: plannerUI.page,
      enrollment: enrollmentUI.page,
      notes: notesUI.page,
      cloud: cloudUI.page,
      offline: offlineUI.page,
      library: libraryUI.page,
      liveclass: liveClassUI.page,
      study: studyUI.page,
      work: assignments,
      exam: examUI.route,
      classroom: classroomUI.route,
      bell: noticesUI.page,
      file: files,
      message: messagesUI.page,
      devices,
      agent,
      grid: toolsView,
      account: accountsUI.route,
      batch: accountsUI.batchView,
    }
    const view = await f[page]()
    if (request !== state.seq) return
    $('#content').innerHTML = page === 'home' ? view.html : view
    if (page === 'home') await view.readMore()
  } catch (e) {
    if (request !== state.seq) return
    const local = state.info?.status?.data?.stored_session
      ? [
          ['snapshot_status', '课程快照', 'snapshot'],
          ['offline_files', '离线资料', 'offline'],
          ['notes', '本机笔记', 'notes'],
          ['planner_events', '本机日程', 'cal'],
        ]
          .filter(([tool, , route]) => page !== route && available(tool))
          .map(([, label, route]) =>
            btn(label, () => (route === 'cal' ? plannerUI.openLocal() : go(route)), 'btn-outline', route),
          )
          .join('')
      : ''
    $('#content').innerHTML = panel(
      '暂时无法读取',
      `<div class="stack">${hint(e.message, 'error')}<div class="row wrap">${btn('重新读取', () => go(page), 'btn-outline', 'sync')}${btn('账户设置', () => go('account'), 'subtle')}</div>${local ? '<div class="row wrap">' + local + '</div>' : ''}</div>`,
    )
  }
}
function unlock(message = '') {
  app.innerHTML = `<main class="center"><div class="panel entry stack">${brand}<h1>连接到服务</h1><p class="quiet">在部署主机上运行 <code>axxt access-key</code> 获取密钥。</p>
   <label>访问密钥<input id="key" type="password" autocomplete="off"></label>${message ? hint(message, 'error') : ''}${btn(
     '连接',
     () => {
       secret = $('#key').value.trim()
       return boot()
     },
   )}</div></main>`
  $('#key').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') app.querySelector('.btn').click()
  })
}
async function boot() {
  if (!secret) return unlock()
  try {
    state.info = await api('info')
    await appearanceUI.restore?.()
    if (!state.info.companion_only) void plannerUI.syncAlerts?.()
    sessionStorage.setItem('axxt_key', secret)
    if (state.info.companion_only && !state.info.demo && !state.info.read_only) return companionOnly()
    await go(state.page)
  } catch (e) {
    if (e.code === 'ACCOUNT_NOT_FOUND' && currentId()) return accountsUI.resetSelection()
    unlock(e.message)
  }
}
function signIn() {
  app.innerHTML = `<main class="center"><div class="panel entry stack">${brand}<h1>连接你的学习通</h1>
   ${accountsUI.signIn()}
   ${scanUI.open && !state.info.read_only ? btn('扫一扫', () => scanUI.open(), 'btn-outline', 'scan') : ''}
   ${btn('课程广场', () => go('enrollment'), 'btn-outline', 'book')}
   ${available('inbox') ? btn('待交文件', () => go('file'), 'btn-outline', 'inbox') : ''}
   ${btn('浏览公开图书', () => go('library'), 'btn-outline', 'library')}
   ${!state.info.read_only && state.info.local ? btn('作为辅助设备', companionOnly, 'btn-outline', 'phone') : ''}
   <div class="row wrap">${btn('外观与阅读', () => go('appearance'), 'subtle', 'appearance')}${btn('Agent 接入', () => go('agent'), 'subtle', 'agent')}</div></div></main>`
}

function beijing(date = new Date()) {
  const d = new Date(date.getTime() + 8 * 3600 * 1000)
  return {
    day: d.toISOString().slice(0, 10),
    hour: d.getUTCHours(),
    label: `${d.getUTCMonth() + 1}月${d.getUTCDate()}日　星期${'日一二三四五六'[d.getUTCDay()]}`,
  }
}
function classes(rows) {
  if (!rows.length) return empty('这天没有排课')
  return rows
    .map(
      (
        l,
        i,
      ) => `<div class="lesson c${i % 6}"><div class="times"><strong>${esc(l.start || '—')}</strong><small>${esc(l.end)}</small></div><div class="rail"></div>
    ${item(
      `<div class="row between"><h3 class="trunc">${esc(l.name)}</h3><span class="slot">第 ${esc(l.first)}${l.last !== l.first ? '–' + esc(l.last) : ''} 节</span></div>
      <div class="room">${l.room ? `<span>${icon('place')}<b class="trunc">${esc(l.room)}</b></span>` : ''}${l.teacher ? `<span>${icon('person')}${esc(l.teacher)}</span>` : ''}</div>`,
      () => searchDialog(l.name),
      'lessonbody',
    )}</div>`,
    )
    .join('')
}
function due(row, i) {
  let date = row.deadline?.slice(0, 10) || '',
    time = row.deadline?.slice(11, row.deadline.endsWith(':00') && row.deadline.length === 19 ? 16 : 19) || ''
  const today = beijing().day,
    soon = date && date <= today
  if (date === today) date = '今天'
  else if (date === beijing(new Date(Date.now() + 86400000)).day) date = '明天'
  else if (date) date = date.slice(5).replace('-', '/')
  return line(
    'doc',
    row.title,
    row.course.name,
    () => showWork(row),
    [2, 3, 0, 1, 4][i % 5],
    `<span class="due ${soon ? 'soon' : ''}">${esc(date ? date + ' ' + time + (row.year_estimated ? '（推算）' : '') : row.deadline_status === 'none' ? '无截止时间' : '时间待核实')}</span>`,
  )
}
function dueList(data, max = 5) {
  if (!data) return empty('暂时无法读取作业')
  const more = data.next_offset != null
  const errors = data.errors || []
  const complete = data.complete === true && !more && !errors.length
  const rows = [...data.items, ...(data.group_tasks || [])]
  return (
    `<div class="list">${rows.slice(0, max).map(due).join('') || empty(complete ? '暂无待交作业' : '本批已读课程未查到待交作业')}</div>` +
    (complete
      ? ''
      : `<p class="bottom-note">${more ? '还有课程未读取。' : ''}${errors.length ? esc(errors.length) + ' 项未核实。' : ''}${!more && !errors.length ? '仅显示本批结果。' : ''}</p>`)
  )
}
const homeworkPageSize = 10
// Paint the first page immediately. Only request subsequent homework pages, not notices or lessons.
function homeHomework(first, request, account) {
  const data = first && {
    ...first,
    items: [...first.items],
    group_tasks: [...(first.group_tasks || [])],
    errors: [...(first.errors || [])],
  }
  const current = () => state.seq === request && state.page === 'home' && currentId() === account
  let gap = !data || data.page_complete !== true || data.errors.length > 0
  let offset = 0
  let warning = ''
  const validPage = (page, start) =>
    page.offset === start &&
    Number.isSafeInteger(page.total_courses) &&
    page.total_courses >= 0 &&
    page.next_offset === (start + homeworkPageSize < page.total_courses ? start + homeworkPageSize : null)
  if (data) {
    if (!validPage(data, 0)) warning = '分页信息不完整，请刷新核对。'
    data.complete = data.complete === true && data.next_offset == null && !gap && !warning
  }
  const count = () => {
    if (!data) return '作业暂时无法读取'
    const n = data.items.length + data.group_tasks.length
    if (data.complete) return n + ' 份作业待处理'
    return n ? '已查到 ' + n + ' 份待处理作业，尚未查全' : '作业尚未查全'
  }
  const canContinue = () => data?.next_offset != null && !warning
  const list = (loading = true) =>
    dueList(data, 4) +
    (warning
      ? hint(warning)
      : !canContinue()
        ? ''
        : loading
          ? '<small>正在读取其余课程…</small>'
          : btn('继续查作业', () => readMore(3), 'text'))
  const draw = (loading) => {
    if (!current()) return
    $('#home-work-count').textContent = count()
    $('#home-work-list').innerHTML = list(loading)
  }
  async function readMore(pages = 2) {
    if (!current() || !canContinue()) return
    for (let i = 0; i < pages && canContinue(); i++) {
      const next = data.next_offset
      await new Promise((resolve) => setTimeout(resolve, 350))
      if (!current()) return
      try {
        const page = await call('deadlines', { offset: next, limit: homeworkPageSize }, account)
        if (!current()) return
        if (
          !data.course_scope ||
          page.course_scope !== data.course_scope ||
          page.total_courses !== data.total_courses
        ) {
          warning = '课程范围已变化，请刷新后重新核对。'
          break
        }
        if (next !== offset + homeworkPageSize || !validPage(page, next)) {
          warning = '分页信息不完整，请刷新核对。'
          break
        }
        gap ||= page.page_complete !== true || page.errors.length > 0
        data.items.push(...page.items)
        data.group_tasks.push(...(page.group_tasks || []))
        data.errors.push(...page.errors)
        data.items.sort((a, b) => (a.deadline || 'z').localeCompare(b.deadline || 'z'))
        offset = next
        data.next_offset = page.next_offset
        data.complete = !gap && page.next_offset == null
        if (canContinue() && i + 1 < pages) draw(true)
      } catch {
        warning = '作业读取中断，已保留查到的内容，请刷新后核对。'
        break
      }
    }
    draw(false)
  }
  return { count, list, readMore }
}
function noticeList(rows) {
  return noticesUI.list?.(rows) ?? empty('没有符合条件的通知')
}
function shortcuts() {
  return `<div class="quick">${[
    ['cal', '查课表', () => plannerUI.openWeek()],
    ['insights', '查成绩', () => go('insights')],
    ['stats', '看进度', () => progress()],
    ['doc', '考试安排', () => go('exam')],
  ]
    .map(([k, t, fn], i) => item(badge(k, [0, 1, 3, 2][i]) + esc(t), fn, ''))
    .join('')}</div>`
}
async function home() {
  const request = state.seq,
    account = currentId()
  const r = await call('brief', { limit: homeworkPageSize }, account)
  const work = homeHomework(r.homework, request, account)
  const reminders = (await plannerUI.home?.()) || ''
  const now = beijing()
  const welcome =
    now.hour < 6
      ? '夜深了'
      : now.hour < 12
        ? '上午好'
        : now.hour < 14
          ? '中午好'
          : now.hour < 18
            ? '下午好'
            : '晚上好'
  const who = state.info.status.data?.account?.name || '同学'
  const facts = []
  if (r.today) facts.push(`今天 ${r.today.lessons.length} 节课`)
  const workIndex = facts.push(work.count()) - 1
  if (r.notices) facts.push(`${r.notices.length === 5 ? '5+' : r.notices.length} 条未读通知`)
  const errors = Object.keys(r.errors || {}).map(
    (k) => ({ today: '课表', notices: '通知', homework: '作业' })[k] || k,
  )
  const html = `<div class="deck"><div class="hero"><div><small>${esc(now.label)}</small><h1 class="trunc">${welcome}，${esc(who)}</h1><p>${facts.map((f, i) => (i === workIndex ? '<span id="home-work-count">' : '<span>') + esc(f) + '</span>').join('')}</p></div>${heroArt}</div>
  ${errors.length ? hint('暂时没查到' + errors.join('、') + '，以下是已读取的内容。') : ''}
  ${reminders}
  <div class="cols"><div class="deck">
  ${panel(
    '今日课表',
    r.today ? classes(r.today.lessons) : empty('课表暂时不可用'),
    next('整周课表', () => plannerUI.openWeek()),
  )}
  ${panel('常用功能', shortcuts())}</div>
  <div class="deck side">
  ${panel(
    '近期作业',
    '<div id="home-work-list" aria-live="polite">' + work.list() + '</div>',
    next('全部作业', () => go('work')),
  )}
  ${panel(
    '未读通知',
    noticeList((r.notices || []).slice(0, 3)),
    next('通知中心', () => go('bell')),
  )}
  </div></div></div>`
  return { html, readMore: work.readMore }
}
async function courseList() {
  return (state.courses ??= await call('courses'))
}
function courseCards(rows) {
  return `<div class="grid">${rows
    .map((r, i) =>
      item(
        `<div class="row between">${badge('book', i)}<span class="coursekey">${esc(r.key)}</span></div><h2 class="trunc">${esc(r.name)}</h2>
    <div class="row between"><span class="quiet trunc">${esc(r.teacher || '授课教师未标明')}</span>${icon('next')}</div>`,
        () => courseCard(r),
        'course c' + (i % 6),
      ),
    )
    .join('')}</div>`
}
async function coursesView() {
  const rows = (await courseList()).filter((c) => !c.archived)
  return `<div class="deck"><div class="row between course-head"><span class="quiet">共 ${rows.length} 门课程</span>
   <div class="row wrap">${btn('课程管理', () => go('enrollment'), 'btn-outline', 'enrollment')}${available('window_list') ? btn('学习窗口', () => go('study'), 'btn-outline', 'study') : ''}${btn('查看进度', progress, 'btn-outline', 'stats')}${available('set_term') ? btn('选择本学期', () => selectTerm(state.courses), 'btn-outline', 'check') : ''}</div></div>
   ${rows.length ? courseCards(rows) : empty('账号下没有课程')}</div>`
}
function courseCard(c) {
  const list = [
    ['work', '课程作业', 'homework'],
    ['work', '学习任务', 'study_plans', () => workUI.studyPlans(c)],
    ['book', '章节与任务点', 'chapters'],
    ['stats', '课程图谱', 'course_graph', () => workUI.courseGraph(c)],
    ['file', '课程资料', 'materials'],
    ['bell', '课程公告', 'announcements'],
    ['classroom', '课堂活动', 'activities'],
    ['stats', '作业成绩', 'grades'],
    ['insights', '课程学情', 'course_insights', () => insightsUI.forCourse(c)],
    ['forum', '课程讨论区', 'course_forum', () => forumUI.forCourse(c)],
    ['doc', '错题集', 'mistakes'],
    ['review', '本机错题本', 'review_set', () => reviewUI.forCourse(c)],
    ['work', 'AI 实践', 'ai_practice', () => workUI.aiPractice(c)],
    ['liveclass', '直播与回放', 'live_classes', () => liveClassUI.forCourse(c)],
    ['notes', '课程笔记与收藏', 'notes', () => notesUI.forCourse(c)],
    ['enrollment', '课程信息与管理', 'course_info', () => enrollmentUI.details(c)],
    ['study', '官方课程页', 'prepare_window', () => studyUI.courseWindow(c)],
  ]
  modal(
    c.name,
    `<p class="quiet">${esc(c.teacher)} · ${esc(c.key)}</p>${context.shareAction({ kind: 'course', course: c.key })}<div class="list">${list
      .filter(([, , v]) => available(v))
      .map(([ic, t, name, fn], i) => line(ic, t, '', fn || (() => courseSection(c, name, t)), i))
      .join('')}</div>`,
  )
}
async function openMaterial(key, folder, id) {
  const d = modal('核对课程资料', busy())
  const course = (await courseList()).find((c) => c.key === key)
  if (!course) throw new Error('请重新核对课程。')
  const r = await call('materials', { course: key, folder })
  if (d !== state.dialog) return
  const matches = r.items.filter((f) => f.id === id && f.folder === folder && !f.open_folder)
  if (matches.length !== 1) throw new Error('资料已变化，请重新查找。')
  return materialOptions(course, matches[0])
}
function materialOptions(c, file) {
  const request = { course: c.key, folder: file.folder || '', file_id: file.id }
  const download = () => offlineUI.download('download', request)
  const share = context.shareAction({ kind: 'material', ...request })
  if (!share && available('download')) return download()
  modal(
    file.name,
    btn(c.name, () => courseSection(c, 'materials', '课程资料', { folder: request.folder }), 'text', 'back') +
      '<p class="details">' +
      esc(file.name) +
      '</p><div class="row wrap">' +
      share +
      (available('download')
        ? btn('下载到离线资料', download, 'btn', 'down')
        : hint('当前服务只读，不能保存下载。')) +
      '</div>',
  )
}
async function courseSection(c, name, title, more = {}) {
  if (name === 'activities') return classroomUI.forCourse(c)
  if (['homework', 'grades', 'mistakes'].includes(name)) return workUI.courseSection(c, name, title, more)
  const n = modal(title, busy())
  const data = await call(name, { course: c.key, ...more })
  if (n !== state.dialog) return
  let html
  if (name === 'materials')
    html = data.items
      .map((f, i) =>
        line(
          f.open_folder ? 'file' : 'doc',
          f.name,
          f.open_folder ? '文件夹' : '下载到运行主机',
          () =>
            f.open_folder ? courseSection(c, name, title, { folder: f.open_folder }) : materialOptions(c, f),
          i,
        ),
      )
      .join('')
  else if (name === 'chapters')
    html = data.items
      .map((ch, i) =>
        line(
          'book',
          ch.title,
          ch.locked ? '暂未开放' : ch.number,
          () => (ch.locked ? toast('章节暂未开放') : showTasks(c, ch)),
          i,
        ),
      )
      .join('')
  else if (name === 'announcements') html = noticesUI.announcement(c, data)
  else return showResult(title, data)
  modal(
    title,
    btn(c.name, () => courseCard(c), 'text', 'back') +
      (data.warning ? hint(data.warning) : '') +
      `<div class="list">${html || (data.warning ? '' : empty(data.empty === true ? '暂无章节' : '没有相关内容'))}</div>`,
  )
}
function showTasks(c, ch) {
  return studyUI.showTasks(c, ch)
}
async function searchDialog(name = '') {
  return searchUI.open(name)
}
async function selectMaterials() {
  const d = modal('选择课程资料', busy())
  const rows = await courseList()
  if (d !== state.dialog) return
  return modal(
    '选择课程资料',
    rows
      .map((c, i) => line('book', c.name, c.teacher, () => courseSection(c, 'materials', '课程资料'), i))
      .join('') || empty('暂无课程'),
  )
}
async function selectTerm(rows) {
  const n = modal('本学期范围', busy())
  const term = await call('term')
  if (n !== state.dialog) return
  modal(
    '本学期范围',
    `<p class="quiet">用于待办和进度查询。全部取消即可恢复所有课程。</p>${rows.map((r, i) => `<label class="row"><input type="checkbox" class="pick" value="${i}" ${term.selection !== 'all' && term.selection.includes(r.key) ? 'checked' : ''}>${esc(r.name)}<small>${esc(r.key)}</small></label>`).join('')}${btn(
      '保存范围',
      async () => {
        await call('set_term', {
          keys: [...sheet.querySelectorAll('.pick:checked')].map((e) => rows[e.value].key),
        })
        close()
        toast('已更新本学期课程')
      },
    )}`,
  )
}
function progress(offset = 0) {
  return studyUI.progress(typeof offset === 'number' ? offset : 0)
}
async function calendar() {
  const w = await call('schedule', { week: state.tab })
  const days = [1, 2, 3, 4, 5, 6, 7]
    .map((k) => {
      const rows = w.lessons.filter((l) => l.weekday === k)
      return rows.length ? panel('星期' + '一二三四五六日'[k - 1] + ' · ' + rows[0].day, classes(rows)) : ''
    })
    .join('')
  function switchWeek(n) {
    state.tab = n
    return go('cal')
  }
  return `<div class="deck"><div class="row between wrap"><div class="row">${w.week > 1 ? btn('上周', () => switchWeek(w.week - 1), 'btn-outline', 'back') : ''}${btn('第 ' + w.week + ' 周', () => switchWeek(0), 'subtle')}${w.week < (w.max_week || 36) ? btn('下周', () => switchWeek(w.week + 1), 'btn-outline', 'next') : ''}</div>${available('export_calendar') ? btn('导出日历', () => offlineUI.download('export_calendar', {}), 'btn-outline', 'down') : ''}</div>${days || empty('本周没有排课')}</div>`
}
function openGroupTask(course, row) {
  return classroomUI.openActivity({
    course,
    id: row.activity_id,
    title: row.title,
    type_id: 35,
    category: 'groups',
    type_name: row.grouped ? '分组任务' : '课堂任务',
    status: row.status,
  })
}
function showWork(row) {
  if (row?.activity_id && !row?.work_id) return openGroupTask(row.course, row)
  return workUI.showWork(row)
}
async function assignments(offset = 0) {
  const r = await call('deadlines', { offset, limit: homeworkPageSize })
  const extra = r.errors.length
    ? `<div class="row between wrap"><span class="quiet">有 ${r.errors.length} 项未能核实。</span>${btn('查看原因', () => showResult('未核实的项目', r.errors), 'text')}</div>`
    : ''
  return `<div class="deck">${panel(
    '待交作业',
    dueList(r, Infinity),
    btn('按课程查看', () => go('book'), 'text'),
  )}${extra}<div class="row">
   ${offset ? btn('上一批', () => loadAssignments(Math.max(0, offset - homeworkPageSize)), 'btn-outline', 'back') : ''}${r.next_offset != null ? btn('下一批', () => loadAssignments(r.next_offset), 'btn-outline', 'next') : ''}</div></div>`
}
async function loadAssignments(offset) {
  const n = ++state.seq
  const html = await assignments(offset)
  if (n === state.seq) $('#content').innerHTML = html
}
function openQuestions(type, args) {
  return workUI.openQuestions(type, args)
}
const fileHeader = (name) => ({
  'X-Axxt-File': btoa(String.fromCharCode(...new TextEncoder().encode(name)))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', ''),
})
function pick(upload, kind = 'file') {
  const input = document.createElement('input')
  input.type = 'file'
  if (kind !== 'file') input.accept = 'image/png,image/jpeg'
  input.onchange = async () => {
    const f = input.files?.[0]
    if (!f) return
    try {
      if (f.size > 50 * 1024 * 1024) throw new Error('请选择小于 50 MiB 的文件。')
      await upload(f)
    } catch (e) {
      explain(e)
    }
  }
  input.click()
}
async function files() {
  const data = await call('inbox')
  const controls = !state.info.status.data?.stored_session
    ? []
    : [
        ['file', '课程资料', () => selectMaterials()],
        ['cloud', '个人云盘', () => go('cloud')],
        ['offline', '离线资料', () => go('offline')],
      ]
  return `<div class="deck"><div class="grid">${controls
    .filter((_, i) => i !== 2 || available('download'))
    .map(([ic, t, fn], i) =>
      item(`<div class="row">${badge(ic, i)}<h2 class="grow">${t}</h2>${icon('next')}</div>`, fn, 'course'),
    )
    .join('')}</div>
    ${await inboxUI.panel(data)}</div>`
}
const labels = {
  scores: '依次填写各项整数分数',
  comment: '评语',
  reply_id: '指定回复编号',
  qr_file: '二维码照片文件名',
  photo_file: '现场照片文件名',
  point: '坐标',
  location: '指定坐标',
  location_request: '位置请求编号',
  place_name: '常用地点完整名称',
  new_name: '新名称',
  place_id: '已保存的地点编号',
  include_coordinates: '显示已保存坐标',
  category: '筛选类型',
  include_class: '显示同学公开回复',
  course: '课程名或编号',
  query: '关键词',
  week: '周次',
  view: '查看范围',
  keyword: '关键词',
  unread: '仅未读',
  limit: '每页数量',
  offset: '跳过的条数',
  ongoing: '仅进行中',
  question_type: '题型',
  pending: '仅待办',
  folder: '目录编号',
  file_id: '文件编号',
  work_id: '作业编号',
  answers: '题号与答案',
  files: '题号与文件名',
  mode: '保存方式',
  open_form: '打开作答页，可能记录开始时间',
  activity_id: '活动编号',
  chapter_id: '章节编号',
  job_id: '任务点编号',
  code: '现场码或手势',
  photo_id: '照片编号',
  qr_link: '现场二维码链接',
  keys: '课程编号列表',
  chat_id: '会话编号',
  message: '消息',
  radius: '上下文条数',
  anchor: '定位消息',
  ticket: '确认凭据',
  target: '预览对象',
  window_id: '窗口编号',
  exam_key: '考试标识',
  revision: '页面版本',
  direction: '切页方式',
  allow_incomplete: '保留未答题交卷',
  ref: '附件标识',
  search: '查找文件',
  device_id: '设备编号',
  request_id: '请求编号',
  reason: '用途',
  kind: '文件类型',
}
const inputNames = {
  all: '全部',
  attendance: '考勤',
  interaction: '互动',
  practice: '练习',
  groups: '分组',
  previous: '上一题',
  overview: '整卷预览',
  back: '返回单题',
  draft: '保存草稿',
  submit: '正式提交',
  week: '整周',
  today: '今天',
  next: '下一节',
  photo: '照片',
  file: '文件',
}
function tool(name, preset = {}) {
  const t = state.info.tools.find((v) => v.name === name)
  if (!t) return toast('此运行环境未提供该操作。')
  if (name !== 'guide' && globalTool(name)) return go(name.startsWith('batch_') ? 'batch' : 'account')
  if (name === 'login_qr' || name === 'login_poll') return accountsUI.login()
  if (name === 'logout') return accountsUI.logout()
  const fields = Object.entries(t.schema.properties).filter(([key]) => key !== 'account_id')
  let body = `<p>${esc(t.description)}</p><code>ax_${name}</code>`
  for (const [k, v] of fields) {
    const required = t.schema.required?.includes(k),
      value = preset[k] ?? v.default ?? '',
      label = esc(labels[k] || k) + (required ? ' *' : '')
    const attr = `data-field="${k}" ${required ? 'required' : ''}`
    if (v.type === 'boolean')
      body += `<label class="row"><input type="checkbox" ${attr} ${value ? 'checked' : ''}>${label}</label>`
    else if (v.enum || k === 'kind')
      body += `<label>${label}<select ${attr}>${(v.enum || ['file', 'photo']).map((x) => `<option value="${esc(x)}" ${x === value ? 'selected' : ''}>${esc(k === 'direction' && x === 'next' ? '下一题' : inputNames[x] || x)}</option>`).join('')}</select></label>`
    else if (v.type === 'string' || v.type === 'integer')
      body += `<label>${label}<input ${attr} type="${v.type === 'integer' ? 'number' : k === 'code' || k === 'scan_ref' || k === 'qr_link' || (k === 'text' && ['scan', 'scan_matches', 'scan_invitation', 'prepare_scan_join', 'prepare_scan_lesson'].includes(name)) ? 'password' : 'text'}" value="${esc(value)}" autocomplete="off"></label>`
    else
      body += `<label>${label} · JSON<textarea ${attr}>${esc(typeof value === 'string' ? value : JSON.stringify(value))}</textarea></label>`
  }
  const run = async () => {
    const args = {}
    for (const [k, v] of fields) {
      const f = sheet.querySelector('[data-field="' + k + '"]')
      if (!f.reportValidity()) return
      if (v.type === 'boolean') {
        args[k] = f.checked
        continue
      }
      if (!f.value && !f.required) continue
      if (v.type === 'string') args[k] = f.value
      else if (v.type === 'integer') args[k] = Number(f.value)
      else {
        try {
          args[k] = JSON.parse(f.value)
        } catch {
          throw new Error('请检查 JSON 格式。')
        }
      }
    }
    const result = await call(name, args)
    showResult(t.description.split('。')[0], result)
  }
  const kinds = {
    session: '操作登录会话',
    commit: '确认执行一次',
    preview: '获取预览',
    read: '查询',
    local: '更新本机记录',
    file: '保存文件',
  }
  modal(
    '工具 · ' + name,
    body + btn(kinds[t.access] || '执行', run, t.access === 'commit' ? 'btn danger' : 'btn'),
  )
}
function toolsView() {
  const tools = state.info.tools
  const body = tools
    .map((t, i) =>
      item(
        `<div class="row">${badge(t.access === 'read' ? 'search' : t.access === 'preview' ? 'doc' : t.access === 'file' ? 'file' : 'grid', i)}<div class="grow"><h3>ax_${esc(t.name)}</h3><small>${esc(t.description)}</small></div>${icon('next')}</div>`,
        () => tool(t.name),
        'course tool',
      ),
    )
    .join('')
  return `<div class="deck"><input type="search" aria-label="查找工具" placeholder="查找功能或 MCP 工具名，共 ${tools.length} 项" id="filter"><div class="grid">${body}</div></div>`
}
document.addEventListener('input', (e) => {
  if (e.target.id === 'filter')
    document
      .querySelectorAll('.tool')
      .forEach((n) => (n.hidden = !n.textContent.toLowerCase().includes(e.target.value.toLowerCase())))
})
function agent() {
  const count = state.info.tools.length
  return `<div class="deck">
  ${panel(
    '连接自己的 AI Agent',
    `<div class="stack"><p>把 MCP 服务加到你常用的 Agent。当前运行环境提供 ${count} 个操作，客户端与 Agent 共用已登录的账号。</p>
    <h3>本机 · stdio</h3><pre>[mcp_servers.xuexitong]\ncommand = "axxt"\nargs = ["mcp"]\n\n[mcp_servers.xuexitong.tools.ax_confirm]\napproval_mode = "prompt"\n\n[mcp_servers.xuexitong.tools.ax_batch_confirm]\napproval_mode = "prompt"</pre><p class="quiet">请将 axxt 替换为部署主机上的绝对路径。只读接入可设置 args = ["mcp", "--read-only"]。</p><p class="quiet">工具较多时，在参数中加 <code>--compact</code>。用 <code>ax_guide</code> 按关键词找操作和参数，确认仍走单独入口。若宿主按工具设置权限，改用精简接入后请同时检查五个分类入口的权限。</p>
    ${state.info.embedded ? '' : `<h3>远程 · Streamable HTTP</h3><pre>${esc(location.origin)}/mcp</pre><p class="quiet">常驻服务用 axxt serve 启动。在主机终端运行 axxt access-key，作为 Bearer 密钥单独配置。外网访问需通过 HTTPS。</p>`}
    </div>`,
    pill('MCP'),
  )}
  ${panel('试着这样问', `<div class="stack"><p>列出本周待交的作业，按截止时间排序。没查全的课程单独标出来。</p><p>整理这学期的课程资料，按课程列出讲义和实验模板。</p><p>看看下一节课在哪里上，把本周课表导出到本机。</p></div>`)}
  ${panel(
    '操作记录',
    `<p class="quiet">查询预览、已执行与待核实的操作。网页里的文字无法代替你的授权。</p>`,
    btn('查看记录', () => follow('actions', {}, '操作记录'), 'text'),
  )}</div>`
}
const respondPosition = (r, remote) =>
  positionRequest(r, remote, { api, call, modal, close, toast, refresh, esc, btn, hint, state })
function interaction(r) {
  if (r.kind === 'location')
    return line('place', r.reason, '定位请求 · 请本人确认', () => respondPosition(r, true))
  return line(
    r.kind === 'photo' ? 'phone' : 'file',
    r.reason,
    '有效至 ' + new Date(r.expires * 1000).toLocaleTimeString('zh-CN'),
    () => {
      const answer = async (file) => {
        const addr = 'link/answer/' + encodeURIComponent(r.request_id)
        await api(addr, file || {}, file ? fileHeader(file.name) : { 'X-Axxt-Decline': '1' })
        close()
        toast(file ? '文件已回传，未提交学习通。' : '已拒绝')
        await refresh()
      }
      modal(
        '文件请求',
        `<p class="details">${esc(r.reason)}</p>${hint('只选择你愿意发给已配对主机的文件。请求内容来自远端。', 'info')}
      <footer>${btn('拒绝', () => answer(null), 'btn-outline')}${btn(
        '选择文件',
        () =>
          pick((f) => {
            modal(
              '核对回传',
              `<small>目标主机</small><strong class="details">${esc(state.info.remote?.url)}</strong><p>${esc(f.name)} · ${Math.ceil(f.size / 1024)} KiB</p><footer>${btn('取消', close, 'btn-outline')}${btn('确认回传', () => answer(f))}</footer>`,
            )
          }, r.kind),
        'btn',
        'upload',
      )}</footer>`,
      )
    },
  )
}
async function connected() {
  const r = state.info.remote
  if (!r)
    return panel(
      '连接到电脑或服务器',
      `<div class="stack"><p class="quiet">配对后可以为主机选择文件或照片，无需传递学习通密码和会话。</p>${btn('扫描或粘贴配对码', join, 'btn', 'scan')}</div>`,
    )
  let body = ''
  try {
    const list = await api('link/poll', {})
    body = `<div class="list">${list.items.map(interaction).join('') || empty('当前没有待处理的请求')}</div>`
  } catch (e) {
    body = hint(e.message, 'error')
  }
  return (
    panel(
      '辅助设备',
      `<div class="stack"><p class="details">${esc(r.name)} · ${esc(r.url)}</p>${body}<div class="row between">${btn('刷新请求', refresh, 'btn-outline', 'sync')}${btn('解除连接', forget, 'text')}</div></div>`,
      pill('已配对', 'good'),
    ) + (await deliveryUI.phone())
  )
}
function forget() {
  modal(
    '解除连接',
    `<p>此设备将停止接收该主机的请求。已回传的文件保留在主机上。</p><footer>${btn('取消', close, 'btn-outline')}${btn(
      '解除连接',
      async () => {
        const r = await api('link/forget', {})
        close()
        if (!r.remote_revoked) toast('主机离线，请在主机上另行撤销。')
        await refresh()
      },
      'btn danger',
    )}</footer>`,
  )
}
async function companionOnly() {
  close()
  actions.clear()
  const ver = ++state.seq
  if (!state.info.companion_only) {
    await api('role', true)
    state.info.companion_only = true
  }
  const view = await connected()
  if (ver !== state.seq) return
  app.innerHTML = `<main class="center"><div class="stack entry">${brand}${view}${btn(
    '切换到独立客户端',
    async () => {
      await api('role', false)
      state.page = 'home'
      await refresh()
    },
    'subtle',
    'home',
  )}</div></main>`
}
function join() {
  const scan = () =>
    pick(async (f) => {
      const data = await api('link/scan', f)
      $('#pair-code').value = data.pairing
      $('#address').textContent = data.host
    }, 'photo')
  const connect = async () => {
    const pairing = $('#pair-code').value.trim(),
      name = $('#device-name').value.trim()
    let host
    try {
      host = new URL(new URL(pairing).searchParams.get('url'))
      if (host.protocol !== 'https:') throw Error()
    } catch {
      throw new Error('配对链接格式有误。')
    }
    if (!name) throw new Error('请填写本机名称。')
    modal(
      '核对主机',
      `<p>仅连接你信任的主机。请核对以下地址和电脑上显示的一致。</p><strong class="details">${esc(host.origin)}</strong>
      <p>设备名称 · ${esc(name)}</p><footer>${btn('取消', close, 'btn-outline')}${btn(
        '确认配对',
        async () => {
          await api('link/join', { pairing, name })
          close()
          await refresh()
        },
      )}</footer>`,
    )
  }
  modal(
    '连接主机',
    `<p class="quiet">在主机的设备协作页生成一次性配对码。</p>${btn('拍照或选择二维码图片', scan, 'btn-outline', 'scan')}
    <label>配对链接<textarea id="pair-code" autocomplete="off" placeholder="axxt://pair?…"></textarea></label><small id="address"></small>
    <label>本机名称<input id="device-name" maxlength="64" value="${esc({ ios: 'iPhone', android: 'Android', macos: 'Mac' }[state.info.os] || '我的设备')}"></label>${btn('继续', connect)}`,
  )
}
function addDevice() {
  const create = async () => {
    const r = await api('invite', { address: $('#lan-ip')?.value.trim() || null })
    modal(
      '用辅助设备扫码',
      `<p>在另一台设备选择「扫描或粘贴配对码」。此码 3 分钟内可用一次。</p>
      <img class="qr" alt="仅供本人设备配对的临时二维码" src="data:image/svg+xml;base64,${esc(r.qr)}"><strong class="details">${esc(r.host)}</strong>
      <details><summary>显示配对链接</summary><textarea readonly id="pairtext">${esc(r.pairing)}</textarea></details>
      <footer>${btn(
        '撤销配对码',
        async () => {
          await api('invite/cancel', {})
          close()
        },
        'btn-outline',
      )}${btn('已扫码，刷新设备', async () => {
        close()
        await refresh()
      })}</footer>`,
    )
  }
  modal(
    '配对辅助设备',
    `<p class="quiet">配对后可以双向传文件，或为指定活动回传一次定位。辅助设备无法操作课程或读取登录信息。</p>
   ${state.info.pair_host ? `<p class="details">${esc(state.info.pair_host)}</p>` : `<label>本机局域网地址与端口<input id="lan-ip" value="${esc(state.info.lan_hint || '')}" placeholder="192.168.1.20:6177"></label><small>生成后在此地址启用独立 HTTPS 配对服务，随主程序退出而停止。</small>`}
   ${btn('生成配对码', create, 'btn', 'scan')}`,
  )
}
function requestFile(d) {
  modal(
    '请求手机协助',
    `<p>已选设备 · ${esc(d.name)}</p><label>需要的材料<input placeholder="例如，课堂示范图" id="why" maxlength="240"></label>
  <label>类型<select id="kind"><option value="file">文件</option><option value="photo">照片</option></select></label>
  ${btn('发出请求', async () => {
    await call('request_file', { device_id: d.id, reason: $('#why').value, kind: $('#kind').value })
    close()
    await refresh()
  })}`,
  )
}
async function devices() {
  const { items } = await call('devices')
  const { items: requests } = await call('transfer_status')
  const list = items
    .map(
      (
        d,
        i,
      ) => `<div class="lineitem">${badge('phone', i)}<div class="grow"><h3 class="trunc">${esc(d.name)}</h3><small>${esc(d.id.slice(0, 8))}</small></div>
   ${
     available('request_file')
       ? btn('请求文件', () => requestFile(d), 'text') +
         btn(
           '撤销',
           () =>
             modal(
               '撤销设备',
               `<p>移除 ${esc(d.name)} 的配对权限？</p>${btn(
                 '确认撤销',
                 async () => {
                   await api('revoke/' + encodeURIComponent(d.id), {})
                   close()
                   await refresh()
                 },
                 'btn danger',
               )}`,
             ),
           'subtle',
         )
       : ''
   }</div>`,
    )
    .join('')
  const history = requests
    .map((r) =>
      r.kind === 'location' && !r.device_id && r.state === 'waiting' && available('request_location')
        ? line('place', r.reason, '等待本机提供一次位置', () => respondPosition(r, false))
        : line(
            r.kind === 'location' ? 'place' : 'file',
            r.reason,
            {
              waiting: r.kind === 'location' ? '等待配对设备定位' : '等待本人选择文件',
              used: '本次位置已使用',
              declined: '已拒绝',
              received: r.kind === 'location' ? '位置已收到 · 尚未使用' : '已回传 · ' + (r.file?.name || ''),
              cancelled: '已取消',
              expired: '已过期',
            }[r.state],
            () =>
              modal(
                r.kind === 'location' ? '位置请求' : '文件请求',
                pretty(r) +
                  ((r.state === 'waiting' || (r.kind === 'location' && r.state === 'received')) &&
                  available('cancel_transfer')
                    ? btn(
                        '取消请求',
                        async () => {
                          await call('cancel_transfer', { request_id: r.request_id })
                          close()
                          await refresh()
                        },
                        'btn-outline',
                      )
                    : ''),
              ),
          ),
    )
    .join('')
  return `<div class="deck">
   ${panel('已配对设备', `<div class="list">${list || empty('配对手机后，可向它请求一份文件或照片。')}</div>`, available('request_file') ? btn('添加设备', addDevice, 'btn', 'add') : '')}
   ${!state.info.read_only ? await deliveryUI.host() : ''}
   ${requests.length ? panel('近期设备请求', `<div class="list">${history}</div>`, btn('刷新', refresh, 'text', 'sync')) : ''}
   ${!state.info.read_only && state.info.local && !state.info.demo ? (await connected()) + btn('仅作为辅助设备使用', companionOnly, 'btn-outline', 'phone') : ''}
  </div>`
}
const context = {
  $,
  app,
  sheet,
  state,
  esc,
  act,
  btn,
  item,
  next,
  line,
  hint,
  empty,
  panel,
  badge,
  pill,
  busy,
  icon,
  pretty,
  modal,
  close,
  toast,
  explain,
  call,
  api,
  available,
  follow,
  review,
  showResult,
  go,
  refresh,
  currentId,
  courseList,
  courseCard,
  courseCards,
  courseSection,
  pick,
  fileHeader,
  tool,
  showTasks,
  openQuestions,
  showWork,
  beijing,
  calendar,
  stage: (file) => api('stage', file, fileHeader(file.name)),
  alertSettings: () => plannerUI.alertSettings(),
  syncAlerts: () => plannerUI.syncAlerts(),
  clearAlerts: () => plannerUI.clearAlerts(),
  offlineDownload: (...a) => offlineUI.download(...a),
  openActivity: (activity) => classroomUI.openActivity(activity),
  examDetails: (exam) => examUI.details(exam),
  openNotice: (notice) => noticesUI.open(notice),
  openNote: (id) => notesUI.openById(id),
  openOffline: (id) => offlineUI.openById(id),
  openDriveFolder: (folder) => cloudUI.openFolder(folder),
  openChat: (chatId) => messagesUI.openById(chatId),
  materialsItem: openMaterial,
  openGroup: (c, row) => openGroupTask(c, row),
  saveReview: (material) => reviewUI.saveQuestion(material),
  stageNotes: (...args) => shareUI.stage(...args),
  shareAction: (...args) => shareUI.action?.(...args) || '',
  scanBook: (id) => libraryUI.details(id),
  scanClass: (row, fileOrText) => classroomUI.fromScan(row, fileOrText),
  scanJoin: (plan) => enrollmentUI.reviewScan(plan),
  liveDetail: (...a) => liveClassUI.detail(...a),
  sharedLesson: (...a) => liveClassUI.sharedLesson(...a),
  studyTask: (...a) => studyUI.studyTask(...a),
  courseWindow: (...a) => studyUI.courseWindow(...a),
}
const reviewUI = createReviewUI(context)
const appearanceUI = createAppearanceUI(context)
const searchUI = createSearchUI(context)
const snapshotUI = createSnapshotUI(context)
const profileUI = createProfileUI(context)
const shareUI = createShareUI(context)
const insightsUI = createInsightsUI(context)
const forumUI = createForumUI(context)
const communityUI = createCommunityUI(context)
const deliveryUI = createDeliveryUI(context)
const scanUI = createScanUI(context)
const inboxUI = createInboxUI(context)
const classroomUI = createClassroomUI(context)
const accountsUI = createAccountsUI(context)
const examUI = createExamUI(context)
const cloudUI = createCloudUI(context)
const enrollmentUI = createEnrollmentUI(context)
const plannerUI = createPlannerUI(context)
const notesUI = createNotesUI(context)
const studyUI = createStudyUI(context)
const messagesUI = createMessagesUI(context)
const workUI = createWorkUI(context)
const offlineUI = createOfflineUI(context)
const libraryUI = createLibraryUI(context)
const liveClassUI = createLiveClassUI(context)
const noticesUI = createNoticesUI(context)
boot()
