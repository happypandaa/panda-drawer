import { t } from './i18n';

/** Shared by the platform introduction and Git link reviews and repairs. */
export function openSourcePortingGuidance(): string {
  return t(`- 对照选定版本的源码盘点功能和依赖，分清开源版、桌面壳和官方托管服务。尽量保留主要功能和原有操作流程。
- 比较纯网页、网页加现有 SDK、网页加一个 Node 24 后台，说清是否需要后台、为什么。文件读写、工程管理、监控、批处理、后台计算或原生功能有缺口，先看 SDK 或后台能否补齐。
- 分清直接写回原文件、另存副本和应用内草稿，说明自动保存到哪里。别假设有 Node 就能拿到文件路径、授权或云服务。
- 只有用法、权限或改造成本差别明显时，才比较轻量和更完整的方案。说清各自能保留什么、变动和损失、替代办法、额外成本和推荐理由。关键取舍等我确认。
- 改完按原有功能和我确认的关键操作逐项验收，列出实测结果、未验证项和限制。不能只看启动或 app check。`);
}
