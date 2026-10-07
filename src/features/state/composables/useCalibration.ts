/**
 * 校准三参数的回填：读当前值 + 提交回填。
 *
 * 取数与状态在本文件，表单在 `features/state/components/CalibrationPanel.vue`——传输在 `shared/api/learning.ts`。
 * 每个领域各有一份校准，所以换领域要重新读（由上层 `refresh` 统一触发）。
 *
 * 回填**只覆盖给了值的项**：用户常常先答一两项，剩下的保持假设、并在 `pending` 里
 * 继续标着「待回填」，这样「哪些是真实值、哪些还是假设」永远可分辨。
 */

import { ref, shallowRef } from "vue";

import { backfillCalibration, fetchCalibration } from "../../../shared/api/learning";
import type { CalibrationView } from "../../../shared/types";

export interface CalibrationDeps {
  /** 传给 IPC 的库路径覆盖值。 */
  dbParam: () => string | undefined;
  /** 当前领域名。 */
  domain: () => string | null;
  /** 回填成功后刷新状态（快照里的 calibration_json 也变了）。 */
  onSaved: () => void | Promise<void>;
  /** 失败回显（交给上层统一收口）。 */
  onError: (message: string) => void;
}

export function useCalibration(deps: CalibrationDeps) {
  /** 当前领域的校准（null = 还没读 / 没有领域）。 */
  const view = shallowRef<CalibrationView | null>(null);
  /** 正在写。 */
  const saving = ref(false);

  /** 读当前领域的校准；没有领域就清空。 */
  async function load(): Promise<void> {
    const domain = deps.domain();
    if (!domain) {
      view.value = null;
      return;
    }
    try {
      view.value = await fetchCalibration(deps.dbParam(), domain);
    } catch (e) {
      view.value = null;
      deps.onError(String(e));
    }
  }

  /** 回填（只发真正改过的项；空值由组件转成 undefined）。 */
  async function save(values: {
    purpose?: string;
    level?: string;
    budget?: string;
  }): Promise<void> {
    const domain = deps.domain();
    if (!domain || saving.value) return;
    saving.value = true;
    try {
      view.value = await backfillCalibration(deps.dbParam(), domain, values);
      await deps.onSaved();
    } catch (e) {
      deps.onError(String(e));
    } finally {
      saving.value = false;
    }
  }

  return { view, saving, load, save };
}
