// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**面板的通用交互、排格与样式**——窗口状态（位置 / 尺寸 / 最小化 / 组内折叠 / 贴右）、
//!   自动排格与避让、命中测试，以及全库唯一的一份「面板通用样式」（[`style`]：行高 / 列宽 / 间距）。
//! 参数和返回：`Panel`（一扇窗的状态）+ `Panels`（一个 demo 的几扇，按 `title` 取）；
//!   `arrange_auto` / `grid_cells` / `dock_cells` 排格；`hit` / `toggle` / `minimize` 命中。
//!   默认宽 260 pt，可沿右沿 / 底沿拉伸；**默认最小化**（底部停靠条上一颗标签）。
//! 一般用法：案例持有一扇或多扇 `Panel`，每帧连同 `PanelSpec` 交给 `draw_panels`；
//!   **案例不算矩形**——位置、避让、贴右边全在这里；`rects()` 给 GPU 档报呈现区，
//!   `hit()` 判「这一下点击归面板还是归视口」。
//! 用在案例：`03_geom23_demo` 下全部带面板的案例。
//!
//! 分界（12-17 用户定）：`panel` 只放**通用**的东西——窗壳行为、排格规则、样式数字。
//! 具体某扇面板里有什么（八颗导入导出按钮、性能指标的措辞）归 [`crate::io`] / [`crate::perf`]；
//! 把数字变成像素归 `backend::egui`。
//!
//! **面板边界 = 系统边界**：灯光系统 / 渲染器 / 场景 / 性能参数 各是一扇窗，不许挤成一扇
//! （`00_doc/00_必读/03_geom23 USD 规范.md §4.7`、§六）。但**一个系统只许一扇**：
//! 同一个系统的行不许拆成两窗。
//!
//! **后端无关**：这里没有 egui 类型，只有 pt 坐标。拖动 / 拉伸的实际命中由后端做，
//! 做完把新位置、新尺寸写回这里（ArkUI 后端同理）。

/// 面板通用样式（行高、列宽、间距）：全库唯一一份数字。
pub mod style;

pub use style::*;

/// 默认宽度（pt）：标签 82 + 轨道 118 + 数值 ≈36 + 内边距 24，刚好一行「名字 / 滑条 / 值」。
pub const DEFAULT_W: f32 = 260.0;
/// 默认高度上限（pt）：**固定 800，可拉伸**（与参考稿 `性能参数面板.svg` 的 372×804 同档）。
/// 比窗口高也照给——面板是要拖动的，谁嫌长谁自己拉短；不替用户压缩到「刚好放下」。
pub const DEFAULT_H: f32 = 800.0;
/// 宽度下限（pt）：再窄「标签 / 轨道 / 数值」三列就互相顶。
pub const MIN_W: f32 = 180.0;
/// 高度下限（pt）：标题条 + 两行。
pub const MIN_H: f32 = 86.0;
/// 面板矩形 `(x, y, 宽, 高)`（pt）。
pub type PanelRect = [f32; 4];

/// 一扇面板：位置 / 尺寸 / 是否最小化都在案例手里（可以存盘、可以每帧重置），后端只按值画。
///
/// **只有两态**：展开（画整扇窗）与最小化（窗消失，底部停靠条上一颗标签）。
/// 曾有 `open`（× 关掉）与 `collapsed`（只留标题条）两个额外状态，三套状态互相打架：
/// 收起后标题条还吃点击、关掉后左上角冒出「叫回来」按钮压在别的面板上。
/// 15 用户定：收起就是最小化，去掉 ×，只留 `–`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    /// 标题栏左上角（pt）。最小化了也留着：还原时窗回到原处。
    pub pos: [f32; 2],
    /// 宽与高（pt）。宽是默认值、可拉伸；高是上限、可拉伸，内容超出就滚动。
    pub size: [f32; 2],
    /// 上一帧真正占的矩形（pt）：展开时是窗、最小化时是底部那颗标签（`draw_dock` 写回）。
    /// GPU 档报呈现区、点击判定都用它。
    pub last_rect: PanelRect,
    /// 分组折叠位图：第 `i` 位 = 第 `i` 组被收起（与 `PanelSpec::sections` 同序）。
    /// 这是**界面状态**，属窗口不属数据源：数据源每帧照样把行全交出来，收不收由这里定。
    pub folded: u32,
    /// 还没被人摆过（true）：后端每帧按 `grid_cells` 自动排格；一旦拖动 / 拉伸（走
    /// `move_to` / `resize`）就变 false，从此尊重人的落点，窗口再变也不挪它。
    pub auto: bool,
    /// 已最小化：这扇窗不画，只剩屏幕底部停靠条上的一颗标签（`dock_cells` 摆的）。
    /// **`last_rect` 归那颗标签**：窗原来的位置一块都不占，不会留看不见却吃鼠标的空气。
    pub minimized: bool,
    /// 靠视窗右边排（性能参数面板的口径）：`arrange_auto` 把它贴右边距、从顶往下堆，
    /// 不参与左起的等分格。人拖过之后仍按人放的位置（`auto = false` 优先）。
    pub align_right: bool,
}

impl Panel {
    /// 在 `pos` 建一扇默认尺寸（260 × 800）的面板，**默认最小化**。
    pub fn at(pos: [f32; 2]) -> Self {
        Self::sized(pos, [DEFAULT_W, DEFAULT_H])
    }

