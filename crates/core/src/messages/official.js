// One operation per invocation. The conversation list supplied by the official
// Web IM is a cross-check, never an input from a message body or a caller script.
async (step) => {
  const reply = (result) => ({ result })
  const here = () => window === top && location.origin === 'https://fe.chaoxing.com' &&
    location.pathname.startsWith('/front/webim/') && Date.now() < step.deadline * 1000
  if (!here()) return reply('wrong_page')
  const all = (s) => Array.from(document.querySelectorAll(s))
  const visible = (el) => {
    if (!el.getClientRects().length || el.closest('[hidden],[inert],[aria-hidden="true"]')) return false
    for (let p = el; p; p = p.parentElement) {
      const style = getComputedStyle(p)
      if (style.display === 'none' || style.visibility !== 'visible' || Number(style.opacity) === 0) return false
    }
    return true
  }
  const allowed = (el) => visible(el) && !el.matches(':disabled,[readonly]') &&
    !el.closest('.disabled,[aria-disabled="true"],[aria-readonly="true"]') &&
    getComputedStyle(el).pointerEvents !== 'none'
  const ready = () => here() && !all('dialog[open],[role=dialog],[role=alertdialog],input[type=password],iframe').some(visible)
  const reachable = (el) => {
    if (!allowed(el)) return false
    el.scrollIntoView({ block: 'nearest', behavior: 'instant' })
    const r = el.getBoundingClientRect()
    const hit = document.elementFromPoint((Math.max(0, r.left) + Math.min(innerWidth,r.right))/2,
      (Math.max(0,r.top) + Math.min(innerHeight,r.bottom))/2)
    return !!hit && (el===hit || el.contains(hit))
  }
  const conversation = () => document.querySelector('#app,[data-v-app]')?.__vue_app__?.config?.globalProperties?.$pinia?.state?.value?.conversation
  const match = () => {
    const chats = conversation()?.conversations
    if (!Array.isArray(chats)) return false
    const found = chats.filter((c) => String(c.id) === step.id)
    if (found.length !== 1 || chats.filter((c) => String(c.name || '').trim() === step.name).length !== 1) return false
    const c = found[0]
    if (String(c.name || '').trim() !== step.name || ![true,false,1,0].includes(c.isGroup) || Boolean(c.isGroup) !== step.group) return false
    if (step.read && String(c.lastMessageId || '') !== step.latest) return false
    return true
  }
  const current = () => {
    const c = conversation()
    const row = c?.currentConversation ?? c?.currentSession ?? c?.activeConversation
    const keys = [row?.id, c?.currentConversationId, c?.activeConversationId].filter((v) => v != null && v !== '')
    return keys.length > 0 && keys.every((v) => String(v) === step.id) && match() && ready()
  }
  async function waitFor(test, count) {
    for (let i = 0; i < count && here(); i++) {
      if (test()) return true
      await new Promise((resolve) => setTimeout(resolve, 250))
    }
    return false
  }
  if (step.op === 'inspect') {
    if (!await waitFor(match, 32)) return reply('unknown')
    return reply(ready() ? 'ready' : 'blocked')
  }
  if (!match() || !ready()) return reply('changed')
  if (['select','send','file','control','quote'].includes(step.op)) {
    // Never pass the service response, cookies, token or page state through the native ABI.
    const response = await fetch('https://learn.chaoxing.com/apis/user/getUserImToken?crossOrigin=true',
      { signal: AbortSignal.timeout(7000), redirect: 'error', credentials: 'include' })
    if (!response.ok) return reply('blocked')
    const data = await response.json()
    const actor = data?.msg
    if (String(actor?.puid) !== step.uid || String(actor?.uid) !== step.me || !match() || !ready()) return reply('changed')
  }
  const menus = async (node, names) => {
    if (!node || !reachable(node) || !ready() || !match()) return false
    const controls = () => all('[role=menuitem],.context-menu button,.context-menu li,.el-dropdown-menu__item,.ant-dropdown-menu-item')
      .filter((v) => visible(v) && names.includes(v.innerText.trim()))
    if (controls().length) return false
    const rect=node.getBoundingClientRect()
    node.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2,clientX:Math.max(rect.left,0)+5,clientY:Math.max(rect.top,0)+5}))
    if (!await waitFor(()=>controls().length>0,8)) return false
    const hits=controls()
    if (hits.length!==1 || !reachable(hits[0]) || !node.isConnected || !match() || !ready()) return false
    if ((step.action==='message_recall'||step.op==='quote') && !current()) return false
    hits[0].click()
    return true
  }
  const original = (ref) => {
    if (!ref?.id || !current()) return null
    const target=all('[data-message-id],[data-msg-id],[data-mid]').filter((el)=>
      visible(el) && ['data-message-id','data-msg-id','data-mid'].some((k)=>el.getAttribute(k)===ref.id))
    if(target.length!==1) return null
    const node=target[0]
    if (node.hasAttribute('data-sender-id') && node.getAttribute('data-sender-id')!==ref.sender_id) return null
    if(![node,...node.querySelectorAll('*')].some((el)=>visible(el)&&el.innerText?.trim()===ref.text.trim()))return null
    return node
  }
  const quoting = () => {
    const refs=all('[data-quote-id],[data-reply-id],blockquote,.quote-message,.reply-message').filter(visible)
    if (!step.original) return refs.length===0
    return refs.length===1 && (refs[0].getAttribute('data-quote-id')===step.original.id ||
      refs[0].getAttribute('data-reply-id')===step.original.id || refs[0].innerText.includes(step.original.text))
  }
  if(step.op==='quote'){
    const node=original(step.original)
    if (!node || !await menus(node,['引用','回复'])) return reply('blocked')
    return reply(await waitFor(()=>current()&&quoting(),8)?'quoted':'changed')
  }
  if(step.op==='control'){
    const ch=step.change
    if(step.action==='chat_pin'||step.action==='chat_mute'){
      const rows=all(['data-conversation-id','data-session-id','data-chat-id','data-id']
        .map(k=>'['+k+'="'+CSS.escape(step.id)+'"]').join(',')).filter((n)=>visible(n)&&
        [n,...n.querySelectorAll('*')].some((el)=>el.innerText?.trim()===step.name))
      if(rows.length!==1)return reply('blocked')
      const choices=step.action==='chat_pin'
        ? ch.enabled?['置顶聊天','置顶会话','置顶']:['取消置顶','取消置顶聊天','取消置顶会话']
        : ch.enabled?['消息免打扰','开启免打扰','开启消息免打扰']:['取消免打扰','关闭消息免打扰','关闭免打扰']
      return reply(await menus(rows[0],choices)?'requested':'blocked')
    }
    if(step.action==='message_recall'){
      const target=original(ch.original)
      if(!target || ch.original.sender_id!==step.me)return reply('changed')
      const success=()=>all('[role=status],[role=alert],.el-message,.ant-message-notice-content,[data-message-id],[data-msg-id]')
        .some((el)=>visible(el)&&['撤回成功','你撤回了一条消息','您撤回了一条消息'].includes(el.innerText.trim()))
      if(success()||!await menus(target,['撤回','撤回消息']))return reply('blocked')
      // Never use a generic "OK" on a modal with an unknown purpose.
      await waitFor(()=>success()||all('[role=dialog],dialog[open]').some(visible),5)
      const dialogs=all('[role=dialog],dialog[open]').filter(visible)
      if(dialogs.length===1 && here() && match() && /确认撤回|确定撤回/.test(dialogs[0].innerText)){
        const confirm=Array.from(dialogs[0].querySelectorAll('button,[role=button]')).filter((b)=>visible(b)&&['确定撤回','确认撤回','撤回'].includes(b.innerText.trim()))
        if(confirm.length===1 && reachable(confirm[0]))confirm[0].click()
      }
      return reply(await waitFor(success,8)?'requested':'uncertain')
    }
    if(['chat_invite','chat_remove'].includes(step.action)){
      // Use only a connected, already authenticated instance provided by the
      // official page. No independent WebSocket login or admin credential.
      const globalProps=document.querySelector('#app,[data-v-app]')?.__vue_app__?.config?.globalProperties
      const connections=Array.from(new Set([window.WebIM?.conn,globalProps?.$WebIM?.conn].filter(Boolean)))
      if (!step.group || connections.length!==1 || ch.member_id===step.me)return reply('blocked')
      const conn=connections[0]
      if (typeof conn.isOpened!=='function'||!conn.isOpened()||String(conn.user)!==step.me || !ready() || !match())return reply('changed')
      if(step.action==='chat_invite'&&typeof conn.inviteUsersToGroup==='function'){
        const result=await conn.inviteUsersToGroup({groupId:step.id,users:[ch.member_id]})
        return reply(result?.data?.some?.((v)=>v.result===true&&String(v.user||v.username)===ch.member_id)?'requested':'uncertain')
      }
      if(step.action==='chat_remove'&&typeof conn.removeGroupMember==='function'){
        await conn.removeGroupMember({groupId:step.id,username:ch.member_id})
        return reply('requested')
      }
    }
    return reply('blocked')
  }
  if (step.op === 'select') {
    const selectors = ['data-conversation-id','data-session-id','data-chat-id','data-id'].map((k) => '['+k+'="'+CSS.escape(step.id)+'"]').join(',')
    const rows = all(selectors).filter((el) => visible(el) && [el,...el.querySelectorAll('*')].some((e) => e.innerText?.trim() === step.name))
    if (rows.length !== 1 || !reachable(rows[0])) return reply('blocked')
    rows[0].click()
    return reply(await waitFor(current,16) ? 'selected' : 'changed')
  }
  if (!current() || !quoting()) return reply('changed')
  const fields = all('textarea,[contenteditable="true"],[contenteditable="plaintext-only"]').filter(visible)
  if (fields.length !== 1 || !allowed(fields[0])) return reply('blocked')
  const el = fields[0]
  const read = () => el.tagName === 'TEXTAREA' ? el.value : el.innerText
  const clear = () => !read().trim() && !el.querySelector('img,video,audio,a,[data-id],[data-at]')
  if (step.op === 'file' || step.op === 'part') {
    if (!clear() || !step.file || typeof DataTransfer !== 'function') return reply('blocked')
    const candidates = all('input[type=file]').filter((n) => !n.disabled && !n.files.length && !n.hasAttribute('webkitdirectory') &&
      (!n.accept || n.accept.split(',').some((a) => {
        const rule=a.trim().toLowerCase()
        return rule==='*/*' || rule===step.file.mime || (rule.startsWith('.') && step.file.name.toLowerCase().endsWith(rule)) ||
          (rule.endsWith('/*') && step.file.mime.startsWith(rule.slice(0,-1)))
      })))
    if (candidates.length !== 1) return reply('blocked')
    const picker = candidates[0]
    const labels = Array.from(picker.labels || [])
    const control = [picker, ...labels, picker.closest('button,[role=button]')].filter(Boolean)
      .find((e) => allowed(e) && /文件|图片|附件|上传/.test([e.innerText,e.title,e.getAttribute('aria-label')].join(' ')))
    if (!control || !reachable(control) || !current() || !clear()) return reply('blocked')
    const unpack = (encoded) => Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0))
    const key = Symbol.for('axxt-file-'+step.transfer)
    if (step.op === 'part') {
      if (step.offset === 0 && !picker[key]) {
        Object.defineProperty(picker,key,{value:{hash:step.file.sha256,size:0,blocks:[]},configurable:true})
      }
      const state=picker[key]
      if (!state || state.hash!==step.file.sha256 || state.size!==step.offset) return reply('changed')
      const chunk=unpack(step.content)
      if (!chunk.length || state.size+chunk.length>step.file.bytes) return reply('changed')
      state.blocks.push(chunk)
      state.size+=chunk.length
      return reply('staged')
    }
    let bytes
    if (step.transfer) {
      const state=picker[key]
      delete picker[key]
      if (!state || state.hash!==step.file.sha256 || state.size!==step.file.bytes) return reply('changed')
      bytes=new Uint8Array(await new Blob(state.blocks).arrayBuffer())
    } else bytes=unpack(step.file.content)
    if (bytes.length !== step.file.bytes) return reply('changed')
    if (step.file.sha256 && crypto.subtle) {
      const actual=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
        (b) => b.toString(16).padStart(2,'0')).join('')
      if (actual!==step.file.sha256) return reply('changed')
    }
    if (!current() || !clear() || !picker.isConnected || picker.files.length) return reply('changed')
    const transfer = new DataTransfer()
    transfer.items.add(new File([bytes], step.file.name, {type:step.file.mime}))
    picker.files = transfer.files
    if (picker.files.length !== 1 || !current()) return reply('changed')
    // Some pages send immediately on change. Never follow with a second send action.
    picker.dispatchEvent(new Event('change',{bubbles:true}))
    return reply('requested')
  }
  const buttons = all('button,[role=button]').filter((b) => visible(b) && b.innerText.trim() === '发送')
  if (buttons.length !== 1 || !step.message) return reply('blocked')
  if (step.op === 'fill') {
    if (!clear() || !reachable(el)) return reply('blocked')
    el.focus()
    if (!clear() || !current()) return reply('changed')
    if (el.tagName === 'TEXTAREA') el.value=step.message
    else el.innerText=step.message
    el.dispatchEvent(new InputEvent('input',{bubbles:true,inputType:'insertText',data:step.message}))
    return reply(el.isConnected && read()===step.message && current() ? 'filled' : 'changed')
  }
  if (step.op !== 'send' || read()!==step.message || !reachable(buttons[0]) || !current() ||
      el.querySelector('img,video,audio,a,[data-id],[data-at]')) return reply('changed')
  buttons[0].click()
  return reply('requested')
}
