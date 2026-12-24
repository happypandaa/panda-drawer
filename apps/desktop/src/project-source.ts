import { gitRepositoryAddress } from './git-repository';
import type { ProjectInfo } from './types';

type SourceProject = Pick<ProjectInfo, 'ownership' | 'documentEpoch' | 'gitSource' | 'projectRoot'>;

export interface ProjectSource {
  ownership: ProjectInfo['ownership'] | null;
  isLocal: boolean;
  kind: 'downloaded' | 'created' | 'local' | 'unknown';
  /** Repository account shown as the author of a downloaded or adapted app. */
  author?: string;
  /** An AI turned this open-source repository into an app, so `author` is the original author. */
  adapted?: boolean;
  host?: 'GitHub' | 'Gitee';
  repository?: string;
  url?: string;
  path?: string;
}

/** The same author's account on the domestic mirror, so both download routes credit one name. */
const mirroredAccounts: Record<string, string> = { mycolorfuldays: 'happypandaa' };

function repositorySource(gitSource: ProjectInfo['gitSource']): Pick<ProjectSource, 'author' | 'adapted' | 'host' | 'repository' | 'url'> {
  const url = typeof gitSource?.url === 'string' ? gitSource.url : undefined;
  const address = url ? gitRepositoryAddress(url) : null;
  if (!address) return { url };
  const host = address.provider === 'GitHub' ? 'GitHub' : 'Gitee';
  const repository = new URL(address.url).pathname.slice(1).replace(/\.git$/, '');
  const account = repository.split('/')[0];
  return { host, repository, author: host === 'Gitee' ? mirroredAccounts[account.toLowerCase()] ?? account : account, ...(gitSource?.adapted ? { adapted: true } : {}) };
}

export function projectSource(project: SourceProject): ProjectSource {
  const { ownership, documentEpoch, gitSource, projectRoot } = project;
  // An unreadable registration has a placeholder user owner and no document epoch.
  if (!documentEpoch || (ownership !== 'user' && ownership !== 'platform')) {
    return { ownership: null, isLocal: false, kind: 'unknown' };
  }
  const repository = gitSource ? repositorySource(gitSource) : {};
  if (ownership === 'user') {
    return { ownership, isLocal: true, kind: gitSource ? 'downloaded' : 'local', path: projectRoot, ...repository };
  }
  return { ownership, isLocal: false, kind: gitSource ? 'downloaded' : 'created', ...repository };
}
