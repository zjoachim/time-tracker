// 极小的入口壳：theme/index.js 只动态 import 这个文件。
// VitePress 会把 app 入口的 dynamicImports 全部写进每页的 <link rel=modulepreload>，
// 所以真正的重模块（three + hero）必须在这层再动态 import，文档页才不会下 789KB。
export function loadHero() {
  return import('./index.js')
}
