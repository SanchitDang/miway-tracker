import type { ReactNode } from 'react';

interface Props {
  title: string;
  children?: ReactNode;
  onRetry?: () => void;
}

/** One look for every loading, empty and error message. */
export function Notice({ title, children, onRetry }: Props) {
  return (
    <div className="notice">
      <p className="notice-title">{title}</p>
      {children !== undefined && <p>{children}</p>}
      {onRetry && (
        <button type="button" className="button" onClick={onRetry}>
          Try again
        </button>
      )}
    </div>
  );
}
