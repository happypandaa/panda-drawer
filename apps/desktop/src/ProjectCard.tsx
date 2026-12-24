import { t, useLocale } from './i18n';
import { localizedProject } from './app-localization';
import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { ArrowUpRight, FolderMinus, FolderOpen, Info, Ellipsis, MessageCircle, Play, Trash2 } from 'lucide-react';
import { useAiTools } from './AiToolsProvider';
import { projectSource } from './project-source';
import type { MaintenanceStatus, ProjectInfo, TaskRecord } from './types';

const labels: Record<ProjectInfo['state'], string> = {
  ready: '可进入', needsBuild: '需要构建', entryMissing: '入口文件缺失', needsConfiguration: '需要配置', missing: '文件缺失', error: '需要检查', maintenance: '维护中', recoveryRequired: '恢复待处理',
};
/** Default icon text: leading digits (up to two) or the first character, upper-cased for Latin letters. */
export function launcherMonogram(name: string) {
  const text = name.trim();
  const digits = /^\d{1,2}/.exec(text);
  if (digits) return digits[0];
  let first = '';
  try {
    const segmenter = new Intl.Segmenter('zh-CN', { granularity: 'grapheme' });
    first = segmenter.segment(text)[Symbol.iterator]().next().value?.segment ?? '';
  } catch { first = Array.from(text)[0] ?? ''; }
  return first ? first.toLocaleUpperCase('en') : '?';
}

export function iconSlot(id: string) {
  let value = 0;
  for (const character of id) value = (Math.imul(value, 31) + character.codePointAt(0)!) >>> 0;
  return value % 8;
}

export type LauncherState = { label: string; tone: 'idle' | 'running' | 'busy' | 'attention' | 'error' };
type LauncherAction = { label: string; accessibleLabel: string; description?: string; disabled: boolean; danger?: boolean; primary?: boolean; dialog?: boolean; group: number; icon: ReactNode; run: () => void };

export function launcherMenuPosition(anchor: { top: number; bottom: number; right: number }, menu: { width: number; height: number }, viewport: { width: number; height: number }) {
  const margin = 8;
  const gap = 6;
  const maxWidth = Math.max(0, viewport.width - margin * 2);
  const width = Math.min(menu.width, maxWidth);
  const below = Math.max(0, viewport.height - margin - anchor.bottom - gap);
  const above = Math.max(0, anchor.top - margin - gap);
  const placement = menu.height > below && above > below ? 'top' : 'bottom';
  const maxHeight = Math.min(Math.max(0, viewport.height - margin * 2), placement === 'top' ? above : below);
  const height = Math.min(menu.height, maxHeight);
  const clamp = (value: number, maximum: number) => Math.max(margin, Math.min(value, maximum));
  return {
    left: clamp(anchor.right - width, viewport.width - width - margin),
    top: clamp(placement === 'top' ? anchor.top - gap - height : anchor.bottom + gap, viewport.height - height - margin),
    maxWidth,
    maxHeight,
    placement,
  };
}

