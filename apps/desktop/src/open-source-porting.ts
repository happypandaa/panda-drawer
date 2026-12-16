import { t } from './i18n';

/** Shared by the platform introduction and Git link reviews and repairs. */
export function openSourcePortingGuidance(): string {
  return t(`- 查选定版本的源码和依赖，分清开源版、桌面壳和官方托管服务。尽量保留主要功能和流程。
- 比较纯网页、网页加 SDK、网页加一个 Node 24 后台，说明理由。纯网页能保留完整流程（如静态工具）就不加后台。
- 原软件能编辑外部文件时，默认保留原件写回。网页不能保证有可写文件句柄时，优先评估 Node 24 后台。panda.files 只管应用附件，不能选取或写回外部原件。
- 后台可用 child_process.execFile 调系统对话框（macOS 用 /usr/bin/osascript + AppKit NSOpenPanel，Windows 仅在策略允许时评估 PowerShell/WinForms）。后台校验并保管用户选定的可信路径，只读写获准文件。网页仅用会话 ID 指定文件，不传任意路径。不预设权限，不绕过策略。
- 会话内普通保存写回同一原件，无需重选。另存为需选新目标，下载副本和 SDK 草稿不能替代写回。说明自动保存目标，降级须我同意。
- 后台可监听获准目录（fs.watch）或批量转换所选文件，退出即停。
- 用法、权限或成本差别明显时才比较轻量和完整方案。说明得失、替代和推荐理由，关键取舍等我确认。
- 改完按原功能和约定操作逐项验收，列出实测结果、未验证项和限制。不能只看启动或 app check。`);
}
