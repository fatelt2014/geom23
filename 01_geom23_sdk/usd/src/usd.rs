// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 原生词汇表（属性名 / 元数据名 / info:id），语义层只认这些名字。
//! 参数和返回：常量 &str；各结构通过 `usd_name()` 或本模块常量对应到 USD 属性。
//! 一般用法：写 `usda` 或做属性对照时只从这里取名字，不在别处手写字符串
//! （§13.1 同一字符串只写一遍；§18 属性对照）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§18 属性对照、§8.2（M1–M16）、§5（T1–T9）、§9（B1–B6）。

/// Stage 元数据。
pub const UP_AXIS: &str = "upAxis";
pub const METERS_PER_UNIT: &str = "metersPerUnit";
pub const TIME_CODES_PER_SECOND: &str = "timeCodesPerSecond";
pub const FRAMES_PER_SECOND: &str = "framesPerSecond";
pub const START_TIME_CODE: &str = "startTimeCode";
pub const END_TIME_CODE: &str = "endTimeCode";
pub const DEFAULT_PRIM: &str = "defaultPrim";

/// 场景树 / prim 属性。
pub const VISIBILITY: &str = "visibility";
pub const PURPOSE: &str = "purpose";
pub const KIND: &str = "kind";
pub const ACTIVE: &str = "active";
pub const XFORM_OP_ORDER: &str = "xformOpOrder";
pub const RESET_XFORM_STACK: &str = "!resetXformStack!";
pub const EXTENT: &str = "extent";
pub const ORIENTATION: &str = "orientation";
pub const DOUBLE_SIDED: &str = "doubleSided";
pub const SUBDIVISION_SCHEME: &str = "subdivisionScheme";
pub const POINTS: &str = "points";
pub const NORMALS: &str = "normals";
pub const PRIMVARS: &str = "primvars";
pub const ST: &str = "primvars:st";
pub const ST1: &str = "primvars:st1";
pub const FACE_VERTEX_COUNTS: &str = "faceVertexCounts";
pub const FACE_VERTEX_INDICES: &str = "faceVertexIndices";
pub const MATERIAL_BINDING: &str = "material:binding";
pub const MATERIAL_BINDING_API: &str = "MaterialBindingAPI";
pub const COLLECTION_API: &str = "CollectionAPI";
pub const MATERIAL_BIND: &str = "materialBind";
pub const LIGHT_LINK: &str = "lightLink";
pub const GEOM_SUBSET: &str = "GeomSubset";
pub const GEOM_SUBSET_FAMILY: &str = "familyName";
pub const GEOM_SUBSET_ELEMENT_TYPE: &str = "elementType";

/// 几何 typeName（Prim 的 typeName）。
pub const TYPE_MESH: &str = "Mesh";
pub const TYPE_SPHERE: &str = "Sphere";
pub const TYPE_CUBE: &str = "Cube";
pub const TYPE_PLANE: &str = "Plane";
pub const TYPE_CYLINDER: &str = "Cylinder";
pub const TYPE_CONE: &str = "Cone";
pub const TYPE_CAPSULE: &str = "Capsule";
pub const TYPE_CAMERA: &str = "Camera";
pub const TYPE_MATERIAL: &str = "Material";
pub const TYPE_SHADER: &str = "Shader";
pub const TYPE_XFORM: &str = "Xform";
/// 出图设置 prim（§12 / §13）：`/World/Render`，带 `rel camera` + `resolution`。
pub const TYPE_RENDER_SETTINGS: &str = "RenderSettings";

/// 光 typeName（§10 / §18）。
pub const TYPE_DISTANT_LIGHT: &str = "DistantLight";
pub const TYPE_SPHERE_LIGHT: &str = "SphereLight";
pub const TYPE_RECT_LIGHT: &str = "RectLight";
pub const TYPE_DISK_LIGHT: &str = "DiskLight";
pub const TYPE_CYLINDER_LIGHT: &str = "CylinderLight";
pub const TYPE_DOME_LIGHT: &str = "DomeLight";

/// Shader `info:id`（§8.1 / §8.2 M1）。
pub const ID_USD_PREVIEW_SURFACE: &str = "UsdPreviewSurface";
pub const ID_USD_UV_TEXTURE: &str = "UsdUVTexture";
pub const ID_USD_PRIMVAR_READER_FLOAT2: &str = "UsdPrimvarReader_float2";
pub const ID_USD_TRANSFORM_2D: &str = "UsdTransform2D";
pub const INFO_ID: &str = "info:id";
pub const INFO_IMPLEMENTATION_SOURCE: &str = "info:implementationSource";
pub const INFO_SOURCE_CODE: &str = "info:sourceCode";
pub const INFO_SOURCE_ASSET: &str = "info:sourceAsset";

