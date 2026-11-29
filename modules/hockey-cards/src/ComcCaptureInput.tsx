import { useState } from "react";

export function ComcCaptureInput({
  label,
  importFile,
}: {
  label: string;
  importFile: (file: File) => Promise<string>;
}) {
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");

  async function load(file: File) {
    setPending(true);
    setMessage("");
    setError("");
    try {
      setMessage(await importFile(file));
    } catch (cause) {
      setError(
        cause instanceof Error
          ? cause.message
          : "The COMC capture could not be imported.",
      );
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <label>
        {label}{" "}
        <input
          type="file"
          accept=".har"
          disabled={pending}
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = "";
            if (file) void load(file);
          }}
        />
      </label>
      {pending && <p role="status">Importing capture…</p>}
      {message && <p role="status">{message}</p>}
      {error && <p role="alert">{error}</p>}
    </>
  );
}
