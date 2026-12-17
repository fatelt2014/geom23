// USD 符合性待核：未过契约 §21 三闸
//! 是什么：平台层密钥存储：抽象 trait 与密钥名。
//! 参数和返回：KeyName(&'static str)；trait Keyring（存、取、删）。
//! 一般用法：引擎拿到 Keyring 实现后只按名字读写，不关心后端。
//! 用在案例：暂无

pub mod secret;

#[cfg(windows)]
pub mod win;

#[cfg(target_env = "ohos")]
pub mod ohos;
