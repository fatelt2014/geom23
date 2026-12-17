// USD 符合性待核：未过契约 §21 三闸
//! 验收测试（规范 §19）：往返、实例器、保留清单、usdz 安全、sidecar、主值域/相机、绝对路径资源。

use geom23_core::math::Vec3;
use geom23_usd::geom::{MeshAsset, Primvar, PrimvarValues, Topology};
use geom23_usd::material::{
    Channel, ColorSpace, ImageRef, MaterialAsset, Source, Surface, TextureAsset, UvTransform,
};
use geom23_usd::time::{EditMode, Pick, Sidecar, Tool};
use geom23_usd::*;
use geom23_usd_io::{file, sidecar, usda, usdz, IoError};

fn sp(s: &str) -> ScenePath {
    ScenePath::parse(s).expect("valid scene path")
}

fn p3(x: f32, y: f32, z: f32) -> Point3 {
    Point3(Vec3::new(x, y, z))
}

fn quad_mesh(path: ScenePath) -> MeshAsset {
    let topo = Topology::new(vec![3, 3], vec![0, 2, 1, 0, 3, 2]).unwrap();
    let points = vec![p3(0.0, 0.0, 0.0), p3(1.0, 0.0, 0.0), p3(1.0, 1.0, 0.0), p3(0.0, 1.0, 0.0)];
    let normals = vec![
        Normal3(Vec3::new(0.0, 0.0, 1.0)),
        Normal3(Vec3::new(0.0, 0.0, 1.0)),
        Normal3(Vec3::new(0.0, 0.0, 1.0)),
        Normal3(Vec3::new(0.0, 0.0, 1.0)),
    ];
    let st = vec![
        TexCoord2([0.0, 0.0]),
        TexCoord2([1.0, 0.0]),
        TexCoord2([1.0, 1.0]),
        TexCoord2([0.0, 1.0]),
    ];
    MeshAsset::new(
        path,
        topo,
        vec![
            Primvar {
                name: Token::intern("points"),
                role: Role::Point,
                interpolation: Interpolation::Vertex,
                values: PrimvarValues::Point(points),
                indices: None,
            },
            Primvar {
                name: Token::intern("normals"),
                role: Role::Normal,
                interpolation: Interpolation::Vertex,
                values: PrimvarValues::Normal(normals),
                indices: None,
            },
            Primvar {
                name: Token::intern("st"),
                role: Role::TexCoord,
                interpolation: Interpolation::Vertex,
                values: PrimvarValues::TexCoord(st),
                indices: None,
            },
        ],
    )
}

fn checker_texture() -> TextureAsset {
    let mut tex = TextureAsset::new(
        AssetPath::new("textures/checker.png").unwrap(),
        ImageRef::new(2, 2, vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]),
        ColorSpace::Srgb,
    );
    tex.wrap = [WrapMode::Repeat, WrapMode::Clamp];
    tex
}

