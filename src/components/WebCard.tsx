import { useEffect, useState } from "react";
import { api, errMsg } from "../api";
import type { WebStatus } from "../types";
import { Notice, ConfirmButton } from "./common";
import { Toggle } from "../ui/controls";
import { Icon } from "../ui/icons";
import { useToast } from "../ui/toast";

/**
 * Settings card for the local web interface: the same app in a browser tab on this computer. Off by default; the
 * link carries a secret, so it is only ever shown inside this window.
 */
/** The official Tailscale package in Windows Package Manager (winget ships with Windows 10 and 11). */
const INSTALL_CMD = "winget install --id Tailscale.Tailscale -e";

/** The remote link as a QR code: point a phone's camera at it to open the link, then add it to the Home Screen. */
function LinkQr({ link }: { link: string }) {
  const [qr, setQr] = useState<{ size: number; path: string } | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    api.webQr(link).then(
      ({ size, dark }) => {
        // one path of 1x1 squares, drawn dark on white with a 4-module quiet zone, as cameras expect
        let path = "";
        dark.forEach((d, i) => { if (d) path += `M${(i % size) + 4} ${Math.floor(i / size) + 4}h1v1h-1z`; });
        if (live) setQr({ size, path });
      },
      (e) => live && setErr(errMsg(e)),
    );
    return () => { live = false; };
  }, [link]);
  if (err) return <Notice kind="error">{err}</Notice>;
  if (!qr) return null;
  const n = qr.size + 8;
  return (
    <div className="link-qr">
      <svg viewBox={`0 0 ${n} ${n}`} width={200} height={200} shapeRendering="crispEdges" role="img" aria-label="QR code for the remote link">
        <rect width={n} height={n} fill="#fff" />
        <path d={qr.path} fill="#000" />
      </svg>
      <ol className="muted small">
        <li>Point your phone's camera at the code and tap the link that appears.</li>
        <li>Add it to your Home Screen: on an iPhone, tap Share, then <b>Add to Home Screen</b>; on Android, open the menu and choose <b>Add to Home screen</b>.</li>
        <li className="faint">The code contains the secret. Hide it when you're done, and don't share screenshots of it.</li>
      </ol>
    </div>
  );
}

