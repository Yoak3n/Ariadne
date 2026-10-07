/**
 * 能力层画像目录：读一次，列出「这台机器上能组装出哪些 agent」。
 *
 * 目录本身是静态的（`ariadne-agent/builtin.rs` 的 `CATALOG`），
 * 但**工具面要经真实构造才知道**——所以这里读的是 IPC 返回的实际工具名，
 * 不是前端硬编码的说明。领域三条线（生成 / 交流 / 检查）不在此列：
 * 它们挂的是领域工具，属另一套切面。
 */

import { ref, shallowRef } from "vue";

import { fetchAgentProfiles } from "../../../shared/api/learning";
import type { AgentProfileInfo } from "../../../shared/types";

export interface AgentProfilesDeps {
  /** 失败回显（交给上层统一收口）。 */
  onError: (message: string) => void;
}

export function useAgentProfiles(deps: AgentProfilesDeps) {
  const profiles = shallowRef<AgentProfileInfo[]>([]);
  const loading = ref(false);
  /** 是否已经读过一次（空列表与「还没读」要分得开）。 */
  const loaded = ref(false);

  /** 读一次目录（幂等：已读过就直接返回）。 */
  async function load(force = false): Promise<void> {
    if (loaded.value && !force) return;
    loading.value = true;
    try {
      profiles.value = await fetchAgentProfiles();
      loaded.value = true;
    } catch (error) {
      deps.onError(`读 agent 画像失败：${error}`);
    } finally {
      loading.value = false;
    }
  }

  return { profiles, loading, loaded, load };
}
