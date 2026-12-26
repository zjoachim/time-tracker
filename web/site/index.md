---
layout: home
title: Time Tracker

hero:
  name: Time Tracker
  text: Windows程序使用时间追踪器
  tagline: 解压即用，9 个页面，常驻内存约 50MB
  actions:
    - theme: brand
      text: 下载（Windows 10/11）
      link: AppTimer-v3.zip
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
      <p class="tt-lead tt-rv-auto">9 个页面、事件驱动采集、SQLite 本地存储。不联网、不登录、不上传，数据只写进你的硬盘。</p>
<div class="tt-exploded" data-mode="exploded" aria-label="Time Tracker 拆机图：把软件拆成六个可查看的部件">
  <div class="tt-xstage">
    <svg class="tt-xwires" viewBox="0 0 1120 428" aria-hidden="true">
      <g fill="none" stroke="#08090c" stroke-opacity=".4" stroke-width="1" stroke-dasharray="2 5">
        <path d="M302 66 H334 V138 H358"/>
        <path d="M302 278 H334 V246 H358"/>
        <path d="M792 68 H777 V130 H761"/>
        <path d="M792 211 H776 V202 H761"/>
        <path d="M792 349 H776 V272 H761"/>
      </g>
      <g fill="#08090c" fill-opacity=".55">
        <circle cx="302" cy="66" r="2.5"/><circle cx="302" cy="278" r="2.5"/>
        <circle cx="792" cy="68" r="2.5"/><circle cx="792" cy="211" r="2.5"/><circle cx="792" cy="349" r="2.5"/>
        <circle cx="358" cy="138" r="2.5"/><circle cx="358" cy="246" r="2.5"/><circle cx="761" cy="130" r="2.5"/><circle cx="761" cy="202" r="2.5"/><circle cx="761" cy="272" r="2.5"/>
      </g>
    </svg>
    <article class="tt-xpart tt-x-face is-active" data-code="01 / FACE · 9 PAGES" data-title="9 个页面，一屏总览" tabindex="0" style="--jx:0px;--jy:0px;--delay:0s">
      <span class="tt-x-tag">01 / FACE</span>
      <div class="tt-x-screen"><img src="./shots/overview.png" alt="Time Tracker v3 概览实机界面" width="900" height="680" loading="lazy" decoding="async"></div>
      <p class="tt-x-copy">概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。今日总时长、目标进度、应用排行在主屏一眼看全。</p>
    </article>
    <article class="tt-xpart tt-x-collector" data-code="02 / SENSOR · EVENT HOOK" data-title="事件驱动采集" tabindex="0" style="--jx:398px;--jy:112px;--delay:.06s">
      <div class="tt-x-device tt-x-body">
        <span class="tt-x-code">02 / SENSOR · EVENT HOOK</span>
        <h3>事件驱动采集</h3>
        <svg class="tt-xwave" viewBox="0 0 268 44" aria-hidden="true">
          <path d="M0 27 H268" fill="none" stroke="rgba(234,231,221,.24)" stroke-width="1" stroke-dasharray="2 4"/>
          <path d="M0 27 H31 L36 27 L41 9 L47 39 L52 27 H94 L100 27 L104 17 L109 27 H153 L158 27 L163 6 L169 38 L174 27 H215 L220 27 L224 15 L228 27 H268" fill="none" stroke="#f3f1e9" stroke-width="1.25" stroke-linejoin="miter"/>
          <circle class="tt-xpulse" cx="41" cy="9" r="2.2" fill="#fff"/>
          <circle class="tt-xpulse tt-xpulse-b" cx="104" cy="17" r="1.8" fill="#fff"/>
          <circle class="tt-xpulse tt-xpulse-c" cx="163" cy="6" r="2.4" fill="#fff"/>
          <circle class="tt-xpulse tt-xpulse-b" cx="224" cy="15" r="1.8" fill="#fff"/>
        </svg>
        <div class="tt-xwavefoot"><span>SetWinEventHook</span><span>1 s BEAT</span></div>
      </div>
      <p class="tt-x-copy">前台窗口一换就立即结算，另有 1 秒节拍兜底。UWP 系统应用会穿透到真实进程，同样记得到。</p>
    </article>
    <article class="tt-xpart tt-x-db" data-code="03 / STORE · LOCAL DISK" data-title="本地 SQLite" tabindex="0" style="--jx:416px;--jy:-66px;--delay:.12s">
      <div class="tt-x-device tt-x-body tt-x-slab">
        <svg class="tt-x-dbicon" viewBox="0 0 60 62" aria-hidden="true">
          <g fill="none" stroke="#f3f1e9" stroke-width="1.5">
            <ellipse cx="30" cy="11" rx="22" ry="7.5"/>
            <path d="M8 11v13c0 4.2 9.8 7.5 22 7.5s22-3.3 22-7.5V11"/>
            <path d="M8 24v13c0 4.2 9.8 7.5 22 7.5s22-3.3 22-7.5V24"/>
            <path d="M8 37v13c0 4.2 9.8 7.5 22 7.5s22-3.3 22-7.5V37"/>
          </g>
          <circle cx="43" cy="43" r="2.2" fill="#f3f1e9"/>
        </svg>
        <span class="tt-x-code">03 / STORE · LOCAL DISK</span>
        <h3>本地 SQLite</h3>
        <div class="tt-x-dbtable">
          <div><code>app</code><span>名字、别名、分类</span></div>
          <div><code>day</code><span>每天每应用秒数</span></div>
          <div><code>hour</code><span>每小时每应用秒数</span></div>
        </div>
        <div class="tt-x-dbfoot"><span>v3.db</span><span>WAL · LOCAL ONLY</span></div>
      </div>
      <p class="tt-x-copy">应用、天、小时三张表存在 v3.db；数据只在本机，导出 PDF 报告也不经过任何服务器。</p>
    </article>
    <article class="tt-xpart tt-x-goal" data-code="04 / GAUGE · DAILY TARGET" data-title="每日目标" tabindex="0" style="--jx:-220px;--jy:105px;--delay:.03s">
      <div class="tt-x-round tt-x-round-gauge">
        <svg viewBox="0 0 140 140" aria-hidden="true">
          <circle cx="70" cy="70" r="61" fill="none" stroke="rgba(234,231,221,.2)" stroke-width="1"/>
          <circle cx="70" cy="70" r="54" fill="none" stroke="rgba(234,231,221,.42)" stroke-width="5" stroke-dasharray="1.1 8.5"/>
          <circle cx="70" cy="70" r="46" fill="none" stroke="rgba(234,231,221,.2)" stroke-width="6"/>
          <circle cx="70" cy="70" r="46" fill="none" stroke="#f3f1e9" stroke-width="6" pathLength="100" stroke-dasharray="63 100" transform="rotate(135 70 70)"/>
          <line x1="70" y1="70" x2="102" y2="43" stroke="#f3f1e9" stroke-width="2.6" stroke-linecap="butt"/>
          <circle cx="70" cy="70" r="6" fill="#08090c" stroke="#f3f1e9" stroke-width="2"/>
          <circle cx="70" cy="70" r="2" fill="#f3f1e9"/>
          <text x="70" y="113" text-anchor="middle" fill="rgba(234,231,221,.58)" font-family="IBM Plex Mono, monospace" font-size="7.5" letter-spacing="1.2">DAILY</text>
        </svg>
      </div>
      <div class="tt-x-meta"><span class="tt-x-code">04 / GAUGE</span><h3>每日目标</h3><small>预算进度 · 超出只提醒一次</small></div>
      <p class="tt-x-copy">概览页大数字下面是预算进度条：没超出是绿，超出整条转红，剩余或超出精确到分钟。超出当天只提醒一次。</p>
    </article>
    <article class="tt-xpart tt-x-pomo" data-code="05 / TIMER · POMODORO" data-title="番茄钟" tabindex="0" style="--jx:-222px;--jy:-34px;--delay:.08s">
      <div class="tt-x-round tt-x-round-timer">
        <i class="tt-x-crown" aria-hidden="true"></i>
        <svg viewBox="0 0 140 140" aria-hidden="true">
          <circle cx="70" cy="75" r="57" fill="none" stroke="rgba(234,231,221,.2)" stroke-width="1"/>
          <circle cx="70" cy="75" r="49" fill="none" stroke="rgba(234,231,221,.23)" stroke-width="5" stroke-dasharray="1.2 8.2"/>
          <circle cx="70" cy="75" r="42" fill="none" stroke="rgba(234,231,221,.2)" stroke-width="3.5"/>
          <circle cx="70" cy="75" r="42" fill="none" stroke="#f3f1e9" stroke-width="3.5" pathLength="100" stroke-dasharray="68 100" transform="rotate(-90 70 75)"/>
          <text x="70" y="81" text-anchor="middle" fill="#f3f1e9" font-family="IBM Plex Mono, monospace" font-weight="600" font-size="20" letter-spacing="-.6">25:00</text>
          <text x="70" y="94" text-anchor="middle" fill="rgba(234,231,221,.55)" font-family="IBM Plex Mono, monospace" font-size="6.5" letter-spacing="1.3">FOCUS</text>
        </svg>
      </div>
      <div class="tt-x-meta"><span class="tt-x-code">05 / TIMER</span><h3>番茄钟</h3><small>25 / 5 分钟 · 每 4 轮长休 15 分钟</small></div>
      <p class="tt-x-copy">25 分钟专注、5 分钟休息，每 4 个番茄后长休息 15 分钟；切换页面照常倒计时，到点用托盘气泡提醒。</p>
    </article>
    <article class="tt-xpart tt-x-move" data-code="06 / PORT · DATA MIGRATION" data-title="数据位置可搬" tabindex="0" style="--jx:-341px;--jy:-181px;--delay:.14s">
      <div class="tt-x-device tt-x-portcard">
        <svg class="tt-x-porticon" viewBox="0 0 86 46" aria-hidden="true">
          <g fill="none" stroke="#f3f1e9" stroke-width="1.35">
            <rect x="2" y="11" width="24" height="24"/><rect x="60" y="11" width="24" height="24"/>
            <path d="M8 18h10M8 23h10M8 28h7M66 18h10M66 23h10M66 28h7" opacity=".52"/>
            <path d="M32 23h17M43 17l6 6-6 6"/>
            <path d="M52 31H33M38 26l-5 5 5 5" opacity=".38"/>
          </g>
        </svg>
        <div><span class="tt-x-code">06 / PORT · MIGRATION</span><h3>数据位置可搬</h3></div>
      </div>
      <p class="tt-x-copy">数据目录能改到任意位置，迁移时复制并逐文件校验；也能一键导入旧版 JSON，重复导入不会翻倍。</p>
    </article>
  </div>
  <div class="tt-xconsole">
    <span class="tt-xconsole-code">01 / FACE · 9 PAGES</span>
    <strong class="tt-xconsole-title">9 个页面，一屏总览</strong>
    <p class="tt-xconsole-desc">概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。今日总时长、目标进度、应用排行在主屏一眼看全。</p>
    <button class="tt-xtoggle" type="button" aria-label="合拢整机"><span class="tt-xtoggle-sign" aria-hidden="true">−</span><span class="tt-xtoggle-text">合拢整机</span></button>
  </div>
