#version 450
// 代码风格鸿蒙化
// 场景顶点着色器（全通道 PBR 版）：只做几何变换与属性透传；光照与材质通道在片元阶段完成。
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;

layout(location = 0) out vec3 v_pos;
layout(location = 1) out vec3 v_nrm;
layout(location = 2) out vec2 v_uv;
layout(location = 3) out vec4 v_eyeIor;
layout(location = 4) out vec4 v_env;
layout(location = 5) out vec4 v_sky;
layout(location = 6) out vec4 v_sky2;
layout(location = 7) out vec4 v_mat;
layout(location = 8) out vec4 v_mat2;
layout(location = 9) out vec4 v_emissive;
layout(location = 10) out vec4 v_spec;

layout(push_constant) uniform Push {
  mat4 mvp;
  vec4 light;
  vec4 base;
  vec4 params;
  vec4 extra;
  vec4 anim;
  vec4 model[3];
  vec4 nmat[3];
  vec4 sky;
} pc;

void main() {
  vec3 p_m = a_pos;
  p_m.y += pc.anim.y * sin(pc.anim.x * pc.anim.w + pc.anim.z);
  vec3 p_w = vec3(
    dot(pc.model[0], vec4(p_m, 1.0)),
    dot(pc.model[1], vec4(p_m, 1.0)),
    dot(pc.model[2], vec4(p_m, 1.0))
  );
  vec3 n_w = vec3(
    dot(pc.nmat[0], vec4(a_normal, 0.0)),
    dot(pc.nmat[1], vec4(a_normal, 0.0)),
    dot(pc.nmat[2], vec4(a_normal, 0.0))
  );
  v_pos = p_w;
  v_nrm = n_w;
  v_uv = a_uv;
  v_eyeIor = vec4(pc.extra.yzw, pc.light.x);
  v_env = vec4(pc.params.x, pc.params.y, pc.params.z, pc.params.w);
  v_sky = vec4(pc.sky.rgb, pc.sky.a);
  v_sky2 = vec4(pc.nmat[0].w, pc.nmat[1].w, pc.nmat[2].w, 0.0);
  v_mat = pc.base;
  v_mat2 = vec4(pc.extra.x, 0.0, 0.0, 0.0);
  v_emissive = vec4(pc.light.yzw, 0.0);
  v_spec = vec4(1.0, 1.0, 1.0, 0.0);
  gl_Position = pc.mvp * vec4(p_m, 1.0);
}