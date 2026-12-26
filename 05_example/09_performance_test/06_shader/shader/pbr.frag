#version 300 es
// 由 geom23-shader-lang 生成：声明式表达式图 → GLSL ES 3.00，请勿手改。
precision highp float;

in vec3 v_normal;
in vec3 v_view;
in vec2 v_uv;
uniform vec3 light_dir;
uniform sampler2D base_color_map;
uniform vec3 emissive;
uniform sampler2D roughness_map;
uniform sampler2D normal_map;
out vec4 fragColor;

void main() {
    vec3 t3 = normalize(v_normal);
    vec3 t4 = normalize(light_dir);
    vec3 t5 = normalize(v_view);
    vec4 t8 = texture(base_color_map, v_uv);
    vec3 t9 = t8.xyz;
    vec4 t13 = texture(roughness_map, v_uv);
    float t14 = t13.x;
    vec4 t16 = texture(normal_map, v_uv);
    vec3 t17 = t16.xyz;
    vec3 t20 = (t17 * vec3(2.0, 2.0, 2.0));
    vec3 t21 = (t20 - vec3(1.0, 1.0, 1.0));
    vec3 t22 = (t3 + t21);
    vec3 t23 = normalize(t22);
    float t25 = dot(t23, t4);
    float t26 = max(t25, 0.0);
    float t28 = (1.0 - 0.0);
    vec3 t29 = (vec3(0.04, 0.04, 0.04) * t28);
    vec3 t30 = (t9 * 0.0);
    vec3 t31 = (t29 + t30);
    float t32 = (1.0 - t14);
    float t33 = (t32 * t32);
    vec3 t34 = (t9 * t28);
    vec3 t35 = (t34 * t26);
    vec3 t36 = (t31 * t33);
    vec3 t37 = (t36 * t26);
    vec3 t38 = (t35 + t37);
    vec3 t40 = (t38 + vec3(0.05, 0.05, 0.05));
    float t41 = dot(t23, t5);
    float t42 = max(t41, 0.0);
    float t43 = (1.0 - t42);
    vec3 t44 = (emissive * t43);
    vec3 t45 = (t40 + t44);
    fragColor = vec4(t45, 1.0);
}
