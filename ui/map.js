// No location is requested during page load. The basemap is opt-in per open editor.
const systems = { wgs84: 'WGS 84 · GPS', gcj02: 'GCJ-02 · 高德 / 腾讯', bd09: 'BD-09 · 百度' }
const clamp = (n, a, b) => Math.min(b, Math.max(a, n))
const wrap = (x) => ((((x + 180) % 360) + 360) % 360) - 180
const fixed = (n) => Number(n).toFixed(6)
const summary = (p) =>
  `${systems[p.system]} · ${fixed(p.longitude)}, ${fixed(p.latitude)}${p.address ? ' · ' + p.address : ''}`
function project(p, z) {
  const span = 256 * 2 ** z,
    lat = (clamp(p.latitude, -85.05112878, 85.05112878) * Math.PI) / 180
  return [(span * (p.longitude + 180)) / 360, (span * (1 - Math.asinh(Math.tan(lat)) / Math.PI)) / 2]
}
function unproject(x, y, z) {
  const span = 256 * 2 ** z
  return {
    longitude: wrap((x / span) * 360 - 180),
    latitude: (Math.atan(Math.sinh(Math.PI * (1 - 2 * clamp(y / span, 0, 1)))) * 180) / Math.PI,
  }
}
export async function devicePosition() {
  let raw
  if (window.webkit?.messageHandlers?.axxtPosition) {
    try {
      raw = await window.webkit.messageHandlers.axxtPosition.postMessage('once')
    } catch {
      throw new Error('未能获取本机位置。请检查定位权限，或改用地图选点。')
    }
  } else {
    if (!navigator.geolocation || !window.isSecureContext)
      throw new Error('该环境不能调用定位。请在本机应用或 HTTPS 页面操作。')
    const info = await new Promise((resolve, reject) =>
      navigator.geolocation.getCurrentPosition(
        resolve,
        (e) => {
          reject(
            new Error(
              { 1: '系统或浏览器未授权定位。', 2: '当前无法获取位置。', 3: '定位超时，请重试。' }[e.code] ||
                '定位失败。',
            ),
          )
        },
        { enableHighAccuracy: true, timeout: 25000, maximumAge: 0 },
      ),
    )
    raw = {
      measured_at: Math.floor(info.timestamp / 1000),
      accuracy_m: info.coords.accuracy,
      longitude: info.coords.longitude,
      latitude: info.coords.latitude,
    }
  }
  if (![raw.measured_at, raw.accuracy_m, raw.longitude, raw.latitude].every(Number.isFinite))
    throw new Error('设备没有提供完整定位信息。')
  return { ...raw, system: 'wgs84', address: '', source: 'device' }
}
// Web Mercator viewer. Draw the graticule offline, or only tiles inside the viewport when enabled.
function viewport(canvas, onPick) {
  const ctx = canvas.getContext('2d')
  let center = { longitude: 105, latitude: 35 },
    point = null,
    zoom = 3,
    grab = null,
    online = false,
    failed = false
  let size = [0, 0],
    repaint = 0,
    panBase = null
  const tiles = new Map()
  const later = () => {
    if (!repaint && canvas.isConnected) repaint = requestAnimationFrame(paint)
  }
  const marker = (x, y) => {
    ctx.save()
    ctx.translate(x, y)
    ctx.fillStyle = '#2257df'
    ctx.strokeStyle = '#fff'
    ctx.lineWidth = 2
    ctx.beginPath()
    ctx.moveTo(0, 1)
    ctx.bezierCurveTo(0, 1, -13, -12, -13, -19)
    ctx.arc(0, -19, 13, Math.PI, 0)
    ctx.bezierCurveTo(13, -12, 0, 1, 0, 1)
    ctx.fill()
    ctx.stroke()
    ctx.fillStyle = 'white'
    ctx.beginPath()
    ctx.arc(0, -19, 4, 0, Math.PI * 2)
    ctx.fill()
    ctx.restore()
  }
  function paint() {
    repaint = 0
    if (!canvas.isConnected) return
    const rect = canvas.getBoundingClientRect(),
      w = rect.width,
      h = rect.height
    if (!w || !h) return
    size = [w, h]
    const dpr = Math.min(2, devicePixelRatio || 1)
    canvas.width = Math.round(w * dpr)
    canvas.height = Math.round(h * dpr)
    ctx.scale(dpr, dpr)
    const [cx, cy] = project(center, zoom),
      x0 = cx - w / 2,
      y0 = cy - h / 2,
      world = 2 ** zoom
    ctx.fillStyle = '#edf3fa'
    ctx.fillRect(0, 0, w, h)
    ctx.strokeStyle = '#d5e2f0'
    ctx.lineWidth = 1
    ctx.fillStyle = '#7691ae'
    ctx.font = '11px system-ui'
    const delta = 360 / (256 * world),
      digits = clamp(Math.ceil(-Math.log10(delta * 80)), 0, 6)
    for (let x = -(x0 % 100); x < w; x += 100) {
      ctx.beginPath()
      ctx.moveTo(x, 0)
      ctx.lineTo(x, h)
      ctx.stroke()
      ctx.fillText(unproject(x + x0, cy, zoom).longitude.toFixed(digits) + '°', x + 5, 17)
    }
    for (let y = -(y0 % 55); y < h; y += 55) {
      ctx.beginPath()
      ctx.moveTo(0, y)
      ctx.lineTo(w, y)
      ctx.stroke()
      if (y > 28) ctx.fillText(unproject(cx, y + y0, zoom).latitude.toFixed(digits) + '°', 7, y - 4)
    }
    if (online) {
      const keep = new Set()
      for (let tx = Math.floor(x0 / 256); tx < Math.ceil((x0 + w) / 256); tx++) {
        for (
          let ty = Math.max(0, Math.floor(y0 / 256));
          ty < Math.min(world, Math.ceil((y0 + h) / 256));
          ty++
        ) {
          const key = `${zoom}/${((tx % world) + world) % world}/${ty}`
          keep.add(key)
          let tile = tiles.get(key)
          if (!tile && !grab) {
            tile = new Image()
            tile.crossOrigin = 'anonymous'
            tile.referrerPolicy = 'origin'
            tile.onload = later
            tile.onerror = () => {
              failed = true
              later()
            }
            tile.src = 'https://tile.openstreetmap.org/' + key + '.png'
            tiles.set(key, tile)
          }
          if (tile?.complete && tile.naturalWidth)
            ctx.drawImage(tile, Math.round(tx * 256 - x0), Math.round(ty * 256 - y0), 256, 256)
        }
      }
      if (tiles.size > 55) for (const k of tiles.keys()) if (!keep.has(k)) tiles.delete(k)
    }
    if (point) {
      const [x, y] = project(point, zoom)
      let dx = x - cx
      if (dx > world * 128) dx -= world * 256
      if (dx < -world * 128) dx += world * 256
      marker(dx + w / 2, y - y0)
    }
    if (!point || grab) {
      ctx.lineWidth = 1.5
      ctx.strokeStyle = '#244a7d'
      ctx.beginPath()
      ctx.moveTo(w / 2 - 7, h / 2)
      ctx.lineTo(w / 2 + 7, h / 2)
      ctx.moveTo(w / 2, h / 2 - 7)
      ctx.lineTo(w / 2, h / 2 + 7)
      ctx.stroke()
    }
    const status = canvas.closest('.geo-wrap')?.querySelector('.geo-caption')
    if (status)
      status.textContent = (failed ? '底图未完整载入 · ' : online ? '' : '离线网格 · ') + `缩放 ${zoom} 级`
  }
  function choose(x, y) {
    point = unproject(x, y, zoom)
    onPick(point)
    later()
  }
  canvas.onpointerdown = (e) => {
    if (grab || e.button !== 0) return
    canvas.setPointerCapture(e.pointerId)
    grab = { id: e.pointerId, x: e.clientX, y: e.clientY, dragging: false }
    panBase = project(center, zoom)
  }
  canvas.onpointermove = (e) => {
    if (grab?.id !== e.pointerId) return
    const dx = e.clientX - grab.x,
      dy = e.clientY - grab.y
    if (Math.hypot(dx, dy) > 4) grab.dragging = true
    if (!grab.dragging) return
    center = unproject(panBase[0] - dx, panBase[1] - dy, zoom)
    later()
  }
  canvas.onpointerup = (e) => {
    if (grab?.id !== e.pointerId) return
    const moved = grab.dragging
    grab = null
    if (!moved) {
      const r = canvas.getBoundingClientRect()
      choose(panBase[0] + e.clientX - r.left - size[0] / 2, panBase[1] + e.clientY - r.top - size[1] / 2)
    } else later()
  }
  canvas.onpointercancel = () => {
    grab = null
    later()
  }
  canvas.onlostpointercapture = () => {
    grab = null
    later()
  }
  function changeZoom(n) {
    zoom = clamp(zoom + n, 1, 19)
    failed = false
    later()
  }
  canvas.onkeydown = (e) => {
    const offsets = { ArrowUp: [0, -30], ArrowDown: [0, 30], ArrowLeft: [-30, 0], ArrowRight: [30, 0] }
    const [x, y] = project(center, zoom)
    if (e.key in offsets) {
      const [dx, dy] = offsets[e.key]
      center = unproject(x + dx, y + dy, zoom)
      later()
    } else if (e.key === 'Enter' || e.key === ' ') {
      choose(x, y)
    } else if (e.key === '+' || e.key === '-') changeZoom(e.key === '+' ? 1 : -1)
    else return
    e.preventDefault()
  }
  const observer = new ResizeObserver(later)
  observer.observe(canvas)
  paint()
  return {
    focus(p) {
      center = { longitude: p.longitude, latitude: clamp(p.latitude, -85.05, 85.05) }
      point = { ...p }
      zoom = Math.max(zoom, 16)
      later()
    },
    step: changeZoom,
    selectCenter: () => choose(...project(center, zoom)),
    enable(b) {
      online = b
      failed = false
      if (!b) tiles.clear()
      later()
    },
    close() {
      observer.disconnect()
      tiles.clear()
      cancelAnimationFrame(repaint)
    },
  }
}

