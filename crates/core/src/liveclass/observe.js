// Read only the selected, visible official page. Never start playback, read cues,
// traverse a cross-origin frame, or click an admission / verification control.
function inspectLivePage({ expected, route, focus, scroll }) {
  if (location.href !== expected) return { state: 'manual' }
  const visible = (el) => el?.getClientRects().length && getComputedStyle(el).visibility !== 'hidden'
  if (route === 'activity_list') {
    const nodes = [...document.querySelectorAll('[activeid],[data-active-id],[data-activeid]')].filter(
      (el) =>
        visible(el) &&
        ['activeid', 'data-active-id', 'data-activeid'].some((k) => el.getAttribute(k) === focus.activity),
    )
    if (scroll && nodes.length === 1) nodes[0].scrollIntoView({ block: 'center' })
    return { state: nodes.length === 1 ? 'located' : 'manual' }
  }
  let doc = document
  if (route === 'chapter') {
    const frames = [...document.querySelectorAll('iframe')].filter((el) => {
      let data = {}
      try {
        data = JSON.parse(el.getAttribute('data') || '{}')
      } catch {}
      if (!visible(el) || !data || typeof data !== 'object') return false
      const job = String(data._jobid || data.jobid || el.getAttribute('jobid') || '')
      const id = String(data.liveId || '')
      if (id && focus.live && ![focus.live, focus.resolved].includes(id)) return false
      if (id && [focus.live, focus.resolved].includes(id)) return true
      if (job || focus.job) return job === focus.job
      // An optional, jobless slide deck can still be distinguished by its exact module
      // and title. Multiple matches always leave the decision to the student.
      if (!focus.title || String(data.title || data.name || '') !== focus.title) return false
      if (focus.module === 'insertppt') return data.module === 'insertppt'
      if (focus.kind === 'microCourse') {
        try {
          const addr = new URL(el.src)
          return (
            addr.origin === location.origin &&
            addr.pathname === '/ananas/modules/zt/microCourse/index-pc.html'
          )
        } catch {
          return false
        }
      }
      return false
    })
    if (frames.length !== 1) return { state: 'manual' }
    if (scroll) frames[0].scrollIntoView({ block: 'center' })
    try {
      doc = frames[0].contentDocument
    } catch {
      return { state: 'located' }
    }
    if (!doc) return { state: 'located' }
  }
  const players = [...doc.querySelectorAll('video,audio')].filter(visible)
  if (players.length !== 1) return { state: route === 'chapter' ? 'located' : 'manual' }
  const p = players[0]
  const captions = Array.from(p.textTracks || [])
    .filter((t) => t.kind === 'subtitles' || t.kind === 'captions')
    .slice(0, 12)
    .map((t) => ({ language: t.language || '', showing: t.mode === 'showing' }))
  return {
    state: p.ended ? 'ended' : p.paused ? 'paused' : p.readyState < 3 ? 'buffering' : 'playing',
    seconds: Number.isFinite(p.currentTime) ? Math.floor(p.currentTime) : null,
    duration: Number.isFinite(p.duration) ? Math.ceil(p.duration) : null,
    captions,
  }
}
