## 案例规范
case_dir/                        案例目录
│
├── main.rs                      entry 启动入口：窗口标题与尺寸、交给引擎的声明、导出位置、按键提示
├── shell.rs                     shell 壳：每一帧调用一次引擎，判断是否关闭窗口
├── lib.rs                       lib root 库目标入口（可选）：只列出对外公开的模块
│
├── data.rs                      data 数据：生成或读取案例需要的数据
│
├── cases.rs                     cases 声明：案例清单、每个案例的函数、辅助函数
├── <category>_cases.rs          category cases 按类别拆分的声明文件：内容较多时使用，一个文件一类案例
│   │
│   └── (文件内部，不是文件)
│       ├── helpers              helpers 辅助函数：把重复的写法集中起来
│       ├── case functions       case functions 案例函数：每个案例一个函数，只说明画什么
│       ├── declaration           declaration 总声明函数：按顺序排列所有案例，交给 main.rs
│       └── tests                 tests 测试：检查案例清单和每个案例的结果
│
└── tests.rs                     tests 所有案例的测试（可选，从声明文件中移出时使用）

case_dir/ 之外
│
├── Cargo.toml                   manifest 工程配置：定义包名和依赖
├── <name>案例.md                 requirements 需求文档：说明要做什么，案例清单、视图与交互
├── CASE_README.md               readme 运行说明：说明如何运行，命令、环境变量、产物位置
└── reference/<name>/            reference 对照脚本：与案例对应的参考代码，用于比较效果
engine/                          引擎
└── runtime/                     runtime 运行时：窗口、绘制、输入、导出；案例侧只向它提供声明

## 引用方向

main.rs ── declaration ──▶ *_cases.rs ── data ──▶ data.rs
   │
   └── start ──▶ shell.rs ── tick each frame ──▶ engine runtime
```
| 规则 rule | 说明 |
|---|---|
| `main.rs` 只引用总声明函数 `declaration` | 不直接调用各个案例函数 |
| `shell.rs` 只使用引擎运行时 | 不引用任何案例文件 |
| `data.rs` 不引用其他案例文件 | 只产出数值 |
| 各个 `*_cases.rs` 可以互相引用辅助函数 | 数据始终从 `data.rs` 取得 |