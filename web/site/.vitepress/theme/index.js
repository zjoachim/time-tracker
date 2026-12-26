import DefaultTheme from 'vitepress/theme'
import './style.css'

export default {
  extends: DefaultTheme,
  enhanceApp({ router }) {
    if (typeof window === 'undefined') return

    const state = { mod: null, loading: null }

    function isHome() {
      const p = location.pathname
      return p === '/' || p === '/index.html' || p === '/time-tracker/' || p === '/time-tracker/index.html'
    }

    function isSmallScreen() {
      return window.matchMedia('(max-width: 768px)').matches
    }

    // 只在首页、空闲时加载 three 与 hero 模块；其它页面一个字节都不下
    function ensureHero() {
      if (state.mod) return Promise.resolve(state.mod)
      if (state.loading) return state.loading
      state.loading = import('./hero/boot.js')
        .then((b) => b.loadHero())
        .then((m) => { state.mod = m.mountHero(); return state.mod })
        .catch((err) => { console.warn('[hero] 加载失败', err); return null })
      return state.loading
    }

    function showHero() {
      if (isSmallScreen()) return
      ensureHero().then((h) => { if (h) h.show() })
    }

    function hideHero() {
      if (state.mod) state.mod.hide()
    }

    // 页面切换过渡：只用 opacity —— 祖先一旦带 transform，fixed 的右侧目录会跟着内容滚走
    router.onBeforeRouteChange = () => {
      const el = document.querySelector('.VPContent')
      if (el) { el.style.opacity = '0'; el.style.transition = 'none' }
    }
    router.onAfterRouteChanged = () => {
      const el = document.querySelector('.VPContent')
      if (el) {
        requestAnimationFrame(() => {
          el.style.transition = 'opacity 0.25s ease'
          el.style.opacity = '1'
        })
      }
      if (isHome()) {
        showHero()
      } else {
        hideHero()
        document.documentElement.style.overflow = ''
        document.body.style.overflow = ''
      }
    }

    // 首屏：等浏览器空闲再拉 three（约 600KB），不跟正文抢带宽
    const idle = window.requestIdleCallback
      ? (fn) => window.requestIdleCallback(fn, { timeout: 2000 })
      : (fn) => setTimeout(fn, 350)
    if (isHome()) idle(showHero)
  },
}
