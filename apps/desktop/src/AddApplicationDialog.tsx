import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Check, FolderOpen, Link, LoaderCircle, Plus, Sparkles, TriangleAlert } from 'lucide-react';
import { AiProjectHelp } from './AiProjectHelp';
import { useAiTools } from './AiToolsProvider';
import { useFrontendPlatform } from './frontend-platform';
import { inspectLink, linkInspectionFailure } from './link-inspection';
import type { LinkInspection, LinkInspectionSetting } from './link-inspection';
import { Modal } from './Modal';
import { t, useLocale } from './i18n';
import { iconSlot, launcherMonogram } from './ProjectCard';
import { gitRepositoryAddress } from './git-repository';
import { availableCatalogApps, catalogSourceUrl, localizedCatalogApp, useAppCatalogState } from './app-catalog';
import type { CatalogApp, CatalogRepositories } from './app-catalog';
import { downloadRoutes, otherDownloadRoute } from './download-routes';
import type { DownloadRoute } from './download-routes';
import { DownloadRouteFailure } from './DownloadRouteFailure';

export interface ApplicationSource { url: string; branch?: string | null; name?: string; catalogId?: string; catalogRepositories?: CatalogRepositories; catalogApp?: CatalogApp; downloadRoute?: DownloadRoute; agent?: boolean }

// These logos come from the app manifests and ship with the desktop app.
const catalogLogoIds = new Set(['gleaner', 'clack', 'readio', 'radio-bob']);

function RecommendationIcon({ app, compact = false }: { app: CatalogApp; compact?: boolean }) {
  if (catalogLogoIds.has(app.id)) return <img className="app-library-logo" src={`/ui/recommended-apps/${app.id}.png`} alt="" />;
  const color = compact ? ` launcher-color-${iconSlot(app.id)}` : '';
  return <span className={`app-library-monogram${color}`} aria-hidden="true">{compact ? launcherMonogram(app.name) : Array.from(app.name)[0]}</span>;
}

export function RecommendedApplications({ apps, existingUrls, existingIds = [], disabled, compact = false, onAdd }: {
  apps: CatalogApp[] | null; existingUrls: string[]; existingIds?: string[]; disabled: boolean; compact?: boolean;
  onAdd: (source: ApplicationSource) => void;
}) {
  const { locale } = useLocale();
  const [selecting, setSelecting] = useState(false);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  async function add(app: CatalogApp) {
    if (selecting || disabled) return;
    setSelecting(true);
    try {
      const route = await downloadRoutes.getRoute();
      const url = catalogSourceUrl(app, route === 'cn' ? 'gitee' : 'github');
      const actualRoute = gitRepositoryAddress(url)?.provider === 'Gitee' ? 'cn' : 'global';
      const original = apps?.find(value => value.id === app.id) ?? app;
      if (alive.current) onAdd({ url,
        branch: app.branch, name: original.name, catalogId: app.id, catalogRepositories: app.repo, catalogApp: original, downloadRoute: actualRoute,
        ...(app.agent ? { agent: true } : {}) });
    } finally { if (alive.current) setSelecting(false); }
  }
  if (!apps) return null;
  const available = availableCatalogApps(apps, existingUrls, existingIds).map(app => localizedCatalogApp(app, locale));
  const needs = (app: CatalogApp) => [...(app.agent ? [t('需要你的 AI 工具配合')] : []), ...(app.needs.length ? [t('需要 {items}', { items: app.needs.join(t('、')) })] : [])].join(t('；'));
  if (compact) return <section className="app-recommendations is-compact" aria-label={t('推荐应用')}>
    <div className="app-recommendations-heading"><h3>{t('推荐应用')}</h3><span>{t('都是开源的，加进来后代码就在你电脑上')}</span></div>
    {available.length === 0 ? <p className="project-help">{t('推荐的应用都已添加')}</p> : <div className="app-recommendation-list">{available.slice(0, 4).map(app => <article className="app-recommendation" key={app.id}>
      <RecommendationIcon app={app} compact />
      <div className="app-recommendation-content"><strong>{app.name}</strong><p>{app.summary}</p><span className={`app-needs${app.agent ? ' is-agent' : app.needs.length ? ' needs-setup' : ' is-ready'}`} title={app.note}>{needs(app) || t('不用配置，加完就能用')}</span></div>
      <button className="refresh-button app-recommendation-add" disabled={disabled || selecting} onClick={() => void add(app)}>{t('添加')}</button>
    </article>)}</div>}
  </section>;
  return <section className="app-recommendations" aria-label={t('推荐应用')}>
    <h3>{t('推荐应用')}</h3>
    {available.length === 0 ? <p className="project-help">{t('推荐的应用都已添加')}</p> : <div className="app-recommendation-list">{available.map(app => <article className="app-recommendation" key={app.id}>
      <RecommendationIcon app={app} />
      <div className="app-recommendation-content"><div className="app-recommendation-title"><strong>{app.name}</strong><span className={`app-needs${app.needs.length || app.agent ? ' needs-setup' : ''}`}>{needs(app) || t('无需配置')}</span></div><p>{app.summary}</p>{app.note && <small>{app.note}</small>}</div>
      <button className="primary-button" disabled={disabled || selecting} onClick={() => void add(app)}>{t('添加')}</button>
    </article>)}</div>}
  </section>;
}

