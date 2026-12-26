#version 450
// 代码风格鸿蒙化
// 场景片元着色器（全通道 PBR 版）：单张 2×2 材质图集承载全部 USD PreviewSurface 通道。
// Q0 基色(rgb)+不透明度(a)，Q1 金属/粗糙/遮蔽/清漆强度，Q2 法线(rgb)+清漆粗糙度(a)，
// Q3 自发光(rgb)+opacityThreshold(a)。不读 push_constant（避开 AMD 驱动崩溃）。
layout(location = 0) in vec3 v_pos;
layout(location = 1) in vec3 v_nrm;
layout(location = 2) in vec2 v_uv;
layout(location = 3) in vec4 v_eyeIor;
layout(location = 4) in vec4 v_env;
layout(location = 5) in vec4 v_sky;
layout(location = 6) in vec4 v_sky2;
layout(location = 7) in vec4 v_mat;
layout(location = 8) in vec4 v_mat2;
layout(location = 9) in vec4 v_emissive;
layout(location = 10) in vec4 v_spec;

layout(std140, set = 0, binding = 0) uniform Lights {
  vec4 header;
  vec4 items[40];
  vec4 env[9];
} lights;
layout(set = 1, binding = 0) uniform sampler2D u_tex;
layout(location = 0) out vec4 frag;

const float PI = 3.141592653589793;

float enc1(float c) {
  return c > 0.0031308 ? 1.055 * pow(max(c, 0.0), 1.0 / 2.4) - 0.055 : 12.92 * c;
}
vec3 enc3(vec3 c) {
  return vec3(enc1(c.r), enc1(c.g), enc1(c.b));
}
float wrapAxis(float u, float code) {
  if (code < 0.5) { return u - floor(u); }
  if (code < 1.5) { return clamp(u, 0.0, 1.0); }
  if (code < 2.5) {
    float w = u - 2.0 * floor(u * 0.5);
    float a = abs(w);
    return a <= 1.0 ? a : 2.0 - a;
  }
  return clamp(u, 0.0, 1.0);
}
vec4 texQuad(vec2 uv, vec2 q, vec2 qsize, vec2 tsize) {
  vec2 local = clamp(uv, vec2(0.0), vec2(1.0));
  vec2 px = q * qsize + vec2(0.5) + local * (qsize - vec2(1.0));
  return texture(u_tex, px / tsize);
}
float ggxD(float nh, float alpha) {
  float a2 = alpha * alpha;
  float d = nh * nh * (a2 - 1.0) + 1.0;
  return a2 / max(PI * d * d, 1.0e-8);
}
float smithG1(float nx, float alpha) {
  float a2 = alpha * alpha;
  float c = clamp(nx, 0.0, 1.0);
  return 2.0 * c / max(c + sqrt(a2 + (1.0 - a2) * c * c), 1.0e-6);
}
float coatLobe(float nh, float nv, float nl, float vh, float alphaC) {
  float g1v = smithG1(nv, alphaC);
  float common = ggxD(nh, alphaC) * g1v * smithG1(nl, alphaC) / max(4.0 * nv * nl, 1.0e-6);
  float fc = 0.04 + 0.96 * pow(1.0 - vh, 5.0);
  return fc * common;
}

