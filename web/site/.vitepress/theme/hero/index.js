// 原版 hero：三圈倾斜点云环 + 点阵钟面（点状指针、点状轴心、12 个颗粒刻度），纯白 additive。
// 观感与最初版本保持一致，只做不改画面的底层改进：
//   · three 从 npm 本地打包（原来是运行时从 unpkg CDN import）
//   · 三环旋转改成按经过时间计算（原来是每帧 += 常量，120Hz 屏上会 2 倍速）
//   · setPixelRatio 封顶 2（HiDPI 屏上不发虚）
//   · 不可见 / 隐藏标签页停掉动画循环；prefers-reduced-motion 只画一帧静帧
//   · 从首页切到文档页时，点云不销毁，等比缩小滑到右下角空白处继续转；回首页再滑回去
//     （停靠灵感来自 Lucian UX/UI Prompt #378 · MIT License · https://lucianlabs.dev/uxui-prompt/#378）
import * as THREE from 'three'

let hero = null

export function mountHero() {
  if (!hero) hero = new Hero()
  return hero
}

class Hero {
  constructor() {
    this.visible = false
    this.running = false
    this.failed = false
    this.destroyed = false
    this.inView = true
    this.time = 0
    this.phase = 0
    this.pulse = 0
    this.mx = 0
    this.my = 0
    this.frames = 0
    this.last = 0
    this.mode = 'hidden' // hidden | home | docked
    this.dockScale = 1
    this.reduced = typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
    this._stillDrawn = false
    this._tick = this._tick.bind(this)
    this._resize = this._resize.bind(this)
    this._onVisibility = this._onVisibility.bind(this)
    this._onReduced = this._onReduced.bind(this)
    this._onContextLost = this._onContextLost.bind(this)
    this._onPointer = this._onPointer.bind(this)
    this._onDown = this._onDown.bind(this)

    try {
      this._init()
    } catch (e) {
      console.warn('[hero] init failed:', e)
      this.failed = true
    }
    if (typeof window !== 'undefined') window.__heroStats = () => this.stats()
  }

