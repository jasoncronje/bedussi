import { useEffect, useState } from 'react';

/** The time, renewed every `ms` (TimelineView(.periodic)). */
export function useNow(ms = 20000): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), ms);
    return () => clearInterval(id);
  }, [ms]);
  return now;
}
