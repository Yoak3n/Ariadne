import { createApp } from "vue";

import App from "./App.vue";
import "./shared/styles/tokens.css"; // 刻度先于主题：主题补颜色，刻度管字号 / 间距 / 圆角
import "./shared/styles/theme.css";

createApp(App).mount("#app");
