---
layout: home
title: Time Tracker

hero:
  name: Time Tracker
  text: Windows程序使用时间追踪器
  tagline: Rust 原生 · 9 个页面 · 常驻内存约 7MB
  actions:
    - theme: brand
      text: 下载（Windows 10/11）
      link: TimeTracker-v4.zip
    - theme: alt
      text: 使用指南
      link: /guide
    - theme: alt
      text: GitHub Releases
      link: https://github.com/zjoachim/time-tracker/releases
---

<style>
:root {
  --vp-home-hero-name-color: transparent;
  --vp-home-hero-name-background: -webkit-linear-gradient(120deg, #aaa, #fff);
}

#hero-clock-canvas {
  position: fixed; left: 0; top: 0;
  width: 67vw; height: 100vh;
  z-index: 0; pointer-events: none;
}
.VPHome { max-width: none !important; }
.VPHero {
  margin-left: 67vw !important; width: 33vw !important;
  height: 100vh; display: flex; align-items: center;
}
.VPHero .container { max-width: none !important; margin: 0 2rem; }
.VPHero .main { text-align: left; padding-left: 0.5rem; }
.VPHero .name { font-size: 2.4rem !important; letter-spacing: 0.06em; }
.VPHero .text {
  font-size: 1.1rem !important; white-space: nowrap;
  margin-left: -0.3rem;
}
.VPHero .tagline { text-align: left; font-size: 0.85rem !important; }
.VPHero .actions { justify-content: flex-start; }

@media (max-width: 768px) {
  html, body { overflow: auto !important; }
  #hero-clock-canvas { width: 100vw !important; height: 42vh !important; }
  .VPHero {
    margin-left: 0 !important; width: 100vw !important;
    height: auto !important; min-height: 100vh;
    position: relative; top: 0 !important;
    display: flex; align-items: flex-start;
    padding: 44vh 1.25rem 2rem !important; box-sizing: border-box;
  }
  .VPHero .container { margin: 0 !important; width: 100%; }
  .VPHero .main { padding-left: 0 !important; }
  .VPHero .name { font-size: 1.8rem !important; }
  .VPHero .text { font-size: 1rem !important; white-space: normal !important; margin-left: 0 !important; }
  .VPHero .tagline { font-size: 0.8rem !important; }
  .VPHero .actions { justify-content: flex-start; flex-wrap: wrap; }
}
</style>

