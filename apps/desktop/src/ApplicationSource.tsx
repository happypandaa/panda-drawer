import { ArrowUpRight, FolderOpen } from 'lucide-react';
import { t } from './i18n';
import { launcherMonogram } from './ProjectCard';
import type { ProjectSource } from './project-source';

/** Who made this app, or whose folder it is: the first thing under the name. */
export function ApplicationSource({ source, onOpenSource, onOpenFolder }: {
  source: ProjectSource;
  onOpenSource: () => void;
  onOpenFolder?: () => void;
}) {
  if (source.author) {
    const label = source.adapted ? t("原作者") : t("作者");
    return <section className="application-source is-author" aria-label={label}>
      <span className="source-avatar" aria-hidden="true">{launcherMonogram(source.author)}</span>
      <div className="application-source-copy">
        <small>{label}</small>
        <strong title={source.author}>{source.author}</strong>
        <small title={source.repository}>{source.host} · {source.repository}</small>
      </div>
      <button type="button" className="refresh-button" onClick={onOpenSource}>{source.adapted ? t("原项目主页") : t("作者的项目主页")}<ArrowUpRight size={15} aria-hidden="true" /></button>
    </section>;
  }
  const [title, note] = source.kind === 'local' ? [t("你的本机文件夹"), source.path]
    : source.kind === 'created' ? [t("你新建的应用"), t("文件夹由小抽屉保管")]
    : source.kind === 'downloaded' ? [t("下载的应用"), source.url]
    : [t("来源待核对"), undefined];
  return <section className="application-source" aria-label={title}>
    <span className="application-source-icon" aria-hidden="true"><FolderOpen size={20} /></span>
    <div className="application-source-copy">
      <strong>{source.isLocal && <span className="project-source-dot" aria-hidden="true" />}{title}</strong>
      {note && <small title={note}>{note}</small>}
    </div>
    {source.kind === 'local' && onOpenFolder && <button type="button" className="refresh-button" onClick={onOpenFolder}>{t("打开文件夹")}</button>}
  </section>;
}
