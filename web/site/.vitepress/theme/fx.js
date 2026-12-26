// 站点动效补充：全部原生实现（无新依赖）。
// 参考 / 移植自以下开源素材（MIT）：
//   React Bits — Glare Hover https://www.reactbits.dev/animations/glare-hover
//   React Bits — Shiny Text https://www.reactbits.dev/text-animations/shiny-text
//   React Bits — Scroll Reveal https://www.reactbits.dev/text-animations/scroll-reveal
//   React Bits — Click Spark https://www.reactbits.dev/animations/click-spark
//   React Bits — Dot Grid https://www.reactbits.dev/backgrounds/dot-grid
//   Aceternity UI — Tracing Beam https://ui.aceternity.com/components/tracing-beam
//   Aceternity UI — Sparkles https://ui.aceternity.com/components/sparkles
//   Uiverse — Back to top https://uiverse.io/vinodjangid07/afraid-falcon-17

const clamp = (v, a, b) => Math.max(a, Math.min(b, v))
const isReduced = () => typeof window !== 'undefined' && window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches
// 等 Vue hydration 完成后再往它管理的 DOM 里加节点（hydrate 期间插入会被覆盖并报 mismatch）
function afterReady(fn) {
  if (typeof document === 'undefined') return
  if (document.readyState === 'complete') { fn(); return }
  window.addEventListener('load', function onLoad() { window.removeEventListener('load', onLoad); fn() }, { once: true })
}

let inited = false

// ───────────────────────── 1. Click Spark ─────────────────────────
let sparkCanvas = null, sparkCtx = null, sparks = [], sparkRaf = 0, sparkW = 0, sparkH = 0, sparkDpr = 1, sparkLast = 0

function resizeSpark() {
  if (!sparkCanvas) return
  sparkDpr = Math.min(window.devicePixelRatio || 1, 2)
  sparkW = window.innerWidth; sparkH = window.innerHeight
  sparkCanvas.width = Math.floor(sparkW * sparkDpr)
  sparkCanvas.height = Math.floor(sparkH * sparkDpr)
  sparkCtx.setTransform(sparkDpr, 0, 0, sparkDpr, 0, 0)
}
function setupSpark() {
  if (sparkCanvas) return
  sparkCanvas = document.createElement('canvas')
  sparkCanvas.id = 'tt-click-sparks'
  sparkCanvas.setAttribute('aria-hidden', 'true')
  document.body.appendChild(sparkCanvas)
  sparkCtx = sparkCanvas.getContext('2d')
  resizeSpark()
}
function onSparkClick(e) {
  if (e.button !== 0 || isReduced()) return
  if (!sparkCanvas) setupSpark()
  const x = e.clientX, y = e.clientY
  const n = 11
  for (let i = 0; i < n; i++) {
    const a = (Math.PI * 2 * i) / n + (Math.random() - 0.5) * 0.55
    const sp = 120 + Math.random() * 190
    sparks.push({ x, y, vx: Math.cos(a) * sp, vy: Math.sin(a) * sp, age: 0, life: 0.36 + Math.random() * 0.2, w: 0.8 + Math.random() * 0.9 })
  }
  if (!sparkRaf) { sparkLast = 0; sparkRaf = requestAnimationFrame(stepSpark) }
}
function stepSpark(now) {
  if (!sparkCtx) { sparkRaf = 0; return }
  if (!sparkLast) sparkLast = now
  const dt = Math.min(0.05, (now - sparkLast) / 1000 || 0.016)
  sparkLast = now
  sparkCtx.clearRect(0, 0, sparkW, sparkH)
  const alive = []
  for (const p of sparks) {
    p.age += dt
    if (p.age >= p.life) continue
    p.x += p.vx * dt; p.y += p.vy * dt
    p.vx *= Math.exp(-3.4 * dt); p.vy *= Math.exp(-3.4 * dt); p.vy += 90 * dt
    const k = 1 - p.age / p.life
    sparkCtx.strokeStyle = 'rgba(255,255,255,' + (0.9 * k).toFixed(3) + ')'
    sparkCtx.lineWidth = p.w * (0.45 + 0.55 * k)
    sparkCtx.lineCap = 'round'
    const tail = 0.018
    sparkCtx.beginPath()
    sparkCtx.moveTo(p.x - p.vx * tail, p.y - p.vy * tail)
    sparkCtx.lineTo(p.x, p.y)
    sparkCtx.stroke()
    alive.push(p)
  }
  sparks = alive
  if (alive.length) sparkRaf = requestAnimationFrame(stepSpark)
  else { sparkCtx.clearRect(0, 0, sparkW, sparkH); sparkRaf = 0 }
}

