// 拆机图：悬停/聚焦任意部件更新下方读数条；按钮在“合拢整机”和“拆开仪表”之间切换。
export function initExploded() {
  const roots = document.querySelectorAll('.tt-exploded')
  for (let r = 0; r < roots.length; r++) {
    const root = roots[r]
    if (root.dataset.bound === '1') continue
    root.dataset.bound = '1'
    const parts = Array.prototype.slice.call(root.querySelectorAll('.tt-xpart'))
    const btn = root.querySelector('.tt-xtoggle')
    const sign = root.querySelector('.tt-xtoggle-sign')
    const txt = root.querySelector('.tt-xtoggle-text')
    const codeEl = root.querySelector('.tt-xconsole-code')
    const titleEl = root.querySelector('.tt-xconsole-title')
    const descEl = root.querySelector('.tt-xconsole-desc')
    const face = root.querySelector('.tt-x-face')
    if (!parts.length || !btn || !face) continue

    function activate(part) {
      if (!part) return
      parts.forEach(function (p) { p.classList.toggle('is-active', p === part) })
      const copy = part.querySelector('.tt-x-copy')
      codeEl.textContent = part.dataset.code || ''
      titleEl.textContent = part.dataset.title || ''
      descEl.textContent = copy ? copy.textContent : ''
    }
    parts.forEach(function (part) {
      const copy = part.querySelector('.tt-x-copy')
      if (copy && part.dataset.title) part.setAttribute('aria-label', part.dataset.title + '：' + copy.textContent)
      part.addEventListener('pointerenter', function () { activate(part) })
      part.addEventListener('focus', function () { activate(part) })
      part.addEventListener('click', function () { activate(part) })
    })
    btn.addEventListener('click', function () {
      const assembled = !root.classList.contains('is-assembled')
      root.classList.toggle('is-assembled', assembled)
      root.dataset.mode = assembled ? 'assembled' : 'exploded'
      btn.setAttribute('aria-label', assembled ? '拆开仪表' : '合拢整机')
      if (sign) sign.textContent = assembled ? '+' : '−'
      if (txt) txt.textContent = assembled ? '拆开仪表' : '合拢整机'
      parts.forEach(function (p) {
        if (p === face) return
        p.inert = assembled
        p.setAttribute('aria-hidden', assembled ? 'true' : 'false')
      })
      if (assembled) activate(face)
    })
  }
}