    /// 自定尺寸（宽仍不得低于 `MIN_W`，构造时夹一次）。
    pub fn sized(pos: [f32; 2], size: [f32; 2]) -> Self {
        let mut p = Self {
            pos,
            size: [0.0; 2],
            last_rect: [0.0; 4],
            folded: 0,
            auto: true,
            minimized: true,
            align_right: false,
        };
        p.resize(size);
        p.auto = true; // 构造不算「人摆过」
        // 最小化时命中区归底部标签（由 `draw_dock` 当场写）；窗的原位置一块都不占。
        p.last_rect = [0.0; 4];
        p
    }

    /// 靠视窗右边排（链式）：性能参数这类「读的那一扇」贴右沿，不跟着左边那几扇挪。
    ///
    /// **只在构造时用**：`Panel` 是 `Copy`，在 `&mut Panel` 上调用它只会改到一份副本。
    /// 拿着 `&mut` 时用 [`Panel::dock_right`]。
    pub fn right(mut self) -> Self {
        self.align_right = true;
        self
    }

    /// 就地改成贴右（不消费自己）。
    pub fn dock_right(&mut self) {
        self.align_right = true;
    }

    /// 一开门就展开（链式）：默认是最小化的，性能参数面板要默认展开（15 用户定）。
    pub fn expanded(mut self) -> Self {
        self.expand();
        self
    }

    /// 就地展开（不消费自己）：拿着 `&mut Panel` 时用这个，与 `expanded()` 同义。
    pub fn expand(&mut self) {
        if self.minimized {
            self.minimized = false;
            self.last_rect = [self.pos[0], self.pos[1], self.size[0], self.size[1]];
        }
    }

    /// 这扇窗此刻**实际**占的高度（pt）：只有展开态，就是 `size[1]`。
    pub fn height(&self) -> f32 {
        self.size[1]
    }

    /// 单扇案例的自动落位：整块可用区里摆一扇（`auto` 为假就不动，尊重人的拖动）。
    pub fn arrange(&mut self, avail: [f32; 2]) {
        if self.auto {
            let (pos, size) = grid_cells(avail, 1)[0];
            self.auto_place(pos, size);
        }
    }

    /// 自动排格写入（保留 `auto`）：后端按 `grid_cells` 摆位时走它，不是拖动。
    pub fn auto_place(&mut self, pos: [f32; 2], size: [f32; 2]) {
        self.pos = pos;
        self.size = [size[0].max(MIN_W), size[1].max(MIN_H)];
        self.last_rect = [pos[0], pos[1], self.size[0], self.height()];
    }

    /// 挪到 `pos`（pt）：拖动由后端执行，拖完调这里，命中区立刻跟过去。
    /// 案例自己改 `pos` 也要调它——只改字段的话 `hit()` 还停在旧矩形上。
    pub fn move_to(&mut self, pos: [f32; 2]) {
        self.pos = pos;
        self.auto = false; // 人摆过了，别再自动排
        self.last_rect = [pos[0], pos[1], self.size[0], self.height()];
    }

    /// 改尺寸（pt，按 `MIN_W` / `MIN_H` 夹）：拉伸由后端执行，拉完调这里。
    pub fn resize(&mut self, size: [f32; 2]) {
        self.size = [size[0].max(MIN_W), size[1].max(MIN_H)];
        self.auto = false;
        self.last_rect = [self.pos[0], self.pos[1], self.size[0], self.height()];
    }

    /// 面板当前矩形：展开时是窗、最小化时是底部那颗标签（`draw_dock` 写回 `last_rect`）。
    pub fn rect(&self) -> PanelRect {
        self.last_rect
    }

    /// 点 `(x, y)`（pt）是否落在这扇面板此刻占的矩形上（含最小化后的标签）。
    /// 案例用它决定「点击 / 滚轮归面板还是归相机」。
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let [rx, ry, rw, rh] = self.rect();
        rw > 0.0 && rh > 0.0 && x >= rx && x < rx + rw && y >= ry && y < ry + rh
    }

    /// 最小化 ↔ 还原。键盘快捷键与 `–` 走同一条路（不再有「× 关掉」这一态）。
    pub fn toggle(&mut self) {
        self.toggle_min();
    }

    /// 最小化：窗收起，只剩底部停靠条上的一颗标签。
    ///
    /// `last_rect` 当场清零：窗原来的位置一块都不占，不会留一片看不见却吃鼠标的空气；
    /// 标签矩形由后端算完写进 `last_rect`（和窗一样：`hit()` / 呈现区一律认 `last_rect`），
    /// 所以「指针在标签上」也照旧算「指针在 UI 上」，不会漏到 3D 视口去。
    pub fn minimize(&mut self) {
        if !self.minimized {
            self.minimized = true;
            self.last_rect = [0.0; 4];
        }
    }

    /// 还原：窗回到最小化之前的落点与尺寸（`pos` / `size` 一直留着，从没被清掉）。
    ///
    /// `auto` 不在这里改：本来就是自动排格的，还原后继续跟着网格走；人摆过的仍在原处。
    pub fn restore(&mut self) {
        if self.minimized {
            self.minimized = false;
            self.last_rect = [self.pos[0], self.pos[1], self.size[0], self.size[1]];
        }
    }

    /// 最小化 ↔ 还原（一颗按钮走完）。
    pub fn toggle_min(&mut self) {
        if self.minimized {
            self.restore();
        } else {
            self.minimize();
        }
    }

    /// 第 `i` 组是否被收起。越界（组数 > 32）一律当展开：宁可多显示，不许点不动。
    pub fn is_folded(&self, i: usize) -> bool {
        i < 32 && (self.folded >> i) & 1 == 1
    }

    /// 收起 / 展开第 `i` 组（组头被点时后端调它）。
    pub fn toggle_fold(&mut self, i: usize) {
        if i < 32 {
            self.folded ^= 1 << i;
        }
    }
}

