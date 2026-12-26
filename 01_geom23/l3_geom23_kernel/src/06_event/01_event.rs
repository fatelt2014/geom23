//! 事件（`kernel.md` §4 `event`、§9 / §16 第四期）。
//!
//! 文档口径：
//! - 发布者只登记主题和内容，**不关心谁订阅**；
//! - 订阅时指定送达的线程，**默认是发布所在线程**；
//! - 同一帧内的事件**在本帧内送达**，处理顺序与发布顺序一致。
//!
//! 实现口径（骨架）：
//! - [`EventBus::publish`] 只入队并给序号，不当场回调（保证「按发布顺序」不被递归打断）；
//! - 每帧末调一次 [`EventBus::drain_frame`]（或按线程调 [`EventBus::drain_for`]）送达；
//! - 一条事件可能被多个订阅者听，**逐个订阅者记账**：送过的不会再送，没轮到的留在队列等下一次；
//! - 没有订阅者的主题不报错（发布者不需要知道谁听），送不出去就直接丢。
//!
//! 线程归属：本模块只做「该送给哪一类线程」的过滤，真正把回调切到那个线程由
//! [`crate::thread::ThreadPool`]（工作线程类）与 [`crate::thread::MainThreadQueue`]（主线程类）负责；
//! 帧循环里两者各管一段，见 [`crate::frame::FrameDriver::run_frame`]。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::thread::{ThreadKind, ThreadPool};

/// 事件的送达目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Delivery {
    /// 发布所在线程（`kernel.md` §9 的默认值）。
    SameThread,
    /// 主线程。
    Main,
    /// 渲染线程。
    Render,
    /// 工作线程（不指定具体哪一个）。
    Worker,
}

impl Delivery {
    /// 解析成本次发布实际送达的线程：`SameThread` 落回发布方所在线程。
    pub fn resolve(self, source: ThreadKind) -> ThreadKind {
        match self {
            Self::SameThread => source,
            Self::Main => ThreadKind::Main,
            Self::Render => ThreadKind::Render,
            Self::Worker => ThreadKind::Worker,
        }
    }
}

/// 一条已发布、待送达的事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// 发布序号（1 起，单调递增；即送达顺序）。
    pub sequence: u64,
    /// 主题。
    pub topic: String,
    /// 发布方所在线程。
    pub source: ThreadKind,
    /// 内容（骨架期就是字节，具体编解码由上层定）。
    pub payload: Vec<u8>,
}

type Handler = Box<dyn FnMut(&Event) + Send>;

struct Subscriber {
    topic: String,
    delivery: Delivery,
    /// 回调要能被投到别的线程上送达，故用 `Arc<Mutex<..>>` 共享（每次送达只锁这一次调用）。
    handler: Arc<Mutex<Handler>>,
}

/// 主题订阅 + 发布队列。
#[derive(Default)]
pub struct EventBus {
    subscribers: Vec<Subscriber>,
    queue: VecDeque<Event>,
    /// 每条事件已经送达过的订阅者下标（按发布序号记）。
    delivered: HashMap<u64, Vec<usize>>,
    next_sequence: u64,
}

impl EventBus {
    /// 空总线。
    pub fn new() -> Self {
        Self {
            subscribers: Vec::new(),
            queue: VecDeque::new(),
            delivered: HashMap::new(),
            next_sequence: 1,
        }
    }

    /// 订阅一个主题；`delivery` 是送达线程（默认用 [`Delivery::SameThread`]）。
    pub fn subscribe(
        &mut self,
        topic: impl Into<String>,
        delivery: Delivery,
        handler: impl FnMut(&Event) + Send + 'static,
    ) {
        self.subscribers.push(Subscriber {
            topic: topic.into(),
            delivery,
            handler: Arc::new(Mutex::new(Box::new(handler))),
        });
    }

    /// 订阅数量。
    pub fn subscriber_count(&self) -> usize {
        self.subscribers.len()
    }

    /// 发布一条事件：入队并返回序号（不当场回调）。
    pub fn publish(
        &mut self,
        source: ThreadKind,
        topic: impl Into<String>,
        payload: impl Into<Vec<u8>>,
    ) -> u64 {
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        self.queue.push_back(Event {
            sequence,
            topic: topic.into(),
            source,
            payload: payload.into(),
        });
        sequence
    }

    /// 待送达的事件数。
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// 把「该送本站线程」的那一份送达，其余留在队列里。
    ///
    /// 主线程在帧末调 `drain_for(ThreadKind::Main)`，渲染线程调自己的那一份。
    pub fn drain_for(&mut self, target: ThreadKind) -> usize {
        self.deliver(|resolved| resolved == target)
    }

