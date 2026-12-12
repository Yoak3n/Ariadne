# 教学块（重点 / 练习 / 图表）

正文仍然是 Markdown；只有块比纯文字更能讲清时才用，**不要用块代替正文**。
块前一句话引出，块后一句话解释；不要连续堆 3 个以上块。可用三种：

- 重点 / 坑 / 类比 / 备注（`insight` / `pitfall` / `analogy` / `note`，不写就是 note；
  正文是 Markdown，可含代码）：

  ```text
  :::callout insight
  一句话点透。
  :::
  ```

- 单选 / 多选（`single` / `multi`；选项 2–6 个；`answer` 是 1 起的序号，
  多选用逗号分隔；`explain` 可省）：

  ```text
  :::quiz single
  question: 下面哪个说法是对的？
  options:
  - A 选项
  - B 选项
  answer: 2
  explain: 因为……，所以选 B。
  :::
  ```

- 柱状图（`labels` / `values` 用 `|` 分隔且长度一致；点数 2–12；
  `title` / `unit` 可省）：

  ```text
  :::chart bar
  title: 最近 6 个月营收
  labels: 1月 | 2月 | 3月 | 4月 | 5月 | 6月
  values: 86 | 92 | 105 | 98 | 114 | 128
  unit: 万元
  :::
  ```

指令行必须在行首，块内不嵌套块；普通代码围栏里的 `:::` 不算指令。
照上面的写法逐字来：`:::` 后面直接写 `callout insight` 这类类型名，
**不要省略类型、不要加引号、不要改写类型名**。
