import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js'
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js'
import { UnrealBloomPass } from 'three/addons/postprocessing/UnrealBloomPass.js'
import { AfterimagePass } from 'three/addons/postprocessing/AfterimagePass.js'
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js'
import { OutputPass } from 'three/addons/postprocessing/OutputPass.js'

// 暗角 + 细颗粒（在 OutputPass 之后，处理的是显示空间的值）
const GradeShader = {
  uniforms: {
    tDiffuse: { value: null },
    uTime: { value: 0 },
    uGrain: { value: 0.035 },
    uVignette: { value: 0.55 },
  },
  vertexShader: /* glsl */ `
    varying vec2 vUv;
    void main() {
      vUv = uv;
      gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
    }
  `,
  fragmentShader: /* glsl */ `
    uniform sampler2D tDiffuse;
    uniform float uTime;
    uniform float uGrain;
    uniform float uVignette;
    varying vec2 vUv;

    float hash(vec2 p) {
      return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
    }

    void main() {
      vec4 c = texture2D(tDiffuse, vUv);
      float n = hash(vUv * vec2(1920.0, 1080.0) + fract(uTime * 0.7) * 137.0) - 0.5;
      c.rgb += n * uGrain;
      float d = distance(vUv, vec2(0.5));
      float v = smoothstep(0.78, 0.18, d);
      c.rgb *= mix(1.0, 0.25 + 0.75 * v, uVignette);
      gl_FragColor = c;
    }
  `,
}

export function createPost(THREE, renderer, scene, camera, { w, h, samples = 4 } = {}) {
  const rt = new THREE.WebGLRenderTarget(Math.max(1, w), Math.max(1, h), {
    type: THREE.HalfFloatType,
    samples,
  })
  const composer = new EffectComposer(renderer, rt)

  composer.addPass(new RenderPass(scene, camera))

  const afterimage = new AfterimagePass(0.78)
  composer.addPass(afterimage)

  const bloom = new UnrealBloomPass(new THREE.Vector2(Math.max(1, w), Math.max(1, h)), 0.32, 0.5, 0.58)
  composer.addPass(bloom)

  composer.addPass(new OutputPass())

  const grade = new ShaderPass(GradeShader)
  composer.addPass(grade)

  return {
    composer,
    bloom,
    afterimage,
    grade,
    setTime(t) { grade.uniforms.uTime.value = t },
    setSize(width, height, pixelRatio) {
      if (pixelRatio) composer.setPixelRatio(pixelRatio)
      composer.setSize(width, height)
    },
    dispose() {
      afterimage.dispose && afterimage.dispose()
      bloom.dispose && bloom.dispose()
      grade.dispose && grade.dispose()
      composer.dispose && composer.dispose()
      rt.dispose()
    },
  }
}