    /// 把「送发布方自己线程」的那一份送达（`SameThread` 订阅者的口子），返回送达次数。
    ///
    /// 跨线程的订阅者不动，事件继续留在队列等目标线程。
    pub fn drain_same_thread(&mut self) -> usize {
        let mut delivered = 0;
        let events = core::mem::take(&mut self.queue);
        for mut event in events {
            delivered += self.deliver_one(&mut event, |resolved, source| resolved == source);
            if self.has_remaining_subscriber(&event) {
                self.queue.push_back(event);
            } else {
                self.delivered.remove(&event.sequence);
            }
        }
        delivered
    }

    /// 不限线程，把队列里所有能送的都送掉（测试与 `SameThread` 场景用）。
    ///
    /// 与 [`EventBus::drain_same_thread`] 的区别：这条连跨线程订阅者也当场送（骨架期没有真线程切换）。
    pub fn drain_frame(&mut self) -> usize {
        self.deliver(|_| true)
    }

    /// 把「该送 `target` 那一份」投到工作线程上送达，等它送完再返回，返回送达次数。
    ///
    /// 工作线程类（[`ThreadKind::Worker`]）订阅者走这条：回调**真的在工作线程上跑**，
    /// 且为了满足 §9「处理顺序与发布顺序一致」，这一份用**一条**池任务按序送完（不拆并行）。
    pub fn deliver_on_pool(&mut self, target: ThreadKind, pool: &ThreadPool) -> usize {
        let mut jobs: Vec<(Arc<Mutex<Handler>>, Event)> = Vec::new();
        let events = core::mem::take(&mut self.queue);
        for event in events {
            for index in 0..self.subscribers.len() {
                let subscriber = &self.subscribers[index];
                if subscriber.topic != event.topic {
                    continue;
                }
                if subscriber.delivery.resolve(event.source) != target {
                    continue;
                }
                let already = self
                    .delivered
                    .get(&event.sequence)
                    .is_some_and(|done| done.contains(&index));
                if already {
                    continue;
                }
                jobs.push((Arc::clone(&subscriber.handler), event.clone()));
                self.delivered
                    .entry(event.sequence)
                    .or_default()
                    .push(index);
            }
            if self.has_remaining_subscriber(&event) {
                self.queue.push_back(event);
            } else {
                self.delivered.remove(&event.sequence);
            }
        }

        let count = jobs.len();
        if count > 0 {
            let task: Box<dyn FnOnce() + Send> = Box::new(move || {
                for (handler, event) in jobs {
                    match handler.lock() {
                        Ok(mut handler) => handler(&event),
                        Err(poisoned) => poisoned.into_inner()(&event),
                    }
                }
            });
            // fan_out 会等这条送完；池已回收时就地送，不丢事件
            pool.fan_out(vec![task]);
        }
        count
    }

    fn deliver(&mut self, accept: impl Fn(ThreadKind) -> bool) -> usize {
        let mut delivered = 0;
        let events = core::mem::take(&mut self.queue);
        for mut event in events {
            delivered += self.deliver_one(&mut event, |resolved, _| accept(resolved));
            if self.has_remaining_subscriber(&event) {
                self.queue.push_back(event);
            } else {
                self.delivered.remove(&event.sequence);
            }
        }
        delivered
    }

    fn deliver_one(
        &mut self,
        event: &mut Event,
        accept: impl Fn(ThreadKind, ThreadKind) -> bool,
    ) -> usize {
        let mut count = 0;
        for index in 0..self.subscribers.len() {
            if self.subscribers[index].topic != event.topic {
                continue;
            }
            let already = self
                .delivered
                .get(&event.sequence)
                .is_some_and(|done| done.contains(&index));
            if already {
                continue;
            }
            let resolved = self.subscribers[index].delivery.resolve(event.source);
            if !accept(resolved, event.source) {
                continue;
            }
            let handler = Arc::clone(&self.subscribers[index].handler);
            match handler.lock() {
                Ok(mut handler) => handler(event),
                Err(poisoned) => poisoned.into_inner()(event),
            }
            self.delivered
                .entry(event.sequence)
                .or_default()
                .push(index);
            count += 1;
        }
        count
    }

