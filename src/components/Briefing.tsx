import { useEffect, useState } from "react";
import { api } from "../api";
import { useApp } from "../context";
import { useLoad } from "../lib/hooks";
import { timeAgo } from "../lib/format";
import { readBriefingOpen, writeBriefingOpen } from "../lib/prefs";
import { listen } from "../transport";
import { Icon } from "../ui/icons";
import type { BriefingView } from "../types";

/**
 * Today's Briefing: the last day's headlines grouped into the stories that matter, one line each, made in the
 * background by local AI after a refresh. Each line opens to the articles it came from. The title bar says when a
 * briefing is being gathered and when the last check found nothing new. Shows nothing while local AI is off or
 * unavailable and no briefing exists; collapses to its title bar, remembered per browser.
 */
export function BriefingCard() {
  const app = useApp();
  const v = useLoad(() => api.newsBriefing(), [app.dataVersion]);
  const reload = v.reload;
  // the backend says when gathering starts and how it ended; only this card needs to look again
  useEffect(() => {
    const sub = listen("briefing-status", () => reload());
    // look once more when listening starts: at launch the first run can change the status before the listener is ready
    void sub.then(() => reload()).catch(() => {});
    return () => void sub.then((f) => f()).catch(() => {});
  }, [reload]);
  return v.data ? <BriefingPanel view={v.data} /> : null;
}

/** A slim card that says background work is under way, in the briefing's style: "Fetching New Articles" and the like. */
export function WorkingCard({ title, state }: { title: string; state: string }) {
  return (
    <section className="card briefing closed" aria-label={title}>
      <div className="briefing-head">
        <Icon name="sparkle" size={15} />
        <span className="briefing-title">{title}</span>
        <span className="briefing-status" role="status">
          <span className="spinner" aria-hidden="true" />
          <span className="briefing-state">{state}</span>
        </span>
      </div>
    </section>
  );
}

export function BriefingPanel({ view }: { view: BriefingView }) {
  const [open, setOpen] = useState(readBriefingOpen);
  const [story, setStory] = useState<number | null>(null);
  const { briefing: data, gathering } = view;
  // "nothing new" only once it's newer than the briefing it would have replaced
  const nothingNew = !gathering && view.nothing_new_at !== null && (!data || view.nothing_new_at > data.created_at);
  if (!data && !gathering && !(view.active && nothingNew)) return null;

  const status = gathering ? (
    <span className="briefing-status" role="status">
      <span className="spinner" aria-hidden="true" />
      <span className="briefing-state">Gathering Brief</span>
    </span>
  ) : nothingNew ? (
    <span className="briefing-status" role="status" title={data ? `Last briefing ${timeAgo(data.created_at)}. Nothing new to brief since then.` : "Not enough news from the last day to brief yet."}>
      <span className="briefing-state">No New Stories</span>
      <span className="briefing-when"> · Checked {timeAgo(view.nothing_new_at)}</span>
    </span>
  ) : data ? (
    <span className="briefing-status">
      <span className="briefing-when">Updated {timeAgo(data.created_at)}</span>
    </span>
  ) : null;

  // no briefing yet: just the title bar and what's happening
  if (!data) {
    return (
      <section className="card briefing closed" aria-label="Today's Briefing">
        <div className="briefing-head">
          <Icon name="sparkle" size={15} />
          <span className="briefing-title">Today's Briefing</span>
          {status}
        </div>
      </section>
    );
  }

  const toggle = () => {
    setOpen(!open);
    writeBriefingOpen(!open);
  };
  return (
    <section className={`card briefing ${open ? "" : "closed"}`} aria-label="Today's Briefing">
      <button className="briefing-head" onClick={toggle} aria-expanded={open}>
        <Icon name="sparkle" size={15} />
        <span className="briefing-title">Today's Briefing</span>
        <span className="chip ai sm" title={`Grouped from ${data.article_count} headlines by ${data.model} on this computer. AI can be wrong: the articles are the source.`}>AI</span>
        {!open && <span className="briefing-count">{data.stories.length} {data.stories.length === 1 ? "Story" : "Stories"}</span>}
        {status}
        <Icon name="chevron" size={14} className="briefing-caret" />
      </button>
      {open && (
        <ol className="briefing-list">
          {data.stories.map((s, i) => {
            const sources = [...new Set(s.articles.map((a) => a.source_name))];
            const expanded = story === i;
            return (
              <li key={i} className={expanded ? "open" : ""}>
                <button className="briefing-story" onClick={() => setStory(expanded ? null : i)} aria-expanded={expanded}>
                  <span className="briefing-headline">{s.headline}</span>
                  <span className="briefing-sources">{sources.slice(0, 3).join(", ")}{sources.length > 3 ? ` +${sources.length - 3}` : ""}</span>
                </button>
                {expanded && (
                  <ul className="briefing-articles">
                    {s.articles.map((a) => (
                      <li key={a.id}>
                        <button className="link" onClick={() => void api.openExternal(a.url)}>{a.title}</button>
                        <span className="faint"> · {a.source_name}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}