<div class="tt-home-content">

  <section class="tt-section tt-panel tt-paper" id="features" data-no="02">
    <div class="tt-wrap" data-fig="FIG. 02 · FEATURE MATRIX / 06 CHANNELS">
      <p class="tt-kicker">FEATURES</p>
      <h2 class="tt-h2 tt-rv-auto">一块屏幕，看清电脑把时间花在哪</h2>
      <p class="tt-lead tt-rv-auto">Rust 原生重写：9 个页面、事件驱动采集、SQLite 本地存储。不联网、不登录、不上传，数据只写进你的硬盘。</p>
      <div class="tt-bento">
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3.25" y="4.25" width="17.5" height="15.5"/><path d="M9.08 4.25v15.5M14.92 4.25v15.5M3.25 9.42h17.5M3.25 14.58h17.5"/><rect x="11.1" y="10.9" width="1.8" height="1.8" fill="currentColor" stroke="none"/><path d="M1 7h1.25M1 17h1.25M21.75 7H23M21.75 17H23"/></svg></span>
            <h3>9 个页面，一屏总览</h3>
          </div>
          <p>概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。今日总时长、目标进度、应用排行在主屏一眼看全。</p>
          <div class="tt-chips">
            <span>概览</span><span>累计</span><span>图表</span><span>时段</span><span>趋势</span><span>分类</span><span>历史</span><span>番茄钟</span><span>设置</span>
          </div>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.75"/><circle cx="12" cy="12" r="6.2" stroke-dasharray="1.1 2.55"/><path d="M12 12 16.4 8.6"/><circle cx="12" cy="12" r="1.15" fill="currentColor" stroke="none"/><path d="M12 2v2.1M22 12h-2.1M12 22v-2.1M2 12h2.1"/></svg></span>
            <h3>事件驱动采集</h3>
          </div>
          <p>前台窗口一换就立即结算，另有 1 秒节拍兜底。UWP 系统应用会穿透到真实进程，同样记得到。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><ellipse cx="12" cy="5.5" rx="7.25" ry="2.9"/><path d="M4.75 5.5v6.2c0 1.6 3.25 2.9 7.25 2.9s7.25-1.3 7.25-2.9V5.5"/><path d="M4.75 11.7v6.2c0 1.6 3.25 2.9 7.25 2.9s7.25-1.3 7.25-2.9v-6.2"/><ellipse cx="12" cy="5.5" rx="2.6" ry=".95"/><circle cx="7" cy="12" r=".55" fill="currentColor" stroke="none"/><circle cx="7" cy="18" r=".55" fill="currentColor" stroke="none"/><path d="M21.5 9.5h1.25M21.5 13.5h1.25M21.5 17.5h1.25"/></svg></span>
            <h3>本地 SQLite</h3>
          </div>
          <p>应用、天、小时三张表存在 <code>time-tracker.db</code>；数据只在本机，导出 PDF 报告也不经过任何服务器。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3.25 17.5a8.75 8.75 0 0 1 17.5 0"/><path d="M12 17.5l4.9-5.4"/><circle cx="12" cy="17.5" r="1.25" fill="currentColor" stroke="none"/><path d="M6.2 11.4l1.2 1.2M17.8 11.4l-1.2 1.2M12 6.7v1.8M3.25 17.5h2.2M18.55 17.5h2.2"/><path d="M8.4 17.5h7.2" stroke-opacity=".4"/></svg></span>
            <h3>每日目标</h3>
          </div>
          <p>概览页大数字下面是预算进度条：没超出是绿，超出整条转红，剩余或超出精确到分钟。超出当天只提醒一次。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="13.25" r="7.25"/><circle cx="12" cy="13.25" r="4.8" stroke-dasharray=".55 2.45"/><path d="M12 9.4v3.85l2.7 1.55"/><path d="M9.2 3.25h5.6M12 3.25v2.75M17.9 7.5l1.4-1.4"/><circle cx="12" cy="13.25" r=".85" fill="currentColor" stroke="none"/><path d="M12 19.9v1.35"/></svg></span>
            <h3>番茄钟</h3>
          </div>
          <p>25 分钟专注、5 分钟休息，每 4 个番茄后长休息 15 分钟；切换页面照常倒计时，到点用托盘气泡提醒。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="6" width="7" height="12"/><rect x="14" y="6" width="7" height="12"/><path d="M10 12h4M12.2 10.1 14.1 12l-1.9 1.9"/><path d="M5.4 8.6h2.2M5.4 15.4h2.2M16.4 8.6h2.2M16.4 15.4h2.2"/><path d="M7.5 3.25h9M1 9.5v5M23 9.5v5"/></svg></span>
            <h3>数据位置可搬</h3>
          </div>
          <p>数据目录能改到任意位置，迁移时复制并逐文件校验；首次启动会自动接续 v2 / v3 的旧数据，无需手动搬运。</p>
        </article>
      </div>
    </div>
  </section>

  <section class="tt-section tt-metrics-section tt-panel" id="numbers">
    <div class="tt-kinetic" aria-hidden="true"><div class="tt-kinetic-track"><span>6.6 MB · RUST NATIVE · 50 MB · PYTHON ERA · 9 PAGES · LOCAL FIRST · </span><span>6.6 MB · RUST NATIVE · 50 MB · PYTHON ERA · 9 PAGES · LOCAL FIRST · </span></div></div>
    <div class="tt-wrap" data-fig="FIG. 03 · TELEMETRY / 04 READOUTS">
      <p class="tt-kicker">NUMBERS</p>
      <h2 class="tt-h2 tt-rv-auto">7MB 的 Rust 原生窗口，比上一代再轻约 7 倍</h2>
      <p class="tt-lead tt-rv-auto">v4 用 Rust 直接驱动 Win32 GDI：没有 Python 运行时，没有浏览器内核，5MB 单文件。</p>
      <div class="tt-metrics">
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="7">7</span><em>MB</em></div>
          <p>v4 常驻内存</p><small>私有工作集实测约 6.6MB</small>
        </div>
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="50">50</span><em>MB</em></div>
          <p>上一代 v3</p><small>Python + Pillow 自绘</small>
        </div>
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="9">9</span><em>页</em></div>
          <p>功能页面</p><small>一个窗口全部切换</small>
        </div>
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="5">5</span><em>MB</em></div>
          <p>单文件体积</p><small>免运行时，解压即用</small>
        </div>
      </div>
      <div class="tt-mem-bars tt-rv-auto" aria-label="常驻内存对比：Time Tracker v4 约 6.6MB，上一代 v3 约 50MB，更早的 v2 约 360MB">
        <div class="tt-mem-row"><span class="tt-mem-name">Time Tracker v4</span><span class="tt-mem-track"><i class="tt-mem-fill" style="--w:1.8%"></i></span><b class="tt-mem-val">6.6 MB</b></div>
        <div class="tt-mem-row"><span class="tt-mem-name">上一代 v3</span><span class="tt-mem-track"><i class="tt-mem-fill" style="--w:13.9%"></i></span><b class="tt-mem-val">50 MB</b></div>
        <div class="tt-mem-row"><span class="tt-mem-name">更早的 v2</span><span class="tt-mem-track"><i class="tt-mem-fill" style="--w:100%"></i></span><b class="tt-mem-val">360 MB</b></div>
      </div>
    </div>
  </section>

  <section class="tt-section tt-showcase-section tt-panel tt-paper" id="screens" data-no="04">
    <div class="tt-wrap">
      <div class="tt-show-head">
        <div class="tt-show-intro">
          <p class="tt-kicker">SCREENS</p>
          <h2 class="tt-h2 tt-rv-auto">Rust 原生，自绘九页</h2>
          <p class="tt-lead tt-rv-auto">九个页面共用一套设计令牌，自绘于 Win32 GDI 画布；顶栏还可切到全屏翻页时钟。3D 展台自动巡展，也可以点左侧页面名、拖拽或按方向键切换。截图为筛选后的历史数据，以暗色中性主题实机渲染。</p>
        </div>
        <div class="tt-show-meta" aria-hidden="true"><span class="tt-show-count"><b id="tt-show-current">01</b><i>/ 09</i></span><span class="tt-show-name" id="tt-show-name">概览</span></div>
      </div>
      <div class="tt-showcase">
        <div class="tt-show-nav" role="tablist" aria-label="应用页面切换" aria-orientation="vertical">
          <button class="tt-show-tab is-active" type="button" role="tab" aria-selected="true" tabindex="0" data-slide="0"><span class="tt-show-idx">01</span><span>概览</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="1"><span class="tt-show-idx">02</span><span>累计</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="2"><span class="tt-show-idx">03</span><span>图表</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="3"><span class="tt-show-idx">04</span><span>时段</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="4"><span class="tt-show-idx">05</span><span>趋势</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="5"><span class="tt-show-idx">06</span><span>分类</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="6"><span class="tt-show-idx">07</span><span>历史</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="7"><span class="tt-show-idx">08</span><span>番茄钟</span></button>
          <button class="tt-show-tab" type="button" role="tab" aria-selected="false" tabindex="-1" data-slide="8"><span class="tt-show-idx">09</span><span>设置</span></button>
        </div>
        <div class="tt-stage" tabindex="0" role="group" aria-roledescription="3D 截图轮播" aria-label="应用界面截图，可左右拖拽或按方向键切换">
          <div class="tt-shots" id="tt-shots">
            <figure class="tt-shot is-active"><img src="./shots/overview.png" alt="概览页" width="900" height="680" loading="lazy" decoding="async"><figcaption>概览<small>今日总时长 · 分类胶囊 · 应用排行</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/cumulative.png" alt="累计页" width="900" height="680" loading="lazy" decoding="async"><figcaption>累计<small>跨天排行 · 占比 · 进度条</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/chart.png" alt="图表页" width="900" height="680" loading="lazy" decoding="async"><figcaption>图表<small>环形图 + 柱状图 · 今日 / 累计</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/hours.png" alt="时段页" width="900" height="680" loading="lazy" decoding="async"><figcaption>时段<small>24 小时分布 · 7 天热力图</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/trend.png" alt="趋势页" width="900" height="680" loading="lazy" decoding="async"><figcaption>趋势<small>单应用近 14 天折线</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/category.png" alt="分类页" width="900" height="680" loading="lazy" decoding="async"><figcaption>分类<small>未分类 / 工作 / 学习 / 娱乐 / 社交 / 其他</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/history.png" alt="历史页" width="900" height="680" loading="lazy" decoding="async"><figcaption>历史<small>最近 30 天 · 选中看明细</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/pomodoro.png" alt="番茄钟页" width="900" height="680" loading="lazy" decoding="async"><figcaption>番茄钟<small>25 / 5 分钟，完成数累计</small></figcaption></figure>
            <figure class="tt-shot"><img src="./shots/settings.png" alt="设置页" width="900" height="680" loading="lazy" decoding="async"><figcaption>设置<small>数据位置 · 预算 · 采集参数</small></figcaption></figure>
          </div>
        </div>
      </div>
      <div class="tt-show-progress" aria-hidden="true"><i></i></div>
    </div>
  </section>

  <section class="tt-section tt-download-section tt-panel" id="download" data-no="05">
    <div class="tt-wrap">
      <div class="tt-download-card tt-rv-auto">
        <div class="tt-download-glow" aria-hidden="true"></div>
        <p class="tt-kicker">DOWNLOAD</p>
        <h2 class="tt-h2">下载 Time Tracker</h2>
        <p class="tt-lead">Windows 10 / 11 · 解压即用 · 不联网 · 不写注册表（除可选的开机自启）</p>
        <div class="tt-download-actions">
          <a class="tt-dl-btn" href="TimeTracker-v4.zip" title="TimeTracker-v4.zip · 2.3 MB">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11m0 0 4.2-4.2M12 15l-4.2-4.2M5 19.5h14"/></svg>
            <span>下载 TimeTracker-v4.zip</span>
            <em>2.3 MB</em>
          </a>
          <a class="tt-dl-alt" href="https://github.com/zjoachim/time-tracker/releases" target="_blank" rel="noreferrer">GitHub Releases ↗</a>
        </div>
        <dl class="tt-dl-meta">
          <div><dt>文件</dt><dd>TimeTracker-v4.zip（2.3 MB）</dd></div>
          <div><dt>内含</dt><dd>time-tracker.exe（5.1 MB 单文件）</dd></div>
          <div><dt>SHA-256</dt><dd><code class="tt-sha">6E02D5F8330F42C6A3F2F428D3269E1749063C769621CDAEA929A0FE8CE53A67</code><button class="tt-copy" type="button" data-copy="6E02D5F8330F42C6A3F2F428D3269E1749063C769621CDAEA929A0FE8CE53A67">复制</button></dd></div>
        </dl>
        <p class="tt-dl-note">v4 是 Rust 编译的原生可执行文件，无需安装 Python / WebView2。没有代码签名，所以以 zip 分发避免浏览器拦截；解开就是可执行文件。</p>
      </div>
      <footer class="tt-deck-footer">
        <div class="tt-livebar"><span>Time Tracker <b>v4.0</b></span><span>本地时间 <b class="tt-live-clock">--:--:--</b></span><span>纯本地 · 不联网</span></div>
        <p class="tt-deck-copy">Windows 程序使用时间追踪器 · 个人非商业免费使用</p>
      </footer>
    </div>
  </section>

</div>
