import { invoke } from '@tauri-apps/api/core';
import { t } from './i18n';

/** Read-only answer to "what is behind this link", before anything is downloaded. */
export interface LinkInspectionSetting { name: string; label: string; required: boolean; secret: boolean; hasDefault: boolean }
export interface LinkInspectionApp {
  app: { name: string; version?: string; description?: string };
  localization?: unknown;
  hasBackend: boolean;
  agent: boolean;
  settings: LinkInspectionSetting[];
}
export type LinkInspection =
  | { state: 'app'; url: string; provider: string; app: LinkInspectionApp }
  | { state: 'not-app'; url: string; provider: string }
  | { state: 'invalid-manifest'; url: string; provider: string; problem: string };

const text = (value: unknown): value is string => typeof value === 'string' && value.length > 0;

export function checkedLinkInspection(value: unknown): LinkInspection {
  const fail = () => { throw new Error(t('检查结果无法识别，请重试。')); };
  if (!value || typeof value !== 'object') return fail();
  const result = value as Record<string, unknown>;
  if (!text(result.url) || !text(result.provider)) return fail();
  const base = { url: result.url as string, provider: result.provider as string };
  if (result.state === 'not-app') return { state: 'not-app', ...base };
  if (result.state === 'invalid-manifest') return { state: 'invalid-manifest', ...base, problem: text(result.problem) ? result.problem as string : '' };
  if (result.state !== 'app' || !result.app || typeof result.app !== 'object') return fail();
  const app = result.app as Record<string, unknown>;
  const decl = app.app as Record<string, unknown> | undefined;
  if (!decl || !text(decl.name) || !Array.isArray(app.settings)) return fail();
  const settings = (app.settings as unknown[]).flatMap(item => {
    const field = item as Record<string, unknown> | null;
    return field && text(field.name) && text(field.label) ? [{ name: field.name as string, label: field.label as string,
      required: field.required === true, secret: field.secret === true, hasDefault: field.hasDefault === true }] : [];
  });
  return { state: 'app', ...base, app: {
    app: { name: decl.name as string, ...(text(decl.version) ? { version: decl.version as string } : {}), ...(text(decl.description) ? { description: decl.description as string } : {}) },
    localization: app.localization ?? undefined, hasBackend: app.hasBackend === true, agent: app.agent === true, settings,
  } };
}

export async function inspectLink(url: string): Promise<LinkInspection> {
  return checkedLinkInspection(await invoke<unknown>('environment_git_source_inspect', { input: { url } }));
}

/** Plain words for a check that could not finish; the native message is not shown. */
export function linkInspectionFailure(cause: unknown): { message: string; canAddAnyway: boolean } {
  const code = cause && typeof cause === 'object' && 'code' in cause ? String((cause as { code: unknown }).code) : '';
  if (code === 'GIT_REMOTE_CHECK_FAILED') return { message: t('打不开这个链接。请确认地址正确、仓库是公开的，并检查网络。'), canAddAnyway: false };
  if (code === 'GIT_REMOTE_URL_INVALID') return { message: t('请粘贴仓库首页的地址，例如 https://github.com/作者/仓库名。'), canAddAnyway: false };
  if (code === 'GIT_REMOTE_CHECK_TIMEOUT') return { message: t('检查超时了。可能是网络较慢或仓库很大。'), canAddAnyway: true };
  if (code === 'GIT_REMOTE_CHECK_BUSY') return { message: t('上一次检查还没结束，请稍后再试。'), canAddAnyway: false };
  return { message: t('这次没能检查完。'), canAddAnyway: true };
}
