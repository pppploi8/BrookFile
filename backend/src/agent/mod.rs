//! pi 接入层。
//!
//! 网盘不自研模型调用：把宿主机上已安装的 pi CLI 当作外部后端，按「一次消息 = 一个
//! 进程」的方式驱动，并把它的输出归一化成一套事件流交给前端。
//!
//! 分层：
//! - `types`    归一化类型（探测结果 / 模型条目 / 会话 / 事件流）+ 标题派生
//! - `pi`       接入实现：探测、枚举模型、读取会话、启动一次调用
//! - `state`    安装状态、启用开关与模型清单缓存
//! - `space`    业务隔离空间 → 工作目录
//! - `process`  子进程生命周期
//! - `shim`     自定义工具在 pi 侧的原生物化
//! - `bridge`   自定义工具回传通道（一次性 token）

pub mod bridge;
pub mod errors;
pub mod pi;
pub mod process;
pub mod shim;
pub mod space;
pub mod state;
pub mod types;

// 只重导出上层会用到的名字；类型（会话 / 历史 / 模型条目等）由 `pi` 直接引用
// `types::` 下的定义。
pub use bridge::ToolBridge;
pub use state::AgentState;
pub use types::{AgentEvent, RunRequest, ToolBridgeInfo, ToolMode};
