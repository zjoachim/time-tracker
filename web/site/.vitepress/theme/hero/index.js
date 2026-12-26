import * as THREE from 'three'
import { createRings } from './ring.js'
import { createClock } from './clock.js'
import { createDust } from './dust.js'
import { createPost } from './post.js'

let current = null

export function mountHero() {
  if (!current) current = new Hero()
  return current
}

class Hero {
  constructor() {
    this.visible = false
    this.paused = true
    this.destroyed = false
    this.failed = false
    this.inView = true
    this.time = 0
    this.frames = 0
    this.px = 0
    this.py = 0
    this.pointerPower = 0
    this.reduced = typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
    this._v = new THREE.Vector3()
    this._pointerWorld = new THREE.Vector3()
    this._stillDrawn = false

    this._tick = this._tick.bind(this)
    this._onResize = this._onResize.bind(this)
    this._onPointer = this._onPointer.bind(this)
    this._onVisibility = this._onVisibility.bind(this)
    this._onReducedChange = this._onReducedChange.bind(this)
    this._onContextLost = this._onContextLost.bind(this)

    this._init()
    if (typeof window !== 'undefined') window.__heroStats = () => this.stats()
  }

  _quality() {
    const forced = new URLSearchParams(location.search).get('heroq')
    const coarse = window.matchMedia('(pointer: coarse)').matches
    if (forced === 'low' || (!forced && (this.software || coarse))) return { rings: 4200, dust: 64, samples: 0 }
    return { rings: 14000, dust: 128, samples: 4 }
  }

  _init() {
    try {
      const canvas = document.createElement('canvas')
      canvas.id = 'hero-clock-canvas'
      canvas.setAttribute('aria-hidden', 'true')
      canvas.style.display = 'none'
      document.body.prepend(canvas)
      this.canvas = canvas

      const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, powerPreference: 'high-performance' })
      this.renderer = renderer
      renderer.setClearColor(0x000000, 0)
      renderer.toneMapping = THREE.ACESFilmicToneMapping
      renderer.toneMappingExposure = 0.95
      this.dpr = Math.min(window.devicePixelRatio || 1, 2)
      renderer.setPixelRatio(this.dpr)

