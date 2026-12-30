// Optional fixture generator. The committed silent MP4 uses only artwork drawn here.
// Requires a local Chrome, playwright-core and ffmpeg with H.264 support.
const { chromium } = require('playwright-core')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const path = require('node:path')

function draw(t) {
  const ctx = document.querySelector('canvas').getContext('2d')
  const sky = ctx.createLinearGradient(0, 0, 0, 360)
  sky.addColorStop(0, '#c1dfef')
  sky.addColorStop(1, '#f3eddb')
  function rect(x, y, width, height, color) {
    ctx.fillStyle = color
    ctx.fillRect(x, y, width, height)
  }
  function circle(x, y, radius, color) {
    ctx.beginPath()
    ctx.arc(x, y, radius, 0, Math.PI * 2)
    ctx.fillStyle = color
    ctx.fill()
  }
  rect(0, 0, 640, 360, sky)
  circle(465 - 8 * t, 94 + 3 * t, 44, '#fff7dd')
  rect(0, 270, 640, 90, '#dda578')
  rect(296, 185, 344, 100, '#b16947')
  ctx.save()
  ctx.translate(8 * t, 0)
  for (let i = 0; i < 4; ++i) {
    const x = 265 + i * 116
    const h = 100 + 10 * i
    rect(x, h, 118, 323 - h, i % 2 ? '#f4d196' : '#f6d9a4')
    circle(x + 58, 211, 43, '#974a33')
    rect(x + 15, 211, 86, 112, '#974a33')
    circle(x + 65, 216, 36, '#274a60')
    rect(x + 29, 216, 72, 107, '#274a60')
  }
  ctx.restore()
  for (let i = 0; i < 5; i++) {
    rect(190 - i * 14, 302 + i * 12, 490, 12, '#ad6244')
    rect(190 - i * 14, 302 + i * 12, 490, 4, '#fff1cd')
  }
  const x = 323 + 8 * t
  ctx.lineWidth = 2
  ctx.strokeStyle = '#fe633a'
  ctx.beginPath()
  ctx.arc(x, 211, 43, Math.PI, Math.PI + Math.PI * Math.min(1, t / 2))
  ctx.stroke()
  ctx.beginPath()
  ctx.moveTo(x - 43, 211)
  ctx.lineTo(x - 43 + 86 * Math.min(1, t / 2), 211)
  ctx.stroke()
  ctx.fillStyle = '#153348'
  ctx.font = 'bold 13px system-ui'
  ctx.fillText('01   /   GEOMETRY', 32, 50)
  ctx.font = 'bold 32px system-ui'
  ctx.fillText('建筑里的几何', 30, 99)
  ctx.font = '17px system-ui'
  ctx.fillText('拱门与半圆', 32, 137)
  ctx.globalAlpha = Math.max(0, Math.min(1, t - 2))
  ctx.font = 'italic 22px Georgia'
  ctx.fillText('L = πr', 32, 197)
  ctx.globalAlpha = 1
  ctx.fillStyle = '#224359'
  ctx.font = '13px system-ui'
  ctx.fillText('离线演示', 32, 334)
}
async function run() {
  const out = path.join(__dirname, '..', 'crates', 'axxt', 'src', 'geometry.mp4')
  const browser = await chromium.launch({ channel: 'chrome' })
  try {
    const page = await browser.newPage()
    await page.setContent('<canvas width="640" height="360"></canvas>')
    const ffmpeg = spawn(
      process.env.FFMPEG || 'ffmpeg',
      [
        '-loglevel',
        'error',
        '-y',
        '-f',
        'image2pipe',
        '-vcodec',
        'png',
        '-framerate',
        '20',
        '-i',
        '-',
        '-an',
        '-vcodec',
        'libx264',
        '-pix_fmt',
        'yuv420p',
        '-movflags',
        '+faststart',
        '-map_metadata',
        '-1',
        out,
      ],
      { stdio: ['pipe', 'ignore', 'inherit'] },
    )
    const done = once(ffmpeg, 'close')
    for (let i = 0; i < 120; i++) {
      await page.evaluate(draw, i / 20)
      const png = await page.evaluate(() => document.querySelector('canvas').toDataURL().split(',')[1])
      if (!ffmpeg.stdin.write(Buffer.from(png, 'base64'))) await once(ffmpeg.stdin, 'drain')
    }
    ffmpeg.stdin.end()
    if ((await done)[0] !== 0) throw Error('Could not render demo')
  } finally {
    await browser.close()
  }
}
run().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