fn rich_stage() -> Stage {
    let mut stage = Stage::new();
    stage.meta.time_codes_per_second = 24.0;
    stage.meta.frames_per_second = 24.0;
    stage.meta.start_time_code = 0.0;
    stage.meta.end_time_code = 48.0;

    // /World
    let world = Node::group(sp("/World"), None);
    stage.nodes.push(world);

    // 材质：带贴图 + 常量输入
    let mut surface = Surface::default();
    surface.diffuse_color = Source::Mul(
        Box::new(Source::Tex {
            texture: TextureId(0),
            uv: UvTransform {
                offset: Vec2::new(0.25, 0.0),
                tiling: Vec2::new(2.0, 2.0),
                rotation_deg: 30.0,
                channel: 0,
            },
            channel: Channel::Rgb,
            space: ColorSpace::Srgb,
        }),
        Box::new(Source::ConstColor(ColorLinear([0.8, 0.8, 0.8]))),
    );
    surface.roughness = Source::Const(0.35);
    surface.metallic = Source::Const(0.1);
    surface.occlusion_strength = Source::Const(0.75);
    stage.textures.push(checker_texture());
    stage
        .materials
        .push(MaterialAsset::new(sp("/World/Looks/Wood"), surface));

    // /World/Assets
    stage
        .nodes
        .push(Node::group(sp("/World/Assets"), Some(0)));
    stage.meshes.push(quad_mesh(sp("/World/Assets/Quad")));

    let mut xf = Xform::trs(
        Vec3::new(1.0, 2.0, 3.0),
        Vec3::new(0.0, 0.0, 45.0),
        Vec3::new(2.0, 2.0, 2.0),
    );
    xf.reset_xform_stack = false;
    let mut quad_node = Node::with_payload(
        sp("/World/Assets/Quad"),
        Some(1),
        xf,
        NodeKind::Mesh(MeshId(0)),
    );
    quad_node.bindings.push(Binding::stronger(MaterialId(0), Purpose::Default));
    stage.nodes.push(quad_node);

    // 基本体
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Ball"),
        Some(1),
        Xform::identity(),
        NodeKind::Sphere { radius: 0.5 },
    ));
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Box"),
        Some(1),
        Xform::trs(Vec3::new(0.0, 3.0, 0.0), Vec3::splat(0.0), Vec3::new(1.0, 1.0, 1.0)),
        NodeKind::Cube { half: 0.5 },
    ));
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Floor"),
        Some(1),
        Xform::identity(),
        NodeKind::Plane {
            half: Vec2::new(4.0, 3.0),
        },
    ));
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Tube"),
        Some(1),
        Xform::identity(),
        NodeKind::Cylinder {
            radius: 0.2,
            height: 1.0,
        },
    ));
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Cone"),
        Some(1),
        Xform::identity(),
        NodeKind::Cone {
            radius: 0.2,
            height: 1.0,
        },
    ));
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Capsule"),
        Some(1),
        Xform::identity(),
        NodeKind::Capsule {
            radius: 0.2,
            height: 1.0,
        },
    ));

    // 光：Rect（动画强度）
    stage.lights.push(LightAsset {
        path: sp("/World/Lights/Key"),
        kind: LightKind::Rect,
        xform: Xform::trs(Vec3::new(0.0, 0.0, 3.0), Vec3::new(-45.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        color: Animated::Const(ColorLinear([1.0, 0.95, 0.9])),
        intensity: Animated::Samples {
            times: vec![0.0, 48.0],
            values: vec![100.0, 200.0],
            interp: Interp::Linear,
        },
        exposure: 0.0,
        normalize: true,
        diffuse: 1.0,
        specular: 1.0,
        shaping: Some(Shaping {
            cone_angle_deg: 60.0,
            cone_softness: 0.5,
            focus: None,
        }),
        params: LightParams::Rect {
            width: 1.0,
            height: 0.5,
        },
    });
    stage.lights.push(LightAsset {
        path: sp("/World/Lights/Sky"),
        kind: LightKind::Dome,
        xform: Xform::identity(),
        color: Animated::Const(ColorLinear([0.2, 0.3, 0.5])),
        intensity: Animated::Const(1.0),
        exposure: 0.0,
        normalize: true,
        diffuse: 1.0,
        specular: 1.0,
        shaping: None,
        params: LightParams::Dome {
            texture: None,
            color: ColorLinear([0.2, 0.3, 0.5]),
        },
    });
    stage
        .nodes
        .push(Node::group(sp("/World/Lights"), Some(0)));
    stage.nodes.push(Node::with_payload(
        sp("/World/Lights/Key"),
        Some(9),
        stage.lights[0].xform.clone(),
        NodeKind::Light(LightId(0)),
    ));
    stage.nodes.push(Node::with_payload(
        sp("/World/Lights/Sky"),
        Some(9),
        Xform::identity(),
        NodeKind::Light(LightId(1)),
    ));

    // 相机
    let mut cam = CameraAsset::new(
        sp("/World/Cameras/Main"),
        Xform::trs(Vec3::new(0.0, -5.0, 2.0), Vec3::new(75.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
    );
    cam.lens.focal_length = 35.0;
    cam.lens.h_aperture = 36.0;
    cam.lens.v_aperture = 24.0;
    cam.lens.h_offset = 0.1;
    cam.lens.v_offset = -0.2;
    cam.clipping = (0.1, 1000.0);
    stage.cameras.push(cam);
    stage
        .nodes
        .push(Node::group(sp("/World/Cameras"), Some(0)));
    stage.nodes.push(Node::with_payload(
        sp("/World/Cameras/Main"),
        Some(12),
        stage.cameras[0].xform.clone(),
        NodeKind::Camera(CameraId(0)),
    ));

    // 出图设置组（§13 根布局：`/World/Render` 是 `RenderSettings` prim）。
    stage
        .nodes
        .push(Node::group(sp("/World/Render"), Some(0)));

    stage.render.camera = Some(CameraId(0));
    stage.render.resolution = (1280, 720);
    stage
}

fn all_import_diags_clean(diags: &Diagnostics) -> bool {
    !diags.has_fatal()
}

#[test]
fn roundtrip_bit_identical() {
    let stage = rich_stage();
    let text1 = usda::export(&stage);

    let mut diags = Diagnostics::default();
    let limits = Limits::DEFAULT;
    let stage2 = match usda::import(&text1, &limits, &mut diags) {
        Ok(s) => s,
        Err(e) => panic!("import failed: {e}\n----\n{text1}"),
    };
    assert!(all_import_diags_clean(&diags));
    let text2 = usda::export(&stage2);
    let stage3 = usda::import(&text2, &limits, &mut diags)
        .unwrap_or_else(|e| panic!("second import failed: {e}\n----\n{text2}"));
    let text3 = usda::export(&stage3);

    // 导出幂等：两次往返后字节完全一致。
    assert_eq!(text2, text3, "export not idempotent\n---1---\n{text1}\n---2---\n{text2}");

    // 结构逐项比对。
    assert_eq!(stage2.nodes.len(), stage.nodes.len());
    for (a, b) in stage.nodes.iter().zip(stage2.nodes.iter()) {
        assert_eq!(a.path, b.path);
        assert_eq!(a.payload, b.payload);
        assert_eq!(a.xform, b.xform, "xform mismatch on {}", a.path.as_str());
        assert_eq!(a.bindings.len(), b.bindings.len());
    }
    // 相机主值：焦距/孔径/偏移/裁切。
    assert_eq!(stage2.cameras.len(), 1);
    let c = &stage2.cameras[0];
    assert!((c.lens.focal_length - 35.0).abs() < 1e-4);
    assert!((c.lens.h_aperture - 36.0).abs() < 1e-4);
    assert!((c.lens.v_aperture - 24.0).abs() < 1e-4);
    assert!((c.lens.h_offset - 0.1).abs() < 1e-4);
    assert!((c.lens.v_offset + 0.2).abs() < 1e-4);
    assert!((c.clipping.0 - 0.1).abs() < 1e-4);
    assert!((c.clipping.1 - 1000.0).abs() < 1e-4);

    // 灯：类型、强度采样、参数。
    assert_eq!(stage2.lights.len(), 2);
    assert_eq!(stage2.lights[0].kind, LightKind::Rect);
    assert_eq!(
        stage2.lights[0].intensity,
        Animated::Samples {
            times: vec![0.0, 48.0],
            values: vec![100.0, 200.0],
            interp: Interp::Linear
        }
    );
    assert_eq!(stage2.lights[1].kind, LightKind::Dome);
    match &stage2.lights[1].params {
        LightParams::Dome { color, .. } => {
            assert!((color.0[0] - 0.2).abs() < 1e-4 && (color.0[2] - 0.5).abs() < 1e-4);
        }
        other => panic!("dome params lost: {other:?}"),
    }

    // 渲染设置写层元数据，不虚构节点。
    assert_eq!(stage2.render.resolution, (1280, 720));
    assert!(stage2.render.camera.is_some());

    // 材质：贴图 + 颜色相乘，贴图内容往返保留。
    assert_eq!(stage2.materials.len(), 1);
    assert_eq!(stage2.textures.len(), 1);
    // 贴图像素由 toolkit 层按 `path` 重新解码（usd-io 只负责 USD 文本/容器，不解码 PNG）。
    assert_eq!(stage2.textures[0].path.as_str(), "textures/checker.png");
    match &stage2.materials[0].surface.diffuse_color {
        Source::Mul(a, b) => {
            assert!(matches!(**a, Source::Tex { .. }));
            assert!(matches!(**b, Source::ConstColor(_)));
        }
        other => panic!("diffuse graph lost: {other:?}"),
    }
    // UV 变换往返（取整误差内）。
    if let Source::Mul(a, _) = &stage2.materials[0].surface.diffuse_color {
        if let Source::Tex { uv, .. } = &**a {
            assert!((uv.offset.x - 0.25).abs() < 1e-4);
            assert!((uv.offset.y - 0.0).abs() < 1e-4);
            assert!((uv.tiling.x - 2.0).abs() < 1e-4);
            assert!((uv.tiling.y - 2.0).abs() < 1e-4);
            assert!((uv.rotation_deg - 30.0).abs() < 1e-3);
        } else {
            panic!("texture lost");
        }
    }
    // 常量输入与遮蔽强度。
    assert!(matches!(stage2.materials[0].surface.occlusion_strength, Source::Const(v) if (v - 0.75).abs() < 1e-4));
}

#[test]
fn facevarying_roundtrip() {
    let mut stage = Stage::new();
    stage.nodes.push(Node::group(sp("/World"), None));
    let topo = Topology::new(vec![3, 3], vec![0, 2, 1, 0, 3, 2]).unwrap();
    let points = vec![p3(0.0, 0.0, 0.0), p3(1.0, 0.0, 0.0), p3(1.0, 1.0, 0.0), p3(0.0, 1.0, 0.0)];
    let st = vec![
        TexCoord2([0.0, 0.0]),
        TexCoord2([1.0, 0.0]),
        TexCoord2([1.0, 1.0]),
        TexCoord2([0.0, 1.0]),
        TexCoord2([0.0, 0.0]),
        TexCoord2([1.0, 1.0]),
    ];
    let mesh = MeshAsset::new(
        sp("/World/Tri"),
        topo,
        vec![
            Primvar {
                name: Token::intern("points"),
                role: Role::Point,
                interpolation: Interpolation::Vertex,
                values: PrimvarValues::Point(points),
                indices: None,
            },
            Primvar {
                name: Token::intern("st"),
                role: Role::TexCoord,
                interpolation: Interpolation::FaceVarying,
                values: PrimvarValues::TexCoord(st.clone()),
                indices: Some(vec![0, 1, 2, 0, 2, 3]),
            },
        ],
    );
    let mut mesh = mesh;
    mesh.double_sided = true;
    stage.meshes.push(mesh);
    stage.nodes.push(Node::with_payload(
        sp("/World/Tri"),
        Some(0),
        Xform::identity(),
        NodeKind::Mesh(MeshId(0)),
    ));

    let text = usda::export(&stage);
    assert!(text.contains("faceVarying"), "missing faceVarying:\n{text}");
    let mut diags = Diagnostics::default();
    let stage2 = usda::import(&text, &Limits::DEFAULT, &mut diags).unwrap();
    assert_eq!(stage2.meshes.len(), 1);
    let m = &stage2.meshes[0];
    let pv = m.primvar("st").expect("st primvar missing");
    assert_eq!(pv.interpolation, Interpolation::FaceVarying);
    assert_eq!(pv.values, PrimvarValues::TexCoord(st));
    assert_eq!(pv.indices, Some(vec![0, 1, 2, 0, 2, 3]));
    assert!(m.double_sided);
    assert_eq!(usda::export(&stage2), text);
}

#[test]
fn focal_length_roundtrip() {
    let mut stage = Stage::new();
    stage.nodes.push(Node::group(sp("/World"), None));
    let mut cam = CameraAsset::new(sp("/World/Cam"), Xform::identity());
    cam.lens.focal_length = 85.0;
    cam.lens.h_aperture = 36.0;
    cam.lens.v_aperture = 24.0;
    cam.lens.h_offset = 0.0;
    cam.lens.v_offset = 0.0;
    stage.cameras.push(cam);
    stage.nodes.push(Node::with_payload(
        sp("/World/Cam"),
        Some(0),
        Xform::identity(),
        NodeKind::Camera(CameraId(0)),
    ));
    let text = usda::export(&stage);
    assert!(text.contains("focalLength"), "missing focalLength:\n{text}");
    let mut diags = Diagnostics::default();
    let stage2 = usda::import(&text, &Limits::DEFAULT, &mut diags).unwrap();
    assert!((stage2.cameras[0].lens.focal_length - 85.0).abs() < 1e-4);
    assert_eq!(usda::export(&stage2), text);
}

/// 平行光角直径（USD `DistantLight.inputs:angle`，度）必须能写进 usda、读回来、再导出一致。
/// 0.53 是真实太阳；2.0 是面板量程（0.1..10）内的一个大值。
#[test]
fn angle_roundtrip_usda() {
    for angle_deg in [0.53_f32, 2.0_f32] {
        let mut stage = Stage::new();
        stage.nodes.push(Node::group(sp("/World"), None));

        let xform = Xform::identity();
        stage.lights.push(LightAsset {
            path: sp("/World/Lights/Sun"),
            kind: LightKind::Distant,
            xform: xform.clone(),
            color: Animated::Const(ColorLinear([1.0, 1.0, 1.0])),
            intensity: Animated::Const(1.0),
            exposure: 0.0,
            normalize: true,
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
            params: LightParams::Distant { angle_deg },
        });
        stage
            .nodes
            .push(Node::group(sp("/World/Lights"), Some(0)));
        stage.nodes.push(Node::with_payload(
            sp("/World/Lights/Sun"),
            Some(1),
            xform,
            NodeKind::Light(LightId(0)),
        ));

        let text = usda::export(&stage);
        assert!(text.contains("angle"), "missing angle:\n{text}");
        let expected_prop = format!("float inputs:angle = {angle_deg}");
        let angle_line = text
            .lines()
            .find(|line| line.contains("angle"))
            .expect("usda 文本里应有 angle 属性行");
        assert_eq!(
            angle_line.trim(),
            expected_prop,
            "angle 行原文不符:\n{text}"
        );

        let mut diags = Diagnostics::default();
        let stage2 = usda::import(&text, &Limits::DEFAULT, &mut diags).unwrap();
        assert_eq!(stage2.lights.len(), 1, "应读回一盏灯");
        match &stage2.lights[0].params {
            LightParams::Distant { angle_deg: got } => {
                assert!(
                    (got - angle_deg).abs() < 1e-5,
                    "angle 往返丢值: 写入 {angle_deg}，读回 {got}"
                );
            }
            other => panic!("应为 Distant 参数，实际 {other:?}"),
        }
        assert_eq!(usda::export(&stage2), text, "二次导出与首次不一致");
    }
}

#[test]
fn instancer_roundtrip() {
    let mut stage = Stage::new();
    stage.nodes.push(Node::group(sp("/World"), None));
    stage
        .nodes
        .push(Node::group(sp("/World/Assets"), Some(0)));
    stage.nodes.push(Node::with_payload(
        sp("/World/Assets/Proto"),
        Some(1),
        Xform::identity(),
        NodeKind::Sphere { radius: 0.1 },
    ));
    stage.instancers.push(Instancer {
        path: sp("/World/Instances"),
        prototypes: vec![NodeId(2)],
        proto_indices: vec![0, 0, 0],
        positions: Animated::Const(vec![
            p3(0.0, 0.0, 0.0),
            p3(1.0, 0.0, 0.0),
            p3(2.0, 0.0, 0.0),
        ]),
        orientations: Animated::Const(vec![
            [1.0, 0.0, 0.0, 0.0],
            [0.7071068, 0.0, 0.0, 0.7071068],
            [1.0, 0.0, 0.0, 0.0],
        ]),
        scales: Animated::Const(vec![
            Vector3(Vec3::new(1.0, 1.0, 1.0)),
            Vector3(Vec3::new(1.0, 1.0, 1.0)),
            Vector3(Vec3::new(0.5, 0.5, 0.5)),
        ]),
        ids: Some(vec![10, 11, 12]),
        invisible_ids: vec![11],
    });

    let text = usda::export(&stage);
    assert!(text.contains("PointInstancer"), "no PointInstancer:\n{text}");
    let mut diags = Diagnostics::default();
    let stage2 = usda::import(&text, &Limits::DEFAULT, &mut diags).unwrap();
    assert_eq!(stage2.instancers.len(), 1);
    let inst = &stage2.instancers[0];
    assert_eq!(inst.path, sp("/World/Instances"));
    assert_eq!(inst.prototypes, vec![NodeId(2)]);
    assert_eq!(inst.proto_indices, vec![0, 0, 0]);
    assert_eq!(inst.ids, Some(vec![10, 11, 12]));
    assert_eq!(inst.invisible_ids, vec![11]);
    match &inst.positions {
        Animated::Const(v) => {
            assert_eq!(v.len(), 3);
            assert!((v[2].0.x - 2.0).abs() < 1e-4);
        }
        other => panic!("positions not const: {other:?}"),
    }
    assert_eq!(usda::export(&stage2), text);
}

#[test]
fn bag_roundtrip_bit_identical() {
    let mut stage = Stage::new();
    stage.nodes.push(Node::group(sp("/World"), None));
    stage.nodes.push(Node::with_payload(
        sp("/World/Thing"),
        Some(0),
        Xform::identity(),
        NodeKind::Unknown(Token::intern("SomeCustomSchema")),
    ));

    let mut bag = Bag::new();
    let mut attr = UnknownAttr::new(
        "geom23:customWeight",
        "float",
        Animated::Const(UnknownValue::Float(0.42)),
    );
    attr.metadata.push((
        Token::intern("doc"),
        UnknownValue::String("weight".into()),
    ));
    let mut diags = Diagnostics::default();
    bag.push_attr(attr, "/World/Thing", &Limits::DEFAULT, &mut diags);
    let attr2 = UnknownAttr::new(
        "geom23:tags",
        "string[]",
        Animated::Const(UnknownValue::Array(vec![
            UnknownValue::String("a".into()),
            UnknownValue::String("b".into()),
        ])),
    );
    bag.push_attr(attr2, "/World/Thing", &Limits::DEFAULT, &mut diags);
    bag.push_other(
        "customData",
        UnknownValue::Dict(vec![(
            Token::intern("note"),
            UnknownValue::Int(7),
        )]),
    );
    bag.push_schema(ApiSchema::unknown("Geom23CustomAPI"));
    bag.meta.display_name = Some("Thing".into());
    bag.meta.documentation = Some("A custom thing".into());
    stage.bag.push((sp("/World/Thing"), bag));

    let text = usda::export(&stage);
    assert!(text.contains("SomeCustomSchema"), "{text}");
    let mut diags = Diagnostics::default();
    let stage2 = usda::import(&text, &Limits::DEFAULT, &mut diags).unwrap();
    let text2 = usda::export(&stage2);
    assert_eq!(text, text2, "bag not preserved bit-identically");

    // bag 内容确实被读回
    let (path, bag2) = stage2.bag.iter().find(|(p, _)| *p == sp("/World/Thing")).expect("bag missing");
    assert_eq!(path, &sp("/World/Thing"));
    assert!(bag2.meta.display_name.as_deref() == Some("Thing"));
    assert!(bag2
        .schemas
        .iter()
        .any(|s| s.name == Token::intern("Geom23CustomAPI")));
    let w = bag2
        .meta
        .attrs
        .iter()
        .find(|a| a.name == Token::intern("geom23:customWeight"))
        .expect("customWeight missing");
    assert_eq!(w.value, Animated::Const(UnknownValue::Float(0.42)));
}

#[test]
fn huge_array_rejected() {
    // 数组长度超过 limits.array_len 时，解析器拒绝。
    let mut src = String::from("#usda 1.0\n(\n    defaultPrim = \"World\"\n)\n\ndef Xform \"World\" {\n    int[] numbers = [");
    let limit = 8usize;
    for i in 0..(limit + 1) {
        if i > 0 {
            src.push_str(", ");
        }
        src.push('1');
    }
    src.push_str("]\n}\n");
    let mut limits = Limits::DEFAULT;
    limits.array_len = limit;
    let mut diags = Diagnostics::default();
    let res = usda::import(&src, &limits, &mut diags);
    assert!(res.is_err(), "huge array must be rejected");
    let e = res.err().unwrap();
    assert!(
        e.code.starts_with("usd.err.security.limit") || e.code.starts_with("usd.err.security"),
        "unexpected error code: {e}"
    );
}

#[test]
fn absolute_asset_rejected() {
    let src = r#"#usda 1.0
(
    defaultPrim = "World"
)

def Xform "World"
{
    def Material "Looks_Mat"
    {
        def Shader "PreviewSurface"
        {
            uniform token info:id = "UsdPreviewSurface"
            color3f inputs:diffuseColor.connect = </World/Looks_Mat/PreviewSurface_Tex.outputs:rgb>
            float inputs:roughness = 0.5
        }

        def Shader "PreviewSurface_Tex"
        {
            uniform token info:id = "UsdUVTexture"
            asset inputs:file = @/etc/passwd@
            float2 inputs:st = (0, 0)
            float4 inputs:fallback = (0.5, 0.5, 0.5, 1)
        }
    }
}
"#;
    let mut diags = Diagnostics::default();
    let stage = usda::import(src, &Limits::DEFAULT, &mut diags).expect("import should still succeed with fallback");
    assert!(
        diags.has_code("usd.err.security.path"),
        "absolute asset path must be diagnosed: {:?}",
        diags.items()
    );
    assert!(
        stage.textures.is_empty(),
        "absolute asset must not be loaded as texture"
    );
}

#[test]
fn sidecar_hash_mismatch() {
    let stage = rich_stage();
    let dir = std::env::temp_dir().join(format!("geom23_usd_io_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("scene.usda");

    let mut sc = Sidecar::new(AssetPath::verbatim("./scene.usda"), [0u8; 32]);
    sc.selection.push(Pick {
        path: sp("/World/Assets/Quad"),
        elem: None,
        idx: None,
    });
    sc.mode = (EditMode::Face, Tool::Rotate);
    let saved = file::save(&path, &stage, Some(sc)).expect("save ok");
    assert!(saved.sidecar_path.is_some());

    // 正常加载：sidecar 校验通过。
    let loaded = file::load(&path, &Limits::DEFAULT).expect("load ok");
    assert!(loaded.sidecar.is_some(), "sidecar should load");

    // 篡改 USD 内容：sidecar 哈希不符 → 拒绝加载 sidecar 并记诊断，舞台本身仍可加载。
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("\n# tampered\n");
    std::fs::write(&path, text).unwrap();
    let loaded2 = file::load(&path, &Limits::DEFAULT).expect("usd itself still loads");
    assert!(loaded2.sidecar.is_none(), "mismatched sidecar must be rejected");
    assert!(
        loaded2.diagnostics.has_code("usd.warn.sidecar.hash_mismatch"),
        "hash mismatch must be diagnosed: {:?}",
        loaded2.diagnostics.items()
    );

    // 直接对 sidecar 文本做带哈希校验。
    let sc_path = saved.sidecar_path.unwrap();
    let sc_text = std::fs::read_to_string(&sc_path).unwrap();
    let mut d = Diagnostics::default();
    let res = sidecar::parse_checked(&sc_text, &[0xFFu8; 32], &mut d);
    assert!(res.is_err());
    assert!(d.has_code("usd.warn.sidecar.hash_mismatch"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sidecar_missing_ok() {
    let stage = rich_stage();
    let dir = std::env::temp_dir().join(format!("geom23_usd_io_test_missing_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("only.usda");
    file::save(&path, &stage, None).expect("save ok");
    assert!(!path.with_extension("geom23.json").exists());
    let loaded = file::load(&path, &Limits::DEFAULT).expect("load without sidecar must succeed");
    assert!(loaded.sidecar.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// 最小 stored zip 构造（可覆盖声明的解压长度，用于构造 zip bomb / zip slip 样本）。
fn mini_zip(name: &str, data: &[u8], declared_uncomp: Option<u32>, ext_attr: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let name_b = name.as_bytes();
    let crc = 0u32;
    let comp_size = data.len() as u32;
    let uncomp_size = declared_uncomp.unwrap_or(comp_size);
    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&comp_size.to_le_bytes());
    out.extend_from_slice(&uncomp_size.to_le_bytes());
    out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(name_b);
    out.extend_from_slice(data);
    let central_off = out.len() as u32;
    out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&comp_size.to_le_bytes());
    out.extend_from_slice(&uncomp_size.to_le_bytes());
    out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&ext_attr.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(name_b);
    let central_size = out.len() as u32 - central_off;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn usdz_zip_slip_rejected() {
    for bad in ["../evil.usda", "a/../../evil.usda", "/abs/evil.usda", "C:/evil.usda"] {
        let zip = mini_zip(bad, b"hello", None, 0);
        let res = usdz::read(&zip, &Limits::DEFAULT);
        assert!(res.is_err(), "zip slip entry `{bad}` must be rejected");
    }
    // 符号链接条目同样拒绝。
    let zip = mini_zip("link.usda", b"x", None, 0xA000u32 << 16);
    assert!(usdz::read(&zip, &Limits::DEFAULT).is_err());
}

#[test]
fn zip_bomb_rejected() {
    // 声明解压 1_000_000 字节但只存了 10 字节 → 压缩比 100000:1，超出上限。
    let zip = mini_zip("scene.usda", b"0123456789", Some(1_000_000), 0);
    let res = usdz::read(&zip, &Limits::DEFAULT);
    assert!(res.is_err(), "zip bomb must be rejected");
    let e: IoError = res.unwrap_err();
    assert!(e.code.contains("zip"), "unexpected code: {e}");
}

#[test]
fn usdz_roundtrip_via_file() {
    let stage = rich_stage();
    let dir = std::env::temp_dir().join(format!("geom23_usd_io_test_usdz_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pack.usdz");
    let sc = Sidecar::new(AssetPath::verbatim("./scene.usda"), [0u8; 32]);
    file::save_usdz(&path, &stage, Some(sc)).expect("save usdz");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let loaded = file::load(&path, &Limits::DEFAULT).expect("load usdz");
    assert_eq!(loaded.stage.nodes.len(), stage.nodes.len());
    assert_eq!(usda::export(&loaded.stage), usda::export(&stage));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn up_axis_and_units_are_converted_at_import() {
    // USD规范要求：Stage 恒 upAxis="Z" / metersPerUnit=1；非 Z 上轴与非米单位在导入边界转一次（§21.8 / §21.9 / §27.7-1）。
    let src = r#"#usda 1.0
(
    defaultPrim = "World"
    metersPerUnit = 0.01
    upAxis = "Y"
)

def Xform "World"
{
}
"#;
    let mut diags = Diagnostics::default();
    let stage = usda::import(src, &Limits::DEFAULT, &mut diags).expect("import");
    assert_eq!(stage.meta.up, UpAxis::Z);
    assert!((stage.meta.meters_per_unit - 1.0).abs() < 1e-6);
    let mut cache = ForwardCache::new(stage.nodes.len());
    cache.update(&stage.nodes, 0.0);
    let w = cache.xform.world(0);
    let p = w.transform_point3(Vec3::new(1.0, 2.0, 3.0));
    // (x, y, z) → 0.01 · (x, −z, y)
    assert!((p.x - 0.01).abs() < 1e-6, "{p:?}");
    assert!((p.y + 0.03).abs() < 1e-6, "{p:?}");
    assert!((p.z - 0.02).abs() < 1e-6, "{p:?}");
}

// ===== UsdLux 灯属性命名空间（inputs:）与旧名兼容一轮 =====

/// 六种灯各一盏，带可区分的尺寸/开关/贴图/整形参数。
fn six_light_stage() -> Stage {
    let mut stage = Stage::new();
    stage.nodes.push(Node::group(sp("/World"), None));
    let lights_group = 1u32;
    stage
        .nodes
        .push(Node::group(sp("/World/Lights"), Some(0)));
    stage.textures.push(TextureAsset::new(
        AssetPath::new("textures/env.hdr").unwrap(),
        ImageRef::new(1, 1, vec![0, 0, 0, 255]),
        ColorSpace::Srgb,
    ));

    let mut add = |name: &str,
                   kind: LightKind,
                   base_color: ColorLinear,
                   params: LightParams,
                   shaping: Option<Shaping>| {
        let id = LightId(stage.lights.len() as u32);
        let path = sp(&format!("/World/Lights/{name}"));
        stage.lights.push(LightAsset {
            path: path.clone(),
            kind,
            xform: Xform::identity(),
            color: Animated::Const(base_color),
            intensity: Animated::Const(42.0),
            exposure: 0.5,
            normalize: true,
            diffuse: 1.0,
            specular: 1.0,
            shaping,
            params,
        });
        stage.nodes.push(Node::with_payload(
            path,
            Some(lights_group),
            Xform::identity(),
            NodeKind::Light(id),
        ));
    };

    let warm = ColorLinear([0.8, 0.7, 0.6]);
    add(
        "Sun",
        LightKind::Distant,
        warm,
        LightParams::Distant { angle_deg: 1.25 },
        None,
    );
    add(
        "Ball",
        LightKind::Sphere,
        warm,
        LightParams::Sphere {
            radius: 0.75,
            treat_as_point: true,
        },
        None,
    );
    add(
        "Panel",
        LightKind::Rect,
        warm,
        LightParams::Rect {
            width: 2.0,
            height: 1.0,
        },
        Some(Shaping {
            cone_angle_deg: 60.0,
            cone_softness: 0.5,
            focus: Some(2.0),
        }),
    );
    add(
        "Disk",
        LightKind::Disk,
        warm,
        LightParams::Disk { radius: 0.4 },
        None,
    );
    add(
        "Tube",
        LightKind::Cylinder,
        warm,
        LightParams::Cylinder {
            radius: 0.3,
            height: 1.5,
        },
        None,
    );
    // Dome 颜色与基类 inputs:color 同源（新口径不再单独写 geom23:domeColor）。
    let dome_color = ColorLinear([0.1, 0.2, 0.3]);
    add(
        "Env",
        LightKind::Dome,
        dome_color,
        LightParams::Dome {
            texture: Some(TextureId(0)),
            color: dome_color,
        },
        None,
    );
    stage
}

/// 逐字段比对灯资产（浮点用容差），覆盖 kind/color/intensity/exposure/normalize/params/shaping。
fn assert_light_fields(got: &LightAsset, want: &LightAsset) {
    assert_eq!(got.kind, want.kind, "kind");
    assert_eq!(got.normalize, want.normalize, "normalize");
    assert_eq!(got.intensity, want.intensity, "intensity");
    assert!((got.exposure - want.exposure).abs() < 1e-6, "exposure");
    match (&got.color, &want.color) {
        (Animated::Const(g), Animated::Const(w)) => {
            for i in 0..3 {
                assert!((g.0[i] - w.0[i]).abs() < 1e-6, "color[{i}]");
            }
        }
        (g, w) => panic!("color animation mismatch: {g:?} vs {w:?}"),
    }
    match (&got.shaping, &want.shaping) {
        (Some(g), Some(w)) => {
            assert!((g.cone_angle_deg - w.cone_angle_deg).abs() < 1e-5, "cone angle");
            assert!((g.cone_softness - w.cone_softness).abs() < 1e-5, "cone softness");
            match (g.focus, w.focus) {
                (Some(a), Some(b)) => assert!((a - b).abs() < 1e-5, "focus"),
                (None, None) => {}
                _ => panic!("focus mismatch: {:?} vs {:?}", g.focus, w.focus),
            }
        }
        (None, None) => {}
        _ => panic!("shaping mismatch: {:?} vs {:?}", got.shaping, want.shaping),
    }
    match (&got.params, &want.params) {
        (LightParams::Distant { angle_deg: g }, LightParams::Distant { angle_deg: w }) => {
            assert!((g - w).abs() < 1e-5, "angle");
        }
        (
            LightParams::Sphere {
                radius: gr,
                treat_as_point: gt,
            },
            LightParams::Sphere {
                radius: wr,
                treat_as_point: wt,
            },
        ) => {
            assert!((gr - wr).abs() < 1e-5, "sphere radius");
            assert_eq!(gt, wt, "treat_as_point");
        }
        (
            LightParams::Rect { width: gw, height: gh },
            LightParams::Rect { width: ww, height: wh },
        ) => {
            assert!((gw - ww).abs() < 1e-5, "rect width");
            assert!((gh - wh).abs() < 1e-5, "rect height");
        }
        (LightParams::Disk { radius: g }, LightParams::Disk { radius: w }) => {
            assert!((g - w).abs() < 1e-5, "disk radius");
        }
        (
            LightParams::Cylinder {
                radius: gr,
                height: gh,
            },
            LightParams::Cylinder {
                radius: wr,
                height: wh,
            },
        ) => {
            assert!((gr - wr).abs() < 1e-5, "cylinder radius");
            assert!((gh - wh).abs() < 1e-5, "cylinder height");
        }
        (
            LightParams::Dome {
                texture: gt,
                color: gc,
            },
            LightParams::Dome {
                texture: wt,
                color: wc,
            },
        ) => {
            assert_eq!(gt, wt, "dome texture id");
            for i in 0..3 {
                assert!((gc.0[i] - wc.0[i]).abs() < 1e-6, "dome color[{i}]");
            }
        }
        _ => panic!("params kind mismatch: {:?} vs {:?}", got.params, want.params),
    }
}

#[test]
fn light_usdlux_property_names() {
    let stage = six_light_stage();
    let text = usda::export(&stage);

    for prop in [
        "inputs:angle",
        "inputs:radius",
        "inputs:width",
        "inputs:height",
        "inputs:treatAsPoint",
        "inputs:texture:file",
    ] {
        assert!(text.contains(prop), "缺少 UsdLux 属性 `{prop}`:\n{text}");
    }

    // 旧的无前缀尺寸/开关名与自造 Dome 颜色不得再作为独立属性写出。
    for bad in [
        "float angle =",
        "float radius =",
        "float width =",
        "float height =",
        "bool treatAsPoint =",
        "geom23:domeColor",
    ] {
        assert!(!text.contains(bad), "仍写出旧属性 `{bad}`:\n{text}");
    }

    assert!(
        text.contains("asset inputs:texture:file = @textures/env.hdr@"),
        "Dome 贴图行不符:\n{text}"
    );
}

#[test]
fn light_usdlux_roundtrip_all_kinds() {
    let want = six_light_stage();
    let text = usda::export(&want);

    let mut diags = Diagnostics::default();
    let got = usda::import(&text, &Limits::DEFAULT, &mut diags).expect("import");
    assert!(!diags.has_fatal(), "import fatal: {:?}", diags.items());
    assert_eq!(got.lights.len(), 6, "应读回六盏灯");

    for (g, w) in got.lights.iter().zip(want.lights.iter()) {
        assert_eq!(g.path, w.path, "light path");
        assert_light_fields(g, w);
    }

    let dome = got
        .lights
        .iter()
        .find(|l| l.kind == LightKind::Dome)
        .expect("dome light");
    match &dome.params {
        LightParams::Dome {
            texture: Some(id), ..
        } => {
            assert_eq!(
                got.textures[id.index()].path.as_str(),
                "textures/env.hdr",
                "dome 贴图路径"
            );
        }
        other => panic!("dome texture lost: {other:?}"),
    }

    // 二次导出幂等：往返后文本不再变化。
    let text2 = usda::export(&got);
    assert_eq!(text2, text, "re-export not idempotent:\n---1---\n{text}\n---2---\n{text2}");
}

/// USD `inputs:diffuse` / `inputs:specular` 两路权重（默认 1.0）：usda 写出再读回。
#[test]
fn light_diffuse_specular_roundtrip() {
    let mut want = six_light_stage();
    let weights = [0.25f32, 0.6, 0.0, 1.0, 0.35, 0.8];
    for (light, d) in want.lights.iter_mut().zip(weights.iter().copied()) {
        light.diffuse = d;
        light.specular = (1.0 - d) * 0.5;
    }
    let text = usda::export(&want);
    assert!(
        text.contains("float inputs:diffuse =") && text.contains("float inputs:specular ="),
        "usda 里必须写出两路权重:\n{text}"
    );

    let mut diags = Diagnostics::default();
    let got = usda::import(&text, &Limits::DEFAULT, &mut diags).expect("import");
    assert!(!diags.has_fatal(), "import fatal: {:?}", diags.items());
    assert_eq!(got.lights.len(), want.lights.len());
    for (g, w) in got.lights.iter().zip(want.lights.iter()) {
        assert!(
            (g.diffuse - w.diffuse).abs() < 1e-6,
            "{}: inputs:diffuse 读回 {:.4} ≠ {:.4}",
            w.path.as_str(),
            g.diffuse,
            w.diffuse
        );
        assert!(
            (g.specular - w.specular).abs() < 1e-6,
            "{}: inputs:specular 读回 {:.4} ≠ {:.4}",
            w.path.as_str(),
            g.specular,
            w.specular
        );
    }

    // 缺省：不写两路权重的灯读回默认 1.0。
    let src = r#"#usda 1.0
(
    defaultPrim = "World"
)

def Xform "World"
{
    def DistantLight "Plain"
    {
        float inputs:intensity = 2
    }
}
"#;
    let mut diags = Diagnostics::default();
    let stage = usda::import(src, &Limits::DEFAULT, &mut diags).expect("default import");
    let plain = stage.lights.first().expect("distant light");
    assert!(
        (plain.diffuse - 1.0).abs() < 1e-6 && (plain.specular - 1.0).abs() < 1e-6,
        "缺省 inputs:diffuse/specular 应回 1.0，实得 {:.4}/{:.4}",
        plain.diffuse,
        plain.specular
    );
}

#[test]
fn light_legacy_unprefixed_names_warn_and_read() {
    // 旧写法：Sphere 的无前缀 radius/treatAsPoint，Dome 的自造 geom23:domeColor。
    let src = r#"#usda 1.0
(
    defaultPrim = "World"
)

def Xform "World"
{
    def SphereLight "LegacySphere"
    {
        color3f inputs:color = (1, 1, 1)
        float inputs:intensity = 1
        float radius = 0.75
        bool treatAsPoint = 1
    }

    def DomeLight "LegacyDome"
    {
        color3f geom23:domeColor = (0.4, 0.5, 0.6)
    }
}
"#;
    let mut diags = Diagnostics::default();
    let stage = usda::import(src, &Limits::DEFAULT, &mut diags).expect("legacy import");

    assert!(
        diags.has_code("usd.warn.light.legacy"),
        "旧属性必须记 usd.warn.light.legacy: {:?}",
        diags.items()
    );

    let radius_warn = diags
        .items()
        .iter()
        .find(|d| d.code == "usd.warn.light.legacy" && d.detail.contains("radius"))
        .expect("radius 旧名诊断");
    assert!(
        radius_warn.detail.contains("inputs:radius"),
        "detail 必须写清新口径: {}",
        radius_warn.detail
    );

    let dome_warn = diags
        .items()
        .iter()
        .find(|d| d.code == "usd.warn.light.legacy" && d.detail.contains("geom23:domeColor"))
        .expect("geom23:domeColor 旧名诊断");
    assert!(
        dome_warn.detail.contains("inputs:color"),
        "detail 必须写清新口径: {}",
        dome_warn.detail
    );

    let sphere = stage
        .lights
        .iter()
        .find(|l| l.kind == LightKind::Sphere)
        .expect("sphere");
    match &sphere.params {
        LightParams::Sphere {
            radius,
            treat_as_point,
        } => {
            assert!((radius - 0.75).abs() < 1e-5, "旧 radius 读值错误: {radius}");
            assert!(*treat_as_point, "旧 treatAsPoint 读值错误");
        }
        other => panic!("bad sphere params: {other:?}"),
    }

    let dome = stage
        .lights
        .iter()
        .find(|l| l.kind == LightKind::Dome)
        .expect("dome");
    match &dome.params {
        LightParams::Dome { color, .. } => {
            assert!((color.0[0] - 0.4).abs() < 1e-5);
            assert!((color.0[1] - 0.5).abs() < 1e-5);
            assert!((color.0[2] - 0.6).abs() < 1e-5);
        }
        other => panic!("bad dome params: {other:?}"),
    }
}

#[test]
fn light_roundtrip_leaves_no_bag_residue() {
    let want = six_light_stage();
    let text = usda::export(&want);
    let mut diags = Diagnostics::default();
    let got = usda::import(&text, &Limits::DEFAULT, &mut diags).expect("import");

    for (path, _bag) in &got.bag {
        assert!(
            !path.as_str().starts_with("/World/Lights"),
            "灯 prim 残留未建模属性（会被再次导出）: {}",
            path.as_str()
        );
    }
}
