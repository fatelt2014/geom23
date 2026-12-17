// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景档位预算断言——场景打开后把实测指标和预算逐项对照，越界出违规清单与退出码。
//! 参数和返回：[`SceneBudget`]；[`SceneReport`]；[`Violation`]；[`check`]；[`exit_code`]。
//! 一般用法：加载 / 跑分后填一份 [`SceneReport`]，`check` 出违规；CI / 面板按 [`exit_code`] 判成败。
//! 用在：engine 场景验收；演示模式的预算门禁。

/// 场景预算上限（对应台账 #4 的档位断言）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneBudget {
    /// 单帧毫秒上限。
    pub max_frame_ms: f64,
    /// 一帧绘制调用数上限。
    pub max_draw_calls: u32,
    /// 三角形总数上限。
    pub max_triangles: u64,
    /// 顶点总数上限。
    pub max_vertices: u64,
    /// 几何 / 资源驻留字节上限。
    pub max_alloc_bytes: u64,
}

impl Default for SceneBudget {
    fn default() -> Self {
        Self {
            max_frame_ms: 32.0,
            max_draw_calls: 4096,
            max_triangles: 100_000_000,
            max_vertices: 100_000_000,
            max_alloc_bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}

/// 实测指标报告（由跑分 / 面板采集后填进来）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneReport {
    pub frame_ms: f64,
    pub draw_calls: u32,
    pub triangles: u64,
    pub vertices: u64,
    pub alloc_bytes: u64,
}

/// 一条预算越界记录。
#[derive(Clone, Debug, PartialEq)]
pub struct Violation {
    pub field: &'static str,
    pub budget: u64,
    pub observed: u64,
}

/// 逐项对照；返回越界清单（空 = 达标）。
pub fn check(budget: &SceneBudget, report: &SceneReport) -> Vec<Violation> {
    let mut violations = Vec::new();
    if report.frame_ms > budget.max_frame_ms {
        violations.push(Violation {
            field: "frame_ms",
            budget: budget.max_frame_ms as u64,
            observed: report.frame_ms as u64,
        });
    }
    if report.draw_calls as u64 > budget.max_draw_calls as u64 {
        violations.push(Violation {
            field: "draw_calls",
            budget: budget.max_draw_calls as u64,
            observed: report.draw_calls as u64,
        });
    }
    if report.triangles > budget.max_triangles {
        violations.push(Violation {
            field: "triangles",
            budget: budget.max_triangles,
            observed: report.triangles,
        });
    }
    if report.vertices > budget.max_vertices {
        violations.push(Violation {
            field: "vertices",
            budget: budget.max_vertices,
            observed: report.vertices,
        });
    }
    if report.alloc_bytes > budget.max_alloc_bytes {
        violations.push(Violation {
            field: "alloc_bytes",
            budget: budget.max_alloc_bytes,
            observed: report.alloc_bytes,
        });
    }
    violations
}

/// 门禁退出码：达标 0，有越界 1（与 shell / CI 的非零约定一致）。
pub fn exit_code(violations: &[Violation]) -> i32 {
    if violations.is_empty() { 0 } else { 1 }
}

/// 场景档位（台账 #4）。P1 空场景、P2 白盒、P3 立方体场；阈值以场景文件 `[budget]` 为准，
/// 这里只给档位名与 P1 的硬指标（需求文档：空场景 ≤2 ms）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneTier {
    P1Empty,
    P2Whitebox,
    P3CubeField,
    /// 未识别档位（仍可按文件里的数值断言）。
    Custom,
}

impl SceneTier {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "P1" | "P1_EMPTY" | "EMPTY" => SceneTier::P1Empty,
            "P2" | "P2_WHITEBOX" | "WHITEBOX" => SceneTier::P2Whitebox,
            "P3" | "P3_CUBE_FIELD" | "CUBE_FIELD" => SceneTier::P3CubeField,
            _ => SceneTier::Custom,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SceneTier::P1Empty => "P1",
            SceneTier::P2Whitebox => "P2",
            SceneTier::P3CubeField => "P3",
            SceneTier::Custom => "CUSTOM",
        }
    }

    /// P1 空场景预算（需求：空场景单帧 ≤2 ms，无绘制/三角形/顶点/几何驻留）。
    pub fn p1_empty() -> SceneBudget {
        SceneBudget {
            max_frame_ms: 2.0,
            max_draw_calls: 0,
            max_triangles: 0,
            max_vertices: 0,
            max_alloc_bytes: 0,
        }
    }
}

