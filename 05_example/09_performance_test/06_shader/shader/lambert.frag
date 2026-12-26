#version 300 es
// 由 geom23-shader-lang 生成：声明式表达式图 → GLSL ES 3.00，请勿手改。
precision highp float;

in vec3 v_normal;
in vec3 v_view;
uniform vec3 light_dir;
uniform vec3 base_color;
uniform vec3 emissive;
out vec4 fragColor;

void main() {
    vec3 t3 = normalize(v_normal);
    vec3 t4 = normalize(light_dir);
    vec3 t5 = normalize(v_view);
    float t9 = dot(t3, t4);
    float t10 = max(t9, 0.0);
    vec3 t11 = (base_color * t10);
    vec3 t13 = (t11 + vec3(0.05, 0.05, 0.05));
    float t15 = dot(t3, t5);
    float t16 = max(t15, 0.0);
    float t17 = (1.0 - t16);
    vec3 t18 = (emissive * t17);
    vec3 t19 = (t13 + t18);
    fragColor = vec4(t19, 1.0);
}
