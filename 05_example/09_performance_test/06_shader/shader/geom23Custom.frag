#version 300 es
// 由 geom23-shader-lang 生成：声明式表达式图 → GLSL ES 3.00，请勿手改。
precision highp float;

in vec3 v_normal;
in vec3 v_view;
in vec2 v_uv;
uniform vec3 light_dir;
uniform vec3 base_color;
uniform vec3 emissive;
uniform float opacity;
out vec4 fragColor;

void main() {
    vec3 t3 = normalize(v_normal);
    vec3 t4 = normalize(v_view);
    vec3 t5 = normalize(light_dir);
    float t11 = dot(t3, t5);
    float t12 = max(t11, 0.0);
    vec3 t13 = (base_color * t12);
    vec3 t14 = (emissive * opacity);
    vec3 t15 = (t13 + t14);
    fragColor = vec4(t15, opacity);
}
