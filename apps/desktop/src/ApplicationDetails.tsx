import type { ReactNode } from 'react';

/** Shared content order for web and Node application details. */
export function ApplicationDetails({ source, actions, handoff, notices, information, more, deleteAction }: {
  source?: ReactNode; actions?: ReactNode; handoff?: ReactNode; notices?: ReactNode; information?: ReactNode;
  more?: ReactNode; deleteAction?: ReactNode;
}) {
  return <div className="application-details">
    {notices && <div className="application-detail-notices">{notices}</div>}
    {source}
    {(actions || deleteAction) && <div className="detail-actions detail-action-row application-primary-actions">{actions}{deleteAction}</div>}
    {handoff}
    <div className="application-detail-card">
      {information && <dl className="application-detail-information">{information}</dl>}
      {more}
    </div>
  </div>;
}

export function ApplicationDetailRow({ label, children, action }: { label: string; children: ReactNode; action?: ReactNode }) {
  return <div className="application-detail-row"><dt>{label}</dt><dd>{children}</dd>{action && <div className="application-detail-row-action">{action}</div>}</div>;
}
