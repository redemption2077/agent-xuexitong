// No browser, platform account, OS permission API, alarm or notification service
// is used. The production UI module runs against deterministic test doubles.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const source = fs.readFileSync(path.join(__dirname, '..', 'ui', 'alerts.js'))
const timers = new Map()
let serial = 0
const clock = 1_900_000_000
Date.now = () => clock * 1000
global.setTimeout = (fn, delay, ...args) => {
  timers.set(++serial, { delay, run: () => fn(...args) })
  return serial
}
global.clearTimeout = (id) => timers.delete(id)
global.setInterval = () => 0
global.document = { hidden: false, addEventListener() {} }
const storage = new Map()
global.sessionStorage = {
  getItem: (k) => storage.get(k),
  setItem: (k, v) => storage.set(k, v),
  removeItem: (k) => storage.delete(k),
}
Object.defineProperty(globalThis, 'navigator', {
  configurable: true,
  value: { userAgent: 'AgentXuexitong/0.2' },
})
let requests = 0,
  delivered = []
global.Notification = class {
  static permission = 'default'
  static async requestPermission() {
    requests++
    return (this.permission = 'granted')
  }
  constructor(title, options) {
    delivered.push({ title, options })
    this.closed = false
  }
  close() {
    this.closed = true
    this.onclose?.()
  }
}
const scope = 'a'.repeat(64),
  other = 'b'.repeat(64)
const future = [
  { kind: 'notice', at: clock + 60 },
  { kind: 'planner', at: clock + 600 },
]

async function browser(webAlerts) {
  let valid = true
  const transport = webAlerts(async () => valid)
  assert.equal((await transport.send({ op: 'status' })).mask, 0)
  assert.equal(requests, 0)
  const enable = { op: 'enable', scope_id: scope, mask: 3 }
  const replace = { op: 'replace', scope_id: scope, mask: 3, items: future, recent: [] }
  await transport.send(enable)
  assert.equal(requests, 1)
  await transport.send(replace)
  await transport.send(replace)
  assert.equal(timers.size, 2)
  const jobs = [...timers.entries()]
  assert.equal(jobs[0][1].delay, 60_000)
  timers.delete(jobs[0][0])
  await jobs[0][1].run()
  valid = false
  timers.delete(jobs[1][0])
  await jobs[1][1].run()
  assert.equal(delivered.length, 1)
  assert.match(delivered[0].options.body, /有通知/)
  assert.ok(!JSON.stringify(delivered).includes(scope))
  await transport.send(replace)
  await transport.send({ ...replace, items: future.slice(0, 1) })
  assert.equal(timers.size, 1)
  await transport.send({ op: 'clear' })
  assert.equal(timers.size, 0)
  assert.equal(storage.size, 0)
  await assert.rejects(() => transport.send(replace))
  const mock = webAlerts(async () => true, true)
  await mock.send(enable)
  await mock.send(replace)
  assert.equal(timers.size, 0)
  assert.equal(requests, 1)
}

async function client(create, platform) {
  const calls = [],
    bridges = [],
    actions = new Map()
  let current = 'primary',
    binding = scope,
    setting = { mask: 0 },
    hold,
    release
  function respond(req) {
    bridges.push(req)
    if (req.op === 'status') return setting
    if (req.op === 'enable') {
      setting = { mask: req.mask, scope_id: req.scope_id }
      return setting
    }
    if (req.op === 'clear') {
      setting = { mask: 0 }
      return setting
    }
    assert.equal(req.op, 'replace')
    assert.equal(req.scope_id, setting.scope_id)
    assert.equal(req.mask, setting.mask)
    return { count: req.items.length }
  }
  global.window =
    platform === 'android'
      ? {
          prompt: (key, text) => {
            assert.equal(key, 'axxt:local:alerts')
            return JSON.stringify(respond(JSON.parse(text)))
          },
        }
      : { webkit: { messageHandlers: { axxtAlerts: { postMessage: async (request) => respond(request) } } } }
  const state = {
    dialog: 0,
    info: { embedded: true, os: platform, status: { data: { stored_session: true } } },
  }
  const service = create({
    state,
    currentId: () => current,
    available: (k) => k === 'planner_alerts',
    async call(name, args, id) {
      assert.equal(name, 'planner_alerts')
      calls.push({ name, args, id })
      if (hold) await hold
      return {
        scope_id: binding,
        items: future.filter((r) => args[r.kind === 'notice' ? 'notices' : 'planner']),
        recent: [],
        total: 2,
      }
    },
    modal() {
      return ++state.dialog
    },
    btn(label, fn) {
      actions.set(label, fn)
      return ''
    },
    toast() {},
    close() {},
    esc: String,
    hint: String,
    busy: () => '',
    $: (s) => ({ checked: s === '#al-planner' }),
  })
  await service.syncAlerts()
  assert.equal(calls.length, 0)
  assert.deepEqual(
    bridges.map((r) => r.op),
    ['status'],
  )
  await service.alertSettings()
  assert.equal(
    bridges.some((r) => r.op === 'enable'),
    false,
  )
  await actions.get('确认开启')()
  assert.equal(bridges.at(-1).mask, 1)
  assert.deepEqual(bridges.at(-1).items, [future[1]])
  assert.equal(bridges.filter((r) => r.op === 'enable').length, 1)
  binding = other
  await service.syncAlerts()
  assert.equal(bridges.at(-1).op, 'clear')
  current = 'demo2'
  await service.alertSettings()
  await actions.get('确认开启')()
  assert.equal(setting.scope_id, other)
  hold = new Promise((resolve) => (release = resolve))
  const poll = service.syncAlerts()
  await new Promise((resolve) => setImmediate(resolve))
  const stop = service.clearAlerts()
  release()
  await Promise.all([stop, poll])
  assert.equal(bridges.at(-1).op, 'clear')
  assert.equal(setting.mask, 0)
  hold = null
  await service.alertSettings()
  await actions.get('确认开启')()
  state.info.status.data.stored_session = false
  await service.syncAlerts()
  assert.equal(bridges.at(-1).op, 'clear')
  assert.equal(requests, 1)
}

async function run() {
  const mod = await import('data:text/javascript;base64,' + source.toString('base64'))
  await browser(mod.webAlerts)
  await client(mod.createLocalAlerts, 'ios')
  await client(mod.createLocalAlerts, 'android')
  console.log(
    'PASS local alerts: no implicit permission, replacement, stale events, logout, account changes, browser, Apple and Android bridge doubles',
  )
}
run().catch((e) => {
  console.error(e.message)
  process.exitCode = 1
})