/// 随场景文件加载的预算：场景元信息 + 预算阈值。
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedSceneBudget {
    pub name: String,
    pub tier: SceneTier,
    pub tier_raw: String,
    pub budget: SceneBudget,
}

/// 场景预算文件解析失败（缺字段 / 数值非法 / 段结构错误）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BudgetParseError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for BudgetParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "第 {} 行预算解析失败: {}", self.line, self.message)
    }
}

impl std::error::Error for BudgetParseError {}

/// 加载/读取场景预算文件的 IO 错误。
#[derive(Debug)]
pub struct BudgetLoadError {
    pub path: String,
    pub source: std::io::Error,
}

impl std::fmt::Display for BudgetLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "无法读取场景预算文件 {}: {}", self.path, self.source)
    }
}

impl std::error::Error for BudgetLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn parse_num<T: std::str::FromStr>(line: usize, key: &str, raw: &str) -> Result<T, BudgetParseError>
where
    T::Err: std::fmt::Display,
{
    raw.trim().parse::<T>().map_err(|e| BudgetParseError {
        line,
        message: format!("字段 {key} 的值 {raw:?} 无法解析: {e}"),
    })
}

/// 解析场景文本中的 `[scene]` 与 `[budget]` 段（极简 INI 风格，无第三方依赖）。
///
/// 支持的键：
/// - `[scene] name=`、`tier=P1|P2|P3`
/// - `[budget] frame_ms=`（或 `max_frame_ms=`）、`draw_calls=`、`triangles=`、
///   `vertices=`、`alloc_bytes=`
///
/// 注释以 `#` 或 `;` 开头；未知键忽略（前向兼容）；缺省数值取 [`SceneBudget::default`]。
pub fn parse_scene_budget(text: &str) -> Result<LoadedSceneBudget, BudgetParseError> {
    let mut name = String::new();
    let mut tier_raw = String::new();
    let mut in_budget = false;
    let mut budget = SceneBudget::default();
    let mut frame_seen = false;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            in_budget = section == "budget";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(BudgetParseError {
                line: line_no,
                message: format!("无法识别的行（应为 key=value）: {line:?}"),
            });
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();

        match key.as_str() {
            "name" if !in_budget => name = value.to_string(),
            "tier" if !in_budget => tier_raw = value.to_string(),
            "frame_ms" | "max_frame_ms" if in_budget => {
                budget.max_frame_ms = parse_num(line_no, &key, value)?;
                frame_seen = true;
            }
            "draw_calls" | "max_draw_calls" if in_budget => {
                budget.max_draw_calls = parse_num(line_no, &key, value)?;
            }
            "triangles" | "max_triangles" if in_budget => {
                budget.max_triangles = parse_num(line_no, &key, value)?;
            }
            "vertices" | "max_vertices" if in_budget => {
                budget.max_vertices = parse_num(line_no, &key, value)?;
            }
            "alloc_bytes" | "max_alloc_bytes" if in_budget => {
                budget.max_alloc_bytes = parse_num(line_no, &key, value)?;
            }
            // 其它段（如 [render]）或未知键：忽略，保证前向兼容。
            _ => {}
        }
    }

    if !frame_seen {
        return Err(BudgetParseError {
            line: 0,
            message: "缺少 [budget] frame_ms（单帧预算）".to_string(),
        });
    }

    let tier = if tier_raw.is_empty() {
        SceneTier::Custom
    } else {
        SceneTier::parse(&tier_raw)
    };

    Ok(LoadedSceneBudget {
        name,
        tier,
        tier_raw,
        budget,
    })
}

/// 从文件加载场景预算（路径通常是 `scenes/perf/*.geom23`）。
pub fn load_scene_budget(path: &std::path::Path) -> Result<LoadedSceneBudget, BudgetLoadError> {
    let text = std::fs::read_to_string(path).map_err(|source| BudgetLoadError {
        path: path.display().to_string(),
        source,
    })?;
    parse_scene_budget(&text).map_err(|e| BudgetLoadError {
        path: path.display().to_string(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()),
    })
}

/// 「随场景加载返回退出码」的门禁入口：加载场景预算 → 对照实测报告 → 返回进程退出码。
///
/// 返回：`0` 达标；`1` 有越界；`2` 场景文件缺失/解析失败（调用方应打印错误）。
/// 越界明细通过 [`check`] 得到，调用方负责打印（库不直接写 stdout，便于测试与面板复用）。
pub fn run_gate(
    scene: &LoadedSceneBudget,
    report: &SceneReport,
) -> (i32, Vec<Violation>) {
    let violations = check(&scene.budget, report);
    (exit_code(&violations), violations)
}