/// 自动排位的窗口边距（pt）：与面板内边距 12 同档，留一点「离边」。
const GRID_MARGIN: f32 = 16.0;
/// 自动排位的横向间距（pt）：两扇并排时中间这条缝要够看出是两扇。
const GRID_GAP: f32 = 12.0;

/// 最小化标签的高（pt）：比窗口标题条（26）矮一点，不抢视口。
pub const DOCK_H: f32 = 24.0;
/// 停靠条离**视窗左边 / 底边**的距离（pt）。
pub const DOCK_MARGIN: f32 = 4.0;
/// 相邻两颗标签之间的间隔（pt）。
pub const DOCK_GAP: f32 = 4.0;
/// 标签宽的下限（pt）：再窄就只剩个图标，认不出是哪个系统。
pub const DOCK_MIN_W: f32 = 84.0;
/// 标签宽的上限（pt）：再宽一颗就吃掉半个视口。
pub const DOCK_MAX_W: f32 = 200.0;

/// 把 `n` 扇面板排进 `avail`：返回每扇的 `(左上, 尺寸)`，按先后顺序。
///
/// 规则（12-14 用户定稿）：宽固定 260，可拉伸；**只有一行时高度就是 `DEFAULT_H`（800）**，
/// 一行放不下、折成多行时按可用高度等分（最少 `MIN_H`）。多行仍按 800 排就会
/// 「第二行的标题条压在第一行的滑条上」（截图 `temporary_files\k4\cpu.png`）。
/// 窗内本来就有滚动（`Root::pad` + 滚轮），压矮只影响「要滚几屏」，不丢行。
pub fn grid_cells(avail: [f32; 2], n: usize) -> Vec<([f32; 2], [f32; 2])> {
    grid_cells_tall(avail, n, DEFAULT_H)
}

/// [`grid_cells`] 的本体，多一个「这批面板最高多高」：一行的时候格高就是它。
///
/// 存在的理由：自动排格的几扇可能被人拉过高度，格高得按**这批里最高的**算；
/// 传 `DEFAULT_H` 时与 `grid_cells` 逐点一致。
fn grid_cells_tall(avail: [f32; 2], n: usize, tall: f32) -> Vec<([f32; 2], [f32; 2])> {
    let n = n.max(1);
    let tall = tall.clamp(MIN_H, DEFAULT_H);
    let fit = ((avail[0] - 2.0 * GRID_MARGIN + GRID_GAP) / (DEFAULT_W + GRID_GAP)) as usize;
    let cols = fit.max(1).min(n);
    let rows = n.div_ceil(cols).max(1);
    let cell_h = if rows <= 1 {
        tall
    } else {
        ((avail[1] - 2.0 * GRID_MARGIN - GRID_GAP * (rows as f32 - 1.0)) / rows as f32)
            .clamp(MIN_H, tall)
    };
    (0..n)
        .map(|i| {
            let (c, r) = (i % cols, i / cols);
            // 摆位一律夹进视窗：**尺寸优先于边距**。800 高的面板放进 800 高的视窗，
            // 14 pt 的边距就装不下了——这时候要的是「整扇都看得见」，不是「硬留一圈空」。
            // （留边距会把底沿 14 pt 连同拉伸把手一起切在窗外面，还不让用户滚出来。）
            let pos = [
                (GRID_MARGIN + c as f32 * (DEFAULT_W + GRID_GAP)).min((avail[0] - DEFAULT_W).max(0.0)),
                (GRID_MARGIN + r as f32 * (cell_h + GRID_GAP)).min((avail[1] - cell_h).max(0.0)),
            ];
            (pos, [DEFAULT_W, cell_h])
        })
        .collect()
}

/// 排格：把「开着、仍 `auto`、没最小化」的那几扇按 `grid_cells` 摆好——**全库唯一一份排格**。
///
/// 后端（`draw_panels`）与本类型（[`Panels::arrange`]）都调它：同一套换算只能有一处
/// （`05_AI代理规则契约` 标准 9）。两份各写一遍的下场是「案例先排一次 1200×800、
/// 后端又按真实 `screen_size` 排一次」，窄窗下两套落点错开半帧。
///
/// 最小化的不占格（它只是底边一颗标签）。
pub fn arrange_auto<'a>(panels: impl IntoIterator<Item = &'a mut Panel>, avail: [f32; 2]) {
    let mut auto: Vec<&mut Panel> = Vec::new();
    // 已经被别的面板占掉的地方：人拖过 / 拉过的（`auto = false`）那几扇。
    // 自动格必须绕开它们，否则就是「性能参数那扇整个嵌进系统面板里」（15 用户报的原话）。
    let mut taken: Vec<PanelRect> = Vec::new();
    for p in panels {
        if p.minimized {
            continue;
        }
        if p.auto {
            auto.push(p);
        } else if p.last_rect[2] > 0.0 && p.last_rect[3] > 0.0 {
            taken.push(p.last_rect);
        }
    }
    if auto.is_empty() {
        return;
    }
    // 贴右的那几扇（性能参数）先排：**右边距固定**，从顶往下依次堆，彼此不叠。
    // 它们不参与左起的等分格——「左边几扇编辑面板 + 右边一扇读数」位置才稳，
    // 否则面板数一变，读数那扇就跟着从左往右跳。
    let (mut right_side, mut left_side): (Vec<&mut Panel>, Vec<&mut Panel>) =
        auto.into_iter().partition(|p| p.align_right);
    let mut y = GRID_MARGIN;
    for panel in right_side.drain(..) {
        let w = panel.size[0].clamp(MIN_W, (avail[0] - 2.0 * GRID_MARGIN).max(MIN_W));
        let h = panel.height();
        let x = (avail[0] - GRID_MARGIN - w).max(0.0);
        let pos = [x, y.min((avail[1] - h).max(0.0))];
        panel.auto_place(pos, [w, h]);
        taken.push([pos[0], pos[1], w, h]);
        y += h + GRID_GAP;
    }
    if left_side.is_empty() {
        return;
    }
    // 格高按这批里**最高的那一扇**算：矮的那几扇也照此排，标题条才留得住 16 pt 边距。
    let tall = left_side
        .iter()
        .map(|p| p.height())
        .fold(MIN_H, f32::max);
    let standard = grid_cells_tall(avail, left_side.len(), tall);
    let pool = dodge_cells(avail, &standard);
    for (i, panel) in left_side.iter_mut().enumerate() {
        let (pos, size) = pick_cell(&pool, standard[i], &taken);
        panel.auto_place(pos, size);
        taken.push([pos[0], pos[1], size[0], size[1]]);
    }
}

