import { t } from './i18n';

/** Shared by the platform introduction and Git link reviews and repairs. */
export function openSourcePortingGuidance(): string {
  return t(`查源码，分清开源版、桌面壳和托管服务。说明取舍，等我确认。改完按原流程验收，列实测、未验证项和限制。
后台可监听获准目录或批量转换所选文件，退出即停。

先看源码是否写回外部原件，二选一，别新增需求。
A. 有写回（如 createWritable 或写回原路径），即使有下载兜底也必须保留。未实测目标窗口有可写句柄，就按拿不到处理，首选网页 + Node 24 后台。单文件也一样。
- 后台可用 child_process.execFile 调系统对话框（macOS 已验证 /usr/bin/osascript + AppKit NSOpenPanel，Windows 仅在策略允许时评估 PowerShell/WinForms）。不预设权限，不绕过策略。
- 说明后台弹窗让用户选文件，校验并保管获准路径，网页只用会话 ID，不传任意路径。普通保存由后台写回同一原件，会话内无需重选。
- panda.files 只管应用附件，不能选取或写回外部原件。另存为需另选目标。说明自动保存到哪。下载副本和 SDK 草稿不能替代写回，降级须我同意。
B. 无写回就跳过 A。文本框输入、页面内转换或下载都不算写回。纯网页能保留完整流程就首选纯网页，不加后台。其他缺口再看 SDK 或后台。`);
}