// ───────────────────────── 2. Specular CTA pointer ─────────────────────────
function onSpecularMove(e) {
  const t = e.target
  if (!t || !t.closest) return
  const btn = t.closest('.VPHome .VPHero .actions .VPButton')
  if (!btn) return
  const r = btn.getBoundingClientRect()
  if (!r.width || !r.height) return
  btn.style.setProperty('--mx', (((e.clientX - r.left) / r.width) * 100).toFixed(1) + '%')
  btn.style.setProperty('--my', (((e.clientY - r.top) / r.height) * 100).toFixed(1) + '%')
}

// ───────────────────────── 3. Dot Grid background（文档页） ─────────────────────────
const DOT_GAP = 26
let dotCanvas = null, dotCtx = null, dotW = 0, dotH = 0, dotDpr = 1, dotActive = false
let dotPointer = { x: -9999, y: -9999, active: false }
let dotWaves = []
let dotRaf = 0

function setupDotGrid() {
  if (dotCanvas) return
  dotCanvas = document.createElement('canvas')
  dotCanvas.id = 'tt-dotgrid'
  dotCanvas.setAttribute('aria-hidden', 'true')
  document.body.insertBefore(dotCanvas, document.body.firstChild)
  dotCtx = dotCanvas.getContext('2d')
  resizeDotGrid()
}
function resizeDotGrid() {
  if (!dotCanvas) return
  dotDpr = Math.min(window.devicePixelRatio || 1, 2)
  dotW = window.innerWidth; dotH = window.innerHeight
  dotCanvas.width = Math.floor(dotW * dotDpr)
  dotCanvas.height = Math.floor(dotH * dotDpr)
  dotCtx.setTransform(dotDpr, 0, 0, dotDpr, 0, 0)
  drawDotGrid(performance.now())
}
function scheduleDot() { if (!dotRaf) dotRaf = requestAnimationFrame(frameDot) }
function frameDot(now) {
  dotRaf = 0
  drawDotGrid(now)
  dotWaves = dotWaves.filter(function (w) { return now - w.t0 < 900 })
  if (dotWaves.length && dotActive) scheduleDot()
}
function drawDotGrid(now) {
  if (!dotCtx || !dotActive) return
  dotCtx.clearRect(0, 0, dotW, dotH)
  const sp = DOT_GAP
  const cols = Math.ceil(dotW / sp) + 1
  const rows = Math.ceil(dotH / sp) + 1
  for (let iy = 0; iy < rows; iy++) {
    const y = iy * sp + sp / 2
    for (let ix = 0; ix < cols; ix++) {
      const x = ix * sp + sp / 2
      let boost = 0
      if (dotPointer.active) {
        const dx = x - dotPointer.x, dy = y - dotPointer.y
        const d2 = dx * dx + dy * dy
        if (d2 < 28000) boost = Math.exp(-d2 / (2 * 70 * 70))
      }
      for (let wi = 0; wi < dotWaves.length; wi++) {
        const wv = dotWaves[wi]
        const age = (now - wv.t0) / 1000
        const r = age * 460
        const dx = x - wv.x, dy = y - wv.y
        const dist = Math.sqrt(dx * dx + dy * dy)
        const diff = dist - r
        if (Math.abs(diff) < 110) {
          const b = Math.exp(-(diff * diff) / (2 * 34 * 34)) * (1 - age / 0.9)
          if (b > boost) boost = b
        }
      }
      if (boost > 0.03) {
        dotCtx.fillStyle = 'rgba(255,255,255,' + Math.min(0.85, boost * 0.78).toFixed(3) + ')'
        dotCtx.beginPath()
        dotCtx.arc(x, y, 0.95 + boost * 1.9, 0, 6.2832)
        dotCtx.fill()
      }
    }
  }
}
function onDotMove(e) {
  if (!dotActive) return
  dotPointer.x = e.clientX; dotPointer.y = e.clientY; dotPointer.active = true
  scheduleDot()
}
function onDotDown(e) {
  if (!dotActive || e.button !== 0 || isReduced()) return
  dotWaves.push({ x: e.clientX, y: e.clientY, t0: performance.now() })
  scheduleDot()
}
function onDotLeave() {
  if (!dotActive) return
  dotPointer.active = false
  scheduleDot()
}

