import { useEffect, useState } from 'react';

import { Notice } from './Notice';

const SLOW_AFTER_MS = 5000;

export function Loading({ title }: { title: string }) {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setSlow(true);
    }, SLOW_AFTER_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, []);
  return (
    <Notice title={title}>
      {slow ? 'The server may be waking up. This can take about a minute.' : undefined}
    </Notice>
  );
}
