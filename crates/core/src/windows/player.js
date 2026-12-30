// Only the confirmed, visible card. Never generate a study record, change
// playback rate, seek, answer a checkpoint, flip a page or click a submit control.
({ address, job, kind, title, start, personal, manualPlay }) => {
  const manual = (reason, found = false) => ({ found, manual: true, reason })
  if (window !== top || location.href !== address || location.origin !== 'https://mooc1.chaoxing.com')
    return manual('page_changed')
  if (document.visibilityState === 'hidden') return manual('hidden')
  const visible = (e) => !!e?.getClientRects().length && !e.closest('[hidden],[inert],[aria-hidden="true"]')
  const blocked = (d) =>
    [
      ...d.querySelectorAll(
        '.ans-videoquiz,.ans-videoquiz-overlay,dialog[open],[aria-modal="true"],[role="alertdialog"],input[type=password]',
      ),
    ].some(visible)
  if (blocked(document)) return manual('interaction')
  const list = [...document.querySelectorAll('iframe')].filter((el) => {
    let prop = {}
    try {
      prop = JSON.parse(el.getAttribute('data') || '{}') || {}
    } catch {}
    const keys = [prop.jobid, prop._jobid, el.getAttribute('jobid')]
      .filter((v) => v != null && v !== '')
      .map(String)
    if (job) return keys.includes(job)
    return !keys.length && title && [prop.name, prop.title, prop.bookname, el.title].includes(title)
  })
  if (list.length !== 1 || !visible(list[0])) return manual('locate')
  const frame = list[0]
  if (start) frame.scrollIntoView({ block: 'center' })
  const d = frame.contentDocument
  if (d && blocked(d)) return manual('interaction', true)
  if (kind === 'document' || kind === 'book') {
    const current = d?.querySelector('[aria-current="page"], .page-input, .pageNum')
    const number = Number(current?.value || current?.textContent)
    return { found: true, page: Number.isSafeInteger(number) && number > 0 ? number : null }
  }
  if (!d) return manual('embedded', true)
  const players = [...d.querySelectorAll(kind === 'audio' ? 'audio,video' : 'video')]
  if (!players.length && d.readyState === 'loading') return manual('loading')
  if (players.length !== 1) return manual('embedded', true)
  const player = players[0]
  if (start && !manualPlay && !personal && player.paused && !player.ended && !player.error && player.playbackRate === 1) {
    try {
      player.play()?.catch(() => {})
    } catch {}
  }
  const reason = player.error
    ? 'unavailable'
    : personal && player.paused
      ? 'verification'
      : player.paused && !player.ended
        ? 'tap_play'
        : null
  return {
    found: true,
    paused: player.paused,
    ended: player.ended,
    manual: !!reason,
    reason,
    seconds: Math.floor(player.currentTime),
    duration: Number.isFinite(player.duration) ? Math.ceil(player.duration) : null,
  }
}