/// 把越界清单格式化成可打印的多行文本（案例/CI 直接输出）。
pub fn format_violations(scene: &LoadedSceneBudget, violations: &[Violation]) -> String {
    let mut out = format!(
        "预算门禁 [{}] {}：{} 项越界\n",
        scene.tier.as_str(),
        if scene.name.is_empty() { "(未命名场景)" } else { &scene.name },
        violations.len()
    );
    for v in violations {
        out.push_str(&format!(
            "  ✗ {} 实测 {} > 预算 {}\n",
            v.field, v.observed, v.budget
        ));
    }
    if violations.is_empty() {
        out.push_str("  ✓ 全部指标在预算内\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_budget_passes() {
        let budget = SceneBudget::default();
        let report = SceneReport {
            frame_ms: 16.5,
            draw_calls: 1200,
            triangles: 20_000_000,
            vertices: 40_000_000,
            alloc_bytes: 2 * 1024 * 1024 * 1024,
        };
        let violations = check(&budget, &report);
        assert!(violations.is_empty());
        assert_eq!(exit_code(&violations), 0);
    }

    #[test]
    fn over_budget_is_named_and_fails_gate() {
        let budget = SceneBudget::default();
        let report = SceneReport {
            frame_ms: 45.0,
            draw_calls: 9000,
            triangles: 20_000_000,
            vertices: 40_000_000,
            alloc_bytes: 2 * 1024 * 1024 * 1024,
        };
        let violations = check(&budget, &report);
        assert_eq!(violations.len(), 2);
        let fields: Vec<&str> = violations.iter().map(|v| v.field).collect();
        assert!(fields.contains(&"frame_ms"));
        assert!(fields.contains(&"draw_calls"));
        assert_eq!(exit_code(&violations), 1);
    }

    #[test]
    fn parses_p1_scene_file_and_gate_exit_codes() {
        let text = r#"
# P1 空场景
[scene]
name = p1-empty
tier = P1

[budget]
frame_ms = 2.0
draw_calls = 0
triangles = 0
vertices = 0
alloc_bytes = 0
"#;
        let scene = parse_scene_budget(text).unwrap();
        assert_eq!(scene.name, "p1-empty");
        assert_eq!(scene.tier, SceneTier::P1Empty);
        assert_eq!(scene.budget.max_frame_ms, 2.0);

        // 空场景报告达标 → 0。
        let ok = SceneReport::default();
        let (code, v) = run_gate(&scene, &ok);
        assert_eq!(code, 0);
        assert!(v.is_empty());

        // 有一帧耗时即越界 → 1。
        let bad = SceneReport { frame_ms: 3.1, ..Default::default() };
        let (code, v) = run_gate(&scene, &bad);
        assert_eq!(code, 1);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].field, "frame_ms");
    }

    #[test]
    fn missing_frame_budget_is_parse_error() {
        let err = parse_scene_budget("[scene]\nname=x\n").unwrap_err();
        assert!(err.message.contains("frame_ms"));
    }

    #[test]
    fn unknown_keys_and_comments_are_ignored() {
        let text = "[scene]\nname = p3\n# 注释\n[tier]\nfoo=bar\n[budget]\nframe_ms=16.7\ndraw_calls=4096\n";
        let scene = parse_scene_budget(text).unwrap();
        assert_eq!(scene.tier, SceneTier::Custom);
        assert_eq!(scene.budget.max_frame_ms, 16.7);
        assert_eq!(scene.budget.max_draw_calls, 4096);
    }

    #[test]
    fn p3_cube_field_budget_loads() {
        let text = r#"
[scene]
name = p3-cube-field
tier = P3

[budget]
frame_ms = 16.7
draw_calls = 248
triangles = 6000000
vertices = 12000000
alloc_bytes = 360000000
"#;
        let scene = parse_scene_budget(text).unwrap();
        assert_eq!(scene.tier, SceneTier::P3CubeField);
        let report = SceneReport {
            frame_ms: 7.564,
            draw_calls: 245,
            triangles: 6_000_000,
            vertices: 12_000_000,
            alloc_bytes: 360_000_000,
        };
        let (code, violations) = run_gate(&scene, &report);
        assert_eq!(code, 0, "数据层扫描口径不应触发 P3 主帧预算: {violations:?}");
    }
}
