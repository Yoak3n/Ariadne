//! `ariadne` CLI 的**参数声明**：所有 clap 结构与参数注释都在这里。
//!
//! 为什么单独一个文件：`mod.rs` 按约定只做模块声明与 re-export，不留业务；
//! 而参数声明虽然不是业务，却是实打实的一百多行——混在 `mod.rs` 里会让
//! 「`mod.rs` 是不是又长胖了」这条信号失效。参数改这里，分派在 [`super::dispatch`]。

use clap::{Args, Parser, Subcommand};

/// Ariadne 初始图谱生成管线（MVP CLI 调试台）。
#[derive(Parser)]
#[command(
    name = "ariadne",
    version,
    about = "Ariadne 初始图谱生成管线（MVP CLI 调试台）"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// 五阶段生成初始知识图谱 + 初始卡片
    Generate(GenerateArgs),
    /// 导入外部图谱 JSON（手写基准就地入库；不接 LLM，校验器照常把关）
    Import(ImportArgs),
    /// 主干陪伴 agent 跑一轮（线②交流线；上下文来自状态库）
    Chat(ChatArgs),
    /// 费曼检查（线③）：把你的复述对着 DAG 比对，缺的落成待补、错的记为信号
    Check(CheckArgs),
    /// 回填校准三参数（用途 / 基础 / 预算），生成后也能改
    Calibrate(CalibrateArgs),
    /// 支线（树状会话）：看树 / 开 / 折叠
    Branch(BranchArgs),
    /// 查看学习状态库（读侧：概览 / 分布 / 节点树 / 卡片 / 信号）
    Inspect(InspectArgs),
    /// 迷你评测集（P5）：跑一批 query 并采指标（联网实跑）
    Eval(EvalArgs),
}

/// `generate` 参数。
#[derive(Args)]
pub struct GenerateArgs {
    /// 领域名（如 Python）。
    pub domain: String,
    /// 真跑：接真实 LLM，每阶段一轮（缺省为骨架模式）。
    #[arg(long)]
    pub live: bool,
    /// 断点续跑：复用同名领域的最新状态（跳过咨询与已完成步；中断后重跑用）。
    #[arg(long)]
    pub resume: bool,
    /// 不挂子探测（单 agent 基线；评测对照用）。
    #[arg(long)]
    pub no_fanout: bool,
    /// API key（缺省取本地配置文件 ariadne.local.toml 的 api_key；不走环境变量）。
    #[arg(long)]
    pub llm_api_key: Option<String>,
    /// 端点（缺省 https://ark.cn-beijing.volces.com/api/plan/v3）。
    #[arg(long)]
    pub llm_base_url: Option<String>,
    /// 模型（缺省 deepseek-v4.1-flash）。
    #[arg(long)]
    pub llm_model: Option<String>,
    /// 本地配置文件路径（缺省 ./ariadne.local.toml）。
    #[arg(long)]
    pub llm_config: Option<String>,
    /// 学习状态库路径（缺省 runs/state-<domain>.db；按 docs/db-schema.sql 落库）。
    #[arg(long)]
    pub db: Option<String>,
    /// 检索执行步数上限（缺省 24；0 = 不限。到顶熔断并交付部分框架）。
    #[arg(long)]
    pub max_steps: Option<u32>,
    /// 全程墙钟上限（秒，缺省 2400；0 = 不限）。
    #[arg(long)]
    pub max_wall_secs: Option<u64>,
    /// 全程 token 上限（缺省 3000000；0 = 不限）。
    #[arg(long)]
    pub max_tokens: Option<u64>,
    /// 校准·学习用途（决定图剪裁；缺省为代填假设）。
    #[arg(long)]
    pub purpose: Option<String>,
    /// 校准·已有基础（决定术语表初值；缺省为代填假设）。
    #[arg(long)]
    pub level: Option<String>,
    /// 校准·时间预算（决定第一条路径长度；缺省为代填假设）。
    #[arg(long)]
    pub budget: Option<String>,
}

/// `import` 参数。
#[derive(Args)]
pub struct ImportArgs {
    /// 领域名（如 Python）。
    pub domain: String,
    /// 图谱 JSON 文件（形状 = build 阶段的 ```json 块，先过工具层校验再落库）。
    #[arg(long)]
    pub graph: String,
    /// 学习状态库路径（缺省 runs/state-<domain>.db）。
    #[arg(long)]
    pub db: Option<String>,
    /// 校准·学习用途（缺省为代填假设）。
    #[arg(long)]
    pub purpose: Option<String>,
    /// 校准·已有基础（缺省为代填假设）。
    #[arg(long)]
    pub level: Option<String>,
    /// 校准·时间预算（缺省为代填假设）。
    #[arg(long)]
    pub budget: Option<String>,
}