// ───────────────────────── 4. Hero Sparkles ─────────────────────────
let hs = null // { canvas, ctx, parts, raf, w, h, dpr, main }
let hsRetry = 0

function stopHeroSparkles() {
  if (hsRetry) { clearTimeout(hsRetry); hsRetry = 0 }
  if (!hs) return
  if (hs.raf) cancelAnimationFrame(hs.raf)
  if (hs.ro) hs.ro.disconnect()
  if (hs.canvas && hs.canvas.parentNode) hs.canvas.parentNode.removeChild(hs.canvas)
  hs = null
}
function startHeroSparkles() {
  if (isReduced()) { stopHeroSparkles(); return }
  if (typeof document !== 'undefined' && document.readyState !== 'complete') { afterReady(startHeroSparkles); return }
  const main = document.querySelector('.VPHome .VPHero .main')
  if (!main) {
    if (!hsRetry) hsRetry = setTimeout(function () { hsRetry = 0; if (document.querySelector('.VPHome')) startHeroSparkles() }, 180)
    return
  }
  if (hs && hs.main === main) return
  stopHeroSparkles()
  const canvas = document.createElement('canvas')
  canvas.className = 'tt-hero-sparkles'
  canvas.setAttribute('aria-hidden', 'true')
  main.appendChild(canvas)
  const ctx = canvas.getContext('2d')
  const parts = []
  for (let i = 0; i < 30; i++) {
    parts.push({
      rx: Math.random(), ry: Math.random(),
      size: 0.7 + Math.random() * 1.8,
      phase: Math.random() * Math.PI * 2,
      speed: 0.5 + Math.random() * 1.5,
      drift: 0.4 + Math.random() * 1.6
    })
  }
  hs = { main: main, canvas: canvas, ctx: ctx, parts: parts, raf: 0, w: 0, h: 0, dpr: 1, last: 0, ro: null }
  measureHeroSparkles()
  if ('ResizeObserver' in window) {
    hs.ro = new ResizeObserver(function () { measureHeroSparkles() })
    hs.ro.observe(main)
  }
  let t0 = performance.now()
  function loop(now) {
    if (!hs) return
    if (!document.hidden) drawHeroSparkles((now - t0) / 1000)
    hs.raf = requestAnimationFrame(loop)
  }
  hs.raf = requestAnimationFrame(loop)
}
function measureHeroSparkles() {
  if (!hs) return
  const r = hs.main.getBoundingClientRect()
  const padX = 30, padY = 26
  hs.w = Math.max(60, Math.round(r.width + padX * 2))
  hs.h = Math.max(60, Math.round(r.height + padY * 2))
  hs.padX = padX; hs.padY = padY; hs.cw = r.width; hs.ch = r.height
  hs.dpr = Math.min(window.devicePixelRatio || 1, 2)
  hs.canvas.style.left = -padX + 'px'
  hs.canvas.style.top = -padY + 'px'
  hs.canvas.style.width = hs.w + 'px'
  hs.canvas.style.height = hs.h + 'px'
  hs.canvas.width = Math.floor(hs.w * hs.dpr)
  hs.canvas.height = Math.floor(hs.h * hs.dpr)
  hs.ctx.setTransform(hs.dpr, 0, 0, hs.dpr, 0, 0)
}
function drawHeroSparkles(t) {
  if (!hs) return
  const ctx = hs.ctx
  ctx.clearRect(0, 0, hs.w, hs.h)
  for (let i = 0; i < hs.parts.length; i++) {
    const p = hs.parts[i]
    const x = hs.padX + p.rx * hs.cw + Math.sin(t * p.drift + p.phase) * 5
    const y = hs.padY + p.ry * hs.ch + Math.cos(t * p.drift * 0.8 + p.phase) * 4
    const tw = Math.pow(0.5 + 0.5 * Math.sin(t * p.speed + p.phase), 3)
    const a = 0.12 + 0.8 * tw
    const s = p.size * (0.7 + 0.5 * tw)
    ctx.fillStyle = 'rgba(255,255,255,' + a.toFixed(3) + ')'
    ctx.beginPath()
    ctx.arc(x, y, s, 0, 6.2832)
    ctx.fill()
    if (p.size > 1.7) {
      ctx.strokeStyle = 'rgba(255,255,255,' + (a * 0.55).toFixed(3) + ')'
      ctx.lineWidth = 0.8
      ctx.beginPath()
      ctx.moveTo(x - s * 2.6, y); ctx.lineTo(x + s * 2.6, y)
      ctx.moveTo(x, y - s * 2.6); ctx.lineTo(x, y + s * 2.6)
      ctx.stroke()
    }
  }
}

