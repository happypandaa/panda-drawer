import { t } from './i18n';

/** Shared by the platform introduction and Git link reviews and repairs. */
export function openSourcePortingGuidance(): string {
  return t(`查源码，分清开源版、桌面壳和托管服务。说明取舍，等我确认。改完按原流程验收，列实测、未验证项和限制。
后台可监听获准目录或批量转换所选文件，退出即停。

按源码二选一，附关键语句作证。不加功能。
- 仅输入、转换、读取或下载（含同名）→ 保留原有选取和下载，不改成写回或附件。纯网页能保留完整流程就不加后台，缺口另评估。
- 有写回原件的分支（如 createWritable、写回原路径）→ 必须保留写回。单文件、有下载兜底也一样。目标窗口未实测可写句柄，首选网页 + Node 24 后台。
仅在需要写回原件时说明以下做法。
- 后台可用 child_process.execFile 调系统对话框（macOS 已验证 /usr/bin/osascript + AppKit NSOpenPanel，Windows 仅在策略允许时评估 PowerShell/WinForms）。不预设权限，不绕过策略。
- 后台弹窗让用户选文件，校验并保管获准路径，网页只用会话 ID，不传任意路径。普通保存由后台写回同一原件，会话内无需重选。
- panda.files 只管应用附件，不能选取或写回外部原件。有另存为才另选目标，有自动保存才说明去向。下载副本和 SDK 草稿不能替代写回，降级须我同意。`);
}
