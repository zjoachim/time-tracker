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

/* 骨架屏：Three.js 加载前显示时钟轮廓呼吸动画 */
.VPHome::before {
  content: '';
  position: fixed; left: 0; top: 0;
  width: 67vw; height: 100vh;
  z-index: 0;
  background:
    radial-gradient(circle at 50% 50%, transparent 28%, rgba(255,255,255,0.12) 29%, rgba(255,255,255,0.12) 30.5%, transparent 31%),
    linear-gradient(55deg, transparent 49.5%, rgba(255,255,255,0.1) 49.5%, rgba(255,255,255,0.1) 50.5%, transparent 50.5%),
    linear-gradient(0deg, transparent 49.5%, rgba(255,255,255,0.08) 49.5%, rgba(255,255,255,0.08) 50.5%, transparent 50.5%);
  background-size: 100% 100%, 60% 60%, 50% 50%;
  background-position: center;
  background-repeat: no-repeat;
  animation: skeleton-breathe 1.5s ease-in-out infinite;
}
.VPHome.skeleton-loaded::before {
  display: none;
}
@keyframes skeleton-breathe {
  0%, 100% { opacity: 0.3; }
  50% { opacity: 0.6; }
}
@media (max-width: 768px) {
  .VPHome::before {
    width: 100vw; height: 42vh;
  }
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
  #hero-clock-canvas { display: none !important; }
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

  <section class="tt-section" id="features">
    <div class="tt-wrap">
      <p class="tt-kicker">FEATURES</p>
      <h2 class="tt-h2 tt-rv-auto">一块屏幕，看清电脑把时间花在哪</h2>
      <p class="tt-lead tt-rv-auto">9 个页面、事件驱动采集、SQLite 本地存储。不联网、不登录、不上传，数据只写进你的硬盘。</p>
      <div class="tt-bento">
        <article class="tt-card tt-card-wide tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M3.5 9h17M8 4.5v15"/></svg></span>
            <h3>9 个页面，一屏总览</h3>
          </div>
          <p>概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。今日总时长、目标进度、应用排行在主屏一眼看全。</p>
          <div class="tt-chips">
            <span>概览</span><span>累计</span><span>图表</span><span>时段</span><span>趋势</span><span>分类</span><span>历史</span><span>番茄钟</span><span>设置</span>
          </div>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.2"/><path d="M12 7.5V12l3 1.8"/></svg></span>
            <h3>事件驱动采集</h3>
          </div>
          <p>前台窗口一换就立即结算，另有 1 秒节拍兜底。UWP 系统应用会穿透到真实进程，同样记得到。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><ellipse cx="12" cy="6" rx="7" ry="3"/><path d="M5 6v6c0 1.7 3.1 3 7 3s7-1.3 7-3V6M5 12v6c0 1.7 3.1 3 7 3s7-1.3 7-3v-6"/></svg></span>
            <h3>本地 SQLite</h3>
          </div>
          <p>应用、天、小时三张表存在 <code>v3.db</code>；数据只在本机，导出 PDF 报告也不经过任何服务器。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 17.5 9.2 12l3.4 3.4L20 7.6"/><path d="M15 7.5h5v5"/></svg></span>
            <h3>每日目标</h3>
          </div>
          <p>概览页大数字下面是预算进度条：没超出是绿，超出整条转红，剩余或超出精确到分钟。超出当天只提醒一次。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="13" r="7"/><path d="M12 9.5V13l2.4 1.6M9.5 3.5h5"/></svg></span>
            <h3>番茄钟</h3>
          </div>
          <p>25 分钟专注、5 分钟休息，每 4 个番茄后长休息 15 分钟；切换页面照常倒计时，到点用托盘气泡提醒。</p>
        </article>
        <article class="tt-card tt-rv-auto">
          <div class="tt-card-head">
            <span class="tt-card-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7.5h10l2.5 2.5H20v8.5H4z"/><path d="M8 4.5h6"/></svg></span>
            <h3>数据位置可搬</h3>
          </div>
          <p>数据目录能改到任意位置，迁移时复制并逐文件校验；也能一键导入旧版 JSON，重复导入不会翻倍。</p>
        </article>
      </div>
    </div>
  </section>

  <section class="tt-section tt-metrics-section" id="numbers">
    <div class="tt-wrap">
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
    </div>
  </section>

  <section class="tt-section" id="screens">
    <div class="tt-wrap">
      <p class="tt-kicker">SCREENS</p>
      <h2 class="tt-h2 tt-rv-auto">原生窗口，深色自绘</h2>
      <p class="tt-lead tt-rv-auto">9 个页面共用一套设计令牌。以下为示例数据实机渲染。</p>
      <div class="tt-shots">
        <figure class="tt-shot tt-rv-auto"><img src="./shots/overview.png" alt="概览页" width="900" height="680" loading="lazy"><figcaption>概览<small>今日总时长 · 分类胶囊 · 应用排行</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/cumulative.png" alt="累计页" width="900" height="680" loading="lazy"><figcaption>累计<small>跨天排行 · 占比 · 进度条</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/chart.png" alt="图表页" width="900" height="680" loading="lazy"><figcaption>图表<small>环形图 + 柱状图 · 今日 / 累计</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/hours.png" alt="时段页" width="900" height="680" loading="lazy"><figcaption>时段<small>24 小时分布 · 7 天热力图</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/trend.png" alt="趋势页" width="900" height="680" loading="lazy"><figcaption>趋势<small>单应用近 14 天折线</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/category.png" alt="分类页" width="900" height="680" loading="lazy"><figcaption>分类<small>未分类 / 工作 / 学习 / 娱乐 / 社交 / 其他</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/history.png" alt="历史页" width="900" height="680" loading="lazy"><figcaption>历史<small>最近 30 天 · 选中看明细</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/pomodoro.png" alt="番茄钟页" width="900" height="680" loading="lazy"><figcaption>番茄钟<small>25 / 5 分钟，完成数累计</small></figcaption></figure>
        <figure class="tt-shot tt-rv-auto"><img src="./shots/settings.png" alt="设置页" width="900" height="680" loading="lazy"><figcaption>设置<small>数据位置 · 预算 · 采集参数</small></figcaption></figure>
      </div>
    </div>
  </section>

  <section class="tt-section tt-download-section" id="download">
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
    </div>
  </section>

</div>