function LauncherTile({ id, name, iconDataUrl, disabled, title, opening, statuses, launcherState, description, notice, source, actions, sourceDisabled, onOpenSource, onEnter }: {
  id: string;
  name: string;
  iconDataUrl?: string | null;
  disabled: boolean;
  title?: string;
  opening: boolean;
  statuses: string[];
  launcherState: LauncherState;
  description?: string;
  notice?: string;
  source: ReturnType<typeof projectSource>;
  actions: LauncherAction[];
  sourceDisabled: boolean;
  onOpenSource?: () => void;
  onEnter: () => void;
}) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [contextPoint, setContextPoint] = useState<{ x: number; y: number } | null>(null);
  const [menuPosition, setMenuPosition] = useState<ReturnType<typeof launcherMenuPosition> | null>(null);
  const rootRef = useRef<HTMLElement>(null);
  const entryRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const menuId = useId();
  const descriptionId = useId();
  const slot = iconSlot(id);
  const runtimeLabel = t("应用");
  const unavailable = actions.every(action => action.disabled);
  const summary = [runtimeLabel, source.isLocal ? t("本机文件夹") : null, description, ...statuses.map(value => t(value))].filter(Boolean).join(' · ');
  const tooltip = [name, runtimeLabel, ...statuses.map(value => t(value)), notice ? t(notice) : notice, title ? t(title) : title].filter(Boolean).join(' · ');
  const sourceLabel = {
    downloaded: t("下载的应用"),
    created: t("你新建的应用"),
    local: t("你的本机文件夹"),
    unknown: t("来源待核对"),
  }[source.kind];
  const sourceNote = source.path ?? source.url;

  function restoreFocus() {
    (disabled ? rootRef.current : entryRef.current)?.focus({ preventScroll: true });
  }

  function openMenu(point: { x: number; y: number } | null = null) {
    if (unavailable) return;
    setContextPoint(point);
    setMenuOpen(true);
  }

  function closeMenu(returnFocus = false) {
    setMenuOpen(false);
    if (returnFocus) restoreFocus();
  }

  useLayoutEffect(() => {
    if (!menuOpen) { setMenuPosition(null); return; }
    if (!rootRef.current || !menuRef.current) return;
    const menu = menuRef.current.getBoundingClientRect();
    const anchor = contextPoint ? { top: contextPoint.y, bottom: contextPoint.y, right: contextPoint.x + menu.width } : rootRef.current.getBoundingClientRect();
    setMenuPosition(launcherMenuPosition(anchor, menu, { width: window.innerWidth, height: window.innerHeight }));
  }, [menuOpen, contextPoint]);

  useLayoutEffect(() => {
    if (menuOpen && menuPosition) menuRef.current?.querySelector<HTMLButtonElement>('.launcher-menu-item:not(:disabled)')?.focus({ preventScroll: true });
  }, [menuOpen, menuPosition]);

  useEffect(() => {
    if (!menuOpen) return;
    function outside(event: Event) {
      if (event.target instanceof Node && !menuRef.current?.contains(event.target)) setMenuOpen(false);
    }
    function viewportChanged(event: Event) {
      if (event.type === 'scroll' && event.target instanceof Node && menuRef.current?.contains(event.target)) return;
      if (menuRef.current?.contains(document.activeElement)) restoreFocus();
      setMenuOpen(false);
    }
    function escape(event: globalThis.KeyboardEvent) {
      if (event.key === 'Escape') {
        event.preventDefault();
        setMenuOpen(false);
        restoreFocus();
      }
    }
    document.addEventListener('pointerdown', outside);
    document.addEventListener('focusin', outside);
    document.addEventListener('keydown', escape);
    document.addEventListener('scroll', viewportChanged, true);
    window.addEventListener('resize', viewportChanged);
    return () => {
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('focusin', outside);
      document.removeEventListener('keydown', escape);
      document.removeEventListener('scroll', viewportChanged, true);
      window.removeEventListener('resize', viewportChanged);
    };
  }, [menuOpen, disabled]);

  useEffect(() => { if (unavailable) setMenuOpen(false); }, [unavailable]);

  function moveMenuFocus(event: KeyboardEvent<HTMLDivElement>) {
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const items = [...(menuRef.current?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])];
    const active = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? items.length - 1 : (active + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
    items[next]?.focus();
  }

  return <article ref={rootRef} className={`project-card launcher-tile${menuOpen ? ' menu-open' : ''}`} aria-label={name} aria-describedby={descriptionId} aria-haspopup="menu" aria-controls={menuOpen ? menuId : undefined} aria-expanded={menuOpen} aria-keyshortcuts="Shift+F10" tabIndex={disabled && !unavailable ? 0 : -1} title={tooltip}
    onContextMenu={event => { event.preventDefault(); openMenu({ x: event.clientX, y: event.clientY }); }}
    onKeyDown={event => { if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) { event.preventDefault(); openMenu(); } }}>
    <button ref={entryRef} className="primary-button launcher-open" type="button" disabled={disabled} onClick={onEnter} aria-label={t("进入应用「{p0}」", { p0: String(name) })} aria-describedby={descriptionId} aria-busy={opening} title={tooltip}>
      <span className={`project-icon launcher-icon launcher-color-${slot}${launcherState.tone === 'busy' ? ' is-busy' : ''}`} aria-hidden="true">
        {iconDataUrl ? <img src={iconDataUrl} alt="" /> : <span className="launcher-monogram">{launcherMonogram(name)}</span>}
        {launcherState.tone !== 'idle' && launcherState.tone !== 'busy' && <span className={`launcher-badge is-${launcherState.tone}`} />}
      </span>
      <span className="launcher-name" title={name}>{source.isLocal && <span className="project-source-dot" aria-hidden="true" title={t("本机文件夹：移出小抽屉时文件不动")} />}{name}</span>
      <span className={`launcher-state is-${launcherState.tone}`} aria-hidden="true">{launcherState.label ? t(launcherState.label) : null}</span>
    </button>
    {!unavailable && <button type="button" className="launcher-more" tabIndex={-1} aria-label={t("「{p0}」的更多操作", { p0: String(name) })} title={t("更多操作")} onPointerDown={event => event.stopPropagation()} onMouseDown={event => event.preventDefault()} onClick={event => { event.stopPropagation(); if (menuOpen) closeMenu(); else openMenu(); }}><Ellipsis size={15} aria-hidden="true" /></button>}
    <span id={descriptionId} className="sr-only" aria-live="polite">{summary}</span>
    {menuOpen && createPortal(<div ref={menuRef} id={menuId} className="launcher-menu" role="menu" aria-label={t("应用「{p0}」操作", { p0: String(name) })} data-placement={menuPosition?.placement} style={{ position: 'fixed', right: 'auto', left: menuPosition?.left ?? 0, top: menuPosition?.top ?? 0, maxWidth: menuPosition?.maxWidth, maxHeight: menuPosition?.maxHeight, overflowY: 'auto', zIndex: 80, visibility: menuPosition ? 'visible' : 'hidden' }} onKeyDown={moveMenuFocus}>
      {source.author ? <button type="button" role="menuitem" tabIndex={-1} className="launcher-menu-source is-author" disabled={sourceDisabled || !onOpenSource} aria-label={source.adapted ? t("打开原作者「{author}」的项目主页", { author: source.author }) : t("打开作者「{author}」的项目主页", { author: source.author })} onClick={() => { closeMenu(true); onOpenSource?.(); }}>
        <span className="source-avatar" aria-hidden="true">{launcherMonogram(source.author)}</span>
        <span className="launcher-menu-source-copy"><small>{source.adapted ? t("原作者") : t("作者")}</small><strong>{source.author}</strong></span>
        <ArrowUpRight size={15} aria-hidden="true" />
      </button> : <div className="launcher-menu-source" role="presentation">
        <span className="launcher-menu-source-copy"><strong>{source.isLocal && <span className="project-source-dot" aria-hidden="true" />}{sourceLabel}</strong>{sourceNote && <small title={sourceNote}>{sourceNote}</small>}</span>
      </div>}
      {statuses.length > 0 && <div className="launcher-menu-status" role="presentation">{statuses.map(value => t(value)).join(' · ')}</div>}
      {actions.map((action, index) => {
        const helpId = action.description ? `${menuId}-help-${index}` : undefined;
        return <Fragment key={action.accessibleLabel}>
          {index > 0 && actions[index - 1].group !== action.group && <div className="launcher-menu-separator" role="separator" />}
          <button role="menuitem" tabIndex={-1} type="button" className={`launcher-menu-item${action.danger ? ' danger' : ''}${action.primary ? ' primary' : ''}`} disabled={action.disabled} aria-label={action.accessibleLabel} aria-describedby={helpId} aria-haspopup={action.dialog ? 'dialog' : undefined} onClick={() => { closeMenu(true); action.run(); }}>
            {action.icon}
            <span className="launcher-menu-action-copy">{action.label}</span>
            {action.description && <small id={helpId}>{action.description}</small>}
          </button>
        </Fragment>;
      })}
    </div>, document.body)}
  </article>;
}

