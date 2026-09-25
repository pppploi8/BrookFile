//! 网盘侧的统一错误码。所有面向接口的失败都用这里的常量，
//! 前端按 `errors.<CODE>` 取文案。

pub const PARAM_INVALID: &str = "PARAM_INVALID";
/// 宿主机上找不到 pi 可执行文件
pub const PI_NOT_INSTALLED: &str = "PI_NOT_INSTALLED";
/// pi 已安装但在设置里被停用
pub const PI_NOT_ENABLED: &str = "PI_NOT_ENABLED";
/// 枚举模型清单失败
pub const PI_MODEL_LIST_FAILED: &str = "PI_MODEL_LIST_FAILED";
/// 进程未能正常启动
pub const PI_SPAWN_FAILED: &str = "PI_SPAWN_FAILED";
/// 进程异常结束（模型不存在、认证失效、额度耗尽等）
pub const PI_RUN_FAILED: &str = "PI_RUN_FAILED";
/// 会话文件不存在
pub const PI_SESSION_NOT_FOUND: &str = "PI_SESSION_NOT_FOUND";

/// 已经是终态、后端无对应实体的失败。
pub const INTERNAL_ERROR: &str = "INTERNAL_ERROR";

/// 全部面向接口的错误码。用于区分「错误码」与「内部报错原文」——内部出于
/// SQLite / IO 等原因返回的原文不能当 `fail_code` 外泄，否则前端按
/// `errors.<code>` 取文案会失配（把原文原样显示给用户）。
const ALL_CODES: &[&str] = &[
    PARAM_INVALID,
    PI_NOT_INSTALLED,
    PI_NOT_ENABLED,
    PI_MODEL_LIST_FAILED,
    PI_SPAWN_FAILED,
    PI_RUN_FAILED,
    PI_SESSION_NOT_FOUND,
    INTERNAL_ERROR,
];

pub fn is_known_code(raw: &str) -> bool {
    ALL_CODES.contains(&raw)
}
