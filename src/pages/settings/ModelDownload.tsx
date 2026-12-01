import { useEffect, useSyncExternalStore } from "react";
import { api, errMsg } from "../../api";
import { Notice } from "../../components/common";
import { listen } from "../../transport";
import type { OllamaStatus } from "../../types";
import { Progress } from "../../ui/controls";
import { Icon } from "../../ui/icons";
import { useToast } from "../../ui/toast";

/** The models Steelwire offers to download (the backend allows only these: ollama::RECOMMENDED). */
export const RECOMMENDED = [
  { name: "qwen3:4b", size: "2.5 GB", note: "Faster" },
  { name: "qwen3:8b", size: "5.2 GB", note: "Better Answers" },
] as const;

const OLLAMA_INSTALL_CMD = "winget install Ollama.Ollama";

/** One `model-pull` event: progress while running, then either `done` or `error`. */
interface Pull {
  model: string;
  running: boolean;
  status?: string;
  completed?: number | null;
  total?: number | null;
  done?: boolean;
  error?: string;
}

// The download outlives the Settings page (it runs in the background), so its latest state is kept here, not in the page.
let current: Pull | null = null;
const subscribers = new Set<() => void>();
let listening: Promise<unknown> | null = null;
/** The finished download already announced (kept here too, so coming back to Settings doesn't announce it again). */
let announced: Pull | null = null;
function setPull(p: Pull | null) {
  current = p;
  subscribers.forEach((f) => f());
}
function subscribe(cb: () => void) {
  listening ??= listen<Pull>("model-pull", (e) => setPull(e.payload)).catch(() => (listening = null));
  subscribers.add(cb);
  return () => void subscribers.delete(cb);
}
const usePull = () => useSyncExternalStore(subscribe, () => current);

const gb = (n: number) => (n / 1e9).toFixed(1);

/** Copy a terminal command, with a toast either way. */
function useCopyCommand() {
  const toast = useToast();
  return (cmd: string) =>
    navigator.clipboard.writeText(cmd).then(
      () => toast.ok("Command copied", "Paste it into a terminal on this PC."),
      () => toast.warn("Could not copy", "Select the text and press Ctrl+C instead."),
    );
}

/**
 * Settings › Local AI: getting Ollama when it isn't running, and downloading a recommended model with one click when it
 * is (Ollama does the download; Steelwire only shows its progress). The matching terminal command is offered too.
 */
export function ModelDownload({ status, onFinished }: { status: OllamaStatus | null; onFinished: () => void }) {
  const toast = useToast();
  const copy = useCopyCommand();
  const pull = usePull();

  // the finish and errors are announced once, and the model list refreshed
  useEffect(() => {
    if (!pull || pull.running || announced === pull) return;
    announced = pull;
    if (pull.done) {
      toast.ok(`${pull.model} is ready`, "Steelwire's AI features can use it now.");
      onFinished();
    } else if (pull.error) {
      toast.error("Download failed", pull.error);
    }
  }, [pull, toast, onFinished]);

  if (!status) return null;

  if (!status.reachable) {
    return (
      <div className="stack remote-box">
        <h3>Get Ollama</h3>
        <p className="faint small" style={{ margin: 0 }}>
          Free, and runs AI models on this computer.{" "}
          <button className="link" onClick={() => void api.openExternal("https://ollama.com/download/windows")}>Download it</button>, or run{" "}
          <code>{OLLAMA_INSTALL_CMD}</code> <button className="link" onClick={() => void copy(OLLAMA_INSTALL_CMD)}>Copy</button>. Then start Ollama and press Check Again.
        </p>
      </div>
    );
  }

  const installed = new Set(status.models.map((m) => m.name));
  const missing = RECOMMENDED.filter((m) => !installed.has(m.name));
  const running = pull?.running ? pull : null;
  if (!missing.length && !running) return null;

  const start = async (model: string) => {
    setPull({ model, running: true, status: "Starting" });
    try {
      await api.ollamaPull(model);
    } catch (e) {
      setPull({ model, running: false, error: errMsg(e) });
    }
  };

  const total = running?.total ?? 0;
  const done = running?.completed ?? 0;
  const fraction = total > 0 ? Math.min(1, done / total) : 0;
  const pullCmd = `ollama pull ${running?.model ?? missing[0].name}`;
  return (
    <div className="stack remote-box">
      <h3>Download a Model</h3>
      <p className="faint small" style={{ margin: 0 }}>Ollama downloads it once; after that it works offline.</p>
      {running ? (
        <div className="stack" style={{ gap: 6 }} aria-live="polite">
          <span className="small">
            Downloading <b>{running.model}</b>
            <span className="faint">{total > 0 ? ` · ${gb(done)} of ${gb(total)} GB` : running.status ? ` · ${running.status}` : ""}</span>
          </span>
          <Progress value={total > 0 ? fraction : undefined} label={`Downloading ${running.model}`} />
        </div>
      ) : (
        <div className="row wrap">
          {missing.map((m) => (
            <button key={m.name} className="btn" onClick={() => void start(m.name)}>
              <Icon name="download" size={14} /> {m.name} <span className="faint">· {m.size} · {m.note}</span>
            </button>
          ))}
        </div>
      )}
      {pull?.error && !running && <Notice kind="error" onClose={() => setPull(null)}>{pull.error}</Notice>}
      <p className="faint small" style={{ margin: 0 }}>
        Or in a terminal: <code>{pullCmd}</code> <button className="link" onClick={() => void copy(pullCmd)}>Copy</button>
      </p>
    </div>
  );
}
