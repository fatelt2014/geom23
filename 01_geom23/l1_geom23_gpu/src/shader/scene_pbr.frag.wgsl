// 代码风格鸿蒙化
// 场景片元着色器（全通道 PBR 版，Vulkan 产物）。
// WGSL 经 naga 编译成 SPIR-V，再由构建工具把组1的 texture/sampler 合并为单 binding0 组合采样器。
// 2×2 材质图集：Q0 基色(rgb)+不透明度(a)，Q1 金属/粗糙/遮蔽/清漆强度，
// Q2 法线(rgb)+清漆粗糙度(a)，Q3 自发光(rgb)+opacityThreshold(a)。

struct Lights {
  header: vec4<f32>,
  items: array<vec4<f32>, 40>,
  env: array<vec4<f32>, 9>,
};
@group(0) @binding(0) var<uniform> lights: Lights;
@group(1) @binding(0) var u_tex: texture_2d<f32>;
@group(1) @binding(1) var u_samp: sampler;

const PI: f32 = 3.141592653589793;

fn modf(x: f32, y: f32) -> f32 {
  return x - y * floor(x / y);
}
fn enc1(c: f32) -> f32 {
  var v: f32 = 12.92 * c;
  if (c > 0.0031308) {
    v = 1.055 * pow(max(c, 0.0), 1.0 / 2.4) - 0.055;
  }
  return v;
}
fn enc3(c: vec3<f32>) -> vec3<f32> {
  return vec3<f32>(enc1(c.r), enc1(c.g), enc1(c.b));
}
fn wrapAxis(u: f32, code: f32) -> f32 {
  if (code < 0.5) {
    return u - floor(u);
  }
  if (code < 1.5) {
    return clamp(u, 0.0, 1.0);
  }
  if (code < 2.5) {
    let w = u - 2.0 * floor(u * 0.5);
    let a = abs(w);
    var r: f32 = 2.0 - a;
    if (a <= 1.0) { r = a; }
    return r;
  }
  return clamp(u, 0.0, 1.0);
}
fn texQuad(uv: vec2<f32>, q: vec2<f32>, qsize: vec2<f32>, tsize: vec2<f32>) -> vec4<f32> {
  let local = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
  let px = q * qsize + vec2<f32>(0.5) + local * (qsize - vec2<f32>(1.0));
  return textureSampleLevel(u_tex, u_samp, px / tsize, 0.0);
}
fn ggxD(nh: f32, alpha: f32) -> f32 {
  let a2 = alpha * alpha;
  let d = nh * nh * (a2 - 1.0) + 1.0;
  return a2 / max(PI * d * d, 1.0e-8);
}
fn smithG1(nx: f32, alpha: f32) -> f32 {
  let a2 = alpha * alpha;
  let c = clamp(nx, 0.0, 1.0);
  return 2.0 * c / max(c + sqrt(a2 + (1.0 - a2) * c * c), 1.0e-6);
}
fn coatLobe(nh: f32, nv: f32, nl: f32, vh: f32, alphaC: f32) -> f32 {
  let g1v = smithG1(nv, alphaC);
  let ggxCommon = ggxD(nh, alphaC) * g1v * smithG1(nl, alphaC) / max(4.0 * nv * nl, 1.0e-6);
  let fc = 0.04 + 0.96 * pow(1.0 - vh, 5.0);
  return fc * ggxCommon;
}

