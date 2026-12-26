# 源代码

当前发布 **v4** 用 Rust 重写：原生窗口由 Win32 GDI 直接绘制，采集、SQLite、托盘与自绘界面都在同一个约 5MB 的可执行文件里，不再依赖 Python、Pillow、PyInstaller 或 WebView2。源码位于仓库的 [v4 目录](https://github.com/zjoachim/time-tracker/tree/main/v4)。

<div class="tt-src-specs" role="list" aria-label="v4 技术规格速览">
  <div class="tt-spec" role="listitem"><span>LANGUAGE</span><strong>Rust · edition 2024</strong><small>原生编译，无解释器运行时</small></div>
  <div class="tt-spec" role="listitem"><span>INTERFACE</span><strong>Win32 GDI</strong><small>900×680 自绘画布，无 WebView</small></div>
  <div class="tt-spec" role="listitem"><span>STORAGE</span><strong>SQLite · WAL</strong><small>rusqlite bundled，数据只在本地</small></div>
  <div class="tt-spec" role="listitem"><span>RELEASE</span><strong>Cargo · 单文件 exe</strong><small>约 5.1MB，无需首次解包</small></div>
</div>

v4 的源码按职责分成二十余个模块：`src/win.rs` 处理 Win32 窗口、前台检测与输入；`collector.rs` 与 `supervisor.rs` 负责事件采集、自愈与同步落库；`pages.rs`、`render.rs`、`ui.rs`、`anim.rs` 组成自绘界面与动效；`db.rs`、`legacy.rs` 管理 SQLite 与旧数据迁移；`flipclock.rs` 实现全屏翻页时钟；`tray.rs`、`icons.rs`、`theme.rs`、`pdf.rs` 补齐托盘、图标、主题与报表。

> **档案说明**：v4 仍在收尾，以下保留上一代 v3（Python + Pillow + tkinter）的完整源码阅览室与构造记录，作为可对照的历史档案；它不是 v4 的实现。v4 的目录结构、单测与验收记录见仓库 [docs](https://github.com/zjoachim/time-tracker/tree/main/docs) 与 [v4/README](https://github.com/zjoachim/time-tracker/tree/main/v4)。

<nav class="tt-src-index" aria-label="v3 源码档案索引">
  <a href="#reader"><span>01</span>v3 源码阅览室</a>
  <a href="#modules"><span>02</span>v3 目录结构</a>
  <a href="#rendering"><span>03</span>v3 界面怎么画</a>
  <a href="#collection"><span>04</span>v3 采集怎么算</a>
  <a href="#storage"><span>05</span>v3 数据</a>
  <a href="#packaging"><span>06</span>v3 打包</a>
  <a href="#legacy"><span>07</span>更早的 v2</a>
  <a href="#license"><span>08</span>许可证</a>
</nav>

## v3 源码阅览室 {#reader}

上一代的完整档案，不是节选。左侧按目录选择文件，右侧显示该文件的完整源码；支持筛选、键盘切换、复制当前文件与打开原文件。全部为 v3 公开发布版本的实际文件，只读浏览。

<div id="tt-src-browser" class="tt-src-browser" data-state="loading"><div class="tt-sb-loading"><span>正在装载源文件索引…</span></div></div>

## v3 目录结构 {#modules}

<div class="tt-src-map" role="list" aria-label="v3 目录结构">
  <article class="tt-map-card tt-map-main" role="listitem">
    <header class="tt-map-head">
      <div><span class="tt-map-tag">CORE / v3/app</span><h3>应用内核</h3></div>
      <span class="tt-map-count">12 模块 + ui/</span>
    </header>
    <div class="tt-map-groups">
      <section class="tt-map-group">
        <h4><span>DRAW</span>绘制与窗口</h4>
        <ul>
          <li><code>theme.py</code><p>设计令牌 + 帧合成器（超采样、文字直绘、DPI）</p></li>
          <li><code>window.py</code><p>Tk 窗口、刷新循环、鼠标与滚轮分发</p></li>
        </ul>
      </section>
      <section class="tt-map-group">
        <h4><span>SIGNAL</span>采集信号</h4>
        <ul>
          <li><code>collector.py</code><p>SetWinEventHook 事件驱动采集</p></li>
          <li><code>foreground.py</code><p>前台进程名（含 UWP 穿透）</p></li>
          <li><code>audio.py</code><p>默认播放设备是否在出声（Core Audio）</p></li>
        </ul>
      </section>
      <section class="tt-map-group">
        <h4><span>STORE</span>数据与迁移</h4>
        <ul>
          <li><code>db.py</code><p>SQLite：应用 / 天 / 小时三张表</p></li>
          <li><code>config.py</code><p>设置读写（v3-settings.json）</p></li>
          <li><code>store.py</code><p>只读查询（带 mtime 缓存）</p></li>
          <li><code>import_v2.py</code><p>旧版 JSON 导入</p></li>
          <li><code>migrate.py</code><p>数据目录迁移（复制 + 逐文件校验）</p></li>
        </ul>
      </section>
      <section class="tt-map-group">
        <h4><span>SYSTEM</span>输出与系统</h4>
        <ul>
          <li><code>export.py</code><p>PDF 报告（fpdf2 + 微软雅黑，惰性导入）</p></li>
          <li><code>tray.py</code><p>原生 Shell_NotifyIconW 托盘</p></li>
        </ul>
      </section>
    </div>
  </article>
  <div class="tt-map-side">
    <article class="tt-map-card" role="listitem">
      <header class="tt-map-head">
        <div><span class="tt-map-tag">ENTRY / &amp; TOOLS</span><h3>入口与工具</h3></div>
      </header>
      <ul class="tt-map-list">
        <li><code>run.py</code><p>打包入口（处理 PyInstaller 的临时目录）</p></li>
        <li><code>tools/</code><p>无窗口预览渲染、自动化验收脚本</p></li>
      </ul>
    </article>
    <article class="tt-map-card tt-map-ui" role="listitem">
      <header class="tt-map-head">
        <div><span class="tt-map-tag">INTERFACE / v3/app/ui</span><h3>界面页面</h3></div>
      </header>
      <ul class="tt-map-list">
        <li><code>shell.py</code><p>顶栏 + tab 导航</p></li>
        <li><code>pages.py</code><p>页面注册表</p></li>
        <li><code>...</code><p>概览 / 累计 / 图表 / 时段 / 趋势 / 分类 / 历史 / 番茄钟 / 设置</p></li>
      </ul>
    </article>
  </div>
</div>

## v3 界面怎么画 {#rendering}

<div class="tt-src-pipe" role="list" aria-label="一帧的绘制流程">
  <div class="tt-pipe-step" role="listitem"><span class="tt-pipe-no">01</span><strong>超采样画形状</strong><p><code>Frame</code> 先在放大的画布上画形状。</p></div>
  <div class="tt-pipe-step" role="listitem"><span class="tt-pipe-no">02</span><strong>缩到目标尺寸</strong><p>用 <code>Image.LANCZOS</code> 把画布缩到目标像素尺寸。</p></div>
  <div class="tt-pipe-step" role="listitem"><span class="tt-pipe-no">03</span><strong>逐条直绘文字</strong><p>缩小后再按目标字号逐条画文字，保证小字清晰。</p></div>
  <div class="tt-pipe-step" role="listitem"><span class="tt-pipe-no">04</span><strong>贴进 Tk 画布</strong><p>封成 <code>tk.PhotoImage</code> 贴帧；数据没变就跳过这一帧。</p></div>
</div>

所有圆角、胶囊、扇形都走 `Frame` 的封装，页面里不直接调 `ImageDraw`，这样配色和超采样参数只在一处生效。

<p class="tt-src-codecap"><span>app/theme.py</span><span>finish() · 节选</span></p>

```python
# app/theme.py 节选
def finish(self):
    pw, ph = pixel_size()
    img = self.img.resize((pw, ph), Image.LANCZOS)
    d = ImageDraw.Draw(img)
    for x, y, s, size, color, anchor, spacing, mono, bold, light, centered in self._texts:
        ...
```

## v3 采集怎么算 {#collection}

前台切换走系统事件，不轮询窗口：

<p class="tt-src-codecap"><span>app/collector.py</span><span>SetWinEventHook · 节选</span></p>

```python
# app/collector.py 节选
EVENT_SYSTEM_FOREGROUND = 0x0003
WINEVENT_OUTOFCONTEXT = 0x0000

user32.SetWinEventHook.restype = c_void_p
self._hook_ref = WINEVENTPROC(self._on_foreground)
self._hook = user32.SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND,
                                    0, self._hook_ref, 0, 0, WINEVENT_OUTOFCONTEXT)
```

<div class="tt-src-fact">
  <span class="tt-src-fact-tag">写入节奏</span>
  <p>回到窗口后按秒累加，应用切换、退出时强制落盘，平时缓冲 <strong>5 秒</strong>一写。</p>
</div>

## v3 数据 {#storage}

<div class="tt-src-ledger">
  <div class="tt-ledger-top">
    <div>
      <span class="tt-ledger-label">LOCAL DATABASE / 本机数据库</span>
      <code class="tt-ledger-path">{数据目录}\v3.db</code>
    </div>
    <span class="tt-ledger-mode">SQLite · WAL 模式</span>
  </div>
  <div class="tt-ledger-tables">
    <div><code>app</code><strong>应用</strong><span>名字、别名、分类</span></div>
    <div><code>day</code><strong>每天</strong><span>每天每应用秒数</span></div>
    <div><code>hour</code><strong>每小时</strong><span>每小时每应用秒数</span></div>
  </div>
  <div class="tt-ledger-rule">
    <span>WRITE CLAMP / 写入路径钳制</span>
    <p>单天 <code>86400</code> 秒 · 单小时 <code>3600</code> 秒；<strong>累计值不钳制。</strong></p>
  </div>
</div>

## v3 打包 {#packaging}

<p class="tt-src-codecap"><span>v3/build.bat</span><span>目录版与单文件版</span></p>

```bat
v3\build.bat                      :: 目录版，产物 v3\dist\AppTimer\
py -3.14 -m PyInstaller v3\AppTimer.spec --noconfirm \
    --distpath v3\dist-onefile --workpath v3\build-onefile   :: 单文件版
```

<div class="tt-src-release">
  <div><span>对外分发</span><strong>AppTimer-v3.zip</strong><p>发的是单文件版 <code>v3\dist-onefile\AppTimer.exe</code>，装进 <code>AppTimer-v3.zip</code> 再分发。</p></div>
  <div><span>签名状态</span><strong>未签名 · 走压缩包分发</strong><p>exe 没有代码签名，网页直接下发会被浏览器拦截；压缩包不会触发。</p></div>
</div>

## 更早的 v2 {#legacy}

<div class="tt-src-legacy">
  <span class="tt-legacy-tag">ARCHIVE / V2</span>
  <p>v2 是「Python HTTP 服务 + Vue 3 前端 + Edge 无边框窗口」的架构，源码留在仓库的 <code>v2/frontend/</code> 与 <code>v2/app/</code> 目录，本页不再展开。</p>
</div>

## 许可证 {#license}

<div class="tt-src-license">
  <div class="tt-lic-head">
    <span class="tt-lic-tag">LICENSE / SOURCE-AVAILABLE</span>
    <h3>源码可见，但不是 OSI 开源。</h3>
    <p>Time Tracker <strong>源码可见（source-available）</strong>，采用自定义许可：源码公开可读，但不是 OSI 定义的开源协议。</p>
  </div>
  <div class="tt-lic-grid">
    <section class="tt-lic-col tt-lic-yes">
      <h4><span>允许</span>可以</h4>
      <ul>
        <li>免费下载、安装、自用</li>
        <li>原样分享官方安装包或官方下载链接（保留许可与版权声明）</li>
      </ul>
    </section>
    <section class="tt-lic-col tt-lic-no">
      <h4><span>禁止</span>不可以</h4>
      <ul>
        <li>商用（销售、捆绑、付费服务、企业内部生产性使用）</li>
        <li>修改 / 反编译 / 反汇编</li>
        <li>再发布源码或衍生版本</li>
        <li>拿它的名称与图标给自己背书</li>
      </ul>
    </section>
  </div>
  <div class="tt-lic-foot">
    <p>完整条款见仓库根目录的 <a href="https://github.com/zjoachim/time-tracker/blob/main/LICENSE" target="_blank" rel="noreferrer">LICENSE ↗</a></p>
    <p>程序内使用的第三方组件（Python、Pillow、fpdf2、PyInstaller 等）仍遵循各自的许可。</p>
  </div>
</div>
