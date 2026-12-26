# 源代码

Time Tracker 有两代值得留下的公开源码：**v4** 用 Rust 重写，把界面、采集、存储与动效放进一个原生可执行文件；**v3** 是最后一代 Python 实现，用 Pillow 把仪表一帧一帧画出来。两代都是一次较大的更新，因此各留一份完整档案，在上面的阅览室切换阅读，不重复贴两份目录。

<div class="tt-src-specs" role="list" aria-label="v4 技术规格速览">
  <div class="tt-spec" role="listitem"><span>LANGUAGE</span><strong>Rust · edition 2024</strong><small>原生编译，无解释器运行时</small></div>
  <div class="tt-spec" role="listitem"><span>INTERFACE</span><strong>Win32 GDI</strong><small>900×680 自绘画布，无 WebView</small></div>
  <div class="tt-spec" role="listitem"><span>STORAGE</span><strong>SQLite · WAL</strong><small>rusqlite bundled，数据只在本地</small></div>
  <div class="tt-spec" role="listitem"><span>RELEASE</span><strong>Cargo · 单文件</strong><small>约 5.1MB，约 6.6MB 常驻</small></div>
</div>

<nav class="tt-src-index" aria-label="本页索引">
  <a href="#reader"><span>01</span>双版本源码阅览室</a>
  <a href="#v4"><span>02</span>v4 · Rust 原生实现</a>
  <a href="#v3"><span>03</span>v3 · Python 自绘实现</a>
  <a href="#compare"><span>04</span>两代对照</a>
  <a href="#v2"><span>05</span>更早的 v2</a>
  <a href="#build"><span>06</span>构建与发布</a>
  <a href="#license"><span>07</span>许可证</a>
</nav>

## 双版本源码阅览室 {#reader}

同一套只读界面，两套真实文件。**v4** 收录 `v4/src`、`Cargo.toml` 与 `build.rs`，共 24 个文件、约 1.74 万行 Rust 与构建配置；**v3** 保留 Python 应用、界面、工具、打包脚本共 46 个文件、6,619 行。左侧筛选与上下方向键切换两代都可用。

<div class="tt-arch">
  <input class="tt-arch-radio" type="radio" name="tt-arch" id="tt-arch-v4" checked>
  <input class="tt-arch-radio" type="radio" name="tt-arch" id="tt-arch-v3">
  <div class="tt-arch-switch" role="tablist" aria-label="选择源码档案版本">
    <label for="tt-arch-v4" role="tab"><span>v4</span><strong>Rust 原生重写</strong><small>24 FILES · RUST / WIN32 GDI</small></label>
    <label for="tt-arch-v3" role="tab"><span>v3</span><strong>Python 自绘实现</strong><small>46 FILES · PYTHON / PILLOW</small></label>
  </div>
  <div class="tt-arch-panels">
    <div class="tt-arch-panel" data-arch="v4"><div id="tt-src-browser-v4" class="tt-src-browser" data-version="v4" data-state="loading"><div class="tt-sb-loading"><span>正在装载 v4 源文件索引…</span></div></div></div>
    <div class="tt-arch-panel" data-arch="v3"><div id="tt-src-browser-v3" class="tt-src-browser" data-version="v3" data-state="loading"><div class="tt-sb-loading"><span>正在装载 v3 源文件索引…</span></div></div></div>
  </div>
</div>

## v4：Rust 原生重写，也重做动效 {#v4}

v4 的两条主线是 **Rust 重写** 与 **动效优化**：不是给 v3 套一层壳，而是把每个运行时职责重新落到 Rust 和 Win32 上，同时围绕状态变化重做整套过渡。入口 `src/main.rs` 只做模块装配与两种启动路径：正常运行时启动监督采集与消息循环；传入 `--render-tabs` 时不创建窗口，直接把九个页面渲染为 PNG，供 DPI、可读性和像素回归检查。

