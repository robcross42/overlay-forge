import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { ComcSettings } from "./ComcAdditions";
import { DiagnosticsSettings } from "./DiagnosticsSettings";

type Status = {
  saved_credentials: boolean;
  environment_configured: boolean;
};

export function Settings() {
  const [status, setStatus] = useState<Status>();
  const [clientId, setClientId] = useState("");
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void invoke<Status>("market_status")
      .then((value) => {
        if (active) setStatus(value);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  const update = async (remove: boolean) => {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      if (remove) {
        await invoke("market_forget_credentials");
      } else {
        await invoke("market_save_credentials", {
          clientId: clientId.trim(),
          clientSecret: secret.trim(),
        });
      }
      setClientId("");
      setSecret("");
      setStatus(await invoke<Status>("market_status"));
      setNotice(
        remove
          ? "Saved keys removed."
          : "Keys saved. eBay access has not been verified.",
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <ComcSettings />
      <DiagnosticsSettings />
      <section className="panel form">
        <h2>eBay API</h2>
        <p>
          Use the App ID (Client ID) and Cert ID (Client Secret) from your
          Production keyset.
        </p>
        <p>
          Keys are stored in Windows Credential Manager for your Windows account
          on this computer. Saved keys are never displayed again.
        </p>
        {status && (
          <p>
            {status.saved_credentials
              ? "Saved production keys configured."
              : status.environment_configured
                ? "Using credentials supplied at launch."
                : "No eBay API credentials configured."}
          </p>
        )}
        {status?.saved_credentials && status.environment_configured && (
          <p>Saved keys take priority over credentials supplied at launch.</p>
        )}
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void update(false);
          }}
        >
          <label>
            Production Client ID
            <input
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
              autoComplete="off"
              spellCheck={false}
              maxLength={1024}
              required
              disabled={busy || !isTauri()}
            />
          </label>
          <label>
            Production Client Secret
            <input
              type="password"
              value={secret}
              onChange={(e) => setSecret(e.target.value)}
              autoComplete="new-password"
              spellCheck={false}
              maxLength={1024}
              required
              disabled={busy || !isTauri()}
            />
          </label>
          <div className="actions">
            <button
              type="submit"
              disabled={
                busy || !isTauri() || !clientId.trim() || !secret.trim()
              }
            >
              {busy
                ? "Updating…"
                : status?.saved_credentials
                  ? "Replace keys"
                  : "Save keys"}
            </button>
            <button
              type="button"
              disabled={busy || !isTauri()}
              onClick={() => void update(true)}
            >
              Remove saved keys
            </button>
          </div>
        </form>
        {status?.environment_configured && (
          <p>
            Removing saved keys does not remove credentials supplied at launch.
            Restart normally to stop using those.
          </p>
        )}
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        {notice && <p role="status">{notice}</p>}
        <p>
          Saving does not contact eBay. To fetch listings, open Collection →
          Refresh this card, selected cards, or all cards. eBay production
          access is required.
        </p>
      </section>
    </>
  );
}