    fn has_remaining_subscriber(&self, event: &Event) -> bool {
        let done = self.delivered.get(&event.sequence);
        self.subscribers
            .iter()
            .enumerate()
            .any(|(index, subscriber)| {
                subscriber.topic == event.topic && !done.is_some_and(|done| done.contains(&index))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex;

    #[test]
    fn same_thread_is_the_default_delivery() {
        let mut bus = EventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        bus.subscribe("dirty", Delivery::SameThread, move |event| {
            sink.lock().expect("lock").push(event.sequence);
        });

        bus.publish(ThreadKind::Main, "dirty", vec![1]);
        bus.publish(ThreadKind::Main, "dirty", vec![2]);
        assert_eq!(bus.pending(), 2, "发布只入队");
        assert_eq!(bus.drain_frame(), 2);
        assert_eq!(*seen.lock().expect("lock"), vec![1, 2], "按发布顺序送达");
    }

    #[test]
    fn delivery_targets_are_respected_and_accounted_per_subscriber() {
        let mut bus = EventBus::new();
        let main_hits = Arc::new(Mutex::new(0));
        let render_hits = Arc::new(Mutex::new(0));

        let main_sink = Arc::clone(&main_hits);
        bus.subscribe("resize", Delivery::Main, move |_| {
            *main_sink.lock().expect("lock") += 1;
        });
        let render_sink = Arc::clone(&render_hits);
        bus.subscribe("resize", Delivery::Render, move |_| {
            *render_sink.lock().expect("lock") += 1;
        });

        // 从工作线程发：主线程订阅者要等主线程来取
        bus.publish(ThreadKind::Worker, "resize", vec![]);
        assert_eq!(bus.drain_for(ThreadKind::Main), 1);
        assert_eq!(*main_hits.lock().expect("lock"), 1);
        assert_eq!(*render_hits.lock().expect("lock"), 0, "渲染线程还没来取");
        assert_eq!(bus.pending(), 1, "还有订阅者没听 → 事件留着");

        assert_eq!(bus.drain_for(ThreadKind::Render), 1);
        assert_eq!(*render_hits.lock().expect("lock"), 1);
        assert_eq!(bus.pending(), 0, "两个订阅者都送过了，事件出队");

        // 再 drain 不会重复送达
        assert_eq!(bus.drain_for(ThreadKind::Main), 0);
        assert_eq!(*main_hits.lock().expect("lock"), 1);
    }

    #[test]
    fn same_thread_drain_leaves_cross_thread_events() {
        let mut bus = EventBus::new();
        let same = Arc::new(Mutex::new(0));
        let cross = Arc::new(Mutex::new(0));
        let same_sink = Arc::clone(&same);
        bus.subscribe("tick", Delivery::SameThread, move |_| {
            *same_sink.lock().expect("lock") += 1;
        });
        let cross_sink = Arc::clone(&cross);
        bus.subscribe("tick", Delivery::Render, move |_| {
            *cross_sink.lock().expect("lock") += 1;
        });

        bus.publish(ThreadKind::Main, "tick", vec![]);
        assert_eq!(bus.drain_same_thread(), 1, "只送发布方自己线程那一份");
        assert_eq!(*same.lock().expect("lock"), 1);
        assert_eq!(*cross.lock().expect("lock"), 0);
        assert_eq!(bus.pending(), 1);
        assert_eq!(bus.drain_for(ThreadKind::Render), 1);
        assert_eq!(bus.pending(), 0);
    }

    #[test]
    fn no_subscriber_is_not_an_error() {
        let mut bus = EventBus::new();
        bus.publish(ThreadKind::Main, "nobody-listens", vec![]);
        assert_eq!(bus.drain_frame(), 0);
        assert_eq!(bus.pending(), 0, "没人听的事件直接丢掉，不报错");
    }

    #[test]
    fn unrelated_topics_do_not_cross_talk() {
        let mut bus = EventBus::new();
        let order = Arc::new(Mutex::new(Vec::new()));
        let a = Arc::clone(&order);
        bus.subscribe("a", Delivery::SameThread, move |event| {
            a.lock().expect("lock").push(format!("a{}", event.sequence));
        });
        let b = Arc::clone(&order);
        bus.subscribe("b", Delivery::SameThread, move |event| {
            b.lock().expect("lock").push(format!("b{}", event.sequence));
        });

        bus.publish(ThreadKind::Main, "a", vec![]);
        bus.publish(ThreadKind::Main, "b", vec![]);
        bus.publish(ThreadKind::Main, "a", vec![]);
        bus.drain_frame();
        assert_eq!(
            *order.lock().expect("lock"),
            vec!["a1", "b2", "a3"],
            "同帧按发布顺序送达"
        );
    }

    #[test]
    fn payload_reaches_the_handler() {
        let mut bus = EventBus::new();
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&got);
        bus.subscribe("input", Delivery::Main, move |event| {
            sink.lock().expect("lock").extend_from_slice(&event.payload);
        });
        bus.publish(ThreadKind::Main, "input", vec![7, 8, 9]);
        bus.drain_frame();
        assert_eq!(*got.lock().expect("lock"), vec![7, 8, 9]);
        assert_eq!(bus.subscriber_count(), 1);
    }
}
