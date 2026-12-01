import { api } from "../api";
import { useLoad } from "../lib/hooks";
import { leadSentences } from "../lib/quickread";
import type { Article } from "../types";
import { Icon } from "../ui/icons";

/**
 * The important points of one article, inside the app, at once: the first sentences of the text the feed supplied.
 * The publisher's page is never fetched; "Read the Full Article" opens it in the browser.
 */
export function QuickRead({ a }: { a: Article }) {
  const text = useLoad(() => api.articleText(a.id), [a.id]);
  const lead = text.data ? leadSentences(text.data.text, 420) : "";
  return (
    <div className="qr">
      <div className="qr-lead">
        {text.loading && !text.data ? <span className="faint">Loading…</span> : lead || <span className="faint">The feed supplied only a headline for this story.</span>}
      </div>
      <div className="qr-foot">
        <button className="btn sm" onClick={() => void api.openExternal(a.url)}><Icon name="external" size={13} /> Read the Full Article</button>
        <span className="qr-note">The feed's own first sentences.</span>
      </div>
    </div>
  );
}
