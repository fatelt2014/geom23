#version 300 es
// 由 geom23-shader-lang 生成：声明式表达式图 → GLSL ES 3.00，请勿手改。
precision highp float;

in vec3 v_normal;
in vec3 v_view;
uniform vec3 light_dir;
uniform vec3 base_color;
uniform float opacity;
uniform vec3 emissive;
out vec4 fragColor;

void main() {
    vec3 t3 = normalize(v_normal);
    vec3 t4 = normalize(light_dir);
    vec3 t5 = normalize(v_view);
    float t10 = dot(t3, t4);
    float t11 = max(t10, 0.0);
    vec3 t12 = (base_color * t11);
    vec3 t14 = (t12 * 0.12);
    float t16 = dot(t3, t5);
    float t17 = max(t16, 0.0);
    float t18 = (1.0 - t17);
    vec3 t19 = (emissive * t18);
    vec3 t20 = (emissive * opacity);
    vec3 t21 = (t19 + t20);
    vec3 t22 = (t14 + t21);
    fragColor = vec4(t22, opacity);
}