<div class="tt-v4-grid">
  <article><span>A / DRAW</span><h3>窗口、自绘与动效</h3><p><code>win.rs</code> 管理固定尺寸窗口、前台检测、输入与 DPI；<code>render.rs</code> 提供抗锯齿圆角、路径、文字与合成；<code>pages.rs</code> 是九页布局，<code>ui.rs</code> 驱动事件循环与补间，<code>anim.rs</code> 实现缓动与弹簧。<code>theme.rs</code> 管色板，<code>flipclock.rs</code> 独立绘制全屏翻页时钟。</p></article>
  <article><span>B / SIGNAL</span><h3>采集、节拍与监督</h3><p><code>collector.rs</code> 用前台事件立即结算并以一秒节拍兜底；<code>audio.rs</code> 识别空闲时的持续出声；<code>supervisor.rs</code> 监督采集线程，异常退出后指数退避自愈，停止时等待最后一段落库；<code>startup.rs</code> 管理当前用户的开机自启。</p></article>
  <article><span>C / STORE</span><h3>数据、迁移与报表</h3><p><code>db.rs</code> 以 bundled SQLite 保存应用、天、小时三张表；<code>config.rs</code> 解析可回退的数据目录；<code>legacy.rs</code> 读取 v3 的 <code>v3.db</code> 与更早的 v2 桌面记录；<code>pdf.rs</code> 把日报排成 A4 位图页并写入最小 PDF；<code>tray/toast.rs</code> 是托盘不可用时的自绘提示。</p></article>
  <article><span>D / BUILD</span><h3>图标与发布</h3><p><code>build.rs</code> 在编译期调用 Windows 资源工具，把八档表盘图标编进 exe；<code>icons.rs</code> 与 <code>iconart.rs</code> 为运行期窗口、托盘和应用列表准备图标；<code>mem.rs</code> 记录工作集读数。<code>Cargo.toml</code> 的 release 配置启用体积优化、LTO、单代码生成单元与 unwind。</p></article>
</div>


<div class="tt-motion-lab" data-motion-lab>
  <div class="tt-ml-head">
    <div><span class="tt-ml-kicker">V4 / MOTION SPECIMEN · 网页复刻试片</span><h3>动效不是装饰，是状态变化的连续说明</h3></div>
    <button type="button" class="tt-ml-motion" data-ml-motion aria-pressed="false">动效：开</button>
  </div>
  <p class="tt-ml-lead">v4 的另一半工作是把原生界面的状态切换做顺：方向要能解释变化，数值要能看出从哪来、到哪去；同时尊重系统的减弱动效。下面这块用同一套缓动与节奏在网页里复刻三个代表场景，不是录屏。</p>
  <div class="tt-ml-grid">
    <section class="tt-ml-card tt-ml-pages">
      <span class="tt-ml-no">A / PAGE</span><h4>方向性切页</h4>
      <div class="tt-ml-tabs" role="tablist" aria-label="动效试片页签"><button type="button" role="tab" aria-selected="true" class="is-active" data-ml-tab>概览</button><button type="button" role="tab" aria-selected="false" data-ml-tab>累计</button><button type="button" role="tab" aria-selected="false" data-ml-tab>季度</button><i aria-hidden="true"></i></div>
      <div class="tt-ml-pane" data-ml-pane><strong data-ml-title>总览今日节奏</strong><p data-ml-text>阅读一段说明，页面从右侧滑入 12px；返回时方向相反，与下划线滑动一致。</p></div>
      <small>页签指示器约 320ms 滑动，内容向切换方向滑入；减弱动效时直接到位。</small>
    </section>
    <section class="tt-ml-card tt-ml-chart">
      <span class="tt-ml-no">B / MORPH</span><h4>图表从旧值长到新值</h4>
      <div class="tt-ml-range"><button type="button" class="is-active" data-ml-range="today">今日</button><button type="button" data-ml-range="cumulative">累计</button><b data-ml-total>3h 08m</b></div>
      <div class="tt-ml-bars" aria-label="动效试片柱状图"><i data-ml-bar style="--h:64%"></i><i data-ml-bar style="--h:41%"></i><i data-ml-bar style="--h:26%"></i><i data-ml-bar style="--h:15%"></i><i data-ml-bar style="--h:8%"></i></div>
      <small>切换今日 / 累计，柱高在数百毫秒内由旧值连续插值到新值，不从零重播；猛降的数字也不做逐位乱跳。</small>
    </section>
    <section class="tt-ml-card tt-ml-feedback">
      <span class="tt-ml-no">C / FEEDBACK</span><h4>行、按钮与提示各自有分寸</h4>
      <div class="tt-ml-row"><i></i><span>悬停一行</span><small>进入 120ms · 离开 160ms 淡出</small></div>
      <div class="tt-ml-actions"><button type="button" class="tt-ml-pill" data-ml-pill aria-pressed="true"><i aria-hidden="true"></i><span>已开启</span></button><button type="button" class="tt-ml-notify" data-ml-notify>收一次托盘提醒</button></div>
      <div class="tt-ml-toast" data-ml-toast role="status"><b>番茄钟</b><span>专注结束，起来休息 5 分钟。</span></div>
      <small>状态按钮中性填充从左向右约 180ms 铺开；提示从下 12px 上滑进入，不抢占正在阅读的内容。</small>
    </section>
  </div>
</div>

## v3：Python 直接画出来的仪表 {#v3}

v3 的出发点是把 v2 的 Web 技术栈全部拿走：没有 Vue、没有 ECharts、没有浏览器子进程。窗口仍然是原生 tkinter，但内容不再交给控件库排版，而是用 Pillow 在整个画布上画完再贴上去。三条环形点云轨迹、圆角卡片、胶囊、进度条和环形图全部是自绘形状；形状用 2 倍超采样再按 LANCZOS 缩回，文字在缩放完成后直接绘制以保持清晰。

