import DefaultTheme from 'vitepress/theme'
import './style.css'
import { initTocMarker } from './toc.js'
import { initFxOnce, refreshFx, veilCover, veilReveal } from './fx.js'

export default {
  extends: DefaultTheme,
  enhanceApp({ router }) {
    if (typeof window === 'undefined') return

    const state = { mod: null, loading: null }

    function isHomePath() {
      return location.pathname === '/' || location.pathname === '/index.html' || location.pathname === '/time-tracker/' || location.pathname === '/time-tracker/index.html'
    }
    // 首页以 DOM 为准：.VPHome 只在首页出现；路径判断作为兜底（首次进入时页面可能还没渲染）
    function isHome() {
      return !!document.querySelector('.VPHome') || isHomePath()
    }

    // 只在首页、浏览器空闲时加载 hero（three 约 600KB）；直接进文档页时一个字节都不下
    function ensureHero() {
      if (state.mod) return Promise.resolve(state.mod)
      if (state.loading) return state.loading
      state.loading = import('./hero/boot.js')
        .then((b) => b.loadHero())
        .then((m) => { state.mod = m.mountHero(); return state.mod })
        .catch((err) => { console.warn('[hero] load failed', err); return null })
      return state.loading
    }

    // 首页：点云只属于首屏。向下滚动时渐隐，不滑到第二屏文字/卡片上方；回到顶部再渐显。
    // 文档页：保留右下角小钟停靠（dock）。
    function syncHeroFade() {
      const c = document.getElementById('hero-clock-canvas')
      if (!c) return
      if (!isHome() || window.matchMedia('(max-width: 768px)').matches) { c.style.opacity = ''; return }
      const range = Math.max(1, window.innerHeight * 0.3)
      const k = Math.min(1, Math.max(0, (window.scrollY || 0) / range))
      c.style.opacity = k >= 1 ? '0' : (1 - k).toFixed(3)
    }

    function syncHero() {
      if (isHome()) {
        if (window.matchMedia('(max-width: 768px)').matches) { syncHeroFade(); return }
        ensureHero().then((h) => {
          if (!h) return
          if (isHome()) { if (h.mode !== 'home') h.show(); syncHeroFade() }
          else h.dock()
        })
      } else {
        const c = document.getElementById('hero-clock-canvas')
        if (c) c.style.opacity = ''
        // 从首页切到文档页：点云不销毁、不隐藏，滑到右下角空白处继续转；没加载过就不加载
        if (state.mod) state.mod.dock()
      }
    }

    // 首页滚动：点云保持原位并随滚动渐隐（不再 dock 到右下角，避免盖住第二屏内容）
    let homeScrollRaf = 0
    window.addEventListener('scroll', () => {
      if (homeScrollRaf) return
      homeScrollRaf = requestAnimationFrame(() => {
        homeScrollRaf = 0
        if (!isHome()) return
        if (state.mod && state.mod.mode !== 'home') state.mod.show()
        syncHeroFade()
      })
    }, { passive: true })
    window.addEventListener('resize', () => {
      if (!isHome()) return
      syncHeroFade()
      if (!window.matchMedia('(max-width: 768px)').matches && (!state.mod || state.mod.mode !== 'home')) syncHero()
    }, { passive: true })

    function pathOnly(v) { return String(v || '').split('#')[0].split('?')[0] }

    // 页面切换过渡：只用 opacity —— 祖先一旦带 transform，fixed 的右侧目录会跟着内容滚走
    router.onBeforeRouteChange = (to, from) => {
      const el = document.querySelector('.VPContent')
      if (el) { el.style.opacity = '0'; el.style.transition = 'none' }
      // 同页锚点不盖幕布；跨页时用黑白幕布扫过
      const same = typeof to === 'string' && typeof from === 'string' && pathOnly(to) === pathOnly(from)
      if (!same) veilCover()
    }
    router.onAfterRouteChanged = () => {
      const el = document.querySelector('.VPContent')
      if (el) {
        requestAnimationFrame(() => {
          el.style.transition = 'opacity 0.25s ease'
          el.style.opacity = '1'
        })
      }
      if (!isHome()) {
        document.documentElement.style.overflow = ''
        document.body.style.overflow = ''
      }
      // 等 Vue 把新页面 DOM 换好再判断首页 / 量目录
      requestAnimationFrame(() => {
        syncHero()
        initTocMarker()
        refreshFx(isHome())
        veilReveal()
      })
      setTimeout(() => refreshFx(isHome()), 180)
    }

    // 首屏：等页面 load（Vue hydration 完成）并空闲后再拉 three，不跟正文抢带宽、也不打乱 hydration
    function startHome() {
      const idle = window.requestIdleCallback
        ? (fn) => window.requestIdleCallback(fn, { timeout: 900 })
        : (fn) => setTimeout(fn, 60)
      idle(() => { syncHero(); initTocMarker(); refreshFx(isHome()) })
    }
    initFxOnce()
    if (document.readyState === 'complete') {
      requestAnimationFrame(() => requestAnimationFrame(startHome))
    } else {
      window.addEventListener('load', function () {
        requestAnimationFrame(() => requestAnimationFrame(startHome))
      }, { once: true })
    }
  },
}
