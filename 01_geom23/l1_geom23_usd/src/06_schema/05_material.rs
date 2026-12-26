//! 材质 schema（`usd.md` §5 `schema`：材质的读写）。
//!
//! 对齐 `UsdShade`：`Material` 容器的 `outputs:surface` / `outputs:displacement` 指向
//! 表面着色器；`Shader` 节点用 `info:id` 选实现，输入统一叫 `inputs:<名字>`，输入之间
//! 用属性连接表达数据流（连接写在使用方）。**连接优先于值**：一条输入既有值又有连接时，
//! 下游只该拿到连接源，所以 [`input`] 遇到已接线的输入如实报 `Unsupported`，
//! 让调用方改走 [`input_source`]。
//!
//! 贴图节点（`UsdUVTexture` / `UsdPrimvarReader_*` / `UsdTransform2d`）的读入在
//! [`crate::texture`]；这里只管「材质 → 着色器 → 输入」这一层的搬运。

use crate::error::{Result, UsdError};
use crate::path::SdfPath;
use crate::prim::Prim;
use crate::value::Value;

/// 材质的表面输出（`token outputs:surface`）。
pub const SURFACE_OUTPUT: &str = "outputs:surface";
/// 材质的置换输出（`token outputs:displacement`）。
pub const DISPLACEMENT_OUTPUT: &str = "outputs:displacement";
/// 着色器实现的 id 属性（`uniform token info:id`）。
pub const SHADER_ID_ATTR: &str = "info:id";
/// 几何体绑材质的关系统名（`MaterialBindingAPI`）。
pub const BINDING_RELATION: &str = "material:binding";
/// `UsdPreviewSurface` 的 `info:id`。
pub const PREVIEW_SURFACE_ID: &str = "UsdPreviewSurface";

/// 输入属性名前缀。
const INPUT_PREFIX: &str = "inputs:";

/// 输入名的属性名（`roughness` → `inputs:roughness`）。
#[must_use]
pub fn input_attr(name: &str) -> String {
    format!("{INPUT_PREFIX}{name}")
}

/// 材质 / 着色器节点的实现 id（`info:id`）。
///
/// 没有该属性返回 [`UsdError::NotFound`]；值不是 `token` / `string` 报类型不符。
pub fn shader_id(prim: &Prim) -> Result<String> {
    match prim.attr(SHADER_ID_ATTR).get()? {
        Value::Token(id) | Value::String(id) => Ok(id),
        other => Err(UsdError::TypeMismatch {
            expected: "token".to_string(),
            got: other.type_name().to_string(),
        }),
    }
}

/// 是否某个实现 id 的着色器节点（`def Shader "…" { uniform token info:id = "…" }`）。
#[must_use]
pub fn is_shader_of(prim: &Prim, id: &str) -> bool {
    shader_id(prim).is_ok_and(|got| got == id)
}

