//! 手势仲裁（`ui.md` §8）：按 ArkUI 的优先级顺序识别，支持同时识别、串行识别、互斥识别。
//!
//! 三种关系的骨架期口径：
//! - 互斥 [`GestureRelation::Exclusive`]：先成立的那个赢，后面的本轮不再喂采样；
//! - 串行 [`GestureRelation::Serial`]：按声明顺序逐个判定，前一个失败 / 结束才轮到下一个；
//! - 同时 [`GestureRelation::Simultaneous`]：全部同时喂，谁成立都报。
//!
//! 真正的手势抢占（把一个已成立的识别器打回 `Cancel`）要和 `l3_geom23_ui_scene` 的输入仲裁
//! 一起做，见 lib.rs 交接提醒第 4 条。

use crate::recognize::GestureSample;
use crate::recognize::{GestureState, Recognizer};

/// 多个手势之间的关系。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureRelation {
    /// 同时识别。
    Simultaneous,
    /// 串行识别：前一个不成才轮到下一个。
    Serial,
    /// 互斥识别：只允许一个成立。
    Exclusive,
}

/// 一次仲裁回报：第几个识别器、处于什么状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reported {
    /// 识别器在组内的下标。
    pub index: usize,
    /// 识别器状态。
    pub state: GestureState,
}

/// 一组手势。
pub struct GestureGroup {
    relation: GestureRelation,
    recognizers: Vec<Box<dyn Recognizer>>,
}

impl GestureGroup {
    /// 由关系与识别器构造。
    pub fn new(relation: GestureRelation, recognizers: Vec<Box<dyn Recognizer>>) -> Self {
        Self {
            relation,
            recognizers,
        }
    }

    /// 组内关系。
    pub fn relation(&self) -> GestureRelation {
        self.relation
    }

    /// 识别器个数。
    pub fn len(&self) -> usize {
        self.recognizers.len()
    }

    /// 是否没有识别器。
    pub fn is_empty(&self) -> bool {
        self.recognizers.is_empty()
    }

    /// 按下：每个识别器都要拿到起点，一个不落。
    pub fn down(&mut self, sample: &GestureSample) {
        for recognizer in &mut self.recognizers {
            recognizer.down(sample);
        }
    }

    /// 移动：按关系喂采样；互斥 / 串行在有人成立后就停。
    pub fn moved(&mut self, sample: &GestureSample) -> Vec<Reported> {
        let relation = self.relation;
        let mut reports = Vec::new();
        for (index, recognizer) in self.recognizers.iter_mut().enumerate() {
            let state = recognizer.moved(sample);
            reports.push(Reported { index, state });
            if stops_after(relation, state) {
                break;
            }
        }
        reports
    }

    /// 抬起：同 [`Self::moved`]。
    pub fn up(&mut self, sample: &GestureSample) -> Vec<Reported> {
        let relation = self.relation;
        let mut reports = Vec::new();
        for (index, recognizer) in self.recognizers.iter_mut().enumerate() {
            let state = recognizer.up(sample);
            reports.push(Reported { index, state });
            if stops_after(relation, state) {
                break;
            }
        }
        reports
    }

    /// 已成立的识别器下标（互斥裁决的结果）。
    pub fn recognized(&self) -> Option<usize> {
        self.recognizers
            .iter()
            .position(|recognizer| recognizer.state() == GestureState::Recognized)
    }
}

/// 本关系下，某个识别器成立后是否停止往下喂。
fn stops_after(relation: GestureRelation, state: GestureState) -> bool {
    match relation {
        GestureRelation::Simultaneous => false,
        GestureRelation::Serial | GestureRelation::Exclusive => state == GestureState::Recognized,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;

    use crate::recognize::{PanRecognizer, TapRecognizer};

    fn at(x: f64, y: f64, time: f64) -> GestureSample {
        GestureSample::new(Point2D { x, y }, time, 1)
    }

    #[test]
    fn simultaneous_feeds_every_recognizer() {
        let mut group = GestureGroup::new(
            GestureRelation::Simultaneous,
            vec![
                Box::new(TapRecognizer::new(1)),
                Box::new(PanRecognizer::new(5.0)),
            ],
        );
        group.down(&at(0.0, 0.0, 0.0));
        let reports = group.moved(&at(10.0, 0.0, 0.1));
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].state, GestureState::Failed);
        assert_eq!(reports[1].state, GestureState::Recognized);
    }

    #[test]
    fn exclusive_stops_after_first_recognized() {
        let mut group = GestureGroup::new(
            GestureRelation::Exclusive,
            vec![
                Box::new(TapRecognizer::new(1)),
                Box::new(PanRecognizer::new(5.0)),
            ],
        );
        group.down(&at(0.0, 0.0, 0.0));
        // 位移超过点击容差 → 点击失败，接着让拖动判定并被喂到
        let reports = group.moved(&at(30.0, 0.0, 0.1));
        assert_eq!(reports[0].state, GestureState::Failed);
        assert_eq!(reports[1].state, GestureState::Recognized);
        assert_eq!(group.recognized(), Some(1));
    }

    #[test]
    fn tap_wins_when_finger_does_not_move() {
        let mut group = GestureGroup::new(
            GestureRelation::Exclusive,
            vec![
                Box::new(TapRecognizer::new(1)),
                Box::new(PanRecognizer::new(5.0)),
            ],
        );
        group.down(&at(0.0, 0.0, 0.0));
        let reports = group.up(&at(0.0, 0.0, 0.1));
        assert_eq!(reports[0].state, GestureState::Recognized);
        assert_eq!(reports.len(), 1, "互斥成立后不再喂后面的识别器");
        assert_eq!(group.recognized(), Some(0));
    }
}
