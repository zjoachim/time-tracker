import { GPUComputationRenderer } from 'three/addons/misc/GPUComputationRenderer.js'
import { NOISE_GLSL } from './glsl.js'

// GPGPU 流场：位置/速度存在浮点纹理里，每帧在 GPU 上积分（curl 噪声 + 回弹 + 指针吸引）
const POSITION_SHADER = /* glsl */ `
uniform float uDelta;
void main() {
  vec2 uv = gl_FragCoord.xy / resolution.xy;
  vec4 pos = texture2D(texturePosition, uv);
  vec3 vel = texture2D(textureVelocity, uv).xyz;
  pos.xyz += vel * uDelta;
  gl_FragColor = pos;
}
`

const VELOCITY_SHADER = /* glsl */ `
uniform float uTime;
uniform float uDelta;
uniform sampler2D uHome;
uniform vec3 uPointer;
uniform float uPointerPower;

${NOISE_GLSL}

void main() {
  vec2 uv = gl_FragCoord.xy / resolution.xy;
  vec3 p = texture2D(texturePosition, uv).xyz;
  vec3 v = texture2D(textureVelocity, uv).xyz;
  vec3 home = texture2D(uHome, uv).xyz;

  vec3 flow = curlNoise(p * 0.3 + vec3(0.0, uTime * 0.05, uTime * 0.02));
  vec3 spring = (home - p) * 0.55;

  vec3 d = uPointer - p;
  float dist = length(d) + 0.001;
  vec3 pull = (d / dist) * uPointerPower * 2.2 / (1.0 + dist * dist * 0.45);

  v += (flow * 0.95 + spring + pull) * uDelta;
  v *= exp(-1.1 * uDelta);
  gl_FragColor = vec4(v, 0.0);
}
`

const POINT_VERT = /* glsl */ `
uniform sampler2D uPos;
uniform float uPointScale;
uniform float uTime;
attribute vec2 aRef;
varying float vA;

void main() {
  vec3 p = texture2D(uPos, aRef).xyz;
  vec4 mv = modelViewMatrix * vec4(p, 1.0);
  float rnd = fract(sin(dot(aRef, vec2(37.0, 17.0))) * 43758.5453);
  gl_PointSize = (0.55 + 1.3 * rnd) * uPointScale * (300.0 / max(-mv.z, 0.001));
  vA = 0.45 + 0.4 * sin(uTime * 1.1 + rnd * 60.0);
  gl_Position = projectionMatrix * mv;
}
`

const POINT_FRAG = /* glsl */ `
uniform vec3 uColor;
uniform float uOpacity;
varying float vA;

void main() {
  vec2 q = gl_PointCoord - 0.5;
  float d = length(q);
  if (d > 0.5) discard;
  float soft = smoothstep(0.5, 0.03, d);
  gl_FragColor = vec4(uColor, soft * soft * uOpacity * vA);
}
`

export function createDust(THREE, renderer, { size = 128, color = '#9fb6ff', opacity = 0.3 } = {}) {
  const count = size * size
  const gpu = new GPUComputationRenderer(size, size, renderer)

  const posTex = gpu.createTexture()
  const velTex = gpu.createTexture()
  const homeData = new Float32Array(count * 4)
  const posData = posTex.image.data
  const velData = velTex.image.data

  for (let i = 0; i < count; i++) {
    const u = Math.random() * 2 - 1
    const th = Math.random() * Math.PI * 2
    const r = 2.7 + Math.pow(Math.random(), 0.65) * 2.0
    const s = Math.sqrt(1 - u * u)
    const x = Math.cos(th) * s * r
    const y = Math.sin(th) * s * r
    const z = u * r * 0.42
    posData[i * 4] = homeData[i * 4] = x
    posData[i * 4 + 1] = homeData[i * 4 + 1] = y
    posData[i * 4 + 2] = homeData[i * 4 + 2] = z
    posData[i * 4 + 3] = homeData[i * 4 + 3] = 1
    velData[i * 4] = velData[i * 4 + 1] = velData[i * 4 + 2] = 0
    velData[i * 4 + 3] = 1
  }

  const home = new THREE.DataTexture(homeData, size, size, THREE.RGBAFormat, THREE.FloatType)
  home.needsUpdate = true

  const velVar = gpu.addVariable('textureVelocity', VELOCITY_SHADER, velTex)
  const posVar = gpu.addVariable('texturePosition', POSITION_SHADER, posTex)
  gpu.setVariableDependencies(velVar, [posVar, velVar])
  gpu.setVariableDependencies(posVar, [posVar, velVar])

  velVar.material.uniforms.uTime = { value: 0 }
  velVar.material.uniforms.uDelta = { value: 0 }
  velVar.material.uniforms.uHome = { value: home }
  velVar.material.uniforms.uPointer = { value: new THREE.Vector3(0, 0, 0) }
  velVar.material.uniforms.uPointerPower = { value: 0 }
  posVar.material.uniforms.uDelta = { value: 0 }

  const error = gpu.init()
  if (error) throw new Error('GPUComputationRenderer: ' + error)

  gpu.compute()

  // 渲染用的点集：aRef 指向纹理坐标，位置由 uPos 采样
  const refs = new Float32Array(count * 2)
  for (let i = 0; i < count; i++) {
    const x = i % size
    const y = Math.floor(i / size)
    refs[i * 2] = (x + 0.5) / size
    refs[i * 2 + 1] = (y + 0.5) / size
  }
  const geo = new THREE.BufferGeometry()
  geo.setAttribute('aRef', new THREE.BufferAttribute(refs, 2))
  geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(count * 3), 3))

  const uniforms = {
    uPos: { value: gpu.getCurrentRenderTarget(posVar).texture },
    uTime: { value: 0 },
    uPointScale: { value: 0.12 },
    uColor: { value: new THREE.Color(color) },
    uOpacity: { value: opacity },
  }
  const mat = new THREE.ShaderMaterial({
    uniforms,
    vertexShader: POINT_VERT,
    fragmentShader: POINT_FRAG,
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
  })
  const points = new THREE.Points(geo, mat)
  points.frustumCulled = false

  return {
    points,
    count,
    compute(delta, time, pointer, pointerPower) {
      velVar.material.uniforms.uTime.value = time
      velVar.material.uniforms.uDelta.value = delta
      posVar.material.uniforms.uDelta.value = delta
      if (pointer) velVar.material.uniforms.uPointer.value.copy(pointer)
      velVar.material.uniforms.uPointerPower.value = pointerPower
      gpu.compute()
      uniforms.uPos.value = gpu.getCurrentRenderTarget(posVar).texture
      uniforms.uTime.value = time
    },
    setPointScale(s) { uniforms.uPointScale.value = s },
    dispose() {
      geo.dispose(); mat.dispose(); home.dispose(); gpu.dispose && gpu.dispose()
    },
  }
}
