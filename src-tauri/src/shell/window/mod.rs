//! 窗口：类型与状态（[`schema`]）、配置（`config`）、几何定位（`position`）、
//! 生命周期管理（[`manager`]）、创建（`create`）、激活（`activate`）。
//!
//! 拆法：`manager` 只留对外操作与状态缓存；窗口构建与激活各自成文件，
//! 避免单文件堆到软限以上。

mod activate;
mod config;
mod create;
pub mod manager;
mod position;
pub mod schema;
