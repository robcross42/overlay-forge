import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";

type LogStatus = {
  path: string | null;
  error: string | null;
  max_bytes_per_file: number;
  retained_files: number;
};

export function DiagnosticsSettings() {
  const [status, setStatus] = useState<LogStatus>();
  const [error, setError] = useState("");
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void invoke<LogStatus>("diagnostics_status")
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
  const open = async () => {
    setError("");
    try {
      await invoke("diagnostics_open_folder");
      setStatus(await invoke<LogStatus>("diagnostics_status"));
    } catch (e) {
      setError(String(e));
    }
  };
  return (
    <section className="panel form">
      <h2>Diagnostic logs</h2>
      <p>
        Local plain-text request/response logs use {">>"} for outbound and{" "}
        {"<<"} for inbound data, with request IDs and timings.
      </p>
      <p>
        Relevant payload fields are sampled. Passwords, cookies, tokens,
        authentication bodies, and full page HTML are excluded.
      </p>
      {status?.path && (
        <p>
          <code>{status.path}</code>
        </p>
      )}
      {status && (
        <p>
          Up to {status.retained_files} files,{" "}
          {status.max_bytes_per_file / (1024 * 1024)} MiB each. Older logs
          rotate automatically.
        </p>
      )}
      <button disabled={!isTauri()} onClick={() => void open()}>
        Open log folder
      </button>
      {(error || status?.error) && (
        <p className="error" role="alert">
          {error || status?.error}
        </p>
      )}
    </section>
  );
}
