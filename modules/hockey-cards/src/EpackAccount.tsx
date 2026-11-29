import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";

type Status = {
  authenticated: boolean;
  verified_at: number | null;
  saved_credentials: boolean;
};
export function EpackAccount() {
  const [status, setStatus] = useState<Status>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [saveCredentials, setSaveCredentials] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void invoke<Status>("epack_auth_status")
      .then((s) => {
        if (active) {
          setStatus(s);
          setSaveCredentials(!!s.saved_credentials);
        }
      })
      .catch(() => {
        if (active) setError("Could not read account status.");
      });
    return () => {
      active = false;
    };
  }, []);
  const run = async (command: string, args?: Record<string, unknown>) => {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const result = args
        ? await invoke<Status>(command, args)
        : await invoke<Status>(command);
      setStatus(result);
      if (
        command === "epack_forget_credentials" ||
        command === "epack_delete_pii"
      )
        setSaveCredentials(false);
      if (command === "epack_delete_pii")
        setNotice(
          "Account login data deleted and session cleared. Older backups may still contain encrypted credentials.",
        );
    } catch {
      // Never echo arbitrary bridge errors that could contain submitted form data.
      setError(
        command === "epack_login" || command === "epack_login_saved"
          ? "Sign-in failed. Check your email/password, complete any requested two-factor prompt, or re-enter saved credentials."
          : "Account action failed. Try again when sign-in and collection activity have finished.",
      );
      try {
        setStatus(await invoke<Status>("epack_auth_status"));
      } catch {
        setStatus(undefined);
      }
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="panel">
      <h3>e-Pack account session</h3>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const submittedPassword = password;
          setPassword("");
          void run("epack_login", {
            email,
            password: submittedPassword,
            saveCredentials,
          });
        }}
      >
        <label>
          Email / username
          <input
            type="email"
            autoComplete="username"
            maxLength={1024}
            required
            value={email}
            disabled={busy || !isTauri()}
            onChange={(e) => setEmail(e.target.value)}
          />
        </label>
        <small>Use the email address for your e-Pack account.</small>
        <label>
          Password
          <input
            type="password"
            autoComplete="off"
            maxLength={2048}
            required
            value={password}
            disabled={busy || !isTauri()}
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        <label>
          <input
            type="checkbox"
            checked={saveCredentials}
            disabled={busy || !status || !isTauri()}
            onChange={(e) => {
              if (!e.target.checked && status?.saved_credentials)
                void run("epack_forget_credentials");
              else setSaveCredentials(e.target.checked);
            }}
          />{" "}
          Store credentials encrypted in the database
        </label>
        <small>
          Saved only after successful sign-in, protected by your Windows
          account. Two-factor codes are never saved.
        </small>
        <div className="actions">
          <button
            type="submit"
            disabled={busy || !email || !password || !isTauri()}
          >
            Sign in to e-Pack
          </button>
          {status?.saved_credentials && (
            <button
              type="button"
              disabled={busy || !isTauri()}
              onClick={() => {
                setPassword("");
                void run("epack_login_saved");
              }}
            >
              Sign in with saved credentials
            </button>
          )}
        </div>
      </form>
      <p>
        {status
          ? status.authenticated
            ? "Session authenticated at last verification."
            : "Signed out of this app."
          : "Session status unavailable."}
        {status?.verified_at
          ? ` Last verified: ${new Date(status.verified_at * 1000).toLocaleString()}.`
          : ""}
      </p>
      <div className="actions">
        <button
          disabled={busy || !status?.authenticated || !isTauri()}
          onClick={() => void run("epack_verify_session")}
        >
          Verify session
        </button>
        <button
          disabled={busy || !status?.authenticated || !isTauri()}
          onClick={() => void run("epack_logout")}
        >
          Clear app session
        </button>
        <button
          disabled={busy || !isTauri()}
          onClick={() => {
            setEmail("");
            setPassword("");
            void run("epack_delete_pii");
          }}
        >
          Delete PII
        </button>
      </div>
      <small>
        Delete PII removes account login data and signs out. Collection records
        are kept. Older backups may still contain encrypted credentials.
      </small>
      {busy && (
        <p role="status">
          Working on your account. Complete the Windows two-factor prompt if one
          appears.
        </p>
      )}
      {notice && <p role="status">{notice}</p>}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      <small>Use e-Pack collection to sync your owned cards.</small>
    </section>
  );
}