      const gl = renderer.getContext()
      const dbg = gl.getExtension('WEBGL_debug_renderer_info')
      const rname = dbg ? String(gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL)) : ''
      this.software = /swiftshader|llvmpipe|software|basic render/i.test(rname)
      const q = this._quality()

      this.scene = new THREE.Scene()
      this.camera = new THREE.PerspectiveCamera(40, 1, 0.1, 80)
      this.camera.position.set(0, 0, 9.8)

      this.rings = createRings(THREE, { count: q.rings })
      this.scene.add(this.rings.group)

      this.clock = createClock(THREE)
      this.scene.add(this.clock.group)

      try {
        this.dust = createDust(THREE, renderer, { size: q.dust })
        this.scene.add(this.dust.points)
      } catch (e) {
        console.warn('[hero] 流场不可用，跳过：', e && e.message)
        this.dust = null
      }

      this.post = createPost(THREE, renderer, this.scene, this.camera, { w: 800, h: 900, samples: q.samples })
      this.bloom = this.post.bloom

      this._resize()

      window.addEventListener('resize', this._onResize, { passive: true })
      window.addEventListener('pointermove', this._onPointer, { passive: true })
      document.addEventListener('visibilitychange', this._onVisibility)
      this._mq = window.matchMedia('(prefers-reduced-motion: reduce)')
      this._mq.addEventListener && this._mq.addEventListener('change', this._onReducedChange)
      canvas.addEventListener('webglcontextlost', this._onContextLost, false)
      if ('ResizeObserver' in window) {
        this._ro = new ResizeObserver(this._onResize)
        this._ro.observe(canvas)
      }
      if ('IntersectionObserver' in window) {
        this._io = new IntersectionObserver((es) => {
          this.inView = es[0] ? es[0].isIntersecting : true
          this._sync()
        })
        this._io.observe(canvas)
      }
    } catch (e) {
      console.warn('[hero] 初始化失败：', e)
      this.failed = true
    }
  }

  show() {
    if (this.failed || !this.renderer || this.destroyed) return
    this.visible = true
    this._stillDrawn = false
    this.canvas.style.display = ''
    this._resize()
    const home = document.querySelector('.VPHome')
    if (home) home.classList.add('skeleton-loaded')
    this._sync()
  }

  hide() {
    this.visible = false
    if (this.canvas) this.canvas.style.display = 'none'
    this._sync()
  }

  _sync() {
    if (this.failed || this.destroyed) return
    const canRun = this.visible && !document.hidden && !this.reduced && this.inView
    if (canRun) {
      if (this.paused) this._play()
    } else {
      if (!this.paused) this._stop()
      if (this.visible && this.reduced && !document.hidden && this.inView && !this._stillDrawn) {
        this._stillDrawn = true
        this._renderStill()
      }
    }
  }

  _play() {
    this.paused = false
    this._last = performance.now()
    this.renderer.setAnimationLoop(this._tick)
  }

  _stop() {
    this.paused = true
    this.renderer.setAnimationLoop(null)
  }

  _renderStill() {
    this.time = 3.2
    this._apply(0)
  }

  _tick() {
    const now = performance.now()
    let dt = (now - this._last) / 1000
    this._last = now
    if (!(dt > 0)) dt = 0.016
    dt = Math.min(dt, 0.05)
    this.time += dt
    this._apply(dt)
    this.frames++
  }

  _apply(dt) {
    const t = this.time
    const pulse = this.clock.update(new Date())
    this.rings.update(t, 1 + 0.3 * pulse)

    if (this.dust) {
      this._v.set(this.px, -this.py, 0.5).unproject(this.camera)
      const dir = this._v.sub(this.camera.position).normalize()
      const dist = -this.camera.position.z / (dir.z || -1)
      this._pointerWorld.copy(this.camera.position).addScaledVector(dir, dist)
      this.dust.compute(dt, t, this._pointerWorld, this.pointerPower)
      this.pointerPower *= Math.exp(-dt * 0.9)
    }

    if (dt > 0) {
      const k = 1 - Math.exp(-dt * 3.0)
      this.camera.position.x += (this.px * 0.85 - this.camera.position.x) * k
      this.camera.position.y += (-this.py * 0.5 - this.camera.position.y) * k
      this.camera.lookAt(0, 0, 0)
    }

    this.post.setTime(t)
    this.post.composer.render(dt)
  }

  _resize() {
    if (!this.renderer || this.failed) return
    const w = this.canvas.clientWidth || Math.round(window.innerWidth * 0.67)
    const h = this.canvas.clientHeight || window.innerHeight
    if (!w || !h) return
    this.w = w
    this.h = h
    this.renderer.setPixelRatio(this.dpr)
    this.renderer.setSize(w, h, false)
    this.camera.aspect = w / h
    const need = 3.35
    const half = Math.tan((this.camera.fov * Math.PI) / 360)
    this.camera.position.z = Math.max(need / half, need / (half * this.camera.aspect)) * 1.04
    this.camera.updateProjectionMatrix()
    this.post.setSize(w, h, this.dpr)
    const scale = this.dpr * (h / 900)
    this.rings.setPointScale(0.07 * scale)
    if (this.dust) this.dust.setPointScale(0.08 * scale)
  }

  _onResize() {
    this._resize()
    if (this.reduced && this.visible && !document.hidden) this._renderStill()
  }

  _onPointer(e) {
    this.px = (e.clientX / window.innerWidth) * 2 - 1
    this.py = (e.clientY / window.innerHeight) * 2 - 1
    this.pointerPower = 1
  }

  _onVisibility() { this._sync() }

  _onReducedChange(e) {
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
      frames: this.frames, time: +this.time.toFixed(2), paused: this.paused, visible: this.visible,
      dust: !!this.dust, software: this.software, reduced: this.reduced, failed: this.failed,
      w: this.w, h: this.h, dpr: this.dpr,
    }
  }

  dispose() {
    this._stop()
    this.destroyed = true
    window.removeEventListener('resize', this._onResize)
    window.removeEventListener('pointermove', this._onPointer)
    document.removeEventListener('visibilitychange', this._onVisibility)
    this._mq && this._mq.removeEventListener && this._mq.removeEventListener('change', this._onReducedChange)
    this._ro && this._ro.disconnect()
    this._io && this._io.disconnect()
    try { this.post && this.post.dispose() } catch (e) {}
    this.rings && this.rings.dispose()
    this.clock && this.clock.dispose()
    this.dust && this.dust.dispose()
    this.scene && this.scene.traverse((o) => {
      if (o.geometry) o.geometry.dispose()
      if (o.material) (Array.isArray(o.material) ? o.material : [o.material]).forEach((m) => m.dispose && m.dispose())
    })
    this.renderer && this.renderer.dispose()
    this.canvas && this.canvas.remove()
    current = null
  }
}