/// 两块矩形重叠多少 pt²（贴边、零面积一律不算重叠）。
///
/// 也供后端在 `GEOM23_UI_DEBUG=1` 下自检「这一帧有没有面板叠在一起」用。
pub(crate) fn overlap_area(a: PanelRect, b: PanelRect) -> f32 {
    if a[2] <= 0.0 || a[3] <= 0.0 || b[2] <= 0.0 || b[3] <= 0.0 {
        return 0.0;
    }
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// 避让用的候选落点：先给标准格，再给同一尺寸在视窗里能落下的所有整格位置（逐行往下、逐列往右）。
///
/// 为什么要一整池而不是 `n` 个格：标准格是按「几扇自动面板」等分的，它不知道人手里那扇拉到了哪里。
/// 池子是「这尺寸在视窗里所有可能的落点」，用来在标准格被占时找下一个空位。
fn dodge_cells(avail: [f32; 2], standard: &[([f32; 2], [f32; 2])]) -> Vec<([f32; 2], [f32; 2])> {
    let mut out: Vec<([f32; 2], [f32; 2])> = standard.to_vec();
    let size = standard[0].1;
    let step_x = size[0] + GRID_GAP;
    let step_y = size[1] + GRID_GAP;
    let cols = (((avail[0] - 2.0 * GRID_MARGIN + GRID_GAP) / step_x).floor() as i64).max(1) as usize;
    let rows = (((avail[1] - 2.0 * GRID_MARGIN + GRID_GAP) / step_y).floor() as i64).max(1) as usize;
    for r in 0..rows {
        for c in 0..cols {
            // 与 `grid_cells` 同一条贴顶规则：装不下边距就贴 0，绝不给负坐标。
            let pos = [
                (GRID_MARGIN + c as f32 * step_x).min((avail[0] - size[0]).max(0.0)),
                (GRID_MARGIN + r as f32 * step_y).min((avail[1] - size[1]).max(0.0)),
            ];
            // 整扇必须落在视窗里：宁可少给候选，也不给「一半在窗外」的落点。
            if pos[0] + size[0] > avail[0] + 0.5 || pos[1] + size[1] > avail[1] + 0.5 {
                continue;
            }
            if !out.iter().any(|(p, s)| *p == pos && *s == size) {
                out.push((pos, size));
            }
        }
    }
    out
}

/// 从候选里挑一个落点：标准格空就用标准格（默认行为一个字不变），否则第一个空位，
/// 一个空位都没有才挑「压上去最少」的那个——宁可少压一点，也不许把面板塞到看不见。
fn pick_cell(
    pool: &[([f32; 2], [f32; 2])],
    preferred: ([f32; 2], [f32; 2]),
    taken: &[PanelRect],
) -> ([f32; 2], [f32; 2]) {
    let rect_of = |(pos, size): ([f32; 2], [f32; 2])| [pos[0], pos[1], size[0], size[1]];
    let clash = |r: PanelRect| taken.iter().map(|t| overlap_area(r, *t)).sum::<f32>();
    if clash(rect_of(preferred)) <= 0.0 {
        return preferred;
    }
    if let Some(cell) = pool.iter().find(|c| clash(rect_of(**c)) <= 0.0) {
        return *cell;
    }
    pool.iter()
        .copied()
        .min_by(|a, b| clash(rect_of(*a)).total_cmp(&clash(rect_of(*b))))
        .unwrap_or(preferred)
}

/// 把最小化的那几扇摆成**底部停靠条**：返回每颗标签的 `(x, y, 宽, 高)`，与传入同序。
///
/// 规则（12-14 用户定稿）：贴**视窗左边**起排、边距 4、间隔 4、高 24；宽度按标题量出来的字宽
/// 夹在 `DOCK_MIN_W..DOCK_MAX_W`（写死宽会让「场景」空一半、「geom23 · 编辑模式」挤成一团）。
/// 一行排到右边界之外就**往上一层叠**（同样 24 + 4 一档），绝不把标签挤出视窗——
/// 标签是那扇窗唯一的入口，挤没了用户就再也叫不回来。
pub fn dock_cells(avail: [f32; 2], widths: &[f32]) -> Vec<PanelRect> {
    let right = (avail[0] - DOCK_MARGIN).max(DOCK_MARGIN + DOCK_MIN_W);
    let mut row = 0usize;
    let mut x = DOCK_MARGIN;
    let mut out = Vec::with_capacity(widths.len());
    for w in widths {
        let w = w.clamp(DOCK_MIN_W, DOCK_MAX_W);
        if x + w > right + 0.01 {
            row += 1;
            x = DOCK_MARGIN;
        }
        let y = (avail[1] - DOCK_MARGIN - DOCK_H * (row as f32 + 1.0) - DOCK_GAP * row as f32)
            .max(DOCK_MARGIN);
        out.push([x, y, w, DOCK_H]);
        x += w + DOCK_GAP;
    }
    out
}

/// 一个 demo 的**几扇**面板：按名字取窗口；默认由后端按可用尺寸自动排格（`grid_cells`），
/// 一旦被人拖动 / 拉伸，那扇就固定在人放的位置。
///
/// 为什么要有它：渲染器、灯光系统、场景、性能是**四件不同的事**，挤在一扇长条里要滚半天才
/// 找得到「光照强度」。但名字、位置、尺寸这些必须由界面侧管住，不能交给数据源——数据源只管
/// 自己那一扇里放什么。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panels {
    items: Vec<(String, Panel)>,
}

