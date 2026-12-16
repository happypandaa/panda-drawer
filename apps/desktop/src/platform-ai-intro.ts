import { t } from './i18n';
import { openSourcePortingGuidance } from './open-source-porting';
import { PLATFORM_AI_OVERVIEW } from './project-ai-requirements';
import { defaultPlatformAiDescription } from './frontend-platform';

/**
 * Platform guidance for adapting open-source software, creating an app, or
 * assessing an existing project. Only the optional software URL is specific
 * to the source the user wants to review.
 */
export function buildPlatformAiIntroPrompt(platformVersion?: string, platformDescription = defaultPlatformAiDescription, skillPath?: string, cliPath?: string, sourceUrl?: string): string {
  const version = platformVersion?.trim() || t('未读取');
  const intro = t(`熊猫小抽屉是{platformDescription}（当前版本：{version}）。用通俗中文先给结论，无法读写本机文件或运行命令时先告知。方案经我同意再改。
平台说明：{skill}
CLI：{cli}
{summary}

开源软件先说能否改、改什么、数据存哪、配置和导入需求。
可先用 app reserve --json，再用平台 Git 下载到预留目录只读评估。保留历史和许可证。我同意后再改，依次执行 app check --dir、app add --reservation。
{porting}

新项目先规划功能、后台需求、存储和费用，再用 app create --name。已有项目说明能否接入、得失及下一步。静态判断不算实测。`, {
    porting: openSourcePortingGuidance(),
    cli: cliPath || t('未找到包内 CLI'), platformDescription: t(platformDescription), version, summary: t(PLATFORM_AI_OVERVIEW),
    skill: skillPath ? t('{path}（请先读。改造时再读 references/porting.md）', { path: skillPath }) : t('随平台安装，复制时未读取到路径'),
  });
  const url = sourceUrl?.trim();
  return url ? `${intro}\n${t('软件地址：{url}', { url })}` : intro;
}