/// `chat` 参数。
#[derive(Args)]
pub struct ChatArgs {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 这一轮说的话。
    #[arg(long)]
    pub say: String,
    /// 在哪条支线里说（分支 id，如 br_1；缺省在主干）。
    #[arg(long)]
    pub branch: Option<String>,
    /// 学习状态库路径（缺省 runs/state-<domain>.db）。
    #[arg(long)]
    pub db: Option<String>,
    /// API key（缺省取本地配置文件 ariadne.local.toml；不走环境变量）。
    #[arg(long)]
    pub llm_api_key: Option<String>,
    /// 端点（缺省 https://ark.cn-beijing.volces.com/api/plan/v3）。
    #[arg(long)]
    pub llm_base_url: Option<String>,
    /// 模型（缺省 deepseek-v4.1-flash）。
    #[arg(long)]
    pub llm_model: Option<String>,
    /// 本地配置文件路径（缺省 ./ariadne.local.toml）。
    #[arg(long)]
    pub llm_config: Option<String>,
}

/// `check` 参数（线③）：目标概念 + 你的复述。
#[derive(Args)]
pub struct CheckArgs {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 目标概念：节点行 id 或节点原名。
    #[arg(long)]
    pub node: String,
    /// 你的复述（与 --file 二选一）。
    #[arg(long)]
    pub say: Option<String>,
    /// 从文件读复述（长口述用；与 --say 二选一）。
    #[arg(long)]
    pub file: Option<String>,
    /// 学习状态库路径（缺省 runs/state-<domain>.db）。
    #[arg(long)]
    pub db: Option<String>,
    /// 事实源日志路径（缺省 runs/check-<domain>.jsonl）。
    #[arg(long)]
    pub log: Option<String>,
    /// API key（缺省取本地配置文件 ariadne.local.toml；不走环境变量）。
    #[arg(long)]
    pub llm_api_key: Option<String>,
    /// 端点（缺省 https://ark.cn-beijing.volces.com/api/plan/v3）。
    #[arg(long)]
    pub llm_base_url: Option<String>,
    /// 模型（缺省 deepseek-v4.1-flash）。
    #[arg(long)]
    pub llm_model: Option<String>,
    /// 本地配置文件路径（缺省 ./ariadne.local.toml）。
    #[arg(long)]
    pub llm_config: Option<String>,
}

/// `calibrate` 参数（三者至少给一个；不给就只打印现值）。
#[derive(Args)]
pub struct CalibrateArgs {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径（缺省 runs/state-<domain>.db）。
    #[arg(long)]
    pub db: Option<String>,
    /// 回填·学习用途（空/缺省 = 这次不动它）。
    #[arg(long)]
    pub purpose: Option<String>,
    /// 回填·已有基础（空/缺省 = 这次不动它）。
    #[arg(long)]
    pub level: Option<String>,
    /// 回填·时间预算（空/缺省 = 这次不动它）。
    #[arg(long)]
    pub budget: Option<String>,
}

/// `branch` 参数（三者互斥；都不给即列会话树）。
#[derive(Args)]
pub struct BranchArgs {
    /// 领域名。
    pub domain: String,
    /// 会话目录（缺省 runs/chat-<domain>）。
    #[arg(long)]
    pub dir: Option<String>,
    /// 开一条支线（给标签，如术语名）。
    #[arg(long)]
    pub open: Option<String>,
    /// 开在谁的下面（分支 id；缺省挂主干）。在支线里再岔一条时用。
    #[arg(long)]
    pub parent: Option<String>,
    /// 折叠一条支线（给分支 id，如 br_1）。
    #[arg(long)]
    pub close: Option<String>,
    /// 折叠摘要（配 --close；会进主干视野）。
    #[arg(long)]
    pub summary: Option<String>,
}

/// `eval` 参数（P5 迷你评测集；联网实跑）。
#[derive(Args)]
pub struct EvalArgs {
    /// 评测集 TOML（缺省内置 eval/mini.toml）。
    #[arg(long)]
    pub set: Option<String>,
    /// 报告输出目录（缺省 runs/eval）。
    #[arg(long)]
    pub out: Option<String>,
    /// 只跑前 N 条（冒烟用）。
    #[arg(long)]
    pub limit: Option<usize>,
    /// 单 agent 基线（不挂 spawn_research）。
    #[arg(long)]
    pub no_fanout: bool,
    /// rubric 评分（每 query 多一次独立 LLM 调用）。
    #[arg(long)]
    pub grade: bool,
    /// 对照基线报告 JSON（给出每条差值）。
    #[arg(long)]
    pub baseline: Option<String>,
    /// API key（缺省取本地配置文件 ariadne.local.toml；不走环境变量）。
    #[arg(long)]
    pub llm_api_key: Option<String>,
    /// 端点（缺省 https://ark.cn-beijing.volces.com/api/plan/v3）。
    #[arg(long)]
    pub llm_base_url: Option<String>,
    /// 模型（缺省 deepseek-v4.1-flash）。
    #[arg(long)]
    pub llm_model: Option<String>,
    /// 本地配置文件路径（缺省 ./ariadne.local.toml）。
    #[arg(long)]
    pub llm_config: Option<String>,
}

/// `inspect` 参数。
#[derive(Args)]
pub struct InspectArgs {
    /// 学习状态库路径。
    #[arg(long)]
    pub db: String,
    /// 领域名（同名多跑时取最新；缺省取最近一次登记的领域）。
    #[arg(long)]
    pub domain: Option<String>,
    /// 输出 JSON（机器消费）。
    #[arg(long)]
    pub json: bool,
}