/// UsdPreviewSurface 输入名（§18 表面输入对照）。
pub const INPUT_DIFFUSE_COLOR: &str = "inputs:diffuseColor";
pub const INPUT_METALLIC: &str = "inputs:metallic";
pub const INPUT_ROUGHNESS: &str = "inputs:roughness";
pub const INPUT_SPECULAR_COLOR: &str = "inputs:specularColor";
pub const INPUT_USE_SPECULAR_WORKFLOW: &str = "inputs:useSpecularWorkflow";
pub const INPUT_CLEARCOAT: &str = "inputs:clearcoat";
pub const INPUT_CLEARCOAT_ROUGHNESS: &str = "inputs:clearcoatRoughness";
pub const INPUT_IOR: &str = "inputs:ior";
pub const INPUT_OPACITY: &str = "inputs:opacity";
pub const INPUT_OPACITY_THRESHOLD: &str = "inputs:opacityThreshold";
pub const INPUT_NORMAL: &str = "inputs:normal";
pub const INPUT_OCCLUSION: &str = "inputs:occlusion";
pub const INPUT_DISPLACEMENT: &str = "inputs:displacement";
pub const INPUT_EMISSIVE_COLOR: &str = "inputs:emissiveColor";
pub const INPUT_EMISSIVE_STRENGTH: &str = "inputs:emissiveStrength";
pub const INPUTS_ST: &str = "inputs:st";
pub const INPUTS_FILE: &str = "inputs:file";
pub const INPUTS_SOURCE_COLOR_SPACE: &str = "inputs:sourceColorSpace";
pub const INPUTS_WRAP_S: &str = "inputs:wrapS";
pub const INPUTS_WRAP_T: &str = "inputs:wrapT";
pub const INPUTS_SCALE: &str = "inputs:scale";
pub const INPUTS_BIAS: &str = "inputs:bias";
pub const INPUTS_FALLBACK: &str = "inputs:fallback";
pub const INPUTS_VARNAME: &str = "inputs:varname";
pub const OUTPUTS_SURFACE: &str = "outputs:surface";
pub const OUTPUTS_RGB: &str = "outputs:rgb";
pub const OUTPUTS_RESULT: &str = "outputs:result";

/// 相机属性（§18）。
pub const FOCAL_LENGTH: &str = "focalLength";
pub const HORIZONTAL_APERTURE: &str = "horizontalAperture";
pub const VERTICAL_APERTURE: &str = "verticalAperture";
pub const HORIZONTAL_APERTURE_OFFSET: &str = "horizontalApertureOffset";
pub const VERTICAL_APERTURE_OFFSET: &str = "verticalApertureOffset";
pub const CLIPPING_RANGE: &str = "clippingRange";
pub const PROJECTION: &str = "projection";
pub const RESOLUTION: &str = "resolution";

/// 光属性（§18）。
pub const INPUTS_INTENSITY: &str = "inputs:intensity";
pub const INPUTS_EXPOSURE: &str = "inputs:exposure";
pub const INPUTS_NORMALIZE: &str = "inputs:normalize";
/// USD `inputs:diffuse`（0..1，默认 1.0）：漫反射项是否吃这盏灯。
pub const INPUTS_DIFFUSE: &str = "inputs:diffuse";
/// USD `inputs:specular`（0..1，默认 1.0）：镜面项是否吃这盏灯。
pub const INPUTS_SPECULAR: &str = "inputs:specular";
pub const SHAPING_CONE_ANGLE: &str = "shaping:cone:angle";
pub const SHAPING_CONE_SOFTNESS: &str = "shaping:cone:softness";
/// 灯的种类尺寸/开关输入（UsdLux schema，§18）。
pub const INPUTS_ANGLE: &str = "inputs:angle";
pub const INPUTS_RADIUS: &str = "inputs:radius";
pub const INPUTS_WIDTH: &str = "inputs:width";
pub const INPUTS_HEIGHT: &str = "inputs:height";
pub const INPUTS_TREAT_AS_POINT: &str = "inputs:treatAsPoint";
pub const INPUTS_TEXTURE_FILE: &str = "inputs:texture:file";
pub const REL_CAMERA: &str = "rel camera";