export function createPositionUI({
  $,
  api,
  call,
  state,
  available,
  btn,
  item,
  badge,
  hint,
  icon,
  esc,
  modal,
  close,
  toast,
  empty,
  note,
  onChange,
}) {
  let choice = null,
    request = null,
    activeMap = null,
    stopWatch = null
  const dispose = () => {
    activeMap?.close()
    activeMap = null
    stopWatch?.disconnect()
    stopWatch = null
  }
  const changed = (value) => {
    choice = value
    const name = $('#geo-choice')
    if (name) name.textContent = value?.label || '还未提供位置'
    onChange()
  }
  const clear = () => {
    dispose()
    choice = null
    request = null
  }
  const addrs = () => $('#geo-address')?.value.trim() || ''
  const selected = () => {
    if (!choice) throw new Error('请提供本次签到位置。')
    if (choice.expires && choice.expires * 1000 <= Date.now()) throw new Error('这次定位已过期，请重新获取。')
    return choice.fields
  }
  async function publish(a, p) {
    const seq = state.seq
    const r = await call('request_location', a)
    if (seq !== state.seq) {
      await call('cancel_transfer', { request_id: r.request_id })
      return
    }
    let answer
    try {
      answer = await api('position/' + encodeURIComponent(r.request_id), p)
    } catch (e) {
      await call('cancel_transfer', { request_id: r.request_id }).catch(() => {})
      throw e
    }
    if (seq !== state.seq) {
      await call('cancel_transfer', { request_id: r.request_id })
      return
    }
    changed({
      label: '本机定位 · ' + summary(p) + ' · 误差约 ' + Math.ceil(p.accuracy_m) + ' 米',
      fields: { location_request: r.request_id },
      expires: answer.expires,
    })
    close()
  }
  const validate = (p) => {
    if (
      !Number.isFinite(p.longitude) ||
      !Number.isFinite(p.latitude) ||
      Math.abs(p.longitude) > 180 ||
      Math.abs(p.latitude) > 90 ||
      (p.longitude === 0 && p.latitude === 0)
    )
      throw new Error('请填写有效的经度和纬度。')
    return p
  }
  function edit(a, initial = null, record = null) {
    dispose()
    let stamp = 0,
      source = initial?.source || 'manual',
      measured = source === 'device' ? initial : null
    let editor
    const point = () => {
      if (measured) return validate({ ...measured, address: addrs() })
      const x = $('#geo-lon').value.trim(),
        y = $('#geo-lat').value.trim()
      if (!x || !y) throw new Error('请提供经度和纬度，或在地图上点选。')
      return validate({
        longitude: Number(x),
        latitude: Number(y),
        system: $('#geo-system').value,
        source,
        address: addrs(),
      })
    }
    function updateStatus(text) {
      const el = $('#geo-notice')
      if (el) el.textContent = text
    }
    function fill(p) {
      $('#geo-lon').value = fixed(p.longitude)
      $('#geo-lat').value = fixed(p.latitude)
      $('#geo-system').value = p.system
      source = p.source || 'manual'
      measured = source === 'device' ? p : null
      updateStatus(
        measured
          ? '本机定位 · 误差约 ' + Math.ceil(p.accuracy_m) + ' 米'
          : source === 'map'
            ? '已选择地图位置 · WGS 84'
            : '手动坐标 · ' + systems[p.system],
      )
    }
    const focus = async () => {
      const current = ++stamp
      const p = point()
      const v = await call('position', { point: p })
      if (state.dialog !== n || stamp !== current) return
      editor.focus(v.wgs84)
      fill(p)
    }
    const locate = async () => {
      const current = ++stamp
      updateStatus('正在等待本机提供位置…')
      let p
      try {
        p = await devicePosition()
      } catch (e) {
        if (n === state.dialog) updateStatus(e.message)
        return
      }
      if (n !== state.dialog || stamp !== current) return
      editor.focus(p)
      fill(p)
    }
    const use = async () => {
      const p = point()
      if (measured) {
        await publish(a, p)
        return
      }
      await call('position', { point: p })
      if (state.dialog !== n) return
      changed({
        label: (source === 'map' ? '地图选点 · ' : '手动坐标 · ') + summary(p),
        fields: { location: p },
        point: p,
      })
      close()
    }
    const save = async () => {
      const p = point(),
        name = $('#geo-name').value.trim()
      if (!name) throw new Error('请填写地点名。')
      const r = record
        ? await call('update_place', { place_id: record.id, name: record.name, new_name: name, point: p })
        : await call('save_place', { name, point: p })
      if (n !== state.dialog) return
      if (a)
        changed({
          label: '常用地点 · ' + r.name + ' · ' + summary(p),
          fields: { place_id: r.id },
          point: { ...p, source: 'manual', accuracy_m: null, measured_at: null },
        })
      if (!a && choice?.fields.place_id === record?.id && record) changed(null)
      close()
      toast('已保存 ' + r.name)
      if (!a) await favorites(null)
    }
    const n = modal(
      record ? '修改常用地点' : a ? '选择签到位置' : '添加常用地点',
      `<div class="geo-tools">${btn('用本机定位', locate, 'btn-outline', 'place')}${btn('选中中心', () => editor.selectCenter(), 'text')}</div>
         <div class="geo-wrap"><canvas id="geo-map" tabindex="0" role="application" aria-label="经纬度地图，点击选点或用方向键移动，回车选择中心"></canvas>
         <div class="geo-zoom">${btn('＋', () => editor.step(1), 'geo-step')}${btn('−', () => editor.step(-1), 'geo-step')}</div>
         <span class="geo-caption"></span><a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer" hidden id="geo-credit">© OpenStreetMap contributors</a></div>
         <label class="geo-consent"><input type="checkbox" id="geo-online"><span>加载在线底图<small>启用后 OpenStreetMap 会收到浏览区域的图块请求。未启用时仅显示本地经纬网。</small></span></label>
         <div class="geo-pair"><label>经度<input type="number" step="any" min="-180" max="180" id="geo-lon" inputmode="decimal" placeholder="−180 至 180" autocomplete="off"></label><label>纬度<input type="number" min="-90" max="90" step="any" id="geo-lat" inputmode="decimal" placeholder="−90 至 90" autocomplete="off"></label></div>
         <div class="geo-tools"><select aria-label="输入坐标系" id="geo-system">${Object.entries(systems)
           .map(([k, s]) => `<option value="${k}">${s}</option>`)
           .join('')}</select>${btn('移到坐标', focus, 'btn-outline')}</div>
         <small id="geo-notice" aria-live="polite">点击选点，拖动平移。输入坐标时请选对坐标系。</small>
         <label>地点说明（可选）<input id="geo-address" value="${esc(initial?.address)}" maxlength="160" placeholder="例如 美术楼入口"></label>
         ${a ? `<div class="geo-tools">${btn('取消', close, 'text')}${btn('使用这个位置', use, 'btn', 'check')}</div>` : ''}
         ${available('save_place') ? `<div class="geo-tools geo-save"><input type="text" maxlength="64" id="geo-name" value="${esc(record?.name)}" placeholder="常用地点名" aria-label="常用地点名">${btn(record ? '保存修改' : '保存为常用', save, 'btn-outline', 'star')}</div>` : ''}`,
    )
    const canvas = $('#geo-map')
    editor = viewport(canvas, (p) => {
      stamp++
      fill({ ...p, system: 'wgs84', source: 'map' })
    })
    activeMap = editor
    const watch = new MutationObserver(() => {
      if (!canvas.isConnected || !$('#sheet').open) {
        editor.close()
        watch.disconnect()
        if (activeMap === editor) activeMap = null
      }
    })
    watch.observe($('#sheet'), { attributes: true, attributeFilter: ['open'], childList: true })
    stopWatch = watch
    $('#geo-online').onchange = (e) => {
      editor.enable(e.target.checked)
      $('#geo-credit').hidden = !e.target.checked
    }
    for (const k of ['#geo-lat', '#geo-lon', '#geo-system'])
      $(k).oninput = () => {
        stamp++
        measured = null
        source = 'manual'
        updateStatus('手动坐标 · ' + systems[$('#geo-system').value] + '，点击“移到坐标”核实。')
      }
    if (initial) {
      fill(initial)
      focus().catch((e) => updateStatus(e.message))
    }
  }
  async function favorites(a) {
    const n = modal('常用地点', note('正在读取本机收藏…'))
    const d = await call('places', { include_coordinates: true })
    if (state.dialog !== n) return
    const remove = (p) =>
      modal(
        '删除常用地点',
        `<h3>${esc(p.name)}</h3>${note(summary(p.point))}
      <footer>${btn('保留', () => favorites(a), 'btn-outline')}${btn(
        '确认删除',
        async () => {
          await call('remove_place', { name: p.name, place_id: p.id })
          if (choice?.fields.place_id === p.id) changed(null)
          return favorites(a)
        },
        'btn danger',
      )}</footer>`,
      )
    const choose = (p) => {
      if (!a) return edit(null, p.point, p)
      changed({
        label: '常用地点 · ' + p.name + ' · ' + summary(p.point),
        fields: { place_id: p.id },
        point: p.point,
      })
      close()
    }
    const rows = d.items
      .map(
        (
          p,
        ) => `<div class="geo-pin">${item(`${badge('place')}<div class="grow"><h3 class="details">${esc(p.name)}</h3>${note(summary(p.point))}</div>`, () => choose(p), 'geo-pin-name')}
        ${a && available('update_place') ? btn('编辑', () => edit(null, p.point, p), 'text') : ''}${available('remove_place') ? btn('删除', () => remove(p), 'text') : ''}</div>`,
      )
      .join('')
    modal(
      '常用地点',
      `${note('地点只存入当前运行主机上的此账号。退出登录时清除。')}${rows || empty('还没有常用地点。')}
       ${available('save_place') ? btn('添加地点', () => edit(a), 'btn', 'add') : ''}`,
    )
  }
  async function receive() {
    const rid = request
    if (!rid) return
    const n = modal('等待手机定位', note('正在检查请求…'))
    const r = await call('transfer_status', { request_id: rid })
    if (n !== state.dialog || rid !== request) return
    if (r.state === 'received') {
      changed({
        label: '已配对手机 · 本次定位，有效至 ' + new Date(r.expires * 1000).toLocaleTimeString('zh-CN'),
        fields: { location_request: rid },
        expires: r.expires,
      })
      request = null
      close()
      return
    }
    if (r.state !== 'waiting') {
      request = null
      modal('本次定位未完成', hint('位置请求已拒绝、已取消或已过期。'))
      return
    }
    modal(
      '等待手机定位',
      `<p>请在手机的“设备协作”页刷新，确认本次位置请求。回传后 90 秒内有效。</p>
       <footer>${btn(
         '取消请求',
         async () => {
           await call('cancel_transfer', { request_id: rid })
           request = null
           close()
         },
         'btn-outline',
       )}${btn('查看回传', receive)}</footer>`,
    )
  }
  async function ask(a) {
    if (request) return receive()
    const n = modal('向手机请求位置', note('正在读取设备列表…'))
    const d = await call('devices')
    if (n !== state.dialog) return
    modal(
      '向手机请求位置',
      hint('只请求本次活动的位置。手机需要在前台手动确认。', 'info') +
        d.items
          .map((r) =>
            item(`${badge('phone')}<span class="grow">${esc(r.name)}</span>${icon('next')}`, async () => {
              const seq = state.seq
              const t = await call('request_location', { ...a, device_id: r.id })
              if (state.seq !== seq) return
              request = t.request_id
              return receive()
            }),
          )
          .join('') +
        (d.items.length ? '' : empty('请先在“设备协作”中配对手机。')),
    )
  }
  function form(a) {
    return `<div class="geo-field stack">
      <strong id="geo-choice" class="details">${esc(choice?.label || '还未提供位置')}</strong>
      <div class="row wrap">${btn('定位或选点', () => edit(a, choice?.point), 'btn-outline', 'place')}${btn('常用地点', () => favorites(a), 'btn-outline', 'star')}
        ${available('request_location') && !state.info.demo ? btn('请求手机定位', () => ask(a), 'btn-outline', 'phone') : ''}</div>
      ${note('请核对实际位置。手动选点与设备定位会分开标示，提交前由本机转换坐标系。')}</div>`
  }
  return { form, summary, selected, clear, manage: () => favorites(null) }
}

