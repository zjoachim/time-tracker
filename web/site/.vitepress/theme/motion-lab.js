

export function initMotionLab() {
  document.querySelectorAll('[data-motion-lab]').forEach(function (root) {
    if (root.dataset.bound === '1') return
    root.dataset.bound = '1'
    var tabs = Array.prototype.slice.call(root.querySelectorAll('[data-ml-tab]'))
    var pane = root.querySelector('[data-ml-pane]')
    var paneTitle = root.querySelector('[data-ml-title]')
    var paneText = root.querySelector('[data-ml-text]')
    var msgs = [['总览今日节奏', '阅读一段说明，页面从右侧滑入 12px；返回时方向相反，与下划线滑动一致。'], ['对照累计与今日', '同一页签内容向另一侧退场，新页从对应方向进入；不是所有页面都用同一种淡入。'], ['回看历史与季度', '切换只解释状态的变化方向；关闭动效时直接落到终态，不丢反馈文字。']]
    tabs.forEach(function (b, i) {
      b.addEventListener('click', function () {
        var old = tabs.findIndex(function (x) { return x.classList.contains('is-active') })
        if (old === i) return
        tabs.forEach(function (x, j) { x.classList.toggle('is-active', j === i); x.setAttribute('aria-selected', j === i ? 'true' : 'false') })
        root.style.setProperty('--ml-tab', i)
        if (pane && paneTitle && paneText) {
          paneTitle.textContent = msgs[i][0]; paneText.textContent = msgs[i][1]
          pane.style.animation = 'none'; void pane.offsetWidth
          pane.style.animation = (i > old ? 'tt-ml-in-right' : 'tt-ml-in-left') + ' .42s cubic-bezier(.16,1,.3,1) both'
        }
      })
    })
    var rangeBtns = Array.prototype.slice.call(root.querySelectorAll('[data-ml-range]'))
    var bars = Array.prototype.slice.call(root.querySelectorAll('[data-ml-bar]'))
    var total = root.querySelector('[data-ml-total]')
    var series = { today: [64, 41, 26, 15, 8], cumulative: [38, 82, 57, 31, 18], total: ['3h 08m', '7h 42m'] }
    rangeBtns.forEach(function (b) {
      b.addEventListener('click', function () {
        var mode = b.dataset.mlRange
        rangeBtns.forEach(function (x) { x.classList.toggle('is-active', x === b) })
        series[mode].forEach(function (v, i) { if (bars[i]) bars[i].style.setProperty('--h', v + '%') })
        if (total) total.textContent = series.total[mode === 'today' ? 0 : 1]
      })
    })
    var pill = root.querySelector('[data-ml-pill]')
    if (pill) pill.addEventListener('click', function () {
      var on = pill.getAttribute('aria-pressed') !== 'true'
      pill.setAttribute('aria-pressed', on ? 'true' : 'false')
      pill.querySelector('span').textContent = on ? '已开启' : '已关闭'
    })
    var toast = root.querySelector('[data-ml-toast]')
    var toastTimer = 0
    var notify = root.querySelector('[data-ml-notify]')
    if (notify && toast) notify.addEventListener('click', function () {
      clearTimeout(toastTimer); toast.classList.remove('is-show'); void toast.offsetWidth; toast.classList.add('is-show')
      toastTimer = setTimeout(function () { toast.classList.remove('is-show') }, 2600)
    })
    var motionBtn = root.querySelector('[data-ml-motion]')
    if (motionBtn) motionBtn.addEventListener('click', function () {
      var off = !root.classList.contains('is-reduced')
      root.classList.toggle('is-reduced', off); motionBtn.setAttribute('aria-pressed', off ? 'true' : 'false'); motionBtn.textContent = off ? '动效：关' : '动效：开'
    })
  })
}
