import DefaultTheme from 'vitepress/theme'
import './style.css'
import { initTocMarker } from './toc.js'
import { initFxOnce, refreshFx, veilCover, veilReveal, veilCancel } from './fx.js'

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
      if (!isHome()) { c.style.opacity = ''; return }
      const mobile = window.matchMedia('(max-width: 768px)').matches
      const range = Math.max(1, window.innerHeight * (mobile ? 0.2 : 0.3))
      const k = Math.min(1, Math.max(0, (window.scrollY || 0) / range))
      c.style.opacity = k >= 1 ? '0' : (1 - k).toFixed(3)
      const dial = document.querySelector('.tt-dial-frame')
      if (dial) dial.style.opacity = k >= 1 ? '0' : (1 - k).toFixed(3)
    }

    function syncHero() {
      if (isHome()) {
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
      if (!state.mod || state.mod.mode !== 'home') syncHero()
    }, { passive: true })

    function pathOnly(v) { return String(v || '').split('#')[0].split('?')[0] }
    function isHomeTarget(v) {
      const p = pathOnly(v).replace(/\.html$/, '')
      return p === '/' || p === '/index' || p === '/time-tracker' || p === '/time-tracker/index'
    }
    function syncSourceMode() {
      // Pages 在子路径部署时会把页面类名生成为 _time-tracker_source 等；统一补齐短别名，供四种文档形态命中。
      const doc = document.querySelector('.vp-doc')
      const names = ['source', 'guide', 'faq', 'changelog']
      let kind = ''
      if (doc) {
        for (const name of names) {
          const sig = '_' + name
          const hit = doc.classList.contains(sig) || Array.prototype.some.call(doc.classList, (c) => c.length > sig.length && c.slice(-sig.length) === sig)
          if (hit) { kind = name; if (!doc.classList.contains(sig)) doc.classList.add(sig) }
        }
      }
      for (const name of names) document.documentElement.classList.toggle('tt-' + name + '-mode', kind === name)
    }

    // 页面切换过渡：不再让 .VPContent 变透明再淡入（那会先黑一下再亮，视觉上就是闪烁）。
    // 跨页瞬间用整屏字幕盖满，待新页面 DOM 就绪后整幅向上揭开；页面本身始终保持 opacity:1。
    router.onBeforeRouteChange = (to, from) => {
      const same = typeof to === 'string' && typeof from === 'string' && pathOnly(to) === pathOnly(from)
      if (same) return
      // 首页与文档页之间不用整屏遮罩：保留并让用户看到点云停靠右下 / 滑回原位的 0.9s 动画。
      // 离开首页时钩子里的 from 不一定传入，这里以当前仍在 DOM 中的 .VPHome 为准；去首页看目标路径。
      const leavingHome = isHome()
      const goingHome = typeof to === 'string' && isHomeTarget(to)
      if (leavingHome || goingHome) {
        veilCancel()
        return
      }
      veilCover(to)
    }
    router.onAfterRouteChanged = () => {
      syncSourceMode()
      if (!isHome()) {
        document.documentElement.style.overflow = ''
        document.body.style.overflow = ''
        const doc = document.querySelector('.vp-doc')
        if (doc) { doc.classList.remove('tt-doc-enter'); void doc.offsetWidth; doc.classList.add('tt-doc-enter') }
      }
      // 等 Vue 把新页面 DOM 换好再判断首页 / 量目录；幕布在最上层，标题内容已在透明层下完成渲染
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
      idle(() => { syncSourceMode(); syncHero(); initTocMarker(); refreshFx(isHome()) })
    }
    // 点云首帧不能等 load + 空闲回调：主题入口一执行就先下载 three（与 Vue hydration 并行）。
    // 模块就绪即挂载并首绘，不等文末的 startHome；只有首页走这里，文档页仍不下载点云资源。
    initFxOnce()
    ensureHero().then((h) => {
      if (!h) return
      if (isHome()) {
        if (h.mode !== 'home') h.show()
        syncHeroFade()
      } else {
        // 文档页也保留右下角点云：从首页进入时继续停靠，直接打开文档时加载后立即停靠。
        h.dock()
      }
    })
    if (document.readyState === 'complete') {
      requestAnimationFrame(() => requestAnimationFrame(startHome))
    } else {
      window.addEventListener('load', function () {
        requestAnimationFrame(() => requestAnimationFrame(startHome))
      }, { once: true })
    }
  },
}
