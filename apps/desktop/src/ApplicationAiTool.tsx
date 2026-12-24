import { Copy, MessageCircle } from 'lucide-react';
import { ApplicationDetailRow } from './ApplicationDetails';
import { useAiTools } from './AiToolsProvider';
import type { AiHandoffTarget } from './ai-tools';
import { useFrontendPlatform } from './frontend-platform';
import { t } from './i18n';

interface AiToolProps { target: AiHandoffTarget; disabled: boolean; copying: boolean; onCopy: () => void }

/** The details' second action: hand the app to the chosen tool, or copy the prompt where that is not possible. */
export function ApplicationAiButton({ target, disabled, copying, onCopy }: AiToolProps) {
  const ai = useAiTools();
  const platform = useFrontendPlatform();
  if (!platform.appLibraryAvailable) return null;
  if (!platform.aiHandoffAvailable) return <button type="button" className="application-ai-button" disabled={disabled || copying} onClick={onCopy}><Copy size={16} aria-hidden="true" />{copying ? t('正在准备提示词…') : t('复制提示词')}</button>;
  const tool = ai.buttonTool;
  return <button type="button" className="application-ai-button" disabled={disabled || !ai.enabled || ai.busy} title={t('在你的 AI 工具里直接说想怎么改，不用懂代码。')} onClick={() => void ai.handoff(target)}>
    <MessageCircle size={16} aria-hidden="true" />{ai.busy ? t('正在打开…') : target.purpose === 'create' ? t('告诉 {tool} 你想做什么', { tool }) : t('告诉 {tool} 怎么改', { tool })}
  </button>;
}

export function ApplicationAiRow({ disabled, copying, onCopy }: Omit<AiToolProps, 'target'>) {
  const ai = useAiTools();
  const platform = useFrontendPlatform();
  if (!platform.appLibraryAvailable || !platform.aiHandoffAvailable) return null;
  const locked = disabled || !ai.enabled || ai.busy;
  const chosen = Boolean(ai.selectedTool || ai.lostToolName);
  return <ApplicationDetailRow label={t("AI 工具")} action={<>
    <button type="button" className="text-button" disabled={locked || copying} onClick={onCopy}>{copying ? t('正在准备提示词…') : t('复制提示词')}</button>
    <button type="button" className="text-button" disabled={locked} onClick={ai.openChooser}>{chosen ? t("更换") : t("选择")}</button>
  </>}>{ai.lostToolName ? t('没找到 {tool}', { tool: ai.lostToolName }) : ai.selectedToolName ?? t("还没选")}</ApplicationDetailRow>;
}