type LinkView =
  | { kind: 'idle' }
  | { kind: 'checking'; url: string }
  | { kind: 'result'; inspection: LinkInspection }
  | { kind: 'failed'; url: string; message: string; canAddAnyway: boolean }
  | { kind: 'handed-off'; url: string; tool: string };

const settingLabel = (setting: LinkInspectionSetting, localization: unknown, locale: string) => {
  const translated = (localization as Record<string, { configuration?: Record<string, { label?: string }> } | undefined> | undefined)?.[locale]?.configuration?.[setting.name]?.label;
  return translated || setting.label;
};

/** The link check: paste a link, see what it is, then add it or hand it to the AI to adapt. */
function LinkSourceRow({ url, disabled, onChange }: { url: string; disabled: boolean; onChange: () => void }) {
  return <div className="app-link-source"><Link size={15} aria-hidden="true" /><code title={url}>{url.replace(/^https:\/\//, '').replace(/\.git$/, '')}</code>
    <button type="button" className="text-button" disabled={disabled} onClick={onChange}>{t('换一个链接')}</button></div>;
}

function AiToolLine({ disabled }: { disabled: boolean }) {
  const ai = useAiTools();
  const platform = useFrontendPlatform();
  if (!platform.aiHandoffAvailable || !ai.enabled) return null;
  return <p className="app-link-tool">{ai.selectedTool && !ai.lostToolName
    ? <>{t('交给：')}<strong>{ai.selectedToolName}</strong><button type="button" className="text-button" disabled={disabled} onClick={() => ai.openChooser()}>{t('更换')}</button></>
    : <>{t('还没选择 AI 工具')}<button type="button" className="text-button" disabled={disabled} onClick={() => ai.openChooser()}>{t('选择')}</button></>}</p>;
}

export function AddApplicationDialog({ disabled, existingUrls, existingIds, platformVersion, onAdd, onLocal, onCreate, onClose }: {
  disabled: boolean; existingUrls: string[]; existingIds?: string[]; onAdd: (source: ApplicationSource) => void;
  platformVersion?: string;
  onLocal: () => void; onCreate: () => void; onClose: () => void;
}) {
  const [url, setUrl] = useState('');
  const [view, setView] = useState<LinkView>({ kind: 'idle' });
  const { locale } = useLocale();
  const ai = useAiTools();
  const { apps, error: catalogError } = useAppCatalogState(true);
  const request = useRef(0);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; request.current++; }; }, []);
  const address = gitRepositoryAddress(url);
  const checking = view.kind === 'checking';

  async function check() {
    if (disabled || checking || !address) return;
    // An app that is already added goes straight to the add flow, which explains it.
    if (existingUrls.some(value => gitRepositoryAddress(value)?.url === address.url)) { onAdd({ url: url.trim() }); return; }
    const id = ++request.current;
    setView({ kind: 'checking', url: address.url });
    try {
      const inspection = await inspectLink(url.trim());
      if (alive.current && id === request.current) setView({ kind: 'result', inspection });
    } catch (cause) {
      if (alive.current && id === request.current) setView({ kind: 'failed', url: address.url, ...linkInspectionFailure(cause) });
    }
  }
  function changeLink() { request.current++; setView({ kind: 'idle' }); }
  function addAnyway() { onAdd({ url: url.trim() }); }

  const linkForm = <form className="app-link-form" onSubmit={event => { event.preventDefault(); void check(); }}>
    <label htmlFor="add-application-link">{t('有软件链接')}</label>
    <div><input id="add-application-link" value={url} disabled={checking} onChange={event => setUrl(event.target.value)} placeholder={t('粘贴 GitHub 或 Gitee 上的地址')} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <button className="primary-button" disabled={disabled || checking || !address}>{checking ? <><LoaderCircle className="import-spinner" size={15} aria-hidden="true" />{t('检查中')}</> : t('添加')}</button></div>
    <p className="app-link-hint">{url.trim() && !address ? t('请粘贴仓库首页的地址，例如 https://github.com/作者/仓库名。') : t('小抽屉应用、普通开源软件都可以贴。添加前会先看看它是哪一种。')}</p>
  </form>;

  let body: ReactNode;
  if (view.kind === 'idle') {
    body = <>
      {linkForm}
      <div className="app-library-alternatives"><button disabled={disabled} onClick={onLocal}><FolderOpen size={20} /><strong>{t('本机文件夹')}</strong><span>{t('添加电脑上已有的应用文件夹')}</span></button><button disabled={disabled} onClick={onCreate}><Plus size={20} /><strong>{t('新建')}</strong><span>{t('生成一个起始应用，和你的 AI 一起做出来')}</span></button></div>
      {catalogError && catalogError.mode !== 'auto' && <DownloadRouteFailure route={catalogError.route} disabled={disabled}
        onRetry={() => downloadRoutes.setMode(otherDownloadRoute(catalogError.route))} />}
      {apps && <><p className="app-library-divider">{t('或者，从推荐里挑一个')}</p><RecommendedApplications apps={apps} existingUrls={existingUrls} existingIds={existingIds} disabled={disabled} onAdd={onAdd} /></>}
    </>;
  } else if (view.kind === 'checking') {
    body = <>{linkForm}<section className="app-link-status" role="status">
      <span className="app-link-status-icon"><LoaderCircle className="import-spinner" size={24} aria-hidden="true" /></span>
      <h3>{t('正在看看这个链接里是什么软件')}</h3>
      <p>{t('只读取它的目录和应用说明，不会下载整个软件，通常几秒钟。')}</p>
      <button type="button" className="refresh-button" onClick={changeLink}>{t('取消')}</button>
    </section></>;
  } else if (view.kind === 'failed') {
    body = <><LinkSourceRow url={view.url} disabled={disabled} onChange={changeLink} />
      <section className="app-link-result">
        <span className="app-link-badge is-warning"><TriangleAlert size={14} aria-hidden="true" />{t('没有检查完')}</span>
        <p className="task-error" role="alert">{view.message}</p>
        {view.canAddAnyway && <p className="app-link-note">{t('也可以直接添加：下载完再检查，不是小抽屉应用时会告诉你怎么办。')}</p>}
        <div className="app-link-actions">
          {view.canAddAnyway && <button type="button" className="refresh-button" disabled={disabled} onClick={addAnyway}>{t('直接添加')}</button>}
          <button type="button" className="primary-button" disabled={disabled} onClick={() => void check()}>{t('重新检查')}</button>
        </div>
      </section></>;
  } else if (view.kind === 'handed-off') {
    body = <section className="app-link-handed-off">
      <span className="app-link-done-icon"><Check size={30} aria-hidden="true" /></span>
      <h3>{t('已交给 {tool}', { tool: view.tool })}</h3>
      <p>{t('接下来在 {tool} 里继续。', { tool: view.tool })}</p>
      <ol className="app-link-steps">
        <li><strong>{t('它会先告诉你这个软件能不能改、要改哪些')}</strong></li>
        <li><strong>{t('你同意后它才开始下载和改造')}</strong></li>
        <li><strong>{t('改好后应用会出现在「我的应用」里')}</strong></li>
      </ol>
      <div className="app-link-actions">
        <button type="button" className="refresh-button" onClick={() => { setUrl(''); changeLink(); }}>{t('再添加一个')}</button>
        <button type="button" className="primary-button" onClick={onClose}>{t('完成')}</button>
      </div>
    </section>;
  } else {
    const inspection = view.inspection;
    const handedOff = () => setView({ kind: 'handed-off', url: inspection.url, tool: ai.buttonTool });
    const source = <LinkSourceRow url={inspection.url} disabled={disabled} onChange={changeLink} />;
    if (inspection.state === 'app') {
      const preview = inspection.app;
      const app = { ...preview.app, ...(preview.localization as Record<string, { app?: { name?: string; description?: string } } | undefined> | undefined)?.[locale]?.app };
      const needed = preview.settings.filter(setting => setting.required && !setting.hasDefault);
      body = <>{source}<section className="app-link-result">
        <span className="app-link-badge is-app"><Check size={14} aria-hidden="true" />{t('小抽屉应用，可以直接添加')}</span>
        <div className="app-link-app">
          <span className="app-library-monogram" aria-hidden="true">{Array.from(app.name)[0]}</span>
          <div><h3>{app.name}</h3>{app.description && <p>{app.description}</p>}
            <span className={`app-needs${preview.agent || needed.length ? ' needs-setup' : ''}`}>{[...(preview.agent ? [t('需要你的 AI 工具配合')] : []), ...(needed.length ? [t('需要填写 {count} 项设置', { count: needed.length })] : [])].join(t('；')) || t('不用配置，加完就能用')}</span></div>
        </div>
        <dl className="app-link-facts">
          {preview.settings.length > 0 && <><dt>{t('要填的设置')}</dt><dd>{preview.settings.map(setting => `${settingLabel(setting, preview.localization, locale)}${setting.required ? t('（必填）') : t('（选填）')}`).join(t('、'))}</dd></>}
          <dt>{t('接下来')}</dt><dd>{preview.agent ? t('先选一个放应用的文件夹，再下载完整代码。') : t('下载完整代码并准备运行文件，可能要几分钟。')}</dd>
        </dl>
        <div className="app-link-actions">
          <button type="button" className="refresh-button" onClick={changeLink}>{t('取消')}</button>
          <button type="button" className="primary-button" disabled={disabled} onClick={() => onAdd({ url: url.trim(), name: app.name, ...(preview.agent ? { agent: true } : {}) })}>{t('添加')}</button>
        </div>
      </section></>;
    } else if (inspection.state === 'not-app') {
      body = <>{source}<section className="app-link-result">
        <span className="app-link-badge is-port"><Sparkles size={14} aria-hidden="true" />{t('普通开源软件')}</span>
        <h3>{t('它还不是小抽屉应用，可以让你的 AI 改造')}</h3>
        <p>{t('这个软件还没有为小抽屉做过适配，不能直接添加。交给你的 AI，它会先看看能不能改，再帮你改好、加进来。')}</p>
        <ol className="app-link-steps">
          <li><strong>{t('AI 先读懂这个软件')}</strong><span>{t('告诉你能不能改、要改哪些、数据放在哪')}</span></li>
          <li><strong>{t('你同意后它才动手')}</strong><span>{t('下载到小抽屉的应用文件夹，再改成小抽屉应用')}</span></li>
          <li><strong>{t('改好后出现在「我的应用」里')}</strong><span>{t('和其他应用一样打开、修改、删除')}</span></li>
        </ol>
        <div className="app-link-actions is-split"><AiToolLine disabled={disabled} />
          <div><AiProjectHelp context={{ mode: 'port', sourceKind: 'git', url: inspection.url, platformVersion }} label={t('复制提示词')} className="primary-button" disabled={disabled} onHandedOff={handedOff} /></div>
        </div>
      </section></>;
    } else {
      body = <>{source}<section className="app-link-result">
        <span className="app-link-badge is-warning"><TriangleAlert size={14} aria-hidden="true" />{t('需要先修一下')}</span>
        <h3>{t('这是小抽屉应用，但它的应用说明有问题')}</h3>
        <p>{t('可能是作者还没改完，或者用的是旧格式。让你的 AI 修好后，它会帮你加进来。')}</p>
        {inspection.problem && <details className="app-link-details"><summary>{t('检查详情')}</summary><code>{inspection.problem}</code></details>}
        <div className="app-link-actions is-split"><AiToolLine disabled={disabled} />
          <div><AiProjectHelp context={{ mode: 'add-failed', sourceKind: 'git', url: inspection.url, issues: [inspection.problem].filter(Boolean), platformVersion }} label={t('复制提示词')} className="primary-button" disabled={disabled} onHandedOff={handedOff} /></div>
        </div>
      </section></>;
    }
  }
  return <Modal title={t('添加应用')} onClose={onClose} className="add-application-modal" wide>
    {view.kind === 'idle' && <p className="project-help">{t('每次添加一个应用，开始后请在窗口中等待完成。')}</p>}
    {body}
  </Modal>;
}
