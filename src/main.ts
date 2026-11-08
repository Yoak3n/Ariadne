import { createApp } from "vue";

import App from "./App.vue";
import "./shared/styles/tokens.css"; // 刻度先于主题：主题补颜色，刻度管字号 / 间距 / 圆角
import "./shared/styles/palette.css"; // 配色方案（明暗 × 配色）
import "./shared/styles/theme.css";
import { applyInitialAppearance } from "./shared/theme/palettes";

// 挂载前先落一次外观：深色系统下不闪白（组件里的 useAppearance 接管后续切换）
applyInitialAppearance();

createApp(App).mount("#app");
