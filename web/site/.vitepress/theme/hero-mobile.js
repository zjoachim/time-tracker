// 移动端轻量点阵时钟：纯 Canvas 2D（不加载 three.js / 不跑 WebGL）
// 三圈倾斜点云环 + 点阵刻度 + 两根点状指针，观感对齐桌面版点云钟面。
let mh = null

function loopOnce() {}

export function startMobileHero() {
  if (typeof document === 'undefined' || typeof window === 'undefined') return
  if (mh) return
  if (!document.querySelector('.VPHome')) return
  if (!window.matchMedia('(max-width: 768px)').matches) return
  const canvas = document.createElement('canvas')
  canvas.id = 'tt-mobile-hero'
  canvas.setAttribute('aria-hidden', 'true')
  document.body.insertBefore(canvas, document.body.firstChild)
  const ctx = canvas.getContext('2d')
  if (!ctx) { canvas.remove(); return }
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  mh = { canvas: canvas, ctx: ctx, w: 0, h: 0, dpr: 1, raf: 0, last: 0, t: 0, reduced: reduced }
  resize()
  window.addEventListener('resize', onResize)
  document.addEventListener('visibilitychange', onVis)
  if (reduced) draw(1.2)
  else mh.raf = requestAnimationFrame(loop)
}

export function stopMobileHero() {
  if (!mh) return
  if (mh.raf) cancelAnimationFrame(mh.raf)
  window.removeEventListener('resize', onResize)
  document.removeEventListener('visibilitychange', onVis)
  if (mh.canvas && mh.canvas.parentNode) mh.canvas.parentNode.removeChild(mh.canvas)
  mh = null
}

function onResize() { if (mh) resize() }
function onVis() { if (mh && mh.reduced) draw(1.2) }

function resize() {
  if (!mh) return
  const w = window.innerWidth
  const h = Math.round(window.innerHeight * 0.42)
  mh.dpr = Math.min(window.devicePixelRatio || 1, 2)
  mh.w = w; mh.h = h
  mh.canvas.width = Math.floor(w * mh.dpr)
  mh.canvas.height = Math.floor(h * mh.dpr)
  mh.canvas.style.width = w + 'px'
  mh.canvas.style.height = h + 'px'
  mh.ctx.setTransform(mh.dpr, 0, 0, mh.dpr, 0, 0)
  if (mh.reduced) draw(1.2)
}

function loop(now) {
  if (!mh) return
  if (!mh.last) mh.last = now
  const dt = Math.min(0.05, (now - mh.last) / 1000 || 0.016)
  mh.last = now
  if (!document.hidden) {
    mh.t += dt
    draw(mh.t)
  }
  mh.raf = requestAnimationFrame(loop)
}

function draw(t) {
  if (!mh) return
  const ctx = mh.ctx, w = mh.w, h = mh.h
  ctx.clearRect(0, 0, w, h)
  const cx = w / 2, cy = h * 0.52
  const R = Math.min(w * 0.34, h * 0.44)

  // 三圈倾斜点云环
  for (let k = 0; k < 3; k++) {
    const rr = R * (0.92 + k * 0.075)
    const flat = 0.34 + k * 0.12
    const rot = t * (0.12 + k * 0.07) + k * 1.25
    const cr = Math.cos(rot), sr = Math.sin(rot)
    const op = 0.5 - k * 0.07
    const n = 84
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2
      const x0 = Math.cos(a) * rr
      const y0 = Math.sin(a) * rr * flat
      const x = cx + x0 * cr - y0 * sr
      const y = cy + x0 * sr + y0 * cr
      const tw = 0.65 + 0.35 * Math.sin(a * 7 + t * 2.4 + k)
      ctx.fillStyle = 'rgba(255,255,255,' + (op * tw).toFixed(3) + ')'
      const s = i % 3 === 0 ? 2.1 : 1.5
      ctx.fillRect(x - s / 2, y - s / 2, s, s)
    }
  }

  // 点阵刻度：12 个点，3/6/9/12 稍大
  for (let i = 0; i < 12; i++) {
    const a = (i / 12) * Math.PI * 2 - Math.PI / 2
    const rr = R * 0.66
    const x = cx + Math.cos(a) * rr
    const y = cy + Math.sin(a) * rr
    const big = i % 3 === 0
    ctx.fillStyle = big ? 'rgba(255,255,255,.92)' : 'rgba(255,255,255,.55)'
    const s = big ? 4 : 2.4
    ctx.beginPath(); ctx.arc(x, y, s / 2, 0, 6.2832); ctx.fill()
  }

  // 指针（点状），慢速旋转
  drawHand(ctx, cx, cy, R * 0.36, -Math.PI / 2 + t * 0.21, 0.85)
  drawHand(ctx, cx, cy, R * 0.55, -Math.PI / 2 + t * 0.78, 0.95)

  // 轴心
  ctx.fillStyle = 'rgba(255,255,255,.95)'
  ctx.beginPath(); ctx.arc(cx, cy, 3.2, 0, 6.2832); ctx.fill()
  ctx.strokeStyle = 'rgba(255,255,255,.32)'
  ctx.lineWidth = 1
  ctx.beginPath(); ctx.arc(cx, cy, 9 + Math.sin(t * 1.6) * 1.2, 0, 6.2832); ctx.stroke()
}

function drawHand(ctx, cx, cy, len, angle, alpha) {
  const dx = Math.cos(angle), dy = Math.sin(angle)
  const n = Math.max(10, Math.round(len / 6))
  for (let i = 0; i < n; i++) {
    const k = i / (n - 1)
    const x = cx + dx * len * k
    const y = cy + dy * len * k
    const a = alpha * (0.35 + 0.65 * k)
    ctx.fillStyle = 'rgba(255,255,255,' + a.toFixed(3) + ')'
    const s = 1.7 + k * 1.5
    ctx.fillRect(x - s / 2, y - s / 2, s, s)
  }
  return 0
}
