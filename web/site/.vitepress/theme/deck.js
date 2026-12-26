// 首页整屏分页 + 3D 截图展台 + 数字面板装饰
// 设计参考（仅借鉴交互概念，全部原生实现，无新增依赖）：
//   MotionSites.ai / Showreel.design — full-screen scroll storytelling
//   React Bits — Depth Carousel / Tilted Card / Magic Bento / Line Sidebar / Counter
//     https://www.reactbits.dev/components/depth-carousel
//     https://www.reactbits.dev/components/tilted-card
//     https://www.reactbits.dev/components/line-sidebar
//   Aceternity UI — Moving Border / Number Ticker / 3D Card Effect
//     https://ui.aceternity.com/components/moving-border
//   anime.js — split / scramble text;  https://animejs.com/documentation/text/splittext

const MQ_DECK = '(min-width: 1100px) and (min-height: 640px)'
const isReducedMotion = () => typeof window !== 'undefined' && window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches
const pad2 = (n) => String(n).padStart(2, '0')

let homeOn = false
let deckOn = false
let panels = []
let rail = null
let railButtons = []
let activePanel = -1
let scrollRaf = 0
let onScrollBound = null
let onResizeBound = null
let onMqBound = null
let wheelLocked = false
let wheelAccum = 0
let wheelUnlockAt = 0
let wheelUnlockTimer = 0
let wheelResetTimer = 0
let keyLocked = false
let keyUnlockTimer = 0
let needle = null
let sc = null

// ───────────────────────── 文字解码（anime.js / React Bits Decrypted Text 思路） ─────────────────────────
const GLYPHS = '01<>/\\#%&XZ░▒'
const decryptStore = new WeakMap()
function decryptText(el) {
  if (!el) return
  let st = decryptStore.get(el)
  if (!st) { st = { plain: el.textContent, raf: 0 }; decryptStore.set(el, st) }
  cancelAnimationFrame(st.raf)
  if (isReducedMotion()) { el.textContent = st.plain; return }
  const chars = Array.from(st.plain)
  const dur = Math.min(900, 260 + chars.length * 34)
  const t0 = performance.now()
  function tick(now) {
    const p = Math.min(1, (now - t0) / dur)
    const reveal = Math.floor(p * chars.length)
    let out = ''
    for (let i = 0; i < chars.length; i++) {
      if (i < reveal || !chars[i].trim()) out += chars[i]
      else out += GLYPHS[Math.floor(Math.random() * GLYPHS.length)]
    }
    el.textContent = out
    if (p < 1) st.raf = requestAnimationFrame(tick)
    else el.textContent = st.plain
  }
  st.raf = requestAnimationFrame(tick)
}

// ───────────────────────── 整屏分页（rail + 当前面板） ─────────────────────────
const PANEL_DEFS = [
  { sel: '.VPHero', label: '首屏' },
  { sel: '#features', label: '功能' },
  { sel: '#numbers', label: '数字' },
  { sel: '#screens', label: '截图' },
  { sel: '#download', label: '下载' },
]

function buildRail() {
  if (rail) return
  rail = document.createElement('nav')
  rail.className = 'tt-deck-rail'
  rail.setAttribute('aria-label', '整页导航')
  panels.forEach((p, i) => {
    const b = document.createElement('button')
    b.type = 'button'
    b.className = 'tt-deck-dot'
    b.dataset.deckIndex = String(i)
    b.setAttribute('aria-label', '跳到' + p.label)
    b.innerHTML = '<span class="tt-deck-dot-label">' + p.label + '</span><span class="tt-deck-dot-mark"></span><span class="tt-deck-dot-num">' + pad2(i + 1) + '</span>'
    b.addEventListener('click', () => goToPanel(i))
    rail.appendChild(b)
    railButtons.push(b)
  })
  document.body.appendChild(rail)
}