@fragment
fn main(
  @location(0) v_pos: vec3<f32>,
  @location(1) v_nrm: vec3<f32>,
  @location(2) v_uv: vec2<f32>,
  @location(3) v_eyeIor: vec4<f32>,
  @location(4) v_env: vec4<f32>,
  @location(5) v_sky: vec4<f32>,
  @location(6) v_sky2: vec4<f32>,
  @location(7) v_mat: vec4<f32>,
  @location(8) v_mat2: vec4<f32>,
  @location(9) v_emissive: vec4<f32>,
  @location(10) v_spec: vec4<f32>,
) -> @location(0) vec4<f32> {
  let bits = floor(v_sky.a + 0.5);
  let dirBit = modf(bits, 2.0);
  let twoBit = modf(floor(bits / 2.0), 2.0);
  let specBit = modf(floor(bits / 4.0), 2.0);
  let wrapCode = modf(floor(bits / 8.0), 16.0);
  let rawMode = step(0.5, floor(bits / 128.0));
  let wrapU = modf(wrapCode, 4.0);
  let wrapV = floor(wrapCode / 4.0);

  var albedo = vec3<f32>(1.0);
  var metallic: f32 = 0.0;
  var roughness: f32 = 0.5;
  var occlusion: f32 = 1.0;
  var clearcoat: f32 = 0.0;
  var clearcoatR: f32 = 0.04;
  var emissive = vec3<f32>(0.0);
  var opacity: f32 = 1.0;
  var opacityThreshold: f32 = 0.0;
  var normalEnc = vec3<f32>(0.5, 0.5, 1.0);

  if (rawMode > 0.5) {
    // 内置视口旧通路：只消费 baseColor 数值+贴图，其余通道取中性。
    let t = textureSampleLevel(u_tex, u_samp, v_uv, 0.0).rgb;
    albedo = v_mat.rgb * t;
    metallic = clamp(v_mat.a, 0.0, 1.0);
    roughness = clamp(v_mat2.x, 0.04, 1.0);
    emissive = v_emissive.rgb;
    opacity = clamp(v_env.z, 0.0, 1.0);
  } else {
    let tsize = vec2<f32>(textureDimensions(u_tex));
    let qsize = tsize * 0.5;
    let wuv = vec2<f32>(wrapAxis(v_uv.x, wrapU), wrapAxis(v_uv.y, wrapV));
    let q0 = texQuad(wuv, vec2<f32>(0.0, 0.0), qsize, tsize);
    let q1 = texQuad(wuv, vec2<f32>(1.0, 0.0), qsize, tsize);
    let q2 = texQuad(wuv, vec2<f32>(0.0, 1.0), qsize, tsize);
    let q3 = texQuad(wuv, vec2<f32>(1.0, 1.0), qsize, tsize);
    albedo = q0.rgb;
    opacity = clamp(q0.a, 0.0, 1.0);
    metallic = clamp(q1.r, 0.0, 1.0);
    roughness = clamp(q1.g, 0.04, 1.0);
    occlusion = clamp(q1.b, 0.0, 1.0);
    clearcoat = clamp(q1.a, 0.0, 1.0);
    normalEnc = q2.rgb;
    clearcoatR = clamp(q2.a, 0.04, 1.0);
    emissive = max(q3.rgb, vec3<f32>(0.0));
    opacityThreshold = clamp(q3.a, 0.0, 1.0);
  }
  if (opacityThreshold > 0.0 && opacity < opacityThreshold) {
    discard;
  }

  let p = v_pos;
  let eye = v_eyeIor.xyz;
  let vdir = eye - p;
  let V = normalize(vdir);
  var N0 = normalize(v_nrm);
  if (twoBit > 0.5 && dot(N0, V) < 0.0) {
    N0 = -N0;
  }
  var N = N0;
  // 法线贴图切线基：世界位置与 UV 差分。导数在统一控制流里先取。
  let dp1 = dpdx(p);
  let dp2 = dpdy(p);
  let du1 = dpdx(v_uv);
  let du2 = dpdy(v_uv);
  let dp2perp = cross(dp2, N0);
  let dp1perp = cross(N0, dp1);
  let T = dp2perp * du1.x + dp1perp * du2.x;
  let B = dp2perp * du1.y + dp1perp * du2.y;
  let len2 = dot(T, T) + dot(B, B);
  let nTex = normalEnc * 2.0 - vec3<f32>(1.0);
  if (abs(nTex.x) > 1.0e-4 || abs(nTex.y) > 1.0e-4 || abs(nTex.z - 1.0) > 1.0e-4) {
    if (len2 > 1.0e-12) {
      let invmax = inverseSqrt(len2);
      N = normalize(T * (invmax * nTex.x) + B * (invmax * nTex.y) + N0 * nTex.z);
    }
  }

  let nv = clamp(dot(N, V), 0.0, 1.0);
  let ior = clamp(max(v_eyeIor.w, 1.0), 1.0, 4.0);
  let f0ior = (ior - 1.0) / max(ior + 1.0, 1.0e-6);
  let f0d = vec3<f32>(f0ior * f0ior);
  var f0 = mix(f0d, albedo, vec3<f32>(metallic));
  if (specBit > 0.5) {
    f0 = 0.08 * v_spec.rgb;
  }
  let alpha = max(roughness * roughness, 1.0e-3);
  let alphaC = max(clearcoatR * clearcoatR, 1.0e-3);

  // 环境光：Dome / 方向色 + SH9 漫反射。
  let ambient = max(v_env.x, 0.0);
  let domeDiffW = clamp(v_env.y, 0.0, 1.0);
  let horizon = v_sky.rgb;
  let zenith = v_sky2.rgb;
  let envRgb = mix(horizon, zenith, vec3<f32>(clamp(0.5 + 0.5 * N.z, 0.0, 1.0)));
  let envLum = dot(envRgb, vec3<f32>(0.2126, 0.7152, 0.0722));
  var env = vec3<f32>(ambient);
  if (dirBit > 0.5 && envLum > 1.0e-6) {
    env = envRgb * (ambient / envLum);
  }
  var diffuseEnv = env;
  if (lights.header.y > 0.5) {
    var sh = lights.env[0].xyz * 0.28209479177387814;
    sh = sh + lights.env[1].xyz * (0.4886025119029199 * N.y);
    sh = sh + lights.env[2].xyz * (0.4886025119029199 * N.z);
    sh = sh + lights.env[3].xyz * (0.4886025119029199 * N.x);
    sh = sh + lights.env[4].xyz * (1.0925484305920794 * N.x * N.y);
    sh = sh + lights.env[5].xyz * (1.0925484305920794 * N.y * N.z);
    sh = sh + lights.env[6].xyz * (0.315391525252001 * (3.0 * N.z * N.z - 1.0));
    sh = sh + lights.env[7].xyz * (1.0925484305920794 * N.x * N.z);
    sh = sh + lights.env[8].xyz * (0.5462742152960397 * (N.x * N.x - N.y * N.y));
    diffuseEnv = sh;
  }
  let ambientLit = albedo * (1.0 - metallic) * diffuseEnv * (domeDiffW * occlusion)
    + f0 * env + vec3<f32>(0.04 * clearcoat) * env;

  var direct = vec3<f32>(0.0);
  let lightCount = i32(lights.header.x + 0.5);
  for (var i: i32 = 0; i < 8; i = i + 1) {
    if (i >= lightCount) { break; }
    let place = lights.items[i * 5];
    let color = lights.items[i * 5 + 1];
    let number = lights.items[i * 5 + 2];
    let flags = lights.items[i * 5 + 3];
    let dspec = lights.items[i * 5 + 4];
    let kind = place.w;
    let axis = number.xyz;
    let toLight = place.xyz - p;
    let d2 = max(dot(toLight, toLight), 1.0e-6);
    var L = normalize(place.xyz);
    if (kind > 0.5) { L = normalize(toLight); }
    let negL = -normalize(toLight);
    let faceCos = max(dot(axis, negL), 0.0);
    let soft = max(number.w, 1.0e-6);
    let sphereAtten = clamp(soft / (soft + d2), 0.0, 1.0);
    var bodyAtten = min(number.w / d2, 1.0);
    if (flags.z > 0.5) { bodyAtten = bodyAtten * faceCos; }
    var atten: f32 = 1.0;
    if (kind >= 0.5 && kind < 1.5) { atten = sphereAtten; }
    if (kind >= 1.5) { atten = bodyAtten; }
    let coneGate = flags.w * step(0.5, kind);
    let span = max(flags.y - flags.x, 1.0e-6);
    let ct = clamp((faceCos - flags.x) / span, 0.0, 1.0);
    var coneAmt: f32 = 1.0;
    if (coneGate > 0.0) { coneAmt = ct * ct * (3.0 - 2.0 * ct); }
    let nl = max(dot(N, L), 0.0);
    if (nl > 0.0 && nv > 0.0) {
      let H = normalize(V + L);
      let nh = max(dot(N, H), 0.0);
      let vh = clamp(dot(V, H), 0.0, 1.0);
      let ggxCommon = ggxD(nh, alpha) * smithG1(nv, alpha) * smithG1(nl, alpha)
        / max(4.0 * nv * nl, 1.0e-6);
      let F = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
      let fs = F * ggxCommon;
      let fAvg = (F.r + F.g + F.b) / 3.0;
      let fd = (1.0 - fAvg) * (1.0 - metallic) * albedo / PI;
      var coat: f32 = 0.0;
      if (clearcoat > 0.0) { coat = clearcoat * coatLobe(nh, nv, nl, vh, alphaC); }
      let irr = nl * color.w * atten * coneAmt;
      direct = direct + (fd * (dspec.x * occlusion) + (fs + vec3<f32>(coat)) * dspec.y) * color.rgb * irr;
    }
  }

  let color = ambientLit + direct + emissive;
  let linearFlag = v_env.w;
  if (linearFlag > 1.5) {
    // 自发光掩码（bloom 种子）：直接给发光色，不做色调映射与编码。
    return vec4<f32>(emissive, 1.0);
  }
  var outRgb = enc3(color);
  if (linearFlag > 0.5) { outRgb = color; }
  return vec4<f32>(outRgb, opacity);
}