</div>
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
          <p>应用、天、小时三张表存在 <code>v3.db</code>；数据只在本机，导出 PDF 报告也不经过任何服务器。</p>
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
          <p>数据目录能改到任意位置，迁移时复制并逐文件校验；也能一键导入旧版 JSON，重复导入不会翻倍。</p>
        </article>
      </div>
    </div>
  </section>

  <section class="tt-section tt-metrics-section tt-panel" id="numbers">
    <div class="tt-kinetic" aria-hidden="true"><div class="tt-kinetic-track"><span>50 MB · LIGHTWEIGHT · 360 MB · HEAVY · 9 PAGES · LOCAL FIRST · </span><span>50 MB · LIGHTWEIGHT · 360 MB · HEAVY · 9 PAGES · LOCAL FIRST · </span></div></div>
    <div class="tt-wrap" data-fig="FIG. 03 · TELEMETRY / 04 READOUTS">
      <p class="tt-kicker">NUMBERS</p>
      <h2 class="tt-h2 tt-rv-auto">50MB 的原生窗口，比上一代轻 7 倍</h2>
      <p class="tt-lead tt-rv-auto">界面由 Python 直接绘制，不再背一个浏览器内核。</p>
      <div class="tt-metrics">
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="50">50</span><em>MB</em></div>
          <p>常驻内存</p><small>v3 实测约 50MB</small>
        </div>
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="360">360</span><em>MB</em></div>
          <p>上一代 v2</p><small>WebView2 子进程</small>
        </div>
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="9">9</span><em>页</em></div>
          <p>功能页面</p><small>一个窗口全部切换</small>
        </div>
        <div class="tt-metric tt-rv-auto">
          <div class="tt-metric-val"><span class="tt-num" data-count="31">31</span><em>MB</em></div>
          <p>安装包</p><small>解压即用，不写注册表</small>
        </div>
      </div>
      <div class="tt-mem-bars tt-rv-auto" aria-label="常驻内存对比：Time Tracker v3 约 50MB，上一代 v2 约 360MB">
        <div class="tt-mem-row"><span class="tt-mem-name">Time Tracker v3</span><span class="tt-mem-track"><i class="tt-mem-fill" style="--w:13.9%"></i></span><b class="tt-mem-val">50 MB</b></div>
        <div class="tt-mem-row"><span class="tt-mem-name">上一代 v2</span><span class="tt-mem-track"><i class="tt-mem-fill" style="--w:100%"></i></span><b class="tt-mem-val">360 MB</b></div>
      </div>
    </div>
  </section>

  <section class="tt-section tt-showcase-section tt-panel tt-paper" id="screens" data-no="04">
    <div class="tt-wrap">
      <div class="tt-show-head">
        <div class="tt-show-intro">
          <p class="tt-kicker">SCREENS</p>
          <h2 class="tt-h2 tt-rv-auto">原生窗口，深色自绘</h2>
          <p class="tt-lead tt-rv-auto">九个页面共用一套设计令牌。3D 展台自动巡展，也可以点左侧页面名、左右拖拽或按方向键切换。截图均为示例数据实机渲染。</p>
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
          <a class="tt-dl-btn" href="AppTimer-v3.zip" title="AppTimer-v3.zip · 30.7 MB">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11m0 0 4.2-4.2M12 15l-4.2-4.2M5 19.5h14"/></svg>
            <span>下载 AppTimer-v3.zip</span>
            <em>30.7 MB</em>
          </a>
          <a class="tt-dl-alt" href="https://github.com/zjoachim/time-tracker/releases" target="_blank" rel="noreferrer">GitHub Releases ↗</a>
        </div>
        <dl class="tt-dl-meta">
          <div><dt>文件</dt><dd>AppTimer-v3.zip（30.7 MB）</dd></div>
          <div><dt>内含</dt><dd>AppTimer-v3.exe（31 MB 单文件）</dd></div>
          <div><dt>SHA-256</dt><dd><code class="tt-sha">9C4CE5D9EF454E1808AA2430962AB0D6A7BA76A502EE3D34C03864510E9B0FBF</code><button class="tt-copy" type="button" data-copy="9C4CE5D9EF454E1808AA2430962AB0D6A7BA76A502EE3D34C03864510E9B0FBF">复制</button></dd></div>
        </dl>
        <p class="tt-dl-note">没有代码签名，所以以 zip 分发避免浏览器拦截；解开就是可执行文件。</p>
      </div>
      <footer class="tt-deck-footer">
        <div class="tt-livebar"><span>Time Tracker <b>v3.0.1</b></span><span>本地时间 <b class="tt-live-clock">--:--:--</b></span><span>纯本地 · 不联网</span></div>
        <p class="tt-deck-copy">Windows 程序使用时间追踪器 · 个人非商业免费使用</p>
      </footer>
    </div>
  </section>

</div>