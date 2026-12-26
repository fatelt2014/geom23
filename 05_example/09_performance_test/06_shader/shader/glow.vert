#version 300 es
// 由 geom23-shader-lang 生成：声明式表达式图 → GLSL ES 3.00，请勿手改。
precision highp float;

in vec3 a_position;
in vec3 a_normal;
in vec2 a_uv;
uniform mat4 u_model;
uniform mat4 u_view_proj;
uniform vec3 u_eye;
out vec3 v_normal;
out vec3 v_view;
out vec2 v_uv;

void main() {
    vec4 t7 = vec4(a_position, 1.0);
    vec4 t8 = (u_model * t7);
    vec3 t9 = t8.xyz;
    vec4 t10 = (u_view_proj * t8);
    vec4 t12 = vec4(a_normal, 0.0);
    vec4 t13 = (u_model * t12);
    vec3 t14 = t13.xyz;
    vec3 t15 = normalize(t14);
    vec3 t16 = (u_eye - t9);
    vec3 t17 = normalize(t16);
    gl_Position = t10;
    v_normal = t15;
    v_view = t17;
    v_uv = a_uv;
}
