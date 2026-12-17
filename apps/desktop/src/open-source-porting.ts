import { t } from './i18n';

/** Shared by the platform introduction and Git link reviews and repairs. */
export function openSourcePortingGuidance(): string {
  return t(`查源码区分开源版、桌面壳和托管服务，说明取舍，等我确认。按原流程验收，列实测、未验证项和限制。
后台可监听获准目录或批量转换所选文件，退出即停。

查打开和普通保存，引用代码。不加功能。
- 无写回分支，仅输入、转换、读取或下载（含同名）→ 保留选取和下载，不改成写回或附件。网页能保留流程就不加后台，缺口另评估。
- 写回原件（createWritable、写回原路径）必须保留，单文件、有下载兜底也一样。仅此时说明
  后台用 child_process.execFile 调系统对话框（macOS 已验证 /usr/bin/osascript + AppKit NSOpenPanel，Windows 仅在策略允许时评估 PowerShell/WinForms）。不预设权限，不绕过策略。
  后台弹窗选文件，校验并保管获准路径。网页只用会话 ID，不传任意路径。普通保存由后台写回同一原件，会话内无需重选。
  panda.files 只管应用附件，不能选取或写回原件。另存为才另选目标，有自动保存才说明去向。下载和 SDK 草稿不能替代写回，降级须我同意。

目标窗口未实测的可写句柄按不可用处理。任一分支写回原件，首句用「推荐网页 + Node 24 后台」，排除纯网页和先试后定。`);
}
