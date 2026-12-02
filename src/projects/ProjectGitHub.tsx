import { useState, type FormEvent } from "react";
import type { GitHubFetchError, Project, ProjectsTransport } from "./client";

const fetchErrors: Record<GitHubFetchError, string> = {
  missingCredential: "A GitHub credential has not been configured on the server.",
  invalidCredential: "GitHub rejected the server credential. It may have expired or been revoked.",
  inaccessible: "GitHub could not find or grant access to this repository. Check the link and token's repository permissions.",
  rateLimited: "GitHub's rate limit was reached. Try refreshing later.",
  unavailable: "GitHub is temporarily unavailable. Try refreshing later.",
};

export function ProjectGitHub({ project, client, onChanged }: {
  project: Project; client: NonNullable<ProjectsTransport["github"]>; onChanged: () => void;
}) {
  const [repository, setRepository] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const link = project.github;
  const snapshot = link?.snapshot;
  const repositoryUrl = link ? `https://github.com/${link.repository}` : "";

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await action();
      onChanged();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    void run(() => client.link(project.id, repository));
  }

  return <section className="project-github" aria-label="GitHub">
    <h3>GitHub</h3>
    {link ? <>
      <a href={repositoryUrl} target="_blank" rel="noreferrer">{link.repository}</a>
      {snapshot ? <dl>
        <dt>Default branch</dt><dd>{snapshot.defaultBranch}</dd>
        <dt>Latest commit</dt><dd>{snapshot.latestCommit
          ? <><code>{snapshot.latestCommit.sha.slice(0, 7)}</code> {snapshot.latestCommit.subject}</>
          : "No commits"}</dd>
        <dt>Open pull requests</dt><dd>{snapshot.openPullRequests}</dd>
        <dt>Last fetched</dt><dd>{new Date(snapshot.fetchedAt * 1000).toLocaleString()}{link.error && " · Stale"}</dd>
      </dl> : <p className="muted">No status fetched yet.</p>}
      {link.error && <p className="error" role="status">{fetchErrors[link.error]}</p>}
      <div className="actions">
        <button disabled={busy} onClick={() => void run(() => client.refresh(project.id))}>{busy ? "Working…" : "Refresh GitHub"}</button>
        <button disabled={busy} onClick={() => void run(() => client.unlink(project.id))}>Unlink GitHub</button>
      </div>
    </> : <form onSubmit={submit}>
      <label>GitHub repository<input required maxLength={170} placeholder="owner/repo or GitHub URL"
        value={repository} disabled={busy} onChange={event => setRepository(event.target.value)} /></label>
      <button disabled={busy} type="submit">Link GitHub</button>
    </form>}
    {error && <p className="error" role="alert">{error}</p>}
  </section>;
}
