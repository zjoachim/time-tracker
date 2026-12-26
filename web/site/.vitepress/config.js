import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'Time Tracker',
  description: 'Windows 程序使用时间追踪器：按秒记录前台程序，数据只存本机',
  lang: 'zh-CN',
  base: '/',

  head: [['link', { rel: 'icon', type: 'image/svg+xml', href: 'favicon.svg' }]],

  appearance: 'dark',

  // 首页首屏点云：给 hero 动态块稳定文件名，并只在首页 HTML 里提前发起 modulepreload。
  // 文档页不输出这条预载，仍不会下载 three / 点云代码。
  transformHead({ pageData }) {
    if (pageData.relativePath === 'index.md') {
      return [
        ['link', { rel: 'modulepreload', href: 'assets/chunks/hero.js' }],
        ['link', { rel: 'modulepreload', href: 'assets/chunks/hero-boot.js' }],
      ]
    }
  },

  vite: {
    build: {
      // three 走本地打包（不再从 unpkg CDN 拉），只在首页按需加载
      chunkSizeWarningLimit: 1200,
      rollupOptions: {
        output: {
          chunkFileNames(chunk) {
            const id = String(chunk.facadeModuleId || '').replace(/\\/g, '/')
            if (id.endsWith('/hero/index.js')) return 'assets/chunks/hero.js'
            if (id.endsWith('/hero/boot.js')) return 'assets/chunks/hero-boot.js'
            return 'assets/chunks/[name]-[hash].js'
          },
        },
      },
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
          { text: '最新版 v4（Windows 10/11）', link: 'TimeTracker-v4.zip' },
          { text: 'v3（Python，旧版）', link: 'AppTimer-v3.zip' },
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

