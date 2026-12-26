// 源代码页：只读源码浏览器（按页懒加载，不进入首页包体）
// 文件内容来自 public/source/ 下的实际 v3 源码副本；manifest 提供分组、行数与原始文件链接。

const TOKEN_RE = /(#[^\n]*|"""[\s\S]*|'''[\s\S]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b(?:and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield|True|False|None)\b|\b(?:0[xX][0-9a-fA-F]+|\d+(?:\.\d+)?)\b)/g
const KEYWORDS = new Set('and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield True False None'.split(' '))
const fileCache = new Map()
const manifestCache = new Map()
const manifestLoading = new Map()
let activePath = ''
let loadSeq = 0

function esc(s) {
  return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

function highlightLine(raw) {
  let out = '', last = 0, m
  TOKEN_RE.lastIndex = 0
  while ((m = TOKEN_RE.exec(raw))) {
    if (m.index > last) out += esc(raw.slice(last, m.index))
    const t = m[0]
    let cls = 'tok-k'
    if (t.charAt(0) === '#') cls = 'tok-c'
    else if (t.charAt(0) === '"' || t.charAt(0) === "'") cls = 'tok-s'
    else if (!KEYWORDS.has(t)) cls = 'tok-n'
    out += '<span class="' + cls + '">' + esc(t) + '</span>'
    last = m.index + t.length
  }
  out += esc(raw.slice(last))
  return out
}

const RUST_RE = /(\/\/[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b(?:as|async|await|break|const|continue|crate|dyn|else|enum|extern|false|fn|for|if|impl|in|let|loop|match|mod|move|mut|pub|ref|return|self|Self|static|struct|super|trait|true|type|unsafe|use|where|while|i8|i16|i32|i64|isize|u8|u16|u32|u64|usize|f32|f64|bool|str|String|Vec|Option|Result|Ok|Err|Some|None)\b|\b(?:0x[0-9a-fA-F_]+|[0-9][0-9_]*(?:\.[0-9_]+)?(?:[iu](?:8|16|32|64|size)|f(?:32|64))?)\b)/g
const RUST_KW = new Set('as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while i8 i16 i32 i64 isize u8 u16 u32 u64 usize f32 f64 bool str String Vec Option Result Ok Err Some None'.split(' '))
function highlightRust(raw) {
  let out = '', last = 0, m
  RUST_RE.lastIndex = 0
  while ((m = RUST_RE.exec(raw))) {
    if (m.index > last) out += esc(raw.slice(last, m.index))
    const t = m[0]; let cls = 'tok-n'
    if (t.indexOf('//') === 0) cls = 'tok-c'
    else if (t.charAt(0) === '"' || t.charAt(0) === "'") cls = 'tok-s'
    else if (RUST_KW.has(t)) cls = 'tok-k'
    out += '<span class="' + cls + '">' + esc(t) + '</span>'; last = m.index + t.length
  }
  out += esc(raw.slice(last)); return out
}
function renderCode(text, lang) {
  const src = String(text).replace(/\r\n?/g, '\n').replace(/\n$/, '')
  const lines = src.split('\n')
  const out = new Array(lines.length)
  for (let i = 0; i < lines.length; i++) {
    out[i] = '<span class="line"><span class="ln" aria-hidden="true">' + (i + 1) + '</span><span class="lc">' + (lang === 'rust' ? highlightRust(lines[i]) : highlightLine(lines[i])) + '</span></span>'
  }
  return out.join('')
}

function getManifest(version) {
  if (manifestCache.has(version)) return Promise.resolve(manifestCache.get(version))
  if (manifestLoading.has(version)) return manifestLoading.get(version)
  const file = version === 'v3' ? 'manifest-v3.json' : 'manifest-v4.json'
  const p = fetch(new URL('source/' + file, document.baseURI).href, { cache: 'force-cache' })
    .then(function (r) { if (!r.ok) throw new Error('manifest ' + r.status); return r.json() })
    .then(function (m) { manifestCache.set(version, m); return m })
    .catch(function (e) { manifestLoading.delete(version); throw e })
  manifestLoading.set(version, p)
  return p
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch (e) {
    const ta = document.createElement('textarea')
    ta.value = text
    ta.setAttribute('readonly', '')
    ta.style.position = 'fixed'
    ta.style.left = '-9999px'
    document.body.appendChild(ta)
    ta.select()
    let ok = false
    try { ok = document.execCommand('copy') } catch (err) { ok = false }
    ta.remove()
    return ok
  }
}

function shellHtml(m) {
  const tree = m.groups.map(function (g) {
    const items = g.files.map(function (f) {
      return '<button type="button" class="tt-sb-file" data-path="' + esc(f.path) + '" title="' + esc(f.path) + '"><span class="tt-sb-fname">' + esc(f.name) + '</span><span class="tt-sb-flines">' + f.lines + '</span></button>'
    }).join('')
    return '<details class="tt-sb-group" data-group="' + esc(g.id) + '" open><summary><span>' + esc(g.label) + '</span><small>' + esc(g.title) + '</small><em>' + g.files.length + '</em></summary><div class="tt-sb-files">' + items + '</div></details>'
  }).join('')
  return [
    '<div class="tt-sb-bar"><div class="tt-sb-brand"><i aria-hidden="true"></i><span>SOURCE READER</span><small>/ v3 · 只读</small></div><div class="tt-sb-stats">' + m.totalFiles + ' FILES · ' + m.totalLines.toLocaleString('en-US') + ' LINES · ' + (m.totalBytes / 1024).toFixed(1) + ' KB</div></div>',
    '<aside class="tt-sb-side" aria-label="源文件导航">',
    '<div class="tt-sb-filter-wrap"><input class="tt-sb-filter" type="search" placeholder="筛选文件…" aria-label="筛选源文件" autocomplete="off" spellcheck="false"><kbd>' + m.totalFiles + '</kbd></div>',
    '<div class="tt-sb-tree" role="navigation" aria-label="v3 源文件列表">' + tree + '<p class="tt-sb-empty" hidden>没有匹配的文件</p></div>',
    '</aside>',
    '<section class="tt-sb-main" aria-label="源码内容">',
    '<div class="tt-sb-filebar"><div class="tt-sb-path"><span class="tt-sb-dir"></span><strong class="tt-sb-name"></strong></div><div class="tt-sb-tools"><span class="tt-sb-lang"></span><span class="tt-sb-ln"></span><button type="button" class="tt-sb-copy">复制源码</button><a class="tt-sb-raw" href="#" target="_blank" rel="noopener">原文件 ↗</a></div></div>',
    '<div class="tt-sb-scroll" tabindex="0" aria-label="完整源码"><pre class="tt-sb-pre"><code class="tt-sb-code"></code></pre></div>',
    '</section>'
  ].join('').replace('/ v3 · 只读', '/ ' + m.version + ' · 只读').replace('aria-label="v3 源文件列表"', 'aria-label="' + m.version + ' 源文件列表"')
}

export async function mountSourceBrowser(rootArg) {
  const root = rootArg || document.getElementById('tt-src-browser')
  if (!root || root.dataset.mounted === '1') return
  root.dataset.mounted = '1'
  root.dataset.state = 'loading'
  const version = root.dataset.version || 'v4'
  let seqCounter = 0
  root.innerHTML = '<div class="tt-sb-loading"><i aria-hidden="true"></i><span>正在装载 ' + version + ' 源文件索引…</span></div>'
  let m
  try { m = await getManifest(version) } catch (e) {
    root.dataset.state = 'error'
    root.innerHTML = '<div class="tt-sb-loading"><span>源文件索引加载失败，请刷新重试。</span></div>'
    return
  }
  root.dataset.state = 'ready'
  root.innerHTML = shellHtml(m)
  const fileMap = new Map()
  m.groups.forEach(function (g) { g.files.forEach(function (f) { fileMap.set(f.path, f) }) })
  const filter = root.querySelector('.tt-sb-filter')
  const tree = root.querySelector('.tt-sb-tree')
  const empty = root.querySelector('.tt-sb-empty')
  const dirEl = root.querySelector('.tt-sb-dir')
  const nameEl = root.querySelector('.tt-sb-name')
  const langEl = root.querySelector('.tt-sb-lang')
  const lineEl = root.querySelector('.tt-sb-ln')
  const rawEl = root.querySelector('.tt-sb-raw')
  const copyBtn = root.querySelector('.tt-sb-copy')
  const scroller = root.querySelector('.tt-sb-scroll')
  const codeEl = root.querySelector('.tt-sb-code')
  const main = root.querySelector('.tt-sb-main')

  async function selectFile(path) {
    const f = fileMap.get(path)
    if (!f) return
    activePath = path
    const seq = ++seqCounter
    root.querySelectorAll('.tt-sb-file').forEach(function (b) {
      const on = b.dataset.path === path
      b.classList.toggle('is-active', on)
      if (on) b.setAttribute('aria-current', 'true'); else b.removeAttribute('aria-current')
    })
    dirEl.textContent = f.dir + '/'
    nameEl.textContent = f.name
    langEl.textContent = f.lang === 'python' ? 'PY' : f.lang === 'rust' ? 'RS' : f.lang === 'toml' ? 'TOML' : f.lang === 'bat' ? 'BAT' : f.lang.toUpperCase()
    lineEl.textContent = f.lines + ' 行 · ' + (f.bytes / 1024).toFixed(1) + ' KB'
    rawEl.href = new URL(f.url, document.baseURI).href
    rawEl.setAttribute('download', f.name)
    copyBtn.disabled = true
    copyBtn.textContent = '读取中…'
    codeEl.innerHTML = '<span class="tt-sb-wait">// 正在读取 ' + esc(f.path) + ' …</span>'
    main.dataset.loading = '1'
    try {
      let text = fileCache.get(path)
      if (!text) {
        const res = await fetch(new URL(f.url, document.baseURI).href, { cache: 'force-cache' })
        if (!res.ok) throw new Error('source ' + res.status)
        text = await res.text()
        fileCache.set(path, text)
      }
      if (seq !== seqCounter || !root.isConnected) return
      codeEl.innerHTML = renderCode(text, f.lang)
      scroller.scrollTop = 0
      copyBtn.disabled = false
      copyBtn.textContent = '复制源码'
      copyBtn.dataset.path = path
      main.dataset.loading = '0'
    } catch (e) {
      if (seq !== seqCounter) return
      codeEl.innerHTML = '<span class="tt-sb-wait">// 读取失败，请检查网络后重试</span>'
      copyBtn.textContent = '复制源码'
      main.dataset.loading = '0'
    }
  }

  tree.addEventListener('click', function (e) {
    const b = e.target.closest ? e.target.closest('.tt-sb-file') : null
    if (b) selectFile(b.dataset.path)
  })
  tree.addEventListener('keydown', function (e) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    const list = Array.prototype.slice.call(root.querySelectorAll('.tt-sb-file')).filter(function (b) { return !b.hidden })
    const i = list.indexOf(document.activeElement)
    if (i < 0 || !list.length) return
    e.preventDefault()
    const n = list[(i + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length]
    n.focus()
    selectFile(n.dataset.path)
  })
  filter.addEventListener('input', function () {
    const q = filter.value.trim().toLowerCase()
    let shown = 0
    root.querySelectorAll('.tt-sb-group').forEach(function (g) {
      let c = 0
      g.querySelectorAll('.tt-sb-file').forEach(function (b) {
        const hit = !q || b.dataset.path.toLowerCase().indexOf(q) >= 0
        b.hidden = !hit
        if (hit) c++
      })
      g.hidden = c === 0
      if (q && c) g.open = true
      shown += c
    })
    empty.hidden = shown > 0
  })
  copyBtn.addEventListener('click', async function () {
    const path = copyBtn.dataset.path || activePath
    const text = fileCache.get(path)
    if (!text) return
    const ok = await copyText(text)
    copyBtn.textContent = ok ? '已复制 ' + text.length.toLocaleString('en-US') + ' 字符' : '复制失败'
    copyBtn.classList.toggle('is-done', ok)
    setTimeout(function () { if (copyBtn.isConnected) { copyBtn.textContent = '复制源码'; copyBtn.classList.remove('is-done') } }, 1800)
  })
  selectFile(m.default)
}
