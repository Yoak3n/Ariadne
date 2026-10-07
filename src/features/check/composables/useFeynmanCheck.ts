/**
 * 线③ 费曼检查的状态与生命周期：一次检查 = 提交复述 → 等判定 → 刷新状态。
 *
 * 取数在 `shared/api/learning.ts`，渲染在 `CheckPanel.vue`——这里只管「什么时候能提交、
 * 结果放哪、结束后要刷新什么」。判定落地会改库（缺的块 → 待补项、讲清了 → 生命周期），
 * 所以**结束必刷快照**，否则右栏会停在旧状态。
 *
 * 与线②对话一样是长任务（一次 LLM 往返）：跑的时候禁掉重复提交。
 */

import { ref, shallowRef } from "vue";

import { runCheck } from "../../../shared/api/learning";
import type { CheckReport } from "../../../shared/types";

export interface CheckLineDeps {
  /** 传给 IPC 的库路径覆盖值。 */
  dbParam: () => string | undefined;
  /** 当前领域名。 */
  domain: () => string | null;
  /** 检查结束后刷新状态（判定改了库，快照要跟上）。 */
  onSediment: () => void | Promise<void>;
  /** 失败回显（交给上层统一收口）。 */
  onError: (message: string) => void;
}

export function useFeynmanCheck(deps: CheckLineDeps) {
  /** 是否正在跑（长任务，禁重复提交）。 */
  const running = ref(false);
  /** 最近一次判定（null = 还没跑过）。 */
  const report = shallowRef<CheckReport | null>(null);

  /**
   * 跑一次检查。
   *
   * 不预清 `report`：新的一轮跑着的时候，上一轮结论留在屏幕上比空着好读。
   * 判定缺失（`report.error`）也算这一轮结束，状态要刷——事实源已经留痕了。
   */
  async function run(node: string, explanation: string): Promise<void> {
    const domain = deps.domain();
    if (!domain) {
      deps.onError("先选一个领域，再讲回来。");
      return;
    }
    if (!node.trim()) {
      deps.onError("先选一个要检查的概念。");
      return;
    }
    running.value = true;
    try {
      report.value = await runCheck(deps.dbParam(), domain, node, explanation);
      await deps.onSediment();
    } catch (e) {
      deps.onError(String(e));
    } finally {
      running.value = false;
    }
  }

  return { running, report, run };
}
