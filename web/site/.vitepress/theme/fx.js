// 站点动效：全部原生实现（无新增依赖）。
// 参考 / 移植自以下开源素材（MIT）：
//   React Bits — Glare Hover / Shiny Text / Scroll Reveal / Click Spark / Dot Grid / Count Up / Magnet
//     https://www.reactbits.dev/animations/glare-hover
//     https://www.reactbits.dev/text-animations/shiny-text
//     https://www.reactbits.dev/text-animations/scroll-reveal
//     https://www.reactbits.dev/animations/click-spark
//     https://www.reactbits.dev/backgrounds/dot-grid
//     https://www.reactbits.dev/text-animations/count-up
//   Aceternity UI — Tracing Beam / Sparkles / Card Spotlight / Magnetic Button
//     https://ui.aceternity.com/components/tracing-beam
//     https://ui.aceternity.com/components/sparkles
//     https://ui.aceternity.com/components/card-spotlight
//     https://ui.aceternity.com/components/magnetic-button
//   Uiverse — Back to top (https://uiverse.io/vinodjangid07/afraid-falcon-17)

import { refreshDeck } from './deck.js'

const clamp = (v, a, b) => Math.max(a, Math.min(b, v))
const isReduced = () => typeof window !== 'undefined' && window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches
const finePointer = () => typeof window !== 'undefined' && window.matchMedia && window.matchMedia('(pointer: fine)').matches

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
  if (sparkCanvas || typeof document === 'undefined') return
  sparkCanvas = document.createElement('canvas')
  sparkCanvas.id = 'tt-click-sparks'
  sparkCanvas.setAttribute('aria-hidden', 'true')
  document.body.appendChild(sparkCanvas)
  sparkCtx = sparkCanvas.getContext('2d')
  resizeSpark()
}
// 纸面用墨色火花，暗底与深色仪表内部保持白色火花。
function sparkOnPaper(target) {
  if (!target || !target.closest) return false
  const darkHost = '.tt-shot,.tt-card-icon,.tt-download-card,.tt-deck-footer,.tt-kicker,.tt-show-tab.is-active,.tt-dl-btn,.VPNavBar,.VPFooter,.tt-src-ledger,.tt-src-license,.tt-src-fact,.tt-src-codecap,.tt-map-ui,.tt-src-codecap + div[class*="language-"],.vp-doc._source h1,.tt-src-browser,.tt-veil'
  if (target.closest(darkHost)) return false
  if (target.closest('.tt-deck-rail,.tt-backtop')) return /tt-(source|guide|changelog)-mode/.test(document.documentElement.className) || !!document.querySelector('.tt-panel.is-active.tt-paper')
  if (target.closest('.tt-paper')) return true
  return /tt-(source|guide|changelog)-mode/.test(document.documentElement.className)
}
function onSparkClick(e) {
  if (e.button !== 0 || isReduced()) return
  if (!sparkCanvas) setupSpark()
  const x = e.clientX, y = e.clientY
  const ink = sparkOnPaper(e.target)
  const n = 11
  for (let i = 0; i < n; i++) {
    const a = (Math.PI * 2 * i) / n + (Math.random() - 0.5) * 0.55
    const sp = 120 + Math.random() * 190
    sparks.push({ x, y, vx: Math.cos(a) * sp, vy: Math.sin(a) * sp, age: 0, life: 0.36 + Math.random() * 0.2, w: 0.8 + Math.random() * 0.9, ink: ink })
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
    sparkCtx.strokeStyle = (p.ink ? 'rgba(8,9,12,' : 'rgba(255,255,255,') + (0.9 * k).toFixed(3) + ')'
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

// ───────────────────────── 2. Pointer features: spotlight + magnetic ─────────────────────────
let magEl = null
let tiltEl = null
function onPointerFeatures(e) {
  const t = e.target
  if (!t || !t.closest) return
  const fine = finePointer() && e.pointerType !== 'touch' && !isReduced()

  // spotlight variables（按钮 / 卡片 / 下载卡 / 下载按钮）
  const spot = t.closest('.VPHome .VPHero .actions .VPButton, .tt-card, .tt-dl-btn, .tt-download-card')
  if (spot) {
    const r = spot.getBoundingClientRect()
    if (r.width && r.height) {
      spot.style.setProperty('--mx', (((e.clientX - r.left) / r.width) * 100).toFixed(1) + '%')
      spot.style.setProperty('--my', (((e.clientY - r.top) / r.height) * 100).toFixed(1) + '%')
    }
  }

  // magnetic buttons
  const mb = fine ? t.closest('.VPHome .VPHero .actions .VPButton, .tt-dl-btn') : null
  if (mb !== magEl) {
    if (magEl) magEl.style.translate = ''
    magEl = mb
  }
  if (mb) {
    const r = mb.getBoundingClientRect()
    const dx = e.clientX - (r.left + r.width / 2)
    const dy = e.clientY - (r.top + r.height / 2)
    mb.style.translate = clamp(dx * 0.14, -5, 5).toFixed(1) + 'px ' + clamp(dy * 0.28, -4.5, 4.5).toFixed(1) + 'px'
  }

  // Tilted Card：功能卡随光标做小幅 3D 倾斜（同时驱动 ::before 聚光位置）
  const card = fine ? t.closest('.tt-bento .tt-card') : null
  if (card !== tiltEl) {
    if (tiltEl) { tiltEl.classList.remove('is-tilting'); tiltEl.style.removeProperty('--tt-rx'); tiltEl.style.removeProperty('--tt-ry') }
    tiltEl = card
  }
  if (card) {
    const cr = card.getBoundingClientRect()
    if (cr.width && cr.height) {
      const nx = (e.clientX - cr.left) / cr.width - 0.5
      const ny = (e.clientY - cr.top) / cr.height - 0.5
      card.style.setProperty('--tt-rx', (-ny * 11).toFixed(2) + 'deg')
      card.style.setProperty('--tt-ry', (nx * 15).toFixed(2) + 'deg')
      card.classList.add('is-tilting')
    }
  }

  onDotMove(e)
}
function onPointerOut(e) {
  if (!magEl) return
  if (!e.relatedTarget || !magEl.contains(e.relatedTarget)) {
    magEl.style.translate = ''
    magEl = null
  }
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
  const dotRgb = /tt-(source|guide|changelog)-mode/.test(document.documentElement.className) ? '8,9,12' : '255,255,255'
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
        dotCtx.fillStyle = 'rgba(' + dotRgb + ',' + Math.min(0.85, boost * 0.78).toFixed(3) + ')'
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

// ───────────────────────── 4. Hero Sparkles（桌面首页） ─────────────────────────
let hs = null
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
  if (window.matchMedia('(max-width: 768px)').matches) { stopHeroSparkles(); return }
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
  hs = { main: main, canvas: canvas, ctx: ctx, parts: parts, raf: 0, w: 0, h: 0, dpr: 1, ro: null }
  measureHeroSparkles()
  if ('ResizeObserver' in window) {
    hs.ro = new ResizeObserver(function () { measureHeroSparkles() })
    hs.ro.observe(main)
  }
  let t0 = performance.now()
  function loop(now) {
    if (!hs) return
    if (!document.hidden && hs.main.getBoundingClientRect().bottom > -40) drawHeroSparkles((now - t0) / 1000)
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

// ───────────────────────── 6. Docs: Heading Scroll Reveal + 时间线乱码 ─────────────────────────
let revealIO = null
let revealDoc = null

function scrambleHeading(el) {
  if (!el || el.dataset.ttScramble) return
  el.dataset.ttScramble = '1'
  let node = null
  for (const n of el.childNodes) { if (n.nodeType === 3 && n.textContent.trim()) { node = n; break } }
  if (!node) return
  const orig = node.textContent
  const glyphs = '0123456789.#%&/*+'
  const t0 = performance.now(), dur = 520
  function step(now) {
    const k = Math.min(1, (now - t0) / dur)
    if (k >= 1) { node.textContent = orig; return }
    let out = ''
    for (let i = 0; i < orig.length; i++) {
      const ch = orig[i]
      if (ch === ' ' || ch === '.' || (i === 0 && ch === 'v')) out += ch
      else out += Math.random() < k ? ch : glyphs[Math.floor(Math.random() * glyphs.length)]
    }
    node.textContent = out
    requestAnimationFrame(step)
  }
  requestAnimationFrame(step)
}

function setupReveal() {
  const doc = document.querySelector('.vp-doc')
  if (!doc || doc === revealDoc) return
  if (revealIO) { revealIO.disconnect(); revealIO = null }
  revealDoc = doc
  if (isReduced()) return
  if (doc.classList.contains('_faq')) return // FAQ 用折叠，不做模糊显现
  const isChangelog = doc.classList.contains('_changelog')
  const hs2 = Array.prototype.slice.call(doc.querySelectorAll('h2'))
  if (!hs2.length) return
  const reveal = function (h) {
    h.classList.add('tt-in')
    if (isChangelog) scrambleHeading(h)
  }
  revealIO = new IntersectionObserver(function (entries) {
    for (let i = 0; i < entries.length; i++) {
      const en = entries[i]
      if (en.isIntersecting || en.boundingClientRect.top < 0) {
        reveal(en.target)
        revealIO.unobserve(en.target)
      }
    }
  }, { threshold: 0.01, rootMargin: '0px 0px -5% 0px' })
  const vh = window.innerHeight
  for (let i = 0; i < hs2.length; i++) {
    const h = hs2[i]
    if (h.classList.contains('tt-in')) continue
    h.classList.add('tt-rv')
    if (h.getBoundingClientRect().top < vh * 0.96) reveal(h)
    else revealIO.observe(h)
  }
}

// ───────────────────────── 7. Docs: Back to top + 顶部进度条 ─────────────────────────
let backBtn = null, backProg = null, backLen = 0
let progEl = null

function ensureBackTop() {
  if (backBtn || typeof document === 'undefined') return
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
function ensureProgress() {
  if (progEl || typeof document === 'undefined') return
  progEl = document.createElement('div')
  progEl.id = 'tt-progress'
  progEl.setAttribute('aria-hidden', 'true')
  document.body.appendChild(progEl)
}
function updateBackTop() {
  if (!backBtn) return
  const isDoc = !document.querySelector('.VPHome') && !!document.querySelector('.vp-doc h2') && !document.querySelector('.tt-404')
  const max = Math.max(1, document.documentElement.scrollHeight - window.innerHeight)
  const p = clamp(window.scrollY / max, 0, 1)
  backBtn.classList.toggle('is-shown', isDoc && window.scrollY > 220)
  if (backProg) backProg.style.strokeDashoffset = (backLen * (1 - p)).toFixed(1)
  if (progEl) {
    progEl.classList.toggle('is-on', isDoc && window.scrollY > 40)
    if (isDoc) progEl.style.transform = 'scaleX(' + p.toFixed(4) + ')'
  }
}

// ───────────────────────── 8. FAQ 手风琴 ─────────────────────────
function setupFaq(doc) {
  if (!doc || doc.dataset.ttFaq) return
  doc.dataset.ttFaq = '1'
  const h2s = Array.prototype.slice.call(doc.querySelectorAll('h2')).filter(function (h) { return !h.closest('.tt-faq-panel') })
  h2s.forEach(function (h, idx) {
    h.classList.add('tt-faq-q')
    h.setAttribute('role', 'button')
    h.setAttribute('tabindex', '0')
    h.setAttribute('aria-expanded', 'false')
    const panel = document.createElement('div')
    panel.className = 'tt-faq-panel'
    const inner = document.createElement('div')
    inner.className = 'tt-faq-inner'
    panel.appendChild(inner)
    let n = h.nextSibling
    while (n && !(n.nodeType === 1 && n.tagName === 'H2')) {
      const next = n.nextSibling
      inner.appendChild(n)
      n = next
    }
    h.parentNode.insertBefore(panel, h.nextSibling)
    const card = document.createElement('div')
    card.className = 'tt-faq-card'
    h.parentNode.insertBefore(card, h)
    card.appendChild(h)
    card.appendChild(panel)
    const toggle = function () {
      const open = !h.classList.contains('is-open')
      h.classList.toggle('is-open', open)
      h.setAttribute('aria-expanded', open ? 'true' : 'false')
    }
    h.addEventListener('click', function (e) { if (e.target && e.target.closest && e.target.closest('.header-anchor')) return; toggle() })
    h.addEventListener('keydown', function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggle() } })
    if (idx === 0) { h.classList.add('is-open'); h.setAttribute('aria-expanded', 'true') }
  })
}

// ───────────────────────── 9. 首页第二屏：滚动显现 + 数字滚动 ─────────────────────────
let homeIO = null, countIO = null

function setupHomeFx() {
  if (typeof document === 'undefined') return
  const root = document.querySelector('.tt-home-content')
  if (!root) return
  const reduced = isReduced()

  // 滚动显现
  if (homeIO) { homeIO.disconnect(); homeIO = null }
  const els = Array.prototype.slice.call(root.querySelectorAll('.tt-rv-auto'))
  if (!reduced && els.length) {
    els.forEach(function (el) { if (!el.classList.contains('tt-rv')) el.classList.add('tt-rv') })
    homeIO = new IntersectionObserver(function (entries) {
      for (let i = 0; i < entries.length; i++) {
        const en = entries[i]
        if (en.isIntersecting || en.boundingClientRect.top < 0) {
          en.target.classList.add('tt-in')
          homeIO.unobserve(en.target)
        }
      }
    // 顶部留超大扩展区：从页面顶部/锚点直接跳到下方时，越过视口的内容仍会触发浮现，不会永久停在 opacity:0
    }, { threshold: 0.05, rootMargin: '100000px 0px -6% 0px' })
    const vh = window.innerHeight
    els.forEach(function (el) {
      if (el.classList.contains('tt-in')) return
      if (el.getBoundingClientRect().top < vh * 0.94) el.classList.add('tt-in')
      else homeIO.observe(el)
    })
  }

  // 数字滚动
  const nums = Array.prototype.slice.call(root.querySelectorAll('.tt-num[data-count]')).filter(function (n) { return !n.dataset.ttCounting })
  if (!nums.length) return
  if (reduced) { nums.forEach(function (n) { n.dataset.ttCounting = '1'; n.textContent = n.dataset.count }); return }
  nums.forEach(function (n) { n.dataset.ttCounting = '1' })
  if (countIO) countIO.disconnect()
  countIO = new IntersectionObserver(function (entries) {
    for (let i = 0; i < entries.length; i++) {
      const en = entries[i]
      if (!en.isIntersecting) continue
      countIO.unobserve(en.target)
      runCount(en.target)
    }
  }, { threshold: 0.35 })
  nums.forEach(function (n) { n.textContent = '0'; countIO.observe(n) })
}
function runCount(el) {
  const target = parseFloat(el.dataset.count) || 0
  // 擒纵节奏：两拍（2 × 750ms），每拍 6 个卡位，共 12 个离散档位，最后卡到精确值
  const dur = 1500
  const detents = 12
  const t0 = performance.now()
  function step(now) {
    const k = Math.min(1, (now - t0) / dur)
    const eased = 1 - Math.pow(1 - k, 3)
    const stepped = k < 1 ? Math.floor(eased * detents) / detents : 1
    el.textContent = String(Math.round(target * stepped))
    if (k < 1) requestAnimationFrame(step)
    else el.textContent = String(target)
  }
  requestAnimationFrame(step)
}
function scheduleHomeFx() {
  setupHomeFx()
  requestAnimationFrame(setupHomeFx)
  setTimeout(setupHomeFx, 180)
  setTimeout(setupHomeFx, 500)
}
function stopHomeFx() {
  if (homeIO) { homeIO.disconnect(); homeIO = null }
  if (countIO) { countIO.disconnect(); countIO = null }
}

// ───────────────────────── 首屏下滑引导 ─────────────────────────
// 访客不知道下面还有内容：在首屏按钮下方放一个带滚动动画的提示，点击平滑滚到功能区。
function ensureScrollCue() {
  if (typeof document === 'undefined') return
  const main = document.querySelector('.VPHome .VPHero .main')
  if (!main || main.querySelector('.tt-scroll-cue')) return
  const a = document.createElement('a')
  a.className = 'tt-scroll-cue'
  a.href = '#features'
  a.setAttribute('aria-label', '向下滚动，查看功能与实机截图')
  a.innerHTML = '<span class="tt-scroll-cue-icon" aria-hidden="true"></span><span class="tt-scroll-cue-copy"><b>向下滚动</b><em>看看 9 个页面与实机截图</em></span><svg class="tt-scroll-cue-arrow" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v15m0 0 5.5-5.5M12 19l-5.5-5.5"/></svg>'
  a.addEventListener('click', function (e) {
    const target = document.getElementById('features')
    if (!target) return
    e.preventDefault()
    target.scrollIntoView({ behavior: isReduced() ? 'auto' : 'smooth', block: 'start' })
  })
  main.appendChild(a)
}

// 首屏底部的巨型描边字带：给点云 + 文案增加一层缓慢横移的尺度对比
function ensureHeroGhost() {
  const hero = document.querySelector('.VPHome .VPHero')
  if (!hero || hero.querySelector('.tt-hero-ghost')) return
  const g = document.createElement('div')
  g.className = 'tt-hero-ghost'
  g.setAttribute('aria-hidden', 'true')
  g.innerHTML = '<div class="tt-hero-ghost-track"><span>TIME TRACKER — TIME TRACKER — TIME TRACKER — </span><span>TIME TRACKER — TIME TRACKER — TIME TRACKER — </span></div>'
  hero.insertBefore(g, hero.firstChild)
}

// 机械计时仪器：点云背后的刻度盘 / 十字分划 / 游标读数（纯装饰 SVG，不拦截指针）
function ensureInstrumentDial() {
  if (typeof document === 'undefined' || document.querySelector('.tt-dial-frame')) return
  if (!document.querySelector('.VPHome')) return
  let ticks = ''
  for (let i = 0; i < 120; i++) {
    const a = (i / 120) * Math.PI * 2 - Math.PI / 2
    const major = i % 10 === 0
    const mid = i % 5 === 0
    const r1 = major ? 352 : (mid ? 382 : 398)
    const r2 = 424
    const x1 = (500 + Math.cos(a) * r1).toFixed(1), y1 = (500 + Math.sin(a) * r1).toFixed(1)
    const x2 = (500 + Math.cos(a) * r2).toFixed(1), y2 = (500 + Math.sin(a) * r2).toFixed(1)
    ticks += '<line x1="' + x1 + '" y1="' + y1 + '" x2="' + x2 + '" y2="' + y2 + '" stroke-opacity="' + (major ? '0.9' : mid ? '0.5' : '0.22') + '" stroke-width="' + (major ? 2 : mid ? 1.2 : 0.8) + '"/>'
  }
  const svg = '<svg class="tt-dial-svg" viewBox="0 0 1000 1000" preserveAspectRatio="xMidYMid meet" aria-hidden="true"><g fill="none" stroke="#fff"><circle cx="500" cy="500" r="428" stroke-opacity=".22" stroke-width="1"/><circle cx="500" cy="500" r="334" stroke-opacity=".12" stroke-width="1" stroke-dasharray="2 9"/><circle cx="500" cy="500" r="300" stroke-opacity=".09" stroke-width="1"/><line x1="66" y1="500" x2="934" y2="500" stroke-opacity=".08" stroke-dasharray="1 9"/><line x1="500" y1="66" x2="500" y2="934" stroke-opacity=".08" stroke-dasharray="1 9"/><g stroke="#fff">' + ticks + '</g><g fill="#fff" fill-opacity=".46" font-family="Space Grotesk, Inter, sans-serif" font-size="21" font-weight="500" text-anchor="middle"><text x="500" y="199">00</text><text x="810" y="508">15</text><text x="500" y="817">30</text><text x="190" y="508">45</text></g></g></svg>'
  const f = document.createElement('div')
  f.className = 'tt-dial-frame'
  f.setAttribute('aria-hidden', 'true')
  f.innerHTML = '<div class="tt-dial-sweep"></div>' + svg + '<span class="tt-dial-readout tt-dial-tl">TT—03 / CHRONOGRAPH</span><span class="tt-dial-readout tt-dial-tr">REF. 3.0.1 — LOCAL ONLY</span><span class="tt-dial-readout tt-dial-bl">WINDOWS 10/11 · 64-BIT</span><span class="tt-dial-readout tt-dial-br">± 0.1 s / 60 Hz · 9 PAGES</span><div class="tt-beat-meter" aria-hidden="true"><span>ESC</span><i></i><i></i><i></i><i></i><i></i><i></i><span>06 Hz</span></div>'
  document.body.appendChild(f)
}
function removeInstrumentDial() {
  const f = document.querySelector('.tt-dial-frame')
  if (f && f.parentNode) f.parentNode.removeChild(f)
}

// ───────────────────────── 11. 路由切换幕布（整屏标题卡 + 向上揭开） ─────────────────────────
let veil = null, veilTimer = 0, veilShownAt = 0
function veilInfo(to) {
  const raw = String(to || '').split('#')[0].split('?')[0]
  const p = raw.endsWith('.html') ? raw.slice(0, -5) : raw
  const segs = p.split('/').filter(Boolean)
  const last = segs.length ? segs[segs.length - 1] : ''
  if (last === 'guide') return { no: '01', label: 'GUIDE', title: '使用指南' }
  if (last === 'faq') return { no: '02', label: 'FAQ', title: '常见问题' }
  if (last === 'changelog') return { no: '03', label: 'CHANGELOG', title: '更新日志' }
  if (last === 'source') return { no: '04', label: 'SOURCE', title: '源代码' }
  return { no: '00', label: 'HOME', title: 'Time Tracker' }
}
function ensureVeil() {
  if (veil || typeof document === 'undefined') return
  veil = document.createElement('div')
  veil.id = 'tt-veil'
  veil.setAttribute('aria-hidden', 'true')
  veil.innerHTML = '<div class="tt-veil-bg" aria-hidden="true"><span>TIME TRACKER&nbsp;·&nbsp;TIME TRACKER&nbsp;·&nbsp;TIME TRACKER&nbsp;·&nbsp;TIME TRACKER&nbsp;·&nbsp;</span><span>TIME TRACKER&nbsp;·&nbsp;TIME TRACKER&nbsp;·&nbsp;TIME TRACKER&nbsp;·&nbsp;TIME TRACKER&nbsp;·&nbsp;</span></div><div class="tt-veil-inner"><div class="tt-veil-meta"><span class="tt-veil-no">00</span><span class="tt-veil-meta-line"></span><span class="tt-veil-label">HOME</span></div><div class="tt-veil-title">Time Tracker</div><div class="tt-veil-rule"><i></i></div></div>'
  document.body.appendChild(veil)
}
// 切换页面瞬间直接用整屏字幕盖住（不做半透明淡入淡出，所以不会闪）；新页面就绪后整幅向上揭开。
export function veilCover(to) {
  ensureVeil()
  if (!veil || isReduced()) return
  clearTimeout(veilTimer)
  const info = veilInfo(to)
  const no = veil.querySelector('.tt-veil-no'), label = veil.querySelector('.tt-veil-label'), title = veil.querySelector('.tt-veil-title')
  if (no) no.textContent = info.no
  if (label) label.textContent = info.label
  if (title) title.textContent = info.title
  veilShownAt = performance.now()
  veil.style.transition = 'none'
  veil.classList.remove('is-reveal')
  veil.classList.add('is-cover')
  void veil.offsetWidth
  veil.style.transition = ''
}
export function veilCancel() {
  clearTimeout(veilTimer)
  if (!veil) return
  veil.style.transition = 'none'
  veil.classList.remove('is-cover', 'is-reveal')
  void veil.offsetWidth
  veil.style.transition = ''
}
export function veilReveal() {
  if (!veil || isReduced() || !veil.classList.contains('is-cover')) return
  clearTimeout(veilTimer)
  const wait = Math.max(80, 250 - (performance.now() - veilShownAt))
  veilTimer = setTimeout(function () {
    if (!veil) return
    veil.classList.remove('is-cover')
    veil.classList.add('is-reveal')
    veilTimer = setTimeout(function () {
      if (!veil) return
      veil.style.transition = 'none'
      veil.classList.remove('is-cover', 'is-reveal')
      void veil.offsetWidth
      veil.style.transition = ''
    }, 680)
  }, wait)
}

// ───────────────────────── 12. 404 粒子 ─────────────────────────
let p404 = null
function build404() {
  if (typeof document === 'undefined') return false
  if (document.querySelector('.tt-404')) return true
  const host = document.querySelector('.VPPage') || document.querySelector('.VPContent')
  if (!host) return false
  host.innerHTML = '<div class="tt-404"><canvas id="tt-404-canvas" aria-hidden="true"></canvas><p class="tt-kicker">404 · LOST SIGNAL</p><h1>这一页走丢了</h1><p>它可能已经搬到别的版本，或者链接打错了一个字。<br>点一下下面的粒子，让它们重新聚成 404。</p><div class="tt-404-actions"><a class="tt-dl-btn" href="./">回到首页</a><a class="tt-dl-alt" href="guide.html">看看使用指南</a></div></div>'
  return true
}
function start404() {
  if (p404 || typeof document === 'undefined') return
  const root = document.querySelector('.tt-404')
  const canvas = document.getElementById('tt-404-canvas')
  if (!root || !canvas) return
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const state = { root: root, canvas: canvas, ctx: ctx, w: 0, h: 0, dpr: 1, parts: [], pointer: { x: -9999, y: -9999 }, reduced: isReduced(), raf: 0 }
  p404 = state
  const seed = function () {
    const oc = document.createElement('canvas')
    oc.width = state.w; oc.height = state.h
    const octx = oc.getContext('2d')
    octx.fillStyle = '#fff'; octx.textAlign = 'center'; octx.textBaseline = 'middle'
    const fs = Math.min(state.w * 0.36, state.h * 0.66, 320)
    octx.font = '700 ' + fs + 'px "Space Grotesk", Inter, sans-serif'
    octx.fillText('404', state.w / 2, state.h / 2)
    const data = octx.getImageData(0, 0, state.w, state.h).data
    const pts = []
    const step = Math.max(4, Math.round(fs / 38))
    for (let y = 0; y < state.h; y += step) for (let x = 0; x < state.w; x += step) if (data[(y * state.w + x) * 4 + 3] > 128) pts.push({ x: x, y: y })
    for (let i = pts.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); const tmp = pts[i]; pts[i] = pts[j]; pts[j] = tmp }
    const cap = Math.min(pts.length, 950)
    state.parts = pts.slice(0, cap).map(function (p) {
      return { hx: p.x, hy: p.y, x: p.x + (Math.random() - 0.5) * state.w * 0.9, y: p.y + (Math.random() - 0.5) * state.h * 0.9, vx: 0, vy: 0 }
    })
  }
  const resize = function () {
    const r = root.getBoundingClientRect()
    state.dpr = Math.min(window.devicePixelRatio || 1, 2)
    state.w = Math.max(240, Math.round(r.width)); state.h = Math.max(260, Math.round(r.height))
    canvas.width = Math.floor(state.w * state.dpr); canvas.height = Math.floor(state.h * state.dpr)
    canvas.style.width = state.w + 'px'; canvas.style.height = state.h + 'px'
    ctx.setTransform(state.dpr, 0, 0, state.dpr, 0, 0)
    seed()
  }
  state.onResize = resize
  state.onMove = function (e) { const r = root.getBoundingClientRect(); state.pointer.x = e.clientX - r.left; state.pointer.y = e.clientY - r.top }
  state.onLeave = function () { state.pointer.x = -9999; state.pointer.y = -9999 }
  state.onDown = function (e) {
    if (state.reduced) return
    const r = root.getBoundingClientRect()
    const cx = e.clientX - r.left, cy = e.clientY - r.top
    for (const p of state.parts) {
      const dx = p.x - cx, dy = p.y - cy
      const d = Math.sqrt(dx * dx + dy * dy) + 10
      const f = 900 / (d + 70)
      p.vx += (dx / d) * f * 20; p.vy += (dy / d) * f * 20
    }
  }
  resize()
  window.addEventListener('resize', state.onResize, { passive: true })
  root.addEventListener('pointermove', state.onMove, { passive: true })
  root.addEventListener('pointerleave', state.onLeave, { passive: true })
  root.addEventListener('pointerdown', state.onDown, { passive: true })
  let last = performance.now()
  const loop = function (now) {
    if (!p404) return
    state.raf = requestAnimationFrame(loop)
    if (document.hidden) { last = now; return }
    const dt = Math.min(0.04, (now - last) / 1000 || 0.016); last = now
    ctx.clearRect(0, 0, state.w, state.h)
    for (let i = 0; i < state.parts.length; i++) {
      const p = state.parts[i]
      if (!state.reduced) {
        p.vx += (p.hx - p.x) * 14 * dt
        p.vy += (p.hy - p.y) * 14 * dt
        const px = p.x - state.pointer.x, py = p.y - state.pointer.y
        const pd2 = px * px + py * py
        if (pd2 < 6400 && pd2 > 0.01) {
          const pd = Math.sqrt(pd2)
          const f = (1 - pd / 80) * 1400 * dt
          p.vx += (px / pd) * f; p.vy += (py / pd) * f
        }
        p.vx *= Math.exp(-3.4 * dt); p.vy *= Math.exp(-3.4 * dt)
        p.x += p.vx * dt; p.y += p.vy * dt
      } else { p.x = p.hx; p.y = p.hy }
      ctx.fillStyle = 'rgba(255,255,255,0.72)'
      ctx.fillRect(p.x - 1.1, p.y - 1.1, 2.2, 2.2)
    }
  }
  state.raf = requestAnimationFrame(loop)
}
function stop404() {
  if (!p404) return
  const s = p404
  p404 = null
  cancelAnimationFrame(s.raf)
  window.removeEventListener('resize', s.onResize)
  if (s.root) {
    s.root.removeEventListener('pointermove', s.onMove)
    s.root.removeEventListener('pointerleave', s.onLeave)
    s.root.removeEventListener('pointerdown', s.onDown)
  }
}

// ───────────────────────── 13. Footer live bar ─────────────────────────
let livebar = null, liveTimer = 0
function updateLiveClock() {
  const el = document.querySelector('.tt-live-clock')
  if (!el) return
  const d = new Date()
  const p = function (n) { return String(n).padStart(2, '0') }
  el.textContent = p(d.getHours()) + ':' + p(d.getMinutes()) + ':' + p(d.getSeconds())
}
function ensureLivebar() {
  if (typeof document === 'undefined') return
  const c = document.querySelector('.VPFooter .container')
  if (!c) return
  if (!document.body.contains(livebar)) {
    livebar = document.createElement('p')
    livebar.className = 'tt-livebar'
    livebar.innerHTML = '<span>Time Tracker <b>v4.0</b></span><span>本地时间 <b class="tt-live-clock">--:--:--</b></span><span>纯本地 · 不联网</span>'
    c.appendChild(livebar)
  }
  updateLiveClock()
  if (!liveTimer) liveTimer = setInterval(updateLiveClock, 1000)
}

// ───────────────────────── 14. 首屏视觉：桌面 Sparkles / 移动端点阵时钟 ─────────────────────────
function syncHomeVisuals() {
  if (typeof document === 'undefined') return
  const home = !!document.querySelector('.VPHome') && !document.querySelector('.tt-404')
  if (!home) { stopHeroSparkles(); return }
  // 移动端与桌面共用 Three.js 点云（hero/index.js），这里只管理桌面星点装饰
  startHeroSparkles()
}

// ───────────────────────── 15. 滚动 / 缩放 ─────────────────────────
let scrollRaf = 0
function onScrollTick() {
  if (scrollRaf) return
  scrollRaf = requestAnimationFrame(function () {
    scrollRaf = 0
    updateBeam()
    updateBackTop()
  })
}
function onResizeFx() {
  if (sparkCanvas) resizeSpark()
  if (dotCanvas) resizeDotGrid()
  if (hs) measureHeroSparkles()
  syncHomeVisuals()
  scheduleHomeFx()
  onScrollTick()
}

// ───────────────────────── 16. 全局初始化 / 页面同步 ─────────────────────────
function onDocClick(e) {
  const c = e.target && e.target.closest ? e.target.closest('.tt-copy') : null
  if (!c) return
  const text = c.getAttribute('data-copy') || ''
  const done = function () {
    c.classList.add('is-copied')
    const old = c.textContent
    c.textContent = '已复制'
    clearTimeout(c._ttCopy)
    c._ttCopy = setTimeout(function () { c.classList.remove('is-copied'); c.textContent = old }, 1600)
  }
  const fallback = function () {
    const ta = document.createElement('textarea')
    ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0'
    document.body.appendChild(ta); ta.select()
    try { document.execCommand('copy') } catch (err) {}
    ta.remove(); done()
  }
  if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done).catch(fallback)
  else fallback()
}

function initFx() {
  if (inited || typeof window === 'undefined') return
  inited = true
  window.addEventListener('pointerdown', onSparkClick, true)
  window.addEventListener('pointermove', onPointerFeatures, { passive: true })
  window.addEventListener('pointerout', onPointerOut, true)
  window.addEventListener('pointerdown', onDotDown, { passive: true })
  document.documentElement.addEventListener('pointerleave', onDotLeave, { passive: true })
  document.addEventListener('click', onDocClick)
  window.addEventListener('scroll', onScrollTick, { passive: true })
  window.addEventListener('resize', onResizeFx, { passive: true })
  setupSpark()
  ensureVeil()
  ensureProgress()
  ensureBackTop()
}

function initDocsNow() {
  if (typeof document !== 'undefined' && document.readyState !== 'complete') { afterReady(initDocsNow); return }
  if (document.querySelector('.VPHome') || document.querySelector('.tt-404')) return
  const doc = document.querySelector('.vp-doc')
  if (!doc) return
  ensureBeam(doc)
  setupReveal()
  if (doc.classList.contains('_faq')) setupFaq(doc)
  ensureBackTop()
  ensureLivebar()
  updateBeam()
  updateBackTop()
}

export function refreshFx(isHomeArg) {
  if (typeof window === 'undefined') return
  if (!inited) initFx()
  ensureVeil(); ensureProgress(); ensureBackTop(); ensureLivebar()

  let is404 = !!document.querySelector('.tt-404')
  const home = typeof isHomeArg === 'boolean' ? isHomeArg : !!document.querySelector('.VPHome')
  if (!is404 && !home && !document.querySelector('.vp-doc')) {
    // 404 路由：VitePress 的 404.md lean 水合会丢掉静态 HTML，这里自行补上内容
    setTimeout(function () {
      if (document.querySelector('.VPHome') || document.querySelector('.vp-doc') || document.querySelector('.tt-404')) return
      if (build404()) refreshFx(false)
    }, 100)
  }

  if (is404) {
    stopHeroSparkles(); stopHomeFx(); refreshDeck(false); removeInstrumentDial()
    if (dotCanvas) { dotActive = false; dotCanvas.classList.remove('is-on'); dotWaves = []; dotPointer.active = false; if (dotCtx) dotCtx.clearRect(0, 0, dotW, dotH) }
    if (backBtn) backBtn.classList.remove('is-shown')
    if (progEl) progEl.classList.remove('is-on')
    if (revealIO) { revealIO.disconnect(); revealIO = null }
    revealDoc = null
    start404()
    updateBackTop()
    return
  }
  stop404()

  if (home) {
    if (dotCanvas) {
      dotActive = false
      dotCanvas.classList.remove('is-on')
      dotWaves = []
      dotPointer.active = false
      if (dotCtx) dotCtx.clearRect(0, 0, dotW, dotH)
    }
    if (backBtn) backBtn.classList.remove('is-shown')
    if (progEl) progEl.classList.remove('is-on')
    if (revealIO) { revealIO.disconnect(); revealIO = null }
    revealDoc = null
    syncHomeVisuals()
    scheduleHomeFx()
    ensureScrollCue()
    ensureHeroGhost()
    ensureInstrumentDial()
    refreshDeck(true)
  } else {
    stopHeroSparkles()
    stopHomeFx()
    refreshDeck(false)
    removeInstrumentDial()
    setupDotGrid()
    dotCanvas.classList.add('is-on')
    dotActive = true
    resizeDotGrid()
    if (document.documentElement.classList.contains('tt-source-mode')) {
      import('./source-browser.js').then(function (mod) { document.querySelectorAll('.tt-src-browser').forEach(function (el) { mod.mountSourceBrowser(el) }) }).catch(function (e) { console.warn('[source] browser load failed', e) })
    }
    import('./motion-lab.js').then(function (m) { m.initMotionLab() }).catch(function () {})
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