function setActivePanel(idx) {
  if (idx === activePanel) return
  const prev = activePanel
  activePanel = idx
  panels.forEach((p, i) => p.el.classList.toggle('is-active', i === idx))
  railButtons.forEach((b, i) => {
    b.classList.toggle('is-active', i === idx)
    if (i === idx) b.setAttribute('aria-current', 'step')
    else b.removeAttribute('aria-current')
  })
  document.documentElement.classList.toggle('tt-surface-light', !!(idx >= 0 && panels[idx] && panels[idx].el.classList.contains('tt-paper')))
  if (idx >= 0 && idx !== prev && panels[idx]) {
    panels[idx].el.querySelectorAll('.tt-kicker, .tt-h2').forEach(decryptText)
  }
}

function currentPanelIndex() {
  let best = 0
  let bd = Infinity
  panels.forEach((p, i) => {
    const d = Math.abs(p.el.getBoundingClientRect().top)
    if (d < bd) { bd = d; best = i }
  })
  return best
}

function goToPanel(i) {
  if (!deckOn || !panels.length) return
  const next = Math.max(0, Math.min(panels.length - 1, i))
  if (next === currentPanelIndex()) return
  panels[next].el.scrollIntoView({ behavior: isReducedMotion() ? 'auto' : 'smooth', block: 'start' })
}

// 一个滚轮手势只翻一屏：接管原生滚轮（mandatory snap 下小步滚轮容易被吸回原屏），
// 累积到阈值后平滑滚到相邻整屏；动画期间与触控板惯性尾巴全部吞掉，直到滚动停下。
function onDeckWheel(e) {
  if (!deckOn || e.ctrlKey) return
  if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return
  e.preventDefault()
  const now = performance.now()
  const dy = e.deltaMode === 1 ? e.deltaY * 40 : e.deltaMode === 2 ? e.deltaY * window.innerHeight : e.deltaY
  if (!dy) return
  clearTimeout(wheelResetTimer)
  if (wheelLocked) {
    clearTimeout(wheelUnlockTimer)
    const wait = Math.max(130, wheelUnlockAt - now + 110)
    wheelUnlockTimer = setTimeout(() => { wheelLocked = false; wheelAccum = 0 }, wait)
    return
  }
  wheelAccum += dy
  wheelResetTimer = setTimeout(() => { if (!wheelLocked) wheelAccum = 0 }, 150)
  if (Math.abs(wheelAccum) < 22) return
  const dir = wheelAccum > 0 ? 1 : -1
  wheelAccum = 0
  wheelLocked = true
  wheelUnlockAt = now + 880
  clearTimeout(wheelUnlockTimer)
  wheelUnlockTimer = setTimeout(() => { wheelLocked = false; wheelAccum = 0 }, 880)
  const cur = currentPanelIndex()
  const next = Math.max(0, Math.min(panels.length - 1, cur + dir))
  if (next !== cur) goToPanel(next)
}

