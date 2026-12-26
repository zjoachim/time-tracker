// Lucian UX/UI Prompt #275 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#275
// 右侧目录跟随标记，移植自 Lucian UX/UI Prompt #275（MIT License）。
// VitePress 自带的 .outline-marker 只贴在“最后越过视口顶部的标题”上，固定 18px 高。
// 这里改成：竖条从当前屏内第一个露出的章节拉到最后一个，章节露多少就覆盖多少；
// 露出最多的那一项文字加深；点击条目仍由 VitePress 自身平滑滚动处理。
let raf = 0
let bound = false

function collect() {
  const container = document.querySelector('.VPDocAsideOutline .content')
  if (!container) return null
  let marker = container.querySelector('.tt-toc-marker')
  if (!marker) {
    marker = document.createElement('div')
    marker.className = 'tt-toc-marker'
    marker.setAttribute('aria-hidden', 'true')
    container.appendChild(marker)
  }
  const links = Array.prototype.slice.call(container.querySelectorAll('a.outline-link'))
  return { container: container, marker: marker, links: links }
}

function decodeId(a) {
  let id = a.getAttribute('href') || ''
  if (id.charAt(0) === '#') id = id.slice(1)
  if (!id) return ''
  try { return decodeURIComponent(id) } catch (e) { return id }
}

function draw() {
  raf = 0
  const ctx = collect()
  if (!ctx) return
  const marker = ctx.marker
  const links = ctx.links
  if (!links.length) { marker.style.opacity = '0'; return }

  const items = []
  for (let i = 0; i < links.length; i++) {
    links[i].classList.remove('tt-on')
    const el = document.getElementById(decodeId(links[i]))
    if (el) items.push({ a: links[i], el: el })
  }
  if (!items.length) { marker.style.opacity = '0'; return }

  const scrollY = window.scrollY
  const viewBottom = scrollY + window.innerHeight
  const docHeight = Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0)
  const tops = items.map(function (it) { return it.el.getBoundingClientRect().top + scrollY })

  let first = -1, last = -1, best = -1, bestV = 0
  for (let i = 0; i < items.length; i++) {
    const a = tops[i]
    const b = i + 1 < items.length ? tops[i + 1] : docHeight
    const h = Math.max(b - a, 1)
    const vis = Math.max(0, Math.min(b, viewBottom) - Math.max(a, scrollY)) / h
    if (vis > 0.12) { if (first < 0) first = i; last = i }
    if (vis > bestV) { bestV = vis; best = i }
  }
  if (best < 0) best = 0
  if (first < 0) { first = last = best }
  items[best].a.classList.add('tt-on')

  const cRect = ctx.container.getBoundingClientRect()
  const r0 = items[first].a.getBoundingClientRect()
  const r1 = items[last].a.getBoundingClientRect()
  const y0 = r0.top - cRect.top + 2
  const y1 = r1.bottom - cRect.top - 2
  marker.style.transform = 'translateY(' + y0.toFixed(1) + 'px)'
  marker.style.height = Math.max(8, y1 - y0).toFixed(1) + 'px'
  marker.style.opacity = '1'
}

function schedule() { if (!raf) raf = requestAnimationFrame(draw) }

export function initTocMarker() {
  if (typeof window === 'undefined') return
  // 等页面 load（Vue hydration 完成）后再往 outline 里插标记，避免 hydration mismatch
  if (document.readyState !== 'complete') {
    window.addEventListener('load', function () { initTocMarker() }, { once: true })
    return
  }
  if (!bound) {
    bound = true
    window.addEventListener('scroll', schedule, { passive: true })
    window.addEventListener('resize', schedule, { passive: true })
    window.addEventListener('hashchange', schedule)
  }
  // 路由切换后 Vue 会重建 outline，等两帧再量；再补两次兜底
  requestAnimationFrame(schedule)
  requestAnimationFrame(function () { requestAnimationFrame(schedule) })
  setTimeout(schedule, 150)
  setTimeout(schedule, 500)
}