// Location requests are answered only after the user sees the request and the actual position.
export function positionRequest(
  r,
  remote,
  { api, call, modal, close, toast, refresh, esc, btn, hint, state },
) {
  const send = async (p) => {
    const path = (remote ? 'link/answer/' : 'position/') + encodeURIComponent(r.request_id)
    if (!remote && !p) await call('cancel_transfer', { request_id: r.request_id })
    else await api(path, p || {}, p ? { 'X-Axxt-Location': '1' } : { 'X-Axxt-Decline': '1' })
    close()
    toast(p ? '已提供一次位置，尚未提交学习通。' : '已拒绝本次定位。')
    await refresh()
  }
  const target = remote ? state.info.remote?.url : '本机当前账号'
  const get = async () => {
    const n = state.dialog
    const p = await devicePosition()
    if (n !== state.dialog) return
    modal(
      '确认提供本次位置',
      `<h3 class="details">${esc(r.reason)}</h3><small>接收方 · ${esc(target)}</small>
       <p class="details">${esc(summary(p))}</p><small>误差约 ${Math.ceil(p.accuracy_m)} 米</small>
       ${hint('位置在主机内存中最多保留 90 秒，仅供本次活动。请确认接收方和精度。', 'info')}
       <label>地点说明（可选）<input id="position-note" maxlength="160" autocomplete="off"></label>
       <footer>${btn('拒绝', () => send(null), 'btn-outline')}${btn('确认提供', () => send({ ...p, address: document.getElementById('position-note').value.trim() }))}</footer>`,
    )
  }
  modal(
    '一次定位请求',
    `<p class="details">${esc(r.reason)}</p><strong class="details">接收方 · ${esc(target)}</strong>
       ${hint('由登录的主机发起。下一步会在本机获取一次当前位置，确认后才提供给主机。', 'info')}
       <footer>${btn('拒绝', () => send(null), 'btn-outline')}${btn('获取当前位置', get, 'btn', 'place')}</footer>`,
  )
}
