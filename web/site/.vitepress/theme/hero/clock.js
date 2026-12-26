// 钟面：刻度（InstancedMesh）、数字（Canvas 贴图）、三根指针（真时间）+ 轴心
function makeHandGeometry(THREE, len, tail, wBase, wTip) {
  const g = new THREE.BufferGeometry()
  const v = new Float32Array([
    -wBase, -tail, 0,
     wBase, -tail, 0,
     wTip,  len, 0,
    -wTip,  len, 0,
  ])
  g.setAttribute('position', new THREE.BufferAttribute(v, 3))
  g.setIndex([0, 1, 2, 0, 2, 3])
  return g
}

function makeNumeralsTexture(THREE, radius) {
  const SIZE = 1024
  const SPAN = (radius + 0.55) * 2   // 平面边长（世界单位）
  const px = SIZE / SPAN
  const c = document.createElement('canvas')
  c.width = c.height = SIZE
  const ctx = c.getContext('2d')
  if (!ctx) return null
  ctx.clearRect(0, 0, SIZE, SIZE)
  ctx.fillStyle = 'rgba(226,233,255,0.92)'
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'
  ctx.font = '300 ' + Math.round(0.26 * px) + 'px Inter, "PingFang SC", "Microsoft YaHei", sans-serif'
  const cx = SIZE / 2, cy = SIZE / 2
  const put = (text, x, y) => ctx.fillText(text, cx + x * px, cy - y * px)
  put('12', 0, radius)
  put('3', radius, 0)
  put('6', 0, -radius)
  put('9', -radius, 0)
  const tex = new THREE.CanvasTexture(c)
  tex.colorSpace = THREE.SRGBColorSpace
  tex.anisotropy = 4
  return { tex, span: SPAN }
}

export function createClock(THREE) {
  const group = new THREE.Group()
  const disposables = []

  // ── 刻度：60 个实例，5 的倍数长一些 ──
  const tickGeo = new THREE.BoxGeometry(1, 1, 1)
  const tickMat = new THREE.MeshBasicMaterial({ color: new THREE.Color('#dfe7ff'), toneMapped: false, transparent: true, opacity: 0.9 })
  const ticks = new THREE.InstancedMesh(tickGeo, tickMat, 60)
  const dummy = new THREE.Object3D()
  const TICK_R = 1.98
  for (let i = 0; i < 60; i++) {
    const a = (i / 60) * Math.PI * 2
    const major = i % 5 === 0
    dummy.position.set(Math.sin(a) * TICK_R, Math.cos(a) * TICK_R, 0)
    dummy.rotation.set(0, 0, -a)
    dummy.scale.set(major ? 0.05 : 0.02, major ? 0.2 : 0.085, 1)
    dummy.updateMatrix()
    ticks.setMatrixAt(i, dummy.matrix)
  }
  ticks.instanceMatrix.needsUpdate = true
  group.add(ticks)
  disposables.push(tickGeo, tickMat)

  // ── 数字 12 / 3 / 6 / 9 ──
  const num = makeNumeralsTexture(THREE, 1.52)
  if (num) {
    const plane = new THREE.PlaneGeometry(num.span, num.span)
    const mat = new THREE.MeshBasicMaterial({ map: num.tex, transparent: true, depthWrite: false, toneMapped: false, opacity: 0.85 })
    const mesh = new THREE.Mesh(plane, mat)
    mesh.position.z = 0.02
    group.add(mesh)
    disposables.push(plane, mat, num.tex)
  }

  // ── 指针 ──
  const handMat = (color, opacity) => new THREE.MeshBasicMaterial({
    color: new THREE.Color(color), transparent: true, opacity, toneMapped: false,
    depthWrite: false, blending: THREE.AdditiveBlending, side: THREE.DoubleSide,
  })
  const hourMat = handMat('#ffffff', 0.85)
  const minuteMat = handMat('#ffffff', 0.85)
  const secondMat = handMat('#ffb454', 0.95)

  const hour = new THREE.Mesh(makeHandGeometry(THREE, 0.95, 0.1, 0.06, 0.022), hourMat)
  const minute = new THREE.Mesh(makeHandGeometry(THREE, 1.48, 0.12, 0.042, 0.014), minuteMat)
  const second = new THREE.Mesh(makeHandGeometry(THREE, 1.86, 0.26, 0.013, 0.006), secondMat)
  hour.position.z = 0.04
  minute.position.z = 0.05
  second.position.z = 0.06
  group.add(hour, minute, second)
  disposables.push(hour.geometry, minute.geometry, second.geometry, hourMat, minuteMat, secondMat)

  // ── 轴心 ──
  const hubGeo = new THREE.CircleGeometry(0.085, 24)
  const hubMat = new THREE.MeshBasicMaterial({ color: new THREE.Color('#ffffff'), toneMapped: false, transparent: true, opacity: 0.95, depthWrite: false, blending: THREE.AdditiveBlending })
  const hub = new THREE.Mesh(hubGeo, hubMat)
  hub.position.z = 0.07
  const haloGeo = new THREE.RingGeometry(0.1, 0.24, 32)
  const haloMat = new THREE.MeshBasicMaterial({ color: new THREE.Color('#cfe0ff'), toneMapped: false, transparent: true, opacity: 0.16, depthWrite: false, blending: THREE.AdditiveBlending, side: THREE.DoubleSide })
  const halo = new THREE.Mesh(haloGeo, haloMat)
  halo.position.z = 0.07
  group.add(hub, halo)
  disposables.push(hubGeo, hubMat, haloGeo, haloMat)

  return {
    group,
    // 返回 0..1 的"整秒脉冲"，用于让全场的环跟着秒针呼吸
    update(now) {
      const s = now.getSeconds() + now.getMilliseconds() / 1000
      const m = now.getMinutes() + s / 60
      const h = (now.getHours() % 12) + m / 60
      const TAU = Math.PI * 2
      hour.rotation.z = -(h / 12) * TAU
      minute.rotation.z = -(m / 60) * TAU
      second.rotation.z = -(s / 60) * TAU
      const frac = s - Math.floor(s)
      const pulse = Math.exp(-frac * 7.5)
      secondMat.opacity = 0.78 + 0.22 * pulse
      return pulse
    },
    dispose() { for (const d of disposables) d.dispose && d.dispose() },
  }
}
