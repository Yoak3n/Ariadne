/**
 * 图谱卡片的几何常量（布局与视口都要用，单独放避免 composable 互相引用）。
 *
 * 卡片尺寸必须与 `NodeCard.vue` 的 CSS 一致，否则布局会叠。
 */

export const CARD_W = 200;
export const CARD_H = 56;
export const GAP_X = CARD_W + 44;
export const GAP_Y = 68;
