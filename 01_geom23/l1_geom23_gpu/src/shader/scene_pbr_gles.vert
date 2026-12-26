#version 300 es
// 代码风格鸿蒙化
// GLES 场景顶点着色器（全通道 PBR 版）：只做几何变换与属性透传。
precision highp float;

in highp vec3 a_pos;
in highp vec3 a_normal;
in highp vec2 a_uv;

layout(std140) uniform InstanceBlock {
    mat4  i_mvp;
    vec4  i_light;
    vec4  i_base;
    vec4  i_params;
    vec4  i_extra;
    vec4  i_anim;
    vec4  i_model[3];
    vec4  i_nmat[3];
    vec4  i_sky;
    vec4  i_spec;
    vec4  i_emissive;
};

out highp vec3 v_pos;
out highp vec3 v_nrm;
out highp vec2 v_uv;

void main() {
    vec3 p_m = a_pos;
    p_m.y += i_anim.y * sin(i_anim.x * i_anim.w + i_anim.z);
    vec3 p_w = vec3(dot(i_model[0], vec4(p_m, 1.0)),
                    dot(i_model[1], vec4(p_m, 1.0)),
                    dot(i_model[2], vec4(p_m, 1.0)));
    vec3 n_w = vec3(dot(i_nmat[0], vec4(a_normal, 0.0)),
                    dot(i_nmat[1], vec4(a_normal, 0.0)),
                    dot(i_nmat[2], vec4(a_normal, 0.0)));
    v_pos = p_w;
    v_nrm = n_w;
    v_uv = a_uv;
    gl_Position = i_mvp * vec4(p_m, 1.0);
}