// 键盘翻页同样一次一屏：PageUp / PageDown / ↑ / ↓ / 空格；在截图展台内方向键留给轮播本身。
function onDeckKey(e) {
  if (!deckOn || e.ctrlKey || e.metaKey || e.altKey) return
  const t = e.target
  const tag = t && t.tagName ? t.tagName.toLowerCase() : ''
  if (tag === 'input' || tag === 'textarea' || tag === 'select' || (t && t.isContentEditable)) return
  const inShow = !!(t && t.closest && t.closest('.tt-showcase'))
  if (inShow && (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown' || e.key === 'Home' || e.key === 'End')) return
  let delta = 0
  let target = -1
  if (e.key === 'PageDown' || e.key === 'ArrowDown') delta = 1
  else if (e.key === 'PageUp' || e.key === 'ArrowUp') delta = -1
  else if (e.key === ' ' && !(t && t.closest && t.closest('a,button,[role="button"]'))) delta = e.shiftKey ? -1 : 1
  else if (e.key === 'Home') target = 0
  else if (e.key === 'End') target = panels.length - 1
  else return
  e.preventDefault()
  if (e.repeat || keyLocked) return
  const cur = currentPanelIndex()
  const next = target >= 0 ? target : Math.max(0, Math.min(panels.length - 1, cur + delta))
  if (next === cur) return
  keyLocked = true
  goToPanel(next)
  clearTimeout(keyUnlockTimer)
  keyUnlockTimer = setTimeout(() => { keyLocked = false }, 820)
}

// ───────────────────────── 贯穿五屏的秒针 ─────────────────────────
// 同一根指针：首屏从点云表盘出发 → 功能屏左侧量轴 → 数字屏底部基准线 → 展台分度轴 → 下载屏向下箭头。
// z-index 位于正文之上但用 mix-blend-mode:difference 自动反色，并且静止时只落在留白区，不遮挡文字。
function ensureNeedle() {
  if (needle || typeof document === 'undefined') return
  needle = document.createElement('div')
  needle.id = 'tt-needle'
  needle.setAttribute('aria-hidden', 'true')
  document.body.appendChild(needle)
}
function removeNeedle() {
  if (needle && needle.parentNode) needle.parentNode.removeChild(needle)
  needle = null
}
function needleAnchors() {
  const W = window.innerWidth || 1
  const H = window.innerHeight || 1
  const wrapLeft = Math.max(24, (W - 1120) / 2)
  const gutterX = Math.max(22, wrapLeft - 44)
  let stageX = gutterX
  let stageY = H * 0.5
  let stageLen = Math.min(H * 0.56, 480)
  const scr = document.getElementById('screens')
  const stage = scr ? scr.querySelector('.tt-stage') : null
  if (scr && stage) {
    const pr = scr.getBoundingClientRect()
    const sr = stage.getBoundingClientRect()
    stageX = sr.left - pr.left - 14
    stageY = sr.top - pr.top + sr.height / 2
    stageLen = Math.min(sr.height * 0.9, 540)
  }
  return [
    { x: W * 0.335, y: H * 0.5, len: Math.min(H * 0.8, 820), angle: -58, head: 1, pivot: 1 },
    { x: gutterX, y: H * 0.5, len: Math.min(H * 0.62, 520), angle: -90, head: 0.78, pivot: 0 },
    { x: W * 0.5, y: H - 86, len: Math.min(900, W * 0.62), angle: 0, head: 0.72, pivot: 0.35 },
    { x: stageX, y: stageY, len: stageLen, angle: -90, head: 0.58, pivot: 0 },
    { x: gutterX, y: H * 0.5, len: Math.min(H * 0.64, 500), angle: 90, head: 1, pivot: 0 },
  ]
}
function updateNeedle() {
  if (!needle || !deckOn) return
  const vh = window.innerHeight || 1
  const raw = Math.max(0, Math.min(4, (window.scrollY || 0) / vh))
  const i = Math.min(3, Math.floor(raw))
  let t = raw - i
  t = t * t * (3 - 2 * t)
  const A = needleAnchors()
  const a = A[i], b = A[i + 1]
  const mix = (x, y) => x + (y - x) * t
  needle.style.width = mix(a.len, b.len).toFixed(1) + 'px'
  needle.style.transform = 'translate3d(' + mix(a.x, b.x).toFixed(2) + 'px,' + mix(a.y, b.y).toFixed(2) + 'px,0) translate(-50%,-50%) rotate(' + mix(a.angle, b.angle).toFixed(2) + 'deg)'
  needle.style.setProperty('--tt-head', mix(a.head, b.head).toFixed(3))
  needle.style.setProperty('--tt-pivot', mix(a.pivot, b.pivot).toFixed(3))
}

// 滚动途中的镜头纵深：当前屏静止时完全复位（一屏一整幅）；上下屏在过渡瞬间带透视、缩放、位移与退场暗化，
// 让整屏切换像镜头推进而不是普通滚动。
function updatePanelDepth() {
  const vh = window.innerHeight || 1
  panels.forEach((p, i) => {
    if (i === 0) return
    const w = p.el.querySelector('.tt-wrap')
    if (!w) return
    const d = Math.max(-1.2, Math.min(1.2, p.el.getBoundingClientRect().top / vh))
    w.style.setProperty('--tt-ty', (d * 108).toFixed(2) + 'px')
    w.style.setProperty('--tt-sc', (1 - Math.abs(d) * 0.078).toFixed(4))
    w.style.setProperty('--tt-rx', (-d * 5.2).toFixed(2) + 'deg')
    w.style.setProperty('--tt-op', Math.max(0.22, 1 - Math.abs(d) * 0.62).toFixed(3))
  })
}
function resetPanelDepth() {
  panels.forEach((p) => {
    if (!p.el) return
    const w = p.el.querySelector('.tt-wrap')
    if (!w) return
    w.style.removeProperty('--tt-ty'); w.style.removeProperty('--tt-sc'); w.style.removeProperty('--tt-rx'); w.style.removeProperty('--tt-op')
  })
}

function onDeckScroll() {
  if (!homeOn || !deckOn || scrollRaf) return
  scrollRaf = requestAnimationFrame(() => {
    scrollRaf = 0
    if (!deckOn) return
    let best = 0
    let bd = Infinity
    panels.forEach((p, i) => {
      const d = Math.abs(p.el.getBoundingClientRect().top)
      if (d < bd) { bd = d; best = i }
    })
    updatePanelDepth()
    updateNeedle()
    setActivePanel(best)
  })
}

function syncDeckMode() {
  const should = homeOn && window.matchMedia(MQ_DECK).matches
  if (should === deckOn) {
    if (deckOn) onDeckScroll()
    return
  }
  deckOn = should
  if (deckOn) {
    panels = PANEL_DEFS.map((d) => { const el = document.querySelector(d.sel); return el ? { el, label: d.label } : null }).filter(Boolean)
    if (!panels.length) { deckOn = false; return }
    buildRail()
    ensureNeedle()
    rail.classList.add('is-on')
    document.documentElement.classList.add('tt-deck-on')
    window.addEventListener('scroll', onDeckScroll, { passive: true })
    window.addEventListener('wheel', onDeckWheel, { passive: false })
    window.addEventListener('keydown', onDeckKey)
    onDeckScroll()
  } else {
    document.documentElement.classList.remove('tt-deck-on', 'tt-surface-light')
    if (rail) rail.classList.remove('is-on')
    removeNeedle()
    window.removeEventListener('scroll', onDeckScroll)
    window.removeEventListener('wheel', onDeckWheel)
    window.removeEventListener('keydown', onDeckKey)
    clearTimeout(wheelUnlockTimer); clearTimeout(wheelResetTimer); clearTimeout(keyUnlockTimer)
    wheelLocked = false; wheelAccum = 0; keyLocked = false
    resetPanelDepth()
    panels.forEach((p) => p.el.classList.remove('is-active'))
    activePanel = -1
    railButtons.forEach((b) => b.classList.remove('is-active'))
  }
}

function teardownDeck() {
  homeOn = false
  window.removeEventListener('scroll', onDeckScroll)
  window.removeEventListener('wheel', onDeckWheel)
  window.removeEventListener('keydown', onDeckKey)
  clearTimeout(wheelUnlockTimer); clearTimeout(wheelResetTimer); clearTimeout(keyUnlockTimer)
  wheelLocked = false; wheelAccum = 0; keyLocked = false
  if (window.matchMedia) window.matchMedia(MQ_DECK).removeEventListener('change', onMqBound || (() => {}))
  if (onResizeBound) window.removeEventListener('resize', onResizeBound)
  if (scrollRaf) { cancelAnimationFrame(scrollRaf); scrollRaf = 0 }
  document.documentElement.classList.remove('tt-deck-on', 'tt-surface-light')
  removeNeedle()
  resetPanelDepth()
  panels.forEach((p) => p.el.classList.remove('is-active'))
  panels = []
  if (rail && rail.parentNode) rail.parentNode.removeChild(rail)
  rail = null
  railButtons = []
  activePanel = -1
  deckOn = false
  onScrollBound = null; onResizeBound = null; onMqBound = null
}

// ───────────────────────── 3D 截图展台（Depth Carousel / Tilted Card 思路） ─────────────────────────
function goShowcase(next) {
  if (!sc) return
  const n = sc.cards.length
  sc.active = ((next % n) + n) % n
  renderShowcase()
  restartAutoplay()
}

function renderShowcase() {
  if (!sc) return
  const n = sc.cards.length
  sc.cards.forEach((card, i) => {
    let d = i - sc.active
    if (d > n / 2) d -= n
    if (d < -n / 2) d += n
    card.classList.remove('is-active', 'is-left', 'is-right', 'is-far-left', 'is-far-right', 'is-behind')
    card.classList.add(d === 0 ? 'is-active' : d === -1 ? 'is-left' : d === 1 ? 'is-right' : d === -2 ? 'is-far-left' : d === 2 ? 'is-far-right' : 'is-behind')
    card.setAttribute('aria-hidden', d === 0 ? 'false' : 'true')
  })
  sc.tabs.forEach((t, i) => {
    const on = i === sc.active
    t.classList.toggle('is-active', on)
    t.setAttribute('aria-selected', on ? 'true' : 'false')
    t.tabIndex = on ? 0 : -1
  })
  if (sc.count) {
    sc.count.textContent = pad2(sc.active + 1)
    sc.count.classList.remove('is-ratchet')
    void sc.count.offsetWidth
    sc.count.classList.add('is-ratchet')
  }
  if (sc.name) sc.name.textContent = sc.labels[sc.active] || ''
  if (sc.stage) {
    sc.stage.classList.remove('is-tilting', 'is-dragging')
    sc.stage.style.removeProperty('--tilt-x')
    sc.stage.style.removeProperty('--tilt-y')
    sc.stage.style.removeProperty('--glare-x')
    sc.stage.style.removeProperty('--glare-y')
  }
}

function restartAutoplay() {
  if (!sc) return
  clearTimeout(sc.timer)
  sc.timer = 0
  const bar = sc.bar
  if (bar) { bar.style.animation = 'none'; bar.style.transform = 'scaleX(0)' }
  const can = sc.inView && !sc.hovering && !sc.reduced && !document.hidden
  if (!can) return
  const DUR = 3800
  if (bar) { void bar.offsetWidth; bar.style.animation = 'tt-show-progress ' + DUR + 'ms linear forwards' }
  sc.timer = setTimeout(() => {
    if (!sc) return
    if (sc.inView && !sc.hovering && !document.hidden) goShowcase(sc.active + 1)
  }, DUR)
}

function teardownShowcase() {
  if (!sc) return
  clearTimeout(sc.timer)
  if (sc.io) sc.io.disconnect()
  if (sc.abort) sc.abort.abort()
  sc = null
}

function initShowcase() {
  const root = document.querySelector('.tt-showcase')
  if (!root) return null
  if (sc && sc.root === root && root.isConnected) return sc
  teardownShowcase()
  const cards = Array.from(root.querySelectorAll('.tt-shot'))
  const tabs = Array.from(root.querySelectorAll('.tt-show-tab'))
  if (!cards.length || !tabs.length) return null
  const section = root.closest('section') || root
  const stage = root.querySelector('.tt-stage')
  const ac = new AbortController()
  const sig = ac.signal
  sc = {
    root, stage, cards, tabs,
    count: document.getElementById('tt-show-current'),
    name: document.getElementById('tt-show-name'),
    bar: root.parentElement ? root.parentElement.querySelector('.tt-show-progress i') : null,
    labels: tabs.map((t) => (t.querySelector('span:last-child') ? t.querySelector('span:last-child').textContent : '')),
    active: Math.max(0, cards.findIndex((c) => c.classList.contains('is-active'))),
    timer: 0, hovering: false, inView: false, reduced: isReducedMotion(),
    dragId: null, dragX: 0, dragY: 0, io: null, abort: ac,
  }

  // tab：点击切换 + 方向键漫游
  tabs.forEach((t) => {
    t.addEventListener('click', () => goShowcase(Number(t.dataset.slide) || 0), { signal: sig })
    t.addEventListener('keydown', (e) => {
      let j = sc ? sc.active : 0
      const n = tabs.length
      if (e.key === 'ArrowDown' || e.key === 'ArrowRight') j = (j + 1) % n
      else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') j = (j - 1 + n) % n
      else if (e.key === 'Home') j = 0
      else if (e.key === 'End') j = n - 1
      else return
      e.preventDefault()
      tabs[j].focus()
      goShowcase(j)
    }, { signal: sig })
  })

  // 舞台：键盘、拖拽、3D 倾斜
  if (stage) {
    stage.addEventListener('keydown', (e) => {
      if (!sc) return
      if (e.key === 'ArrowLeft') { e.preventDefault(); goShowcase(sc.active - 1) }
      else if (e.key === 'ArrowRight') { e.preventDefault(); goShowcase(sc.active + 1) }
      else if (e.key === 'Home') { e.preventDefault(); goShowcase(0) }
      else if (e.key === 'End') { e.preventDefault(); goShowcase(sc.cards.length - 1) }
    }, { signal: sig })
    stage.addEventListener('dragstart', (e) => e.preventDefault(), { signal: sig })
    stage.addEventListener('pointerdown', (e) => {
      if (!sc || (e.pointerType === 'mouse' && e.button !== 0)) return
      sc.dragId = e.pointerId; sc.dragX = e.clientX; sc.dragY = e.clientY
      stage.classList.add('is-dragging')
      try { stage.setPointerCapture(e.pointerId) } catch (err) {}
    }, { signal: sig })
    stage.addEventListener('pointermove', (e) => {
      if (!sc) return
      if (e.pointerType !== 'touch') {
        const r = stage.getBoundingClientRect()
        const px = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(r.width, 1))) - 0.5
        const py = Math.min(1, Math.max(0, (e.clientY - r.top) / Math.max(r.height, 1))) - 0.5
        stage.style.setProperty('--tilt-x', (-py * 7).toFixed(2) + 'deg')
        stage.style.setProperty('--tilt-y', (px * 11).toFixed(2) + 'deg')
        stage.style.setProperty('--glare-x', ((px + 0.5) * 100).toFixed(1) + '%')
        stage.style.setProperty('--glare-y', ((py + 0.5) * 100).toFixed(1) + '%')
        stage.classList.add('is-tilting')
      }
    }, { signal: sig })
    const endDrag = (e) => {
      if (!sc || sc.dragId === null || e.pointerId !== sc.dragId) return
      const dx = e.clientX - sc.dragX
      sc.dragId = null
      stage.classList.remove('is-dragging')
      try { stage.releasePointerCapture(e.pointerId) } catch (err) {}
      if (Math.abs(dx) > 42) goShowcase(sc.active + (dx < 0 ? 1 : -1))
    }
    stage.addEventListener('pointerup', endDrag, { signal: sig })
    stage.addEventListener('pointercancel', endDrag, { signal: sig })
    stage.addEventListener('pointerleave', () => {
      if (!sc || sc.dragId !== null) return
      stage.classList.remove('is-tilting')
      stage.style.removeProperty('--tilt-x'); stage.style.removeProperty('--tilt-y')
      stage.style.removeProperty('--glare-x'); stage.style.removeProperty('--glare-y')
    }, { signal: sig })
  }

  // 鼠标悬停暂停巡展；移出后重新计时
  root.addEventListener('pointerenter', (e) => { if (sc && e.pointerType !== 'touch') { sc.hovering = true; restartAutoplay() } }, { signal: sig })
  root.addEventListener('pointerleave', (e) => { if (sc && e.pointerType !== 'touch') { sc.hovering = false; restartAutoplay() } }, { signal: sig })
  document.addEventListener('visibilitychange', () => restartAutoplay(), { signal: sig })

  // 只在本屏进入视口时巡展，离开就停
  if ('IntersectionObserver' in window) {
    sc.io = new IntersectionObserver((entries) => {
      if (!sc) return
      const en = entries[0]
      const vis = !!(en && en.isIntersecting && en.intersectionRatio >= 0.35)
      if (vis !== sc.inView) { sc.inView = vis; restartAutoplay() }
    }, { threshold: [0, 0.35, 0.6] })
    sc.io.observe(section)
  } else {
    sc.inView = true
  }
  renderShowcase()
  if (!sc.io) restartAutoplay()
  return sc
}

// ───────────────────────── 对外唯一入口 ─────────────────────────
export function refreshDeck(isHomeArg) {
  if (typeof window === 'undefined') return
  if (!isHomeArg) { teardownShowcase(); if (homeOn || deckOn) teardownDeck(); return }
  homeOn = true
  initShowcase()
  if (!onMqBound) {
    onMqBound = () => syncDeckMode()
    onResizeBound = () => { if (sc) sc.reduced = isReducedMotion(); syncDeckMode() }
    window.matchMedia(MQ_DECK).addEventListener('change', onMqBound)
    window.addEventListener('resize', onResizeBound, { passive: true })
  }
  syncDeckMode()
}