impl Panels {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// 取第 `key` 扇；还没有就建一扇（先落在 `(16, 16)`，尺寸 260 × 800，实际落点由后端
    /// 每帧按 `grid_cells` 自动排；人拖过之后 `auto` 变 false，后端就不再动它）。
    ///
    /// 返回 `&mut Panel` 是为了让后端把拖动 / 拉伸 / 折叠的新值写回去；
    /// 调用方只读也行（`spec` 那边一律只读）。
    pub fn get(&mut self, key: &str) -> &mut Panel {
        if let Some(i) = self.items.iter().position(|(k, _)| k == key) {
            return &mut self.items[i].1;
        }
        self.items.push((key.to_owned(), Panel::at([GRID_MARGIN, GRID_MARGIN])));
        &mut self.items.last_mut().expect("刚 push 过").1
    }

    /// 按可用尺寸重排所有仍 `auto` 的面板（最小化的不占格——它此刻只是底部一颗标签，
    /// 占的是别处的尺寸）。后端每帧调一次即可：窗口从 640 拉到 1200，展开的那几扇会自己变成一排。
    ///
    /// 换算本体在 [`arrange_auto`]（`draw_panels` 用的是同一份）。
    pub fn arrange(&mut self, avail: [f32; 2]) {
        arrange_auto(self.items.iter_mut().map(|(_, p)| p), avail);
    }

    /// 一次取**几扇**（`keys` 里每个名字只许出现一次）。
    ///
    /// 为什么不是连着调几次 `get`：那样第一个 `&mut` 还没还回去，第二个就借不动了
    /// （`E0499`）。这里先把缺的补出来，再按名字各取一次，所以顺序与 `keys` 一致。
    pub fn get_many(&mut self, keys: &[&str]) -> Vec<&mut Panel> {
        for key in keys {
            self.get(key);
        }
        let names: Vec<String> = self.items.iter().map(|(k, _)| k.clone()).collect();
        let mut slots: Vec<Option<&mut Panel>> = self.items.iter_mut().map(|(_, p)| Some(p)).collect();
        let mut out = Vec::with_capacity(keys.len());
        for key in keys {
            let i = names
                .iter()
                .position(|n| n == key)
                .expect("上面刚补齐过，名字一定在");
            out.push(slots[i].take().expect("同一个 key 在一次 get_many 里只许取一次"));
        }
        out
    }

