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
    vec4 t10 = vec4(t9, 1.0);
    vec4 t11 = (u_view_proj * t10);
    vec4 t13 = vec4(a_normal, 0.0);
    vec4 t14 = (u_model * t13);
    vec3 t15 = t14.xyz;
    vec3 t16 = normalize(t15);
    vec3 t17 = (u_eye - t9);
    vec3 t18 = normalize(t17);
    gl_Position = t11;
    v_normal = t16;
    v_view = t18;
    v_uv = a_uv;
}
