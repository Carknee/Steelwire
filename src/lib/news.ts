/** Menu entries for the News views. The News page applies the matching filter. */
export interface NewsView { id: string; label: string }
export const NEWS_VIEWS: NewsView[] = [
  { id: "all", label: "All Headlines" },
  { id: "unread", label: "Unread" },
  { id: "relevant", label: "Relevant to Me" },
  { id: "saved", label: "Saved" },
  { id: "highlight", label: "Exploitation Reported" },
];
export const CATEGORY_PREFIX = "cat:";
