import { NOISE_GLSL } from './glsl.js'

// 三圈点云环：位置全在顶点着色器里算（curl 扰动 + 自转），CPU 每帧只更新几个 uniform
const VERT = /* glsl */ `
uniform float uTime;
uniform float uPulse;
uniform float uAmp;
uniform float uSpin;
uniform float uSeed;
uniform float uPointScale;
attribute float aSize;
attribute float aPhase;
attribute float aSeed;
varying float vTwinkle;
varying float vFade;

${NOISE_GLSL}

void main() {
  vec3 p = position;
  float a = uTime * uSpin + uSeed;
  float c = cos(a), s = sin(a);
  p = vec3(p.x * c + p.z * s, p.y, -p.x * s + p.z * c);
  vec3 flow = curlNoise(p * 0.42 + vec3(uSeed, uTime * 0.06, aSeed));
  p += flow * uAmp * (0.55 + 0.45 * sin(uTime * 0.7 + aPhase));

  vec4 mv = modelViewMatrix * vec4(p, 1.0);
  float tw = 0.55 + 0.45 * sin(uTime * (0.9 + aSeed * 0.8) + aPhase);
  gl_PointSize = aSize * (0.7 + 0.5 * tw) * uPointScale * (300.0 / max(-mv.z, 0.001));
  vTwinkle = tw;
  vFade = clamp(((-mv.z) - 5.0) / 9.0, 0.0, 1.0);
  gl_Position = projectionMatrix * mv;
}
`

const FRAG = /* glsl */ `
uniform vec3 uColor;
uniform float uOpacity;
uniform float uPulse;
varying float vTwinkle;
varying float vFade;

void main() {
  vec2 q = gl_PointCoord - 0.5;
  float d = length(q);
  if (d > 0.5) discard;
  float soft = smoothstep(0.5, 0.04, d);
  float a = soft * soft * uOpacity * vTwinkle * (1.0 - 0.45 * vFade) * uPulse;
  gl_FragColor = vec4(uColor, a);
}
`

const RING_DEFS = [
  { radius: 2.3, tilt: [0.32, 0.2, 0.12], spin: 0.055, amp: 0.055, color: '#cfe0ff', opacity: 0.3 },
  { radius: 2.5, tilt: [-0.5, 0.55, -0.2], spin: -0.04, amp: 0.075, color: '#a9bcff', opacity: 0.22 },
  { radius: 2.72, tilt: [1.02, -0.35, 0.45], spin: 0.03, amp: 0.09, color: '#8ea4ff', opacity: 0.17 },
]

function makeGeometry(THREE, count, radius, tube) {
  const pos = new Float32Array(count * 3)
  const aSize = new Float32Array(count)
  const aPhase = new Float32Array(count)
  const aSeed = new Float32Array(count)
  for (let i = 0; i < count; i++) {
    const th = Math.random() * Math.PI * 2
    const dr = (Math.random() - 0.5) * 2 * tube + (Math.random() - 0.5) * 0.05
    pos[i * 3] = Math.cos(th) * (radius + dr)
    pos[i * 3 + 1] = Math.sin(th) * (radius + dr)
    pos[i * 3 + 2] = (Math.random() - 0.5) * 0.09
    aSize[i] = 0.45 + Math.pow(Math.random(), 2.2) * 2.4
    aPhase[i] = Math.random() * Math.PI * 2
    aSeed[i] = Math.random()
  }
  const geo = new THREE.BufferGeometry()
  geo.setAttribute('position', new THREE.BufferAttribute(pos, 3))
  geo.setAttribute('aSize', new THREE.BufferAttribute(aSize, 1))
  geo.setAttribute('aPhase', new THREE.BufferAttribute(aPhase, 1))
  geo.setAttribute('aSeed', new THREE.BufferAttribute(aSeed, 1))
  geo.boundingSphere = new THREE.Sphere(new THREE.Vector3(), radius + 1.2)
  return geo
}

export function createRings(THREE, { count = 14000 } = {}) {
  const group = new THREE.Group()
  const items = []

  for (let r = 0; r < RING_DEFS.length; r++) {
    const def = RING_DEFS[r]
    const geo = makeGeometry(THREE, count, def.radius, 0.05 + r * 0.012)
    const uniforms = {
      uTime: { value: 0 },
      uPulse: { value: 1 },
      uAmp: { value: def.amp },
      uSpin: { value: def.spin },
      uSeed: { value: r * 1.37 + 0.4 },
      uPointScale: { value: 0.11 },
      uColor: { value: new THREE.Color(def.color) },
      uOpacity: { value: def.opacity },
    }
    const mat = new THREE.ShaderMaterial({
      uniforms,
      vertexShader: VERT,
      fragmentShader: FRAG,
      transparent: true,
      depthWrite: false,
      depthTest: true,
      blending: THREE.AdditiveBlending,
    })
    const points = new THREE.Points(geo, mat)
    points.frustumCulled = false
    points.rotation.set(def.tilt[0], def.tilt[1], def.tilt[2])
    group.add(points)
    items.push({ points, uniforms })
  }

  return {
    group,
    items,
    update(time, pulse) {
      for (const it of items) {
        it.uniforms.uTime.value = time
        it.uniforms.uPulse.value = pulse
      }
    },
    setPointScale(s) {
      for (const it of items) it.uniforms.uPointScale.value = s
    },
    dispose() {
      for (const it of items) {
        it.points.geometry.dispose()
        it.points.material.dispose()
      }
    },
  }
}
