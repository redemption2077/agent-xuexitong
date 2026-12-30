// Parse only. Rust embeds these adapters as (source)(argument), not as
// standalone scripts. A leading ";" is valid at file scope but breaks the call.
const fs = require('node:fs')
const path = require('node:path')
const vm = require('node:vm')
const root = path.join(__dirname, '..', 'crates', 'core', 'src')
let checked = 0
for (const file of fs.readdirSync(root, { recursive: true })) {
  if (!file.endsWith('.js')) continue
  const source = fs.readFileSync(path.join(root, file), 'utf8')
  new vm.Script('(' + source + ')(null)', { filename: file })
  checked++
}
if (!checked) throw new Error('No bundled adapters found')
console.log('Bundled browser expressions checked:', checked)
