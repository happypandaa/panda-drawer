import { t } from './i18n';
import { openSourcePortingGuidance } from './open-source-porting';
import { PLATFORM_AI_SUMMARY } from './project-ai-requirements';
import { defaultPlatformAiDescription } from './frontend-platform';

/**
 * Platform guidance for adapting open-source software, creating an app, or
 * assessing an existing project. Only the optional software URL is specific
 * to the source the user wants to review.
 */
export function buildPlatformAiIntroPrompt(platformVersion?: string, platformDescription = defaultPlatformAiDescription, skillPath?: string, cliPath?: string, sourceUrl?: string): string {
  const version = platformVersion?.trim() || t('未读取');
  const intro = t(`下面是“熊猫小抽屉”平台的介绍。请用通俗中文先给结论。给出方案并经我同意之前，不要修改文件。不能读写本机文件、运行命令时，第一句就告诉我。

熊猫小抽屉是{platformDescription}（当前版本：{version}）。平台管启停、配置、密钥和日志，AI 管代码、构建和版本。
{summary}

完整的平台说明：{skill}
本机命令行：{cli}

如果是开源软件，先说能否改成小抽屉应用（可以改／改动较大／当前不推荐／信息不足）、要改什么、数据存在哪、所需配置、原有数据要不要导入。
可先用 app reserve --json 预留目录，用平台 Git 下载到该目录，只读评估。我同意后再改，用 app check --dir 检查，再用 app add --reservation 添加。
{porting}

如果是新项目，请帮我规划和开发。先说是否需要后台、怎样用 app create --name 创建、功能怎么拆、数据怎么存、所需配置、外部服务和费用、受限功能怎么替代。
如果是已有项目，先给结论（可以接入／需要修改／当前不推荐／信息不足）、要改什么、会失去什么、下一步怎么做。静态判断不能说成“已经验证能运行”。`, {
    porting: openSourcePortingGuidance(),
    cli: cliPath || t('未找到包内 CLI'), platformDescription: t(platformDescription), version, summary: t(PLATFORM_AI_SUMMARY),
    skill: skillPath ? t('{path}（请先读。改造时再读 references/porting.md）', { path: skillPath }) : t('随平台安装，复制时未读取到路径'),
  });
  const url = sourceUrl?.trim();
  return url ? `${intro}\n${t('软件地址：{url}', { url })}` : intro;
}