  _init() {
    const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, powerPreference: 'high-performance' })
    const canvas = renderer.domElement
    canvas.id = 'hero-clock-canvas'
    canvas.setAttribute('aria-hidden', 'true')
    canvas.style.display = 'none'
    document.body.prepend(canvas)
    this.canvas = canvas
    this.renderer = renderer
    this.dpr = Math.min(window.devicePixelRatio || 1, 2)
    renderer.setPixelRatio(this.dpr)

    const scene = new THREE.Scene()
    const cam = new THREE.PerspectiveCamera(50, 1, 0.5, 80)
    cam.position.set(0, 0, 10)
    this.scene = scene
    this.cam = cam

    // ── 以下几何 / 材质参数与最初版本一致 ──
    function ptsFrom(geo, n) {
      const src = geo.getAttribute('position')
      const b = new Float32Array(n * 3)
      for (let i = 0; i < n; i++) { const j = Math.floor(Math.random() * src.count); b[i * 3] = src.getX(j); b[i * 3 + 1] = src.getY(j); b[i * 3 + 2] = src.getZ(j) }
      return new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(b, 3))
    }

    const ringGroups = []
    const ringMats = []
    const RING_DEF = [
      { opacity: 0.5, size: 0.035 },
      { opacity: 0.43, size: 0.033 },
      { opacity: 0.36, size: 0.031 },
    ]
    for (let a = 0; a < 3; a++) {
      const def = RING_DEF[a]
      const mat = new THREE.PointsMaterial({ color: 0xffffff, size: def.size, transparent: true, opacity: def.opacity, blending: THREE.AdditiveBlending, depthWrite: false })
      ringMats.push({ mat, base: def.size })
      const g = new THREE.Group()
      const rx = Math.random() * Math.PI * 2
      const ry = Math.random() * Math.PI * 2
      const rz = Math.random() * Math.PI * 2
      g.rotation.set(rx, ry, rz)
      g.add(new THREE.Points(ptsFrom(new THREE.TorusGeometry(2.3 + a * 0.15, 0.03, 16, 100), 1600), mat))
      scene.add(g)
      ringGroups.push({ g, rx, ry, rz })
    }
    this.ringGroups = ringGroups
    this.ringMats = ringMats
    this.ringMat = ringMats[0].mat

    const faceGroup = new THREE.Group()
    scene.add(faceGroup)
    this.faceGroup = faceGroup
    const faceMat = new THREE.PointsMaterial({ color: 0xffffff, size: 0.04, transparent: true, opacity: 0.65, blending: THREE.AdditiveBlending, depthWrite: false })
    { const h = new THREE.BoxGeometry(0.05, 1.4, 0.05, 2, 12, 2); h.translate(0, 0.7, 0); faceGroup.add(new THREE.Points(ptsFrom(h, 300), faceMat)) }
    { const m = new THREE.BoxGeometry(0.035, 2.0, 0.035, 2, 14, 2); m.translate(0, 1.0, 0); faceGroup.add(new THREE.Points(ptsFrom(m, 400), faceMat)) }
    const sp = []
    sp.push({ g: new THREE.SphereGeometry(0.12, 12, 12), n: 200 })
    for (let i = 0; i < 12; i++) { const ang = (i / 12) * Math.PI * 2; const s = new THREE.SphereGeometry(i % 3 === 0 ? 0.08 : 0.04, 8, 8); s.translate(Math.cos(ang) * 2.4, Math.sin(ang) * 2.4, 0); sp.push({ g: s, n: i % 3 === 0 ? 100 : 40 }) }
    { const t = sp.reduce((s, x) => s + x.n, 0); const p = new Float32Array(t * 3); let o = 0; for (const { g, n } of sp) { const sg = ptsFrom(g, n); p.set(sg.getAttribute('position').array, o * 3); o += n } const geo = new THREE.BufferGeometry(); geo.setAttribute('position', new THREE.BufferAttribute(p, 3)); faceGroup.add(new THREE.Points(geo, faceMat)) }
    this.faceMat = faceMat
    // ── 原版几何到此为止 ──

    this._resize()

    window.addEventListener('resize', this._resize, { passive: true })
    window.addEventListener('pointermove', this._onPointer, { passive: true })
    window.addEventListener('pointerdown', this._onDown, { passive: true })
    document.addEventListener('visibilitychange', this._onVisibility)
    this._mq = window.matchMedia('(prefers-reduced-motion: reduce)')
    if (this._mq.addEventListener) this._mq.addEventListener('change', this._onReduced)
    canvas.addEventListener('webglcontextlost', this._onContextLost, false)
    if ('IntersectionObserver' in window) {
      this._io = new IntersectionObserver((es) => { this.inView = es[0] ? es[0].isIntersecting : true; this._sync() })
      this._io.observe(canvas)
    }
  }

  show() {
    if (this.failed || this.destroyed) return
    this.mode = 'home'
    this.visible = true
    this._stillDrawn = false
    this.canvas.classList.remove('is-docked')
    this.canvas.style.display = ''
    this._resize()
    this.canvas.style.transform = ''
    this._scaleMats(0)
    const home = document.querySelector('.VPHome')
    if (home) home.classList.add('skeleton-loaded')
    this._sync()
    this._markDock()
  }

  // 切到文档页：滑到右下角空白处。窗口太窄（<1000px）时先藏起来，放大后再回来。
  dock() {
    if (this.failed || this.destroyed) return
    if (this.mode === 'docked' && this.visible) return
    this._resize()
    this.mode = 'docked'
    this._stillDrawn = false
    this.canvas.classList.add('is-docked')
    this.canvas.style.display = ''
    this._applyDock()
    this._sync()
    this._markDock()
  }

  hide() {
    this.mode = 'hidden'
    this.visible = false
    this.canvas.classList.remove('is-docked')
    this.canvas.style.display = 'none'
    this.canvas.style.transform = ''
    this._scaleMats(0)
    this._sync()
    this._markDock()
  }

  _isDockable() {
    return window.innerWidth >= 1000
  }

  _dockScale() {
    return (window.innerWidth >= 1400 ? 196 : 168) / Math.max(this.h || 1, 1)
  }

  // CSS 缩放整张画布后点会同比变小；把材质里的点尺寸补回来（缩到 0.85 倍视觉大小）
  _scaleMats(s) {
    const k = s && s > 0 ? 0.85 / s : 1
    if (this.ringMats) {
      for (let i = 0; i < this.ringMats.length; i++) this.ringMats[i].mat.size = this.ringMats[i].base * k
    } else if (this.ringMat) {
      this.ringMat.size = 0.035 * k
    }
    if (this.faceMat) this.faceMat.size = 0.04 * k
  }

  _onPointer(e) {
    if (this.mode !== 'home' || e.pointerType === 'touch') return
    this.mx = (e.clientX / window.innerWidth) * 2 - 1
    this.my = (e.clientY / window.innerHeight) * 2 - 1
  }

  _onDown() {
    if (this.mode === 'home' || this.mode === 'docked') this.pulse = 1
  }

  _applyDock() {
    const canvas = this.canvas
    if (!canvas || !this.w || !this.h) return
    const s = this._dockScale()
    this.dockScale = s
    this._scaleMats(s)
    if (!this._isDockable()) {
      canvas.style.display = 'none'
      this.visible = false
      this._markDock()
      return
    }
    canvas.style.display = ''
    this.visible = true
    const sw = this.w * s
    const sh = this.h * s
    const mx = window.innerWidth >= 1400 ? 30 : 22
    const my = window.innerWidth >= 1400 ? 32 : 24
    const cx = this.w / 2
    const cy = this.h / 2
    const tx = window.innerWidth - mx - sw / 2 - cx * s
    const ty = window.innerHeight - my - sh / 2 - cy * s
    canvas.style.transform = 'translate(' + tx.toFixed(1) + 'px,' + ty.toFixed(1) + 'px) scale(' + s.toFixed(4) + ')'
    this._markDock()
  }

  _markDock() {
    if (typeof document === 'undefined') return
    document.documentElement.classList.toggle('tt-docked', this.mode === 'docked' && this.visible)
  }

  _sync() {
    if (this.failed || this.destroyed) return
    const canRun = this.visible && !document.hidden && !this.reduced && this.inView
    if (canRun) {
      if (!this.running) this._play()
    } else {
      if (this.running) this._stop()
      if (this.visible && this.reduced && !document.hidden && this.inView && !this._stillDrawn) {
        this._stillDrawn = true
        this._apply(0.9)
        this.renderer.render(this.scene, this.cam)
      }
    }
  }

  _play() {
    this.running = true
    this.last = performance.now()
    this.renderer.setAnimationLoop(this._tick)
  }

  _stop() {
    this.running = false
    this.renderer.setAnimationLoop(null)
  }

  _tick() {
    const now = performance.now()
    let dt = (now - this.last) / 1000
    this.last = now
    if (!(dt > 0)) dt = 0.016
    dt = Math.min(dt, 0.05)
    this.time += dt
    this.pulse *= Math.exp(-dt * 3.4)
    this.phase += dt * (1 + this.pulse * 1.15)
    this._apply(this.phase, dt)
    this.renderer.render(this.scene, this.cam)
    this.frames++
  }

  // 原版：每帧 x += 0.002 + i*0.0012，y += 0.003 - i*0.0008，z += 0.0015 + i*0.001
  // 按 60fps 折算成 rad/s，再用经过时间 t 计算：60Hz 上观感与原版一致，120Hz 不再 2 倍速
  _apply(t, dt) {
    const rg = this.ringGroups
    for (let i = 0; i < rg.length; i++) {
      const r = rg[i]
      r.g.rotation.set(
        r.rx + t * (0.12 + i * 0.072),
        r.ry + t * (0.18 - i * 0.048),
        r.rz + t * (0.09 + i * 0.06)
      )
    }
    this.faceGroup.children[0].rotation.z = t * 0.21
    this.faceGroup.children[1].rotation.z = t * 0.78

    // 鼠标视差 + 点击脉冲的轻推镜（只改相机位置，不碰几何；截图会略大但同一构图）
    const cam = this.cam
    const tx = this.mode === 'home' ? this.mx * 0.36 : 0
    const ty = this.mode === 'home' ? -this.my * 0.24 : 0
    const tz = 10 - (this.mode === 'home' ? this.pulse * 0.34 : 0)
    const k = dt ? Math.min(1, dt * 3.6) : 1
    cam.position.x += (tx - cam.position.x) * k
    cam.position.y += (ty - cam.position.y) * k
    cam.position.z += (tz - cam.position.z) * k
    cam.lookAt(0, 0, 0)
  }

  _resize() {
    if (!this.renderer || this.failed) return
    const canvas = this.canvas
    const w = canvas.clientWidth || window.innerWidth * 0.67
    const h = canvas.clientHeight || window.innerHeight
    this.renderer.setSize(w, h, false)
    this.cam.aspect = w / Math.max(h, 1)
    this.cam.updateProjectionMatrix()
    this.w = w
    this.h = h
    if (this.mode === 'docked') {
      const prev = canvas.style.transition
      canvas.style.transition = 'none'
      this._applyDock()
      void canvas.offsetWidth
      canvas.style.transition = prev
      this._sync()
    }
  }

  _onVisibility() { this._sync() }

  _onReduced(e) {
    this.reduced = !!e.matches
    this._stillDrawn = false
    this._sync()
  }

  _onContextLost(e) {
    e.preventDefault()
    this.failed = true
    this._stop()
    if (this.canvas) this.canvas.style.display = 'none'
    const home = document.querySelector('.VPHome')
    if (home) home.classList.remove('skeleton-loaded')
    console.warn('[hero] WebGL 上下文丢失，退回 CSS 骨架')
  }

  stats() {
    return {
      frames: this.frames, time: +this.time.toFixed(2), running: this.running, visible: this.visible,
      reduced: this.reduced, failed: this.failed, w: this.w, h: this.h, dpr: this.dpr,
      mode: this.mode, dockScale: +this.dockScale.toFixed(4), docked: this.mode === 'docked'
    }
  }

  dispose() {
    this._stop()
    this.destroyed = true
    window.removeEventListener('resize', this._resize)
    window.removeEventListener('pointermove', this._onPointer)
    window.removeEventListener('pointerdown', this._onDown)
    document.removeEventListener('visibilitychange', this._onVisibility)
    if (this._mq && this._mq.removeEventListener) this._mq.removeEventListener('change', this._onReduced)
    if (this._io) this._io.disconnect()
    this.scene && this.scene.traverse((o) => {
      if (o.geometry) o.geometry.dispose()
      if (o.material) (Array.isArray(o.material) ? o.material : [o.material]).forEach((m) => m.dispose && m.dispose())
    })
    this.renderer && this.renderer.dispose()
    this.canvas && this.canvas.remove()
    if (typeof document !== 'undefined') document.documentElement.classList.remove('tt-docked')
    hero = null
  }
}
