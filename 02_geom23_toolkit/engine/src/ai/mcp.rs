// USD 符合性待核：未过契约 §21 三闸
//! 是什么：MCP 服务端实现：三个原语。
//! 参数和返回：ServerMessage；trait McpServer 的 initialize/list_tools/call_tool。
//! 一般用法：只实现规范里的三个原语，不自创第四个。
//! 用在案例：暂无

//
// 分工（2026-12-11 定）：**协议语义在这一层，传输与进程边界在 `04_geom23_server/mcp_server`**。
// 这里提供 `McpServer` trait 与 tools/resources 的类型；那边负责 stdio 读写、握手状态机、
// 分发与超时。理由：库不该决定「怎么被拉起」，而「怎么回答 initialize」也不该散落在 bin 里。