// ───────────────────────── 5. Docs: Tracing Beam ─────────────────────────
function ensureBeam(doc) {
  if (!doc) return null
  let beam = doc.querySelector(':scope > .tt-trace-beam')
  if (!beam) {
    beam = document.createElement('div')
    beam.className = 'tt-trace-beam'
    beam.setAttribute('aria-hidden', 'true')
    const fill = document.createElement('span')
    fill.className = 'tt-trace-beam-fill'
    beam.appendChild(fill)
    doc.appendChild(beam)
  }
  return beam
}
function updateBeam() {
  const beam = document.querySelector('.vp-doc > .tt-trace-beam')
  if (!beam) return
  const doc = beam.parentNode
  const r = doc.getBoundingClientRect()
  const top = r.top + window.scrollY
  const h = Math.max(r.height, 1)
  const p = clamp((window.scrollY + window.innerHeight * 0.5 - top) / h, 0, 1)
  const fill = beam.firstElementChild
  if (fill) fill.style.height = (p * 100).toFixed(2) + '%'
}

// ───────────────────────── 6. Docs: Heading Scroll Reveal ─────────────────────────
let revealIO = null
let revealDoc = null
function setupReveal() {
  const doc = document.querySelector('.vp-doc')
  if (!doc || doc === revealDoc) return
  if (revealIO) { revealIO.disconnect(); revealIO = null }
  revealDoc = doc
  if (isReduced()) return
  const hs = Array.prototype.slice.call(doc.querySelectorAll('h2'))
  if (!hs.length) return
  revealIO = new IntersectionObserver(function (entries) {
    for (let i = 0; i < entries.length; i++) {
      const en = entries[i]
      if (en.isIntersecting || en.boundingClientRect.top < 0) {
        en.target.classList.add('tt-in')
        revealIO.unobserve(en.target)
      }
    }
  }, { threshold: 0.01, rootMargin: '0px 0px -5% 0px' })
  const vh = window.innerHeight
  for (let i = 0; i < hs.length; i++) {
    const h = hs[i]
    if (h.classList.contains('tt-in')) continue
    h.classList.add('tt-rv')
    if (h.getBoundingClientRect().top < vh * 0.96) h.classList.add('tt-in')
    else revealIO.observe(h)
  }
}