export function WebCard() {
  const toast = useToast();
  const [st, setSt] = useState<WebStatus | null>(null);
  const [port, setPort] = useState("47321");
  const [hostsText, setHostsText] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    void api.webStatus().then((s) => { setSt(s); setPort(String(s.port)); setHostsText(s.hosts.join(", ")); }, (e) => setErr(errMsg(e)));
  }, []);

  const apply = async (enabled: boolean, newPort?: number) => {
    setBusy(true);
    setErr(null);
    try {
      const s = await api.webSet(enabled, newPort);
      setSt(s);
      setPort(String(s.port));
      toast.ok(enabled ? "Web interface is on" : "Web interface is off", enabled ? `Listening on 127.0.0.1:${s.port} (this computer only).` : "Nothing is listening any more.");
    } catch (e) {
      setErr(errMsg(e));
    } finally {
      setBusy(false);
    }
  };

  const saveHosts = async () => {
    setBusy(true);
    setErr(null);
    try {
      const s = await api.webSetHosts(hostsText);
      setSt(s);
      setHostsText(s.hosts.join(", "));
      toast.ok(s.hosts.length ? "Private-network name saved" : "Remote names cleared", s.hosts.length ? "Steelwire will answer to it once your private network forwards to this PC." : "Only this computer can reach Steelwire.");
    } catch (e) {
      setErr(errMsg(e));
    } finally {
      setBusy(false);
    }
  };
  const copyText = async (text: string, what: string) => {
    try {
      await navigator.clipboard.writeText(text);
      toast.ok(`${what} copied`, what === "Link" ? "It contains a secret. Keep it private." : "Paste it into a terminal on this PC.");
    } catch {
      toast.warn("Could not copy", "Select the text and press Ctrl+C instead.");
    }
  };
  const serveCmd = `tailscale serve --bg ${st?.port ?? port}`;
  const portNum = Number(port);
  const portValid = Number.isInteger(portNum) && portNum >= 1024 && portNum <= 65535;
  const copy = async () => {
    if (!st?.url) return;
    try {
      await navigator.clipboard.writeText(st.url);
      toast.ok("Link copied", "It contains a secret. Anyone with it can use Steelwire on this computer, so keep it private.");
    } catch {
      toast.warn("Could not copy", "Use “Open in browser” instead.");
    }
  };

  const hasName = (st?.hosts.length ?? 0) > 0;
  // hidden until asked for (it carries the secret), and gone again once the link changes
  const [qrFor, setQrFor] = useState<string | null>(null);
  return (
    <div className="stack">
      <div className="row">
        <Toggle checked={!!st?.running} onChange={(v) => void apply(v, portValid ? portNum : undefined)} label="Serve Steelwire to my browser" disabled={busy || !st} />
        <span>{st?.running ? `On, port ${st.port}` : "Off"} <span className="faint small">· only this PC can reach it</span></span>
      </div>
      <div className="row wrap">
        <label className="field" style={{ maxWidth: 160 }}>
          <span>Port</span>
          <input type="text" inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, "").slice(0, 5))} aria-invalid={!portValid} aria-describedby="web-port-help" />
        </label>
        <button className="btn" disabled={busy || !portValid || !st || portNum === st.port} onClick={() => void apply(!!st?.running, portNum)}>Apply Port</button>
        {!portValid && <span id="web-port-help" className="faint small">Use a number from 1024 to 65535.</span>}
      </div>
      {err && <Notice kind="error" onClose={() => setErr(null)}>{err}</Notice>}
      {st?.running && st.url && (
        <div className="row wrap">
          <button className="btn primary" onClick={() => void api.openExternal(st.url!)}><Icon name="external" size={15} /> Open in Browser</button>
          <button className="btn" onClick={() => void copy()}><Icon name="copy" size={15} /> Copy Link</button>
          <ConfirmButton
            label="New Secret Link"
            confirmLabel="Replace the Secret"
            className="btn ghost sm"
            dialog={{ title: "Make a New Secret Link?", body: "Every browser that is signed in right now, and every bookmarked link, stops working. You will need to open the new link once in each browser." }}
            onConfirm={() => void api.webNewToken().then(setSt, (e) => setErr(errMsg(e)))}
          />
        </div>
      )}
      <div className="stack remote-box">
        <h3>From Your Phone or Laptop</h3>
        <p className="faint small">Through Tailscale, free and private to your own devices. Remote sessions are read-only.</p>
        <details className="setup-steps" open={!hasName}>
          <summary>Setup Steps</summary>
          <ol className="muted small">
            <li>
              Install Tailscale here and on your device, signed in to the same account:{" "}
              <button className="link" onClick={() => void api.openExternal("https://tailscale.com/download/windows")}>download</button>, or run <code>{INSTALL_CMD}</code>{" "}
              <button className="link" onClick={() => void copyText(INSTALL_CMD, "Command")}>Copy</button>
            </li>
            <li>In the Tailscale admin console, under DNS, turn on <b>MagicDNS</b> and <b>HTTPS Certificates</b>.</li>
            <li>
              In a new terminal, run <code>{serveCmd}</code> <button className="link" onClick={() => void copyText(serveCmd, "Command")}>Copy</button>
            </li>
            <li>Enter this PC's name below: the full name on the admin console's Machines page, ending in <code>.ts.net</code>.</li>
          </ol>
        </details>
        <div className="row wrap">
          <label className="field" style={{ minWidth: 0, flex: "1 1 260px" }}>
            <span>This PC's Tailscale Name</span>
            <input type="text" value={hostsText} onChange={(e) => setHostsText(e.target.value)} placeholder="my-pc.tailnet-name.ts.net" spellCheck={false} autoComplete="off" aria-label="This PC's Tailscale name" />
          </label>
          <button className="btn" disabled={busy || !st || hostsText.trim() === (st?.hosts ?? []).join(", ")} onClick={() => void saveHosts()}>Save Name</button>
        </div>
        {st?.running && st.remote_urls.map((u) => (
          <div key={u} className="stack" style={{ gap: 10 }}>
            <div className="row wrap">
              <button className="btn" onClick={() => void copyText(u, "Link")}><Icon name="copy" size={15} /> Copy Remote Link</button>
              <button className="btn" aria-expanded={qrFor === u} onClick={() => setQrFor(qrFor === u ? null : u)}><Icon name="qr" size={15} /> {qrFor === u ? "Hide QR Code" : "Show QR Code"}</button>
              <span className="faint small">Open it once on your device and it stays signed in.</span>
            </div>
            {qrFor === u && <LinkQr link={u} />}
          </div>
        ))}
        {!st?.running && hasName && <p className="faint small">Turn on the web interface above to get the remote link.</p>}
      </div>
      <p className="faint small">Works while this PC is on and Steelwire is open. Lost a device? Make a new secret link.</p>
    </div>
  );
}