export function ProjectCard({ project, status, task, blocked, opening, deletingDisabled, detailsDisabled = false, running = false, hasIssue = false, onEnter, onDetails, onDelete, onOpenFolder, onOpenSource }: {
  project: ProjectInfo;
  /** A background problem reported for this app (shown in 需要处理), even while its files look ready. */
  hasIssue?: boolean;
  status?: MaintenanceStatus;
  task?: TaskRecord;
  blocked: boolean;
  opening: boolean;
  deletingDisabled: boolean;
  detailsDisabled?: boolean;
  running?: boolean;
  onEnter: () => void;
  onDetails: () => void;
  onDelete: () => void;
  onOpenFolder?: () => void;
  /** Opens the public page of the repository this app came from. */
  onOpenSource?: () => void;
}) {
  const { locale } = useLocale();
  const ai = useAiTools();
  project = localizedProject(project, locale);
  const source = projectSource(project);
  const state = status?.recoveryRequired ? 'recoveryRequired' : status?.mode === 'maintenance' ? 'maintenance' : project.state;
  const taskStatus = !task || task.final ? null : task.type === 'storageScan' ? t("正在统计空间") : t("任务进行中");
  const launcherState: LauncherState = opening ? { label: t("进入中…"), tone: 'busy' }
    // Counting storage runs quietly in the background; only real work (build, delete…) marks the tile busy.
    : taskStatus && task?.type !== 'storageScan' ? { label: taskStatus, tone: 'busy' }
    : project.webRuntime?.state === 'closing' ? { label: t("正在关闭"), tone: 'busy' }
    : project.webRuntime?.state === 'failed' ? { label: t("关闭或运行异常"), tone: 'error' }
    : state === 'error' || state === 'missing' ? { label: t(labels[state]), tone: 'error' }
    : hasIssue && state === 'ready' ? { label: t("需要检查"), tone: 'error' }
    : state !== 'ready' ? { label: t(labels[state]), tone: 'attention' }
    : running ? { label: t("运行中"), tone: 'running' } : { label: '', tone: 'idle' };
  const deleteAction = source.isLocal
    ? {
        label: t("移出小抽屉"),
        accessibleLabel: t("把「{name}」移出小抽屉", { name: project.name }),
        description: t("文件夹保留"),
        icon: <FolderMinus size={15} aria-hidden="true" />,
      }
    : source.ownership === 'platform'
      ? {
          label: t("删除应用"),
          accessibleLabel: t("删除应用「{p0}」", { p0: project.name }),
          danger: true,
          icon: <Trash2 size={15} aria-hidden="true" />,
        }
      : {
          label: t("核对清理范围"),
          accessibleLabel: t("核对「{name}」的清理范围", { name: project.name }),
          icon: <Info size={15} aria-hidden="true" />,
        };
  const entryDisabled = blocked || (!running && !['ready', 'needsConfiguration'].includes(project.state)) || project.webRuntime?.state === 'closing' || opening;
  const modifyLabel = t('告诉 {tool} 怎么改', { tool: ai.buttonTool });
  return <LauncherTile id={project.id} name={project.name} iconDataUrl={project.iconDataUrl} launcherState={launcherState}
    disabled={entryDisabled} opening={opening} onEnter={onEnter}
    title={project.state !== 'ready' ? t("请先在详情中检查状态或构建应用") : blocked ? t("请先处理应用维护或等待存放位置任务完成") : undefined}
    description={project.description} source={source} sourceDisabled={detailsDisabled} onOpenSource={onOpenSource}
    statuses={[state !== 'ready' ? t(labels[state]) : null, taskStatus, opening ? t("进入中…") : null].filter((value): value is string => Boolean(value))}
    actions={[
      { group: 0, primary: true, label: t("打开"), accessibleLabel: t("打开应用「{name}」", { name: project.name }), disabled: entryDisabled || detailsDisabled, icon: <Play size={15} aria-hidden="true" />, run: onEnter },
      // Without one-click handoff the details still offer the prompt to copy.
      ...(source.ownership ? [{ group: 0, label: modifyLabel, accessibleLabel: `${modifyLabel} · ${project.name}`, disabled: detailsDisabled || ai.busy, icon: <MessageCircle size={15} aria-hidden="true" />, run: () => { if (ai.enabled) void ai.handoff({ appId: project.id, appName: project.name }); else onDetails(); } }] : []),
      ...(source.ownership && onOpenFolder ? [{ group: 1, label: t("打开应用文件夹"), accessibleLabel: t("打开「{name}」的应用文件夹", { name: project.name }), disabled: detailsDisabled || project.state === 'missing', icon: <FolderOpen size={15} aria-hidden="true" />, run: onOpenFolder }] : []),
      { group: 1, dialog: true, label: t("查看详情"), accessibleLabel: t("查看应用「{p0}」的详情", { p0: String(project.name) }), disabled: detailsDisabled, icon: <Info size={15} aria-hidden="true" />, run: onDetails },
      { group: 2, dialog: true, ...deleteAction, disabled: deletingDisabled, run: onDelete },
    ]} />;
}