// ───────────────────────── 7. Docs: Back to top (progress ring) ─────────────────────────
let backBtn = null, backProg = null, backLen = 0
function ensureBackTop() {
  if (backBtn) return
  const b = document.createElement('button')
  b.type = 'button'
  b.className = 'tt-backtop'
  b.setAttribute('aria-label', '回到顶部')
  b.title = '回到顶部'
  b.innerHTML = '<svg class="tt-backtop-ring" viewBox="0 0 48 48" aria-hidden="true">' +
    '<circle class="tt-backtop-track" cx="24" cy="24" r="21"/>' +
    '<circle class="tt-backtop-prog" cx="24" cy="24" r="21"/></svg>' +
    '<svg class="tt-backtop-arrow" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 19V6M6.5 11.5 12 6l5.5 5.5"/></svg>'
  b.addEventListener('click', function () {
    window.scrollTo({ top: 0, behavior: isReduced() ? 'auto' : 'smooth' })
  })
  document.body.appendChild(b)
  backBtn = b
  backProg = b.querySelector('.tt-backtop-prog')
  backLen = 2 * Math.PI * 21
  backProg.style.strokeDasharray = backLen.toFixed(1)
  backProg.style.strokeDashoffset = backLen.toFixed(1)
}
function updateBackTop() {
  if (!backBtn) return
  const isDoc = !document.querySelector('.VPHome') && !!document.querySelector('.vp-doc h2')
  const max = Math.max(1, document.documentElement.scrollHeight - window.innerHeight)
  const p = clamp(window.scrollY / max, 0, 1)
  backBtn.classList.toggle('is-shown', isDoc && window.scrollY > 220)
  if (backProg) backProg.style.strokeDashoffset = (backLen * (1 - p)).toFixed(1)
}

// ───────────────────────── 8. Docs init / page sync ─────────────────────────
function initDocsNow() {
  if (typeof document !== 'undefined' && document.readyState !== 'complete') { afterReady(initDocsNow); return }
  if (document.querySelector('.VPHome')) return
  const doc = document.querySelector('.vp-doc')
  if (!doc) return
  ensureBeam(doc)
  setupReveal()
  ensureBackTop()
  updateBeam()
  updateBackTop()
}

let scrollRaf = 0
function onScrollTick() {
  if (scrollRaf) return
  scrollRaf = requestAnimationFrame(function () {
    scrollRaf = 0
    updateBeam()
    updateBackTop()
  })
}

function onResize() {
  if (sparkCanvas) resizeSpark()
  if (dotCanvas) resizeDotGrid()
  if (hs) measureHeroSparkles()
  onScrollTick()
}

function initFx() {
  if (inited) return
  inited = true
  window.addEventListener('pointerdown', onSparkClick, true)
  window.addEventListener('pointermove', onSpecularMove, { passive: true })
  window.addEventListener('pointermove', onDotMove, { passive: true })
  window.addEventListener('pointerdown', onDotDown, { passive: true })
  document.documentElement.addEventListener('pointerleave', onDotLeave, { passive: true })
  window.addEventListener('scroll', onScrollTick, { passive: true })
  window.addEventListener('resize', onResize, { passive: true })
  document.addEventListener('visibilitychange', function () {})
  setupSpark()
}

export function refreshFx(isHomeArg) {
  if (typeof window === 'undefined') return
  if (!inited) initFx()
  const home = typeof isHomeArg === 'boolean' ? isHomeArg : !!document.querySelector('.VPHome')

  if (home) {
    // 首页：隐藏点阵背景，启动 Sparkles
    if (dotCanvas) {
      dotActive = false
      dotCanvas.classList.remove('is-on')
      dotWaves = []
      dotPointer.active = false
      if (dotCtx) dotCtx.clearRect(0, 0, dotW, dotH)
    }
    if (backBtn) backBtn.classList.remove('is-shown')
    if (revealIO) { revealIO.disconnect(); revealIO = null }
    revealDoc = null
    startHeroSparkles()
  } else {
    stopHeroSparkles()
    setupDotGrid()
    dotCanvas.classList.add('is-on')
    dotActive = true
    resizeDotGrid()
    initDocsNow()
    requestAnimationFrame(initDocsNow)
    setTimeout(initDocsNow, 120)
    setTimeout(initDocsNow, 450)
  }
  updateBackTop()
  updateBeam()
}

export function initFxOnce() {
  if (typeof window === 'undefined') return
  if (inited) return
  initFx()
}
