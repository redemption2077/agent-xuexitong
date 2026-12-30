// Isolated stdio demo. Never use an installed MCP endpoint or an account.
const assert = require('node:assert/strict')
const { spawn, execFileSync } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const path = require('node:path')
const bin = process.env.AXXT_BIN || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'axxt')
const schemas = JSON.parse(execFileSync(bin, ['schema', '--json'], { encoding: 'utf8' }))
async function demo(readOnly, check) {
  const proc = spawn(bin, ['demo', 'mcp', ...(readOnly ? ['--read-only'] : [])], {
    stdio: ['pipe', 'pipe', 'inherit'],
  })
  const result = once(proc, 'exit')
  const lines = createInterface({ input: proc.stdout })[Symbol.asyncIterator]()
  const timeout = setTimeout(() => proc.kill(), 20000)
  let id = 0
  const send = (packet) => proc.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...packet }) + '\n')
  async function rpc(method, params = {}) {
    send({ id: ++id, method, params })
    const { value } = await lines.next()
    const answer = JSON.parse(value)
    assert.equal(answer.id, id)
    assert(!answer.error)
    return answer.result
  }
  async function call(name, args = {}, error) {
    const result = await rpc('tools/call', { name: 'ax_' + name, arguments: args })
    const body = result.structuredContent
    assert.equal(result.isError, !!error)
    assert.equal(body.error?.code, error)
    assert.equal(body.ok, !error)
    assert.deepEqual(JSON.parse(result.content[0].text), body)
    assert(
      !/demo-forum-|forum-color|forum-pencil|forum-paper|forum-11|不应显示的姓名|其他班不可见|私人正文|private-demo|1010000000000099|80000001|chaoxing\.com|invalid\.example/.test(
        JSON.stringify(body),
      ),
    )
    return body.data
  }
  try {
    await rpc('initialize', {
      protocolVersion: '2025-11-25',
      capabilities: {},
      clientInfo: { name: 'student-offline', version: '1' },
    })
    send({ method: 'notifications/initialized', params: {} })
    const catalog = (await rpc('tools/list')).tools
    await check({ catalog, schemas, readOnly, call })
  } finally {
    proc.stdin.end()
    const [status] = await result
    clearTimeout(timeout)
    assert.equal(status, 0)
  }
}
module.exports = async (check) => {
  await demo(true, check)
  await demo(false, check)
}