void main() {
  float bits = floor(v_sky.a + 0.5);
  float dirBit = mod(bits, 2.0);
  float twoBit = mod(floor(bits / 2.0), 2.0);
  float specBit = mod(floor(bits / 4.0), 2.0);
  float wrapCode = mod(floor(bits / 8.0), 16.0);
  float rawMode = step(0.5, floor(bits / 128.0));
  float wrapU = mod(wrapCode, 4.0);
  float wrapV = floor(wrapCode / 4.0);

  vec3 albedo = vec3(1.0);
  float metallic = 0.0;
  float roughness = 0.5;
  float occlusion = 1.0;
  float clearcoat = 0.0;
  float clearcoatR = 0.04;
  vec3 emissive = vec3(0.0);
  float opacity = 1.0;
  float opacityThreshold = 0.0;
  vec3 normalEnc = vec3(0.5, 0.5, 1.0);

  if (rawMode > 0.5) {
    // 内置视口旧通路：只消费 baseColor 数值+贴图（口径明确），其余通道取中性。
    vec3 t = texture(u_tex, v_uv).rgb;
    albedo = v_mat.rgb * t;
    metallic = clamp(v_mat.a, 0.0, 1.0);
    roughness = clamp(v_mat2.x, 0.04, 1.0);
    emissive = v_emissive.rgb;
    opacity = clamp(v_env.z, 0.0, 1.0);
  } else {
    vec2 tsize = vec2(textureSize(u_tex, 0));
    vec2 qsize = tsize * 0.5;
    vec2 wuv = vec2(wrapAxis(v_uv.x, wrapU), wrapAxis(v_uv.y, wrapV));
    vec4 q0 = texQuad(wuv, vec2(0.0, 0.0), qsize, tsize);
    vec4 q1 = texQuad(wuv, vec2(1.0, 0.0), qsize, tsize);
    vec4 q2 = texQuad(wuv, vec2(0.0, 1.0), qsize, tsize);
    vec4 q3 = texQuad(wuv, vec2(1.0, 1.0), qsize, tsize);
    albedo = q0.rgb;
    opacity = clamp(q0.a, 0.0, 1.0);
    metallic = clamp(q1.r, 0.0, 1.0);
    roughness = clamp(q1.g, 0.04, 1.0);
    occlusion = clamp(q1.b, 0.0, 1.0);
    clearcoat = clamp(q1.a, 0.0, 1.0);
    normalEnc = q2.rgb;
    clearcoatR = clamp(q2.a, 0.04, 1.0);
    emissive = max(q3.rgb, vec3(0.0));
    opacityThreshold = clamp(q3.a, 0.0, 1.0);
  }
  if (opacityThreshold > 0.0 && opacity < opacityThreshold) {
    discard;
  }

  vec3 p = v_pos;
  vec3 eye = v_eyeIor.xyz;
  vec3 vdir = eye - p;
  vec3 V = normalize(vdir);
  vec3 N0 = normalize(v_nrm);
  if (twoBit > 0.5 && dot(N0, V) < 0.0) {
    N0 = -N0;
  }
  vec3 N = N0;
  vec3 nTex = normalEnc * 2.0 - vec3(1.0);
  if (abs(nTex.x) > 1.0e-4 || abs(nTex.y) > 1.0e-4 || abs(nTex.z - 1.0) > 1.0e-4) {
    vec3 dp1 = dFdx(p);
    vec3 dp2 = dFdy(p);
    vec2 du1 = dFdx(v_uv);
    vec2 du2 = dFdy(v_uv);
    vec3 dp2perp = cross(dp2, N0);
    vec3 dp1perp = cross(N0, dp1);
    vec3 T = dp2perp * du1.x + dp1perp * du2.x;
    vec3 B = dp2perp * du1.y + dp1perp * du2.y;
    float len2 = dot(T, T) + dot(B, B);
    if (len2 > 1.0e-12) {
      float invmax = inversesqrt(len2);
      N = normalize(T * (invmax * nTex.x) + B * (invmax * nTex.y) + N0 * nTex.z);
    }
  }

  float nv = clamp(dot(N, V), 0.0, 1.0);
  float ior = clamp(max(v_eyeIor.w, 1.0), 1.0, 4.0);
  float f0ior = (ior - 1.0) / max(ior + 1.0, 1.0e-6);
  vec3 f0d = vec3(f0ior * f0ior);
  vec3 f0 = mix(f0d, albedo, metallic);
  if (specBit > 0.5) {
    f0 = 0.08 * v_spec.rgb;
  }
  float alpha = max(roughness * roughness, 1.0e-3);
  float alphaC = max(clearcoatR * clearcoatR, 1.0e-3);

  // 环境光：Dome / 方向色 + SH9 漫反射。
  float ambient = max(v_env.x, 0.0);
  float domeDiffW = clamp(v_env.y, 0.0, 1.0);
  vec3 horizon = v_sky.rgb;
  vec3 zenith = v_sky2.rgb;
  vec3 envRgb = mix(horizon, zenith, clamp(0.5 + 0.5 * N.z, 0.0, 1.0));
  float envLum = dot(envRgb, vec3(0.2126, 0.7152, 0.0722));
  vec3 env = vec3(ambient);
  if (dirBit > 0.5 && envLum > 1.0e-6) {
    env = envRgb * (ambient / envLum);
  }
  vec3 diffuseEnv = env;
  if (lights.header.y > 0.5) {
    vec3 sh = lights.env[0].xyz * 0.28209479177387814;
    sh += lights.env[1].xyz * (0.4886025119029199 * N.y);
    sh += lights.env[2].xyz * (0.4886025119029199 * N.z);
    sh += lights.env[3].xyz * (0.4886025119029199 * N.x);
    sh += lights.env[4].xyz * (1.0925484305920794 * N.x * N.y);
    sh += lights.env[5].xyz * (1.0925484305920794 * N.y * N.z);
    sh += lights.env[6].xyz * (0.315391525252001 * (3.0 * N.z * N.z - 1.0));
    sh += lights.env[7].xyz * (1.0925484305920794 * N.x * N.z);
    sh += lights.env[8].xyz * (0.5462742152960397 * (N.x * N.x - N.y * N.y));
    diffuseEnv = sh;
  }
  vec3 ambientLit = albedo * (1.0 - metallic) * diffuseEnv * (domeDiffW * occlusion) + f0 * env + vec3(0.04 * clearcoat) * env;

  vec3 direct = vec3(0.0);
  int lightCount = int(lights.header.x + 0.5);
  for (int i = 0; i < 8; i++) {
    if (i >= lightCount) { break; }
    vec4 place = lights.items[i * 5];
    vec4 color = lights.items[i * 5 + 1];
    vec4 number = lights.items[i * 5 + 2];
    vec4 flags = lights.items[i * 5 + 3];
    vec4 dspec = lights.items[i * 5 + 4];
    float kind = place.w;
    vec3 axis = number.xyz;
    vec3 toLight = place.xyz - p;
    float d2 = max(dot(toLight, toLight), 1.0e-6);
    vec3 L = kind > 0.5 ? normalize(toLight) : normalize(place.xyz);
    vec3 negL = -normalize(toLight);
    float faceCos = max(dot(axis, negL), 0.0);
    float soft = max(number.w, 1.0e-6);
    float sphereAtten = clamp(soft / (soft + d2), 0.0, 1.0);
    float bodyAtten = min(number.w / d2, 1.0) * (flags.z > 0.5 ? faceCos : 1.0);
    float atten = kind < 0.5 ? 1.0 : (kind < 1.5 ? sphereAtten : bodyAtten);
    float coneGate = flags.w * (kind > 0.5 ? 1.0 : 0.0);
    float span = max(flags.y - flags.x, 1.0e-6);
    float ct = clamp((faceCos - flags.x) / span, 0.0, 1.0);
    float coneAmt = coneGate > 0.0 ? ct * ct * (3.0 - 2.0 * ct) : 1.0;
    float nl = max(dot(N, L), 0.0);
    if (nl > 0.0 && nv > 0.0) {
      vec3 H = normalize(V + L);
      float nh = max(dot(N, H), 0.0);
      float vh = clamp(dot(V, H), 0.0, 1.0);
      float common = ggxD(nh, alpha) * smithG1(nv, alpha) * smithG1(nl, alpha) / max(4.0 * nv * nl, 1.0e-6);
      vec3 F = f0 + (vec3(1.0) - f0) * pow(1.0 - vh, 5.0);
      vec3 fs = F * common;
      float fAvg = (F.r + F.g + F.b) / 3.0;
      vec3 fd = (1.0 - fAvg) * (1.0 - metallic) * albedo / PI;
      float coat = clearcoat > 0.0 ? clearcoat * coatLobe(nh, nv, nl, vh, alphaC) : 0.0;
      float irr = nl * color.w * atten * coneAmt;
      direct += (fd * (dspec.x * occlusion) + (fs + vec3(coat)) * dspec.y) * color.rgb * irr;
    }
  }

  vec3 color = ambientLit + direct + emissive;
  float linearFlag = v_env.w;
  bool isLinear = linearFlag > 0.5;
  vec3 encColor = enc3(color);
  vec3 outRgb = isLinear ? color : encColor;
  frag = vec4(outRgb, opacity);
}