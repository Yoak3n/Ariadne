/**
 * 模型设置传输层：设置页只认这三个口子。
 *
 * 配置文件的读写与连接测试都在后端（`config::settings` / `run::test_connection`）；
 * 这里不拼路径、不解析 TOML。
 */

import { invoke } from "@tauri-apps/api/core";

import type { SettingsStatus } from "../types";

/** 当前配置状态（不含 key）。 */
export function fetchSettingsStatus(): Promise<SettingsStatus> {
  return invoke<SettingsStatus>("settings_status");
}

/** 保存 LLM 三项；`apiKey` 为空表示保持现有 key。 */
export function saveSettings(
  apiKey: string,
  baseUrl: string,
  model: string,
): Promise<SettingsStatus> {
  return invoke<SettingsStatus>("settings_save", { apiKey, baseUrl, model });
}

/** 用已保存的配置发一句最小请求，验证端点 / key / 模型。 */
export function testSettings(): Promise<void> {
  return invoke<void>("settings_test");
}
