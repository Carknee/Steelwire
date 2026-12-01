import type { ReactElement, SVGProps } from "react";

/** One consistent family: 24px grid, 1.6px round-cap line icons. No external icon dependency. */
const P: Record<string, ReactElement> = {
  news: <><path d="M4 5.5A1.5 1.5 0 0 1 5.5 4h10A1.5 1.5 0 0 1 17 5.5V20H6a2 2 0 0 1-2-2z" /><path d="M17 9h2.5A1.5 1.5 0 0 1 21 10.5V18a2 2 0 0 1-2 2" /><path d="M7.5 8.5h6M7.5 12h6M7.5 15.5h3.5" /></>,
  search: <><circle cx="10.8" cy="10.8" r="6.3" /><path d="m15.6 15.6 4.9 4.9" /></>,
  filter: <path d="M4 5.5h16l-6.2 7.3v5.4l-3.6 1.8v-7.2L4 5.5Z" />,
  settings: <><path d="M4 7h9M17.5 7H20M4 17h2.5M11 17h9" /><circle cx="15.2" cy="7" r="2.2" /><circle cx="8.8" cy="17" r="2.2" /></>,
  bookmark: <path d="M7 4h10a1 1 0 0 1 1 1v15l-6-4-6 4V5a1 1 0 0 1 1-1z" />,
  check: <path d="m5 12.6 4.4 4.4L19 7.4" />,
  "check-circle": <><circle cx="12" cy="12" r="8.5" /><path d="m8.2 12.4 2.8 2.8 4.9-5.4" /></>,
  "x-circle": <><circle cx="12" cy="12" r="8.5" /><path d="m9 9 6 6M15 9l-6 6" /></>,
  alert: <><path d="M12 4 3.5 19h17z" /><path d="M12 10v4.3M12 16.8v.2" /></>,
  info: <><circle cx="12" cy="12" r="8.5" /><path d="M12 11v5M12 8v.2" /></>,
  close: <path d="m6 6 12 12M18 6 6 18" />,
  arrowright: <path d="M5 12h13M13 6.5 18.5 12 13 17.5" />,
  globe: <><circle cx="12" cy="12" r="8.5" /><path d="M3.5 12h17M12 3.5c2.6 2.3 4 5.2 4 8.5s-1.4 6.2-4 8.5c-2.6-2.3-4-5.2-4-8.5s1.4-6.2 4-8.5z" /></>,
  bug: <><path d="M12 3.5 5 6.2v5.4c0 4.3 2.8 7.5 7 8.9 4.2-1.4 7-4.6 7-8.9V6.2z" /><path d="M12 9v4.2M12 16v.1" /></>,
  refresh: <><path d="M20 12a8 8 0 1 1-2.5-5.8" /><path d="M20 4.5V9h-4.5" /></>,
  qr: <><rect x="4" y="4" width="6.5" height="6.5" rx="1" /><rect x="13.5" y="4" width="6.5" height="6.5" rx="1" /><rect x="4" y="13.5" width="6.5" height="6.5" rx="1" /><path d="M13.5 13.5h2.5v2.5M20 13.5v.01M18 18h2v2M13.5 20h2.5" /></>,
  download: <><path d="M12 4v11M7 10.5l5 5 5-5" /><path d="M5 19.5h14" /></>,
  external: <><path d="M14 4h6v6M20 4l-9 9" /><path d="M18 14v4.5a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 18.5v-10A1.5 1.5 0 0 1 6.5 7H10" /></>,
  chevron: <path d="m6 9 6 6 6-6" />,
  copy: <><rect x="8.5" y="8.5" width="11" height="11" rx="2" /><path d="M15.5 8.5V6a1.5 1.5 0 0 0-1.5-1.5H6A1.5 1.5 0 0 0 4.5 6v8A1.5 1.5 0 0 0 6 15.5h2.5" /></>,
  sparkle: <><path d="M12 3.5 13.9 9l5.6 1.9-5.6 1.9L12 18.3l-1.9-5.5L4.5 11 10.1 9z" /><path d="M19 3.5v3M17.5 5h3" /></>,
  shield: <><path d="M12 3.5 5 6.2v5.4c0 4.3 2.8 7.5 7 8.9 4.2-1.4 7-4.6 7-8.9V6.2z" /><path d="m9 12.2 2.2 2.2 3.9-4.3" /></>,
  bolt: <path d="M13.2 3.5 5.5 13.5h5.3L10 20.5l8-10.3h-5.4z" />,
  cpu: <><rect x="7" y="7" width="10" height="10" rx="2" /><rect x="10" y="10" width="4" height="4" rx=".8" /><path d="M10 3.5v3.5M14 3.5v3.5M10 17v3.5M14 17v3.5M3.5 10H7M3.5 14H7M17 10h3.5M17 14h3.5" /></>,
  db: <><ellipse cx="12" cy="6.5" rx="6.5" ry="2.6" /><path d="M5.5 6.5v11c0 1.4 2.9 2.6 6.5 2.6s6.5-1.2 6.5-2.6v-11" /><path d="M5.5 12c0 1.4 2.9 2.6 6.5 2.6s6.5-1.2 6.5-2.6" /></>,
  ellipsis: <><circle cx="5.5" cy="12" r="1.2" fill="currentColor" /><circle cx="12" cy="12" r="1.2" fill="currentColor" /><circle cx="18.5" cy="12" r="1.2" fill="currentColor" /></>,
  link: <><path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1" /><path d="M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.7l1-1" /></>,
  clock: <><circle cx="12" cy="12" r="8.5" /><path d="M12 7.5V12l3 2" /></>,
  min: <path d="M5.5 12h13" />,
  max: <rect x="6" y="6" width="12" height="12" rx="1.2" />,
  restore: <><rect x="5.5" y="9" width="9.5" height="9.5" rx="1.2" /><path d="M9 9V6.2A1.2 1.2 0 0 1 10.2 5h8.6A1.2 1.2 0 0 1 20 6.2v8.6a1.2 1.2 0 0 1-1.2 1.2H15" /></>,
  enter: <path d="M19 6v6a2 2 0 0 1-2 2H6m3.5-3.5L6 14l3.5 3.5" />,
  unread: <circle cx="12" cy="12" r="4.5" fill="currentColor" stroke="none" />,
  read: <circle cx="12" cy="12" r="4.5" />,
};

export type IconName = keyof typeof P;

export function Icon({ name, filled, size, ...rest }: { name: IconName; filled?: boolean; size?: number } & Omit<SVGProps<SVGSVGElement>, "name">) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill={filled ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false" {...rest}>
      {P[name]}
    </svg>
  );
}
