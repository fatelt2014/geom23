// USD 符合性待核：未过契约 §21 三闸
//! 是什么：凭证缓存。
//! 参数和返回：Kind 四种；Credential；CredentialStore 的 get/invalidate。
//! 一般用法：缓存只为减少系统调用，不落盘明文。
//! 用在案例：暂无