<div class="tt-v3-flow" aria-label="v3 每帧的绘制顺序">
  <div><b>01</b><span>读快照</span><small>应用 / 天 / 小时 + 实时收集</small></div>
  <div><b>02</b><span>布局</span><small>按逻辑尺寸与 DPI 计算矩形</small></div>
  <div><b>03</b><span>超采样绘制</span><small>Pillow 画底色、圆角、弧线与图表</small></div>
  <div><b>04</b><span>文字与贴图</span><small>LANCZOS 缩放后直绘文字，贴回 tkinter</small></div>
</div>

v3 的完整文件都在上方阅览室：`app/` 是配置、SQLite、采集线程与各页绘制，`app/ui/` 是九个页面与主题，`tools/` 是校验脚本，`v3/run.py` 是入口，`build.bat` 负责打包。它是 Python 3.14 实现，单文件 exe 内仍带解释器与 Pillow。

## 两代对照 {#compare}

同一套产品定义，两种工程路径。这里只列真正变化的部分：

| | v3 · Python 自绘 | v4 · Rust 原生 |
|---|---|---|
| 语言与界面 | Python 3.14，Pillow 画布贴到 tkinter | Rust edition 2024，Win32 GDI 直接绘制 |
| 运行时 | PyInstaller 单文件，首次启动解包运行库 | 原生单文件，无解释器、无 WebView |
| 常驻内存 | 约 50MB | 主界面私有工作集约 6.6MB；全屏翻页时钟约 14MB 临时占用 |
| 发布体积 | zip 约 30.7MB，解压 exe 约 31MB | exe 约 5.1MB，zip 约 2.3MB |
| 页面 | 九页，环形图、列表、饼图/柱图 | 九页重绘 + 全屏翻页时钟，增加方向性转场、图表数值变形与焦点环 |
| 数据 | SQLite `v3.db` 三表 | 同 schema，`time-tracker.db`，首次启动自动迁移 v3 / v2 |
| 报告 | 文本可搜索的 PDF | 整页位图 PDF；可读可打印，不可搜索复制 |

## 更早的 v2 {#v2}

<div class="tt-src-legacy">
  <span class="tt-legacy-tag">ARCHIVE / V2</span>
  <p>v2 是「Python HTTP 服务 + Vue 3 + ECharts + Edge 无边框窗口」的架构，源码留在仓库的 <code>v2/frontend/</code> 与 <code>v2/app/</code>。它常驻约 <strong>360MB</strong>，大头是 WebView2 子进程：当时为了界面漂亮、图表表现力强，选了 Web 前端方案，把心思几乎都放在观感上，<strong>性能与效率被放到了后面</strong>。回头看，这是为美观付出的昂贵代价。v3 因此改用 Python 自绘，把内存降到约 50MB；v4 再换成 Rust + Win32 GDI，继续把轻量当作硬约束，同时补回动效与原生交互。</p>
</div>

## 构建与发布 {#build}

两代都可以从源码重新构建。v4 只需 Rust 工具链；v3 要 Python 3.14、Pillow 与 PyInstaller。

```bash
# v4：Rust 直接编译，产物是原生单文件
cd v4
cargo build --release
# target/release/time-tracker.exe

# v3：PyInstaller 打包；build.bat 同时保留目录版与单文件版脚本
py -3.14 -m PyInstaller v3\AppTimer.spec --noconfirm --distpath v3\dist-onefile
```

对外分发的是未签名的便携 zip（v4 约 2.3MB、v3 约 30.7MB）。完整构建记录与验收证据在仓库的 `docs/`，版本历史见 [GitHub Releases](https://github.com/zjoachim/time-tracker/releases)。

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
      <ul><li>免费下载、安装、自用</li><li>原样分享官方安装包或官方下载链接（保留许可与版权声明）</li></ul>
    </section>
    <section class="tt-lic-col tt-lic-no">
      <h4><span>禁止</span>不可以</h4>
      <ul><li>商用（销售、捆绑、付费服务、企业内部生产性使用）</li><li>修改 / 反编译 / 反汇编</li><li>再发布源码或衍生版本</li><li>拿它的名称与图标给自己背书</li></ul>
    </section>
  </div>
  <div class="tt-lic-foot">
    <p>完整条款见仓库根目录的 <a href="https://github.com/zjoachim/time-tracker/blob/main/LICENSE" target="_blank" rel="noreferrer">LICENSE ↗</a></p>
    <p>程序内使用的第三方组件（v4 的 rusqlite / SQLite、windows、winit、image 等；v3 的 Python、Pillow、fpdf2、PyInstaller 等）遵循各自的许可。</p>
  </div>
</div>