    /// 只查不改：这条键有没有面板。
    pub fn peek(&self, key: &str) -> Option<&Panel> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, p)| p)
    }

    /// 全部面板（`key` 与窗口），按建立顺序。
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Panel)> {
        self.items.iter().map(|(k, p)| (k.as_str(), p))
    }

    /// 全部矩形的可变写口（后端画完一批后统一写回时可以逐个取）。
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&str, &mut Panel)> {
        self.items.iter_mut().map(|(k, p)| (k.as_str(), p))
    }

    /// 当前占地方的矩形（最小化的面板给的是底部标签，与 `Panel::rect` 同口径）。
    pub fn rects(&self) -> Vec<PanelRect> {
        self.items.iter().map(|(_, p)| p.rect()).collect()
    }

    /// 点 `(x, y)` 是否落在**任一**面板此刻占的矩形上（含底部标签）。
    pub fn hit(&self, x: f32, y: f32) -> bool {
        self.items.iter().any(|(_, p)| p.hit(x, y))
    }

    /// 展开着几扇（验收「一个系统一扇」用）。
    pub fn expanded_count(&self) -> usize {
        self.items.iter().filter(|(_, p)| !p.minimized).count()
    }

    /// 扇数（含最小化的）。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 默认 260 宽；最小化的窗原位置不占地方也不吃点击；展开时按上一帧矩形判命中。
    #[test]
    fn panel_defaults_to_260pt_and_hit_follows_the_last_rect() {
        let mut p = Panel::at([40.0, 30.0]).expanded();
        assert_eq!(p.size[0], DEFAULT_W);
        assert!(p.hit(DEFAULT_W * 0.5 + 40.0, 60.0));
        p.last_rect = [200.0, 100.0, 300.0, 400.0];
        assert!(!p.hit(60.0, 60.0), "拖走之后旧位置不该再吃点击");
        assert!(p.hit(250.0, 150.0));
        p.toggle(); // 最小化 ↔ 还原
        assert!(!p.hit(250.0, 150.0), "最小化后窗原位置不占地方");
        assert_eq!(p.rect(), [0.0; 4], "标签矩形由后端写，此刻还没有");
        p.toggle();
        assert!(!p.minimized);
    }

    /// 尺寸有下限：传 0 也不会造出一扇看不见的窗。
    #[test]
    fn size_is_clamped_to_the_minimum() {
        let p = Panel::sized([0.0, 0.0], [10.0, 10.0]);
        assert_eq!(p.size, [MIN_W, MIN_H]);
    }

    /// `move_to` / `resize` 是拖动与拉伸的唯一写入口：写完命中区当场就位，不等下一帧。
    #[test]
    fn move_and_resize_carry_the_hit_rect_with_them() {
        let mut p = Panel::at([10.0, 10.0]).expanded();
        p.move_to([300.0, 200.0]);
        assert_eq!(p.last_rect, [300.0, 200.0, DEFAULT_W, DEFAULT_H]);
        assert!(!p.hit(20.0, 20.0), "旧位置不再吃点击");
        assert!(p.hit(310.0, 210.0));
        p.resize([400.0, 300.0]);
        assert_eq!(p.rect(), [300.0, 200.0, 400.0, 300.0]);
        assert!(p.hit(690.0, 490.0), "拉伸后右下角要跟着长出去");
        p.resize([1.0, 1.0]);
        assert_eq!(p.size, [MIN_W, MIN_H]);
        assert_eq!(p.last_rect[2..], [MIN_W, MIN_H]);
    }

    /// 折叠是界面状态：默认全展开，点一次收一组，越界（组数 > 32）当展开。
    #[test]
    fn folding_is_a_bit_per_section_and_defaults_to_all_open() {
        let mut p = Panel::at([0.0, 0.0]);
        assert!(!p.is_folded(0) && !p.is_folded(3));
        p.toggle_fold(3);
        assert!(p.is_folded(3), "点过就收起");
        assert!(!p.is_folded(2), "只影响点过的那一组");
        p.toggle_fold(3);
        assert!(!p.is_folded(3), "再点一次展开");
        p.toggle_fold(40);
        assert!(!p.is_folded(40), "位图只有 32 位：越界一律当展开，不许点不动");
        assert_eq!(p.folded, 0);
    }

    /// 多扇面板：同 key 拿到同一扇；展开的那几扇默认尺寸 260 × 800、从左往右排开、不互相压。
    #[test]
    fn panels_key_their_windows_and_auto_row_keeps_260x800() {
        let mut ps = Panels::new();
        for k in ["renderer", "light", "perf"] {
            ps.get(k);
        }
        // 排格几何要在展开态上比（默认最小化，只有底部一颗标签）。
        for k in ["renderer", "light", "perf"] {
            ps.get(k).expand();
        }
        assert_eq!(ps.len(), 3);
        let avail = [1600.0, 900.0];
        ps.arrange(avail);
        let r: Vec<[f32; 4]> = ps.rects();
        for (i, w) in r.iter().enumerate() {
            assert_eq!(w[2], DEFAULT_W, "宽度固定 260（可拉伸）");
            assert_eq!(w[3], DEFAULT_H, "高度固定 800（可拉伸），不按窗口高度压缩");
            assert_eq!(w[0], GRID_MARGIN + i as f32 * (DEFAULT_W + GRID_GAP), "从左往右一行排开");
            assert_eq!(w[1], GRID_MARGIN);
        }
        ps.get("light").toggle(); // 最小化
        assert_eq!(ps.expanded_count(), 2);
        assert_eq!(ps.rects()[1], [0.0; 4], "最小化后窗原位置不占地方");
        // 默认最小化的单扇场景：没有后端写标签矩形时，一块地方都不吃点击。
        let mut one = Panels::new();
        one.get("light");
        assert!(!one.hit(40.0, 40.0), "最小化的也不吃点击");
        assert_eq!(one.expanded_count(), 0);
        // 同一 key 不会长出第二扇：改的状态就是同一扇的状态。
        ps.get("renderer").toggle_fold(1);
        assert!(ps.peek("renderer").expect("renderer 那扇在").is_folded(1));
        assert_eq!(ps.len(), 3, "同名必须回到原来的那一扇");
    }

    /// 800 高的面板放进 800 高的视窗：边距让位，整扇留在窗内（底沿拉伸把手不能被切掉）。
    #[test]
    fn a_panel_taller_than_the_view_sits_flush_not_clipped() {
        let cells = grid_cells([1280.0, 800.0], 1);
        assert_eq!(cells[0].1, [DEFAULT_W, DEFAULT_H]);
        assert_eq!(cells[0].0, [GRID_MARGIN, 0.0], "装不下 14 pt 边距就贴顶，不把底沿切出去");
        // 再矮的视窗也只贴 0，不出现负坐标。
        assert_eq!(grid_cells([1280.0, 400.0], 1)[0].0[1], 0.0);
        // 装得下就还是留边距。
        assert_eq!(grid_cells([1280.0, 900.0], 1)[0].0, [GRID_MARGIN, GRID_MARGIN]);
    }

    /// 排位只动「还没人摆过」的扇：拖过 / 拉过之后，窗口再变也不把它挪走。
    #[test]
    fn arrange_leaves_hand_placed_panels_alone() {
        let mut ps = Panels::new();
        ps.get("a");
        ps.get("b");
        ps.get("a").expand();
        ps.get("b").expand();
        ps.arrange([640.0, 400.0]);
        let kept_b = ps.peek("b").expect("b 在").rect();
        ps.get("a").move_to([420.0, 12.0]);
        ps.get("a").resize([300.0, 200.0]);
        ps.arrange([1600.0, 900.0]);
        assert_eq!(ps.peek("a").expect("a 在").rect(), [420.0, 12.0, 300.0, 200.0], "人摆过的不许再排");
        let new_b = ps.peek("b").expect("b 在").rect();
        assert_eq!(new_b[3], DEFAULT_H, "没摆过的仍按 260 × 800");
        assert_ne!(new_b, kept_b, "窗口变宽后仍按新可用宽重排（这里 b 未被摆过）");
    }

    /// 自动格必须绕开人手摆过的那扇：15 用户报的「性能参数面板进入了其他面板里」。
    #[test]
    fn auto_panels_dodge_a_hand_placed_one() {
        let mut ps = Panels::new();
        ps.get("sys");
        ps.get("perf");
        ps.get("sys").expand();
        ps.get("perf").expand();
        // 人把「系统」拉到左上角并拉宽成一大块（`move_to` / `resize` 之后它就不再自动排）
        ps.get("sys").move_to([GRID_MARGIN, GRID_MARGIN]);
        ps.get("sys").resize([600.0, 700.0]);
        ps.arrange([1200.0, 800.0]);
        let sys = ps.peek("sys").expect("sys 在").rect();
        let perf = ps.peek("perf").expect("perf 在").rect();
        assert_eq!(sys, [GRID_MARGIN, GRID_MARGIN, 600.0, 700.0], "人摆过的仍是原样");
        assert_eq!(
            overlap_area(sys, perf),
            0.0,
            "自动排的那扇不许嵌进人手摆的里：perf {perf:?} 压在 sys {sys:?} 上"
        );
        assert!(perf[0] + perf[2] <= 1200.0 + 0.5, "也不能为了躲而跑到视窗外：{perf:?}");
    }

    /// 人主动把两扇叠在一起是**允许**的（15 用户定）：谁都不许被「好心」推开，排格也不许挪它们。
    #[test]
    fn hand_placed_panels_may_overlap_each_other() {
        let mut ps = Panels::new();
        ps.get("a");
        ps.get("b");
        ps.get("a").expand();
        ps.get("b").expand();
        ps.get("a").move_to([100.0, 100.0]);
        ps.get("a").resize([400.0, 400.0]);
        ps.get("b").move_to([200.0, 200.0]);
        ps.get("b").resize([300.0, 300.0]);
        ps.arrange([1280.0, 800.0]);
        let a = ps.peek("a").expect("a 在").rect();
        let b = ps.peek("b").expect("b 在").rect();
        assert_eq!(a, [100.0, 100.0, 400.0, 400.0], "人摆的位置不许动");
        assert_eq!(b, [200.0, 200.0, 300.0, 300.0], "人摆的位置不许动");
        assert!(
            overlap_area(a, b) > 0.0,
            "两扇都是人摆的，叠就叠着——这正是允许的那种重叠"
        );
    }

    /// 四扇自动面板在窄窗里折成两行，两两之间也不许重叠。
    #[test]
    fn auto_panels_never_overlap_each_other() {
        let mut ps = Panels::new();
        for k in ["a", "b", "c", "d"] {
            ps.get(k).expand();
        }
        ps.arrange([960.0, 600.0]);
        let rects: Vec<PanelRect> = ["a", "b", "c", "d"]
            .iter()
            .map(|k| ps.peek(k).expect("都在").rect())
            .collect();
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert_eq!(
                    overlap_area(rects[i], rects[j]),
                    0.0,
                    "第 {i} 扇 {:?} 与第 {j} 扇 {:?} 叠在一起了",
                    rects[i],
                    rects[j]
                );
            }
        }
    }

    /// 最小化后窗不画、但落点尺寸都留着，`restore` 回到原位；`toggle` 就是最小化 ↔ 还原。
    #[test]
    fn minimize_keeps_the_window_alive_and_restore_brings_it_back_in_place() {
        let mut p = Panel::at([40.0, 30.0]).expanded();
        p.move_to([120.0, 90.0]);
        p.resize([300.0, 500.0]);
        p.minimize();
        assert!(p.minimized, "点了 – 就收起");
        assert_eq!(p.rect(), [0.0; 4], "窗原位置当场清掉，只剩底部标签待后端写");
        assert_eq!(p.pos, [120.0, 90.0], "落点留着，还原要回原位");
        assert_eq!(p.size, [300.0, 500.0], "尺寸也留着");
        // 收起之后窗本身那块地方不该再吃点击（它此刻只是底部一颗标签）。
        p.last_rect = [4.0, 760.0, 96.0, DOCK_H];
        assert!(!p.hit(200.0, 200.0), "收起的窗不许在原来的位置吃点击");
        assert!(p.hit(10.0, 765.0), "标签自己算 UI：指针压在标签上也不许漏给 3D");
        p.restore();
        assert!(!p.minimized);
        assert_eq!(p.rect(), [120.0, 90.0, 300.0, 500.0], "还原回原位原尺寸");
        assert!(p.hit(200.0, 200.0));
        // 没有「× 关掉」这一态：默认就是最小化，toggle 把它还原、再 toggle 又收起。
        let mut q = Panel::at([0.0, 0.0]);
        assert!(q.minimized, "默认最小化");
        q.toggle();
        assert!(!q.minimized, "toggle = 最小化 ↔ 还原");
        q.toggle();
        assert!(q.minimized);
    }

    /// 底部停靠条：贴左边、边距 4、间隔 4、高 24；排不下往上一层叠，绝不丢标签。
    #[test]
    fn dock_cells_pack_from_the_left_edge_at_4pt_margins() {
        let avail = [646.0, 418.0];
        let cells = dock_cells(avail, &[100.0, 120.0, 90.0]);
        assert_eq!(cells.len(), 3, "三颗都要摆出来");
        for c in &cells {
            assert_eq!(c[3], DOCK_H, "高固定 24");
            assert_eq!(c[1], avail[1] - DOCK_MARGIN - DOCK_H, "贴视窗底边、留 4 pt");
        }
        assert_eq!(cells[0][0], DOCK_MARGIN, "从视窗左边开始");
        assert_eq!(cells[1][0], DOCK_MARGIN + 100.0 + DOCK_GAP, "间隔 4");
        assert_eq!(cells[2][0], DOCK_MARGIN + 100.0 + DOCK_GAP + 120.0 + DOCK_GAP);
        // 宽度夹在 84..200：写死宽会让「场景」空一半、「geom23 · 编辑模式」挤成一团。
        let clamped = dock_cells(avail, &[10.0, 400.0]);
        assert_eq!(clamped[0][2], DOCK_MIN_W);
        assert_eq!(clamped[1][2], DOCK_MAX_W);
    }

    /// 一行排不下就往上一层叠（标签是那扇窗唯一的入口，挤没了就叫不回来）。
    #[test]
    fn dock_cells_stack_upward_when_the_row_is_full() {
        let avail = [200.0, 418.0];
        let cells = dock_cells(avail, &[DOCK_MIN_W, DOCK_MIN_W, DOCK_MIN_W]);
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[0][1], cells[1][1], "前两颗同一行");
        assert!(cells[2][1] < cells[0][1], "第三颗叠到上一行");
        for c in &cells {
            assert!(c[0] + c[2] <= avail[0] - DOCK_MARGIN + 0.01, "不许画出视窗右沿");
        }
    }

    /// 最小化的那扇不占自动排位的格子：它一收起，后面的扇应当补上，而不是留个空洞。
    #[test]
    fn minimized_panels_do_not_take_a_grid_cell() {
        let mut ps = Panels::new();
        ps.get("a").expand();
        ps.get("b").expand();
        ps.get("c").expand();
        ps.arrange([1600.0, 400.0]);
        let before = ps.peek("c").expect("c 在").rect();
        ps.get("b").minimize();
        ps.arrange([1600.0, 400.0]);
        let after = ps.peek("c").expect("c 在").rect();
        assert_ne!(before, after, "b 收起后 c 应当往前补一格");
        assert_eq!(after[0], GRID_MARGIN + DEFAULT_W + GRID_GAP, "c 补到第二格");
        assert_eq!(ps.expanded_count(), 2, "此刻只剩两扇展开");
        ps.get("b").restore();
        assert_eq!(ps.expanded_count(), 3);
    }

    /// 面板默认最小化（15 用户定）：一建出来就只剩底部一颗标签，窗原位置一块都不占；
    /// 不然那 800 pt 的空气照样吃鼠标、挡住 3D 视口。展开后命中区跟着长回来。
    #[test]
    fn panels_start_minimized_and_only_the_dock_tab_hits() {
        let mut p = Panel::at([40.0, 30.0]);
        assert!(p.minimized, "默认最小化");
        assert_eq!(p.size, [DEFAULT_W, DEFAULT_H], "展开后的高度照样记着，不许丢");
        assert_eq!(p.height(), DEFAULT_H);
        assert_eq!(p.rect(), [0.0; 4], "窗原位置一块都不占（标签矩形由后端写）");
        assert!(!p.hit(50.0, 40.0), "窗原来那片空气不许吃点击");
        // 后端摆好标签：`last_rect` 归标签，指针压上去算 UI。
        p.last_rect = [4.0, 760.0, 96.0, DOCK_H];
        assert!(p.hit(10.0, 765.0), "标签自己算 UI");
        // 展开：恢复成构造时给的尺寸与落点。
        p.expand();
        assert_eq!(p.rect(), [40.0, 30.0, DEFAULT_W, DEFAULT_H]);
        assert!(p.hit(50.0, 700.0));
        p.minimize();
        assert_eq!(p.rect(), [0.0; 4], "再最小化，窗原位置当场清掉");
    }

    /// 性能参数那扇默认展开且贴视窗右边（15 用户定）：左起的编辑面板在左边，读数那扇在右边，
    /// 两拨互不重叠，也不许被右沿切掉。
    #[test]
    fn the_right_aligned_panel_sits_on_the_right_edge_and_stays_expanded() {
        let mut ps = Panels::new();
        ps.get("renderer");
        // 注意：`Panel` 是 `Copy`，在 `&mut Panel` 上调 `right()` / `expanded()` 这类
        // 「消费 self」的链式方法只会改到一份副本上、静默丢掉。拿着 `&mut` 时用就地方法。
        ps.get("perf").dock_right();
        ps.get("perf").expand();
        ps.arrange([1440.0, 960.0]);
        let perf = ps.peek("perf").expect("perf 在").rect();
        let renderer = ps.peek("renderer").expect("renderer 在").rect();
        assert_eq!(perf[3], DEFAULT_H, "性能参数默认展开，不是标题条");
        assert_eq!(
            perf[0] + perf[2],
            1440.0 - GRID_MARGIN,
            "右沿贴右边距，不是从左边数过来：{perf:?}"
        );
        assert_eq!(perf[1], GRID_MARGIN, "从顶往下摆");
        assert_eq!(overlap_area(perf, renderer), 0.0, "左边那扇不许被读数盖住");
        assert!(renderer[0] < perf[0], "编辑面板在左、读数在右");
        // 其余面板默认最小化在底部停靠条：不占自动格、不在视口里压着读数那扇。
        assert!(ps.peek("renderer").expect("renderer 在").minimized);
        assert_eq!(renderer, [0.0; 4]);
    }
}
