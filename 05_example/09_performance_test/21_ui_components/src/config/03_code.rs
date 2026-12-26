// 代码风格鸿蒙化
// USD 未涉及：组件用法代码模板（纯字符串拼装，一键复制到剪贴板）
//! 是什么：生成每个组件的 ArkUI 用法代码示例（单行，便于一键复制）。
//! 参数和返回：`codeOf(&Catalog, name, label) -> String`。
//! 边界：只拼字符串；不声明控件、不碰窗口与像素。

use super::Catalog;
use crate::style::style::*;
use geom23_studio::ui::*;

/// 生成该组件的 ArkUI 用法代码示例（单行，便于一键复制）。
pub fn codeOf(s: &Catalog, name: &str, label: &str) -> String {
  match name {
    "Viewport3D" | "Viewport2D" => {
      let cfg = s.vpOf(name);
      let mut out = format!("{name}()");
      match cfg.placement {
        ViewportPlacement::Adaptive => {
          out.push_str(&format!(
            ".adaptive().widthPercent(100).height({VIEWPORT_H:.0})"
          ));
        }
        ViewportPlacement::Fixed {
          x,
          y,
          width,
          height,
        } => {
          out.push_str(&format!(".fixed({x:.0}, {y:.0}, {width:.0}, {height:.0})"));
        }
      }
      let defaultDim = if name == "Viewport3D" {
        ViewportDimension::Scene3D
      } else {
        ViewportDimension::Scene2D
      };
      if cfg.dimension != defaultDim {
        out.push_str(&format!(
          ".dimension(ViewportDimension::Scene{})",
          cfg.dimension.label()
        ));
      }
      out
    }
    "Button" => format!("Button(\"{label}\").on_click(() => {{ /* 处理点击 */ }})"),
    "Text" => format!("Text(\"{label}\").font_size(14).fontColor(Color.Black)"),
    "Slider" => "Slider({ value: 42, min: 0, max: 100 }).onChange(v => this.value = v)".into(),
    "Image" => "Image($r('app.media.logo')).width(48).height(48)".into(),
    "Checkbox" | "Toggle" | "Radio" | "Switch" => {
      format!("{name}({{ isOn: true }}).onChange(v => this.checked = v)")
    }
    "Row" | "Column" => format!("{name}() {{ Text(\"{label}\") }} .space(12)"),
    "Panel" => format!("Panel(\"{label}\") {{ Column() {{ /* 内容 */ }} }}"),
    "Scroll" => "Scroll() { Column() { /* 可滚动内容 */ } }.scrollBar(BarState.Auto)".into(),
    "ForEach" | "LazyForEach" | "Repeat" => {
      format!("{name}(this.items, (item) => Text(item.toString()))")
    }
    // 高级组件：ArkUI 在基础控件之上封装的复合控件，各有自己的 options 形状
    "ArcButton" => format!("ArcButton({{ options: {{ text: \"{label}\", label: \"{label}\", backgroundBlurStyle: BlurStyle.NONE }} }})"),
    "ArcSlider" => "ArcSlider({ options: { value: 40, min: 0, max: 100 }, onChange: (v) => this.value = v })".into(),
    "Chip" => format!("Chip({{ label: {{ text: \"{label}\" }}, onClose: () => this.remove() }})"),
    "ChipGroup" => "ChipGroup({ items: [\"标签 A\", \"标签 B\"], space: 8 })".into(),
    "Counter" => format!("Counter() {{ Text(\"{label} · 3\") }}.onInc(() => this.n++).onDec(() => this.n--)"),
    "CounterV2" => "CounterV2({ value: this.n, min: 0, onChange: (v) => this.n = v })".into(),
    "Dialog" | "DialogV2" => format!(
      "{name}({{ title: \"{label}\", primaryButton: {{ value: \"确定\", action: () => {{}} }}, secondaryButton: {{ value: \"取消\", action: () => {{}} }} }})"
    ),
    "DownloadFileButton" => "DownloadFileButton({ options: { filePath: \"model.usda\", onDownload: () => {} } })".into(),
    "EditableTitleBar" => format!("EditableTitleBar({{ options: {{ leftIconStyle: IconStyle.DEFAULT, title: \"{label}\" }} }})"),
    "ExceptionPrompt" => format!("ExceptionPrompt({{ title: \"{label}\", prompt: \"请检查网络后重试\" }})"),
    "Filter" => format!("Filter({{ options: [{{ value: \"{label}\", selected: this.on }}], onSelect: (v) => this.apply(v) }})"),
    "FullScreenLaunchComponent" => "FullScreenLaunchComponent({ content: () => this.Preview(), onError: (e) => {} })".into(),
    "GridObjectSortComponent" => "GridObjectSortComponent({ options: { items: this.items, onSortFinish: (v) => this.items = v } })".into(),
    "Popup" | "PopupV2" => format!(
      "{name}({{ title: \"{label}\", message: \"气泡内容\", showClose: true, onStateChange: (v) => this.show = v }})"
    ),
    "ProgressButton" => format!(
      "ProgressButton({{ progress: this.p, content: \"{label}\", on_click: () => this.p += 0.2 }})"
    ),
    "ProgressButtonV2" => "ProgressButtonV2({ progress: this.p, content: \"上传\", on_click: () => this.p += 0.2 })".into(),
    "SegmentButton" => "SegmentButton({ options: [{ text: \"日\" }, { text: \"周\" }, { text: \"月\" }], selectedIndex: this.seg, onItemClicked: (i) => this.seg = i })".into(),
    "SegmentButtonV2" => "SegmentButtonV2({ options: [{ text: \"全部\" }, { text: \"已读\" }, { text: \"未读\" }, { text: \"失败\" }], selectedIndex: this.seg })".into(),
    "SelectTitleBar" => format!("SelectTitleBar({{ options: [{{ value: 7, label: \"最近 7 天\" }}, {{ value: 30, label: \"最近 30 天\" }}], selected: this.days, title: \"{label}\" }})"),
    "SelectionMenu" => "SelectionMenu({ options: [{ value: 0, text: \"按名称\" }, { value: 1, text: \"按时间\" }], selected: this.sort })".into(),
    "SubHeader" | "SubHeaderV2" => format!(
      "{name}({{ icon: $r('app.media.folder'), primaryTitle: \"{label}\", secondaryTitle: \"更多\", onSecondaryClick: () => {{}} }})"
    ),
    "SwipeRefresher" => "SwipeRefresher({ content: \"下拉刷新\", isLoading: this.loading, onRefresh: () => this.load() })".into(),
    "TabTitleBar" => format!("TabTitleBar({{ tabItems: [{{ text: \"{label}\" }}, {{ text: \"未读 3\" }}], selectedIndex: this.tab }})"),
    "FormMenu" => format!("FormMenu({{ title: \"{label}\", onMenuClick: () => this.open() }})"),
    "ComposeListItem" => "ComposeListItem({ contentItem: { primaryText: \"标题\", secondaryText: \"副标题\" }, operabilityType: OperateItemType.ARROW })".into(),
    "ComposeTitleBar" => "ComposeTitleBar({ contentItem: { primaryText: \"标题\", secondaryText: \"说明\" }, rightItem: { text: \"保存\" } })".into(),
    "FoldSplitContainer" => "FoldSplitContainer({ primary: () => this.Left(), secondary: () => this.Right(), extra: () => this.Extra() })".into(),
    "MultiNavigation" => "MultiNavigation({ isMultiNavigation: true, navDestination: () => this.Page(), onNavigationChange: (i) => this.i = i })".into(),
    "SplitLayout" => "SplitLayout({ primary: () => this.Left(), secondary: () => this.Right() })".into(),
    "ToolBar" | "ToolBarV2" => format!(
      "{name}({{ activateItem: 0, toolbarParam: [{{ text: \"选择\" }}, {{ text: \"移动\" }}, {{ text: \"旋转\" }}], onItemClick: (i) => this.tool = i }})"
    ),
    "TreeView" => "TreeView({ treeNode: this.nodes, onSelect: (n) => this.pick(n) })".into(),
    _ => format!("{name}()  // {label}：ArkUI 组件用法示例"),
  }
}