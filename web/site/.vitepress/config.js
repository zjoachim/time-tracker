import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'Time Tracker',
  description: 'Windows 程序使用时间追踪器：按秒记录前台程序，数据只存本机',
  lang: 'zh-CN',
  base: '/',

  head: [['link', { rel: 'icon', type: 'image/svg+xml', href: 'favicon.svg' }]],

  appearance: 'dark',

  vite: {
    build: {
      // three 的 chunk 接近 800KB，放宽体积告警阈值（它只在首页按需加载）
      chunkSizeWarningLimit: 1200,
    }
  },

  themeConfig: {
    logo: null,

    nav: [
      { text: '首页', link: '/' },
      { text: '使用指南', link: '/guide' },
      { text: '常见问题', link: '/faq' },
      { text: '更新日志', link: '/changelog' },
      { text: '源代码', link: '/source' },
      { text: '反馈', link: 'https://github.com/zjoachim/time-tracker/issues' },
      {
        text: '下载',
        items: [
          { text: '最新版（Windows 10/11）', link: 'AppTimer-v3.zip' },
          { text: 'v2（Win11，旧版）', link: 'AppTimer-v2.exe' },
          { text: 'v1（Win10，旧版）', link: 'AppTimer-v1.exe' },
          { text: 'GitHub Releases', link: 'https://github.com/zjoachim/time-tracker/releases' },
        ],
      },
    ],

    socialLinks: [],

    footer: {
      message: 'Windows 程序使用时间追踪器 · 个人非商业免费使用',
      copyright: 'Copyright © 2026',
    },


  },
})