/// 列出着色器节点的全部输入名（`inputs:` 之后的部分，去重排序）。
pub fn inputs(prim: &Prim) -> Result<Vec<String>> {
    let mut names: Vec<String> = prim
        .attrs()?
        .into_iter()
        .filter_map(|name| name.strip_prefix(INPUT_PREFIX).map(str::to_string))
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// 读某个输入**作者写的值**。
///
/// 该输入已接线（有连接）时返回 [`UsdError::Unsupported`]：USD 的规则是连接优先，
/// 值被忽略，此时要的是 [`input_source`]。
pub fn input(prim: &Prim, name: &str) -> Result<Value> {
    if input_source(prim, name)?.is_some() {
        return Err(UsdError::Unsupported(
            "schema::material.input：输入已接线，连接优先于值，请用 input_source",
        ));
    }
    prim.attr(&input_attr(name)).get()
}

/// 输入当前的连接源（输出端属性路径，如 `/World/Looks/Mat/UV.outputs:rgb`）。
pub fn input_source(prim: &Prim, name: &str) -> Result<Option<SdfPath>> {
    Ok(prim
        .attr(&input_attr(name))
        .connections()?
        .into_iter()
        .next())
}

/// 写着色器节点的某个输入（不碰已有连接：连接还在就仍然连接优先）。
pub fn set_input(prim: &Prim, name: &str, value: &Value) -> Result<()> {
    prim.attr(&input_attr(name)).set(value)
}

/// 材质节点的表面着色器（`outputs:surface` 的连接源，已剥掉属性段）。
pub fn surface_shader(prim: &Prim) -> Result<SdfPath> {
    output_source(prim, SURFACE_OUTPUT)
}

/// 材质节点的置换着色器（`outputs:displacement` 的连接源，已剥掉属性段）。
pub fn displacement_shader(prim: &Prim) -> Result<SdfPath> {
    output_source(prim, DISPLACEMENT_OUTPUT)
}

/// 某个输出上接的 prim 路径。
fn output_source(prim: &Prim, output: &str) -> Result<SdfPath> {
    prim.attr(output)
        .connections()?
        .into_iter()
        .next()
        .map(|source| source.prim_path())
        .ok_or_else(|| UsdError::NotFound(format!("{}.{output}", prim.path())))
}

/// 几何体上绑定的材质（`rel material:binding` 的第一个目标）。
pub fn material_binding(gprim: &Prim) -> Result<Option<SdfPath>> {
    Ok(gprim
        .relations()?
        .get(BINDING_RELATION)
        .and_then(|targets| targets.first().cloned()))
}

/// 给几何体绑材质（覆盖式写 `rel material:binding`）。
pub fn bind_material(gprim: &Prim, material: &SdfPath) -> Result<()> {
    gprim
        .relation(BINDING_RELATION)
        .set_targets(std::slice::from_ref(material))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::parse;
    use crate::stage::Stage;

    /// 造一份最小预览材质：
    /// `/W/Looks/Mat`(Material) → `/W/Looks/Mat/PS`(UsdPreviewSurface)，
    /// 再一个 `/W/Looks/Mat/UV`(UsdUVTexture) 接到 `diffuseColor`。
    fn sample() -> Stage {
        let mut stage = Stage::create().unwrap();
        stage.define_prim("/W", "Xform").unwrap();
        let material = stage.define_prim("/W/Looks/Mat", "Material").unwrap();
        material
            .attr("outputs:surface")
            .connect_to(&parse("/W/Looks/Mat/PS.outputs:surface").unwrap())
            .unwrap();
        let ps = stage.define_prim("/W/Looks/Mat/PS", "Shader").unwrap();
        ps.attr(SHADER_ID_ATTR)
            .set(&Value::Token(PREVIEW_SURFACE_ID.to_string()))
            .unwrap();
        ps.attr("inputs:roughness").set(&Value::Float(0.4)).unwrap();
        ps.attr("inputs:diffuseColor")
            .connect_to(&parse("/W/Looks/Mat/UV.outputs:rgb").unwrap())
            .unwrap();
        let uv = stage.define_prim("/W/Looks/Mat/UV", "Shader").unwrap();
        uv.attr(SHADER_ID_ATTR)
            .set(&Value::Token("UsdUVTexture".to_string()))
            .unwrap();
        uv.attr("inputs:file")
            .set(&Value::Asset("tex/base.png".to_string()))
            .unwrap();
        stage
    }

    #[test]
    fn material_points_at_its_surface_shader() {
        let stage = sample();
        let material = stage.prim_at("/W/Looks/Mat").unwrap();
        assert_eq!(
            surface_shader(&material).unwrap(),
            parse("/W/Looks/Mat/PS").unwrap()
        );
        assert!(matches!(
            displacement_shader(&material),
            Err(UsdError::NotFound(_))
        ));
    }

    #[test]
    fn shader_id_and_input_listing_work() {
        let stage = sample();
        let ps = stage.prim_at("/W/Looks/Mat/PS").unwrap();
        assert_eq!(shader_id(&ps).unwrap(), PREVIEW_SURFACE_ID);
        assert!(is_shader_of(&ps, PREVIEW_SURFACE_ID));
        assert!(!is_shader_of(&ps, "UsdUVTexture"));
        assert_eq!(inputs(&ps).unwrap(), ["diffuseColor", "roughness"]);
        assert_eq!(input(&ps, "roughness").unwrap(), Value::Float(0.4));
        set_input(&ps, "opacity", &Value::Float(0.5)).unwrap();
        assert_eq!(input(&ps, "opacity").unwrap(), Value::Float(0.5));
    }

    #[test]
    fn connected_input_prefers_the_connection_over_the_value() {
        let stage = sample();
        let ps = stage.prim_at("/W/Looks/Mat/PS").unwrap();
        // 作者还写了个常量值 —— 但有连接时它必须被忽略。
        ps.attr("inputs:diffuseColor")
            .set(&Value::Color3([1.0, 0.0, 0.0]))
            .unwrap();
        assert_eq!(
            input_source(&ps, "diffuseColor").unwrap(),
            Some(parse("/W/Looks/Mat/UV.outputs:rgb").unwrap())
        );
        assert!(matches!(
            input(&ps, "diffuseColor"),
            Err(UsdError::Unsupported(_))
        ));
        assert!(matches!(input(&ps, "ior"), Err(UsdError::NotFound(_))));
    }

    #[test]
    fn material_binding_round_trips_on_the_gprim() {
        let mut stage = sample();
        let cube = stage.define_prim("/W/Cube", "Mesh").unwrap();
        assert_eq!(material_binding(&cube).unwrap(), None);
        let target = parse("/W/Looks/Mat").unwrap();
        bind_material(&cube, &target).unwrap();
        assert_eq!(material_binding(&cube).unwrap(), Some(target));
    }
}
