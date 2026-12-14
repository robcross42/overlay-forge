import { useEffect, useState } from "react";
import type { AdminTileStatus } from "./AdminHome";
import { errorMessage } from "../shared/errors";

export type GitHubProblem = "missingCredential" | "invalidCredential" | "inaccessible" | "rateLimited" | "unavailable";
export type GitHubReply<T> = ({ state: "connected" } & T) | { state: GitHubProblem };

export interface GitHubRepository {
  name: string;
  description: string | null;
  defaultBranch: string;
  private: boolean;
  archived: boolean;
}

export interface GitHubSnapshot {
  defaultBranch: string;
  latestCommit: { sha: string; subject: string } | null;
  openPullRequests: number;
  fetchedAt: number;
}

export type GitHubStatus = GitHubReply<{ login: string }>;
export type GitHubRepositoriesPage = GitHubReply<{ repositories: GitHubRepository[]; hasMore: boolean }>;
export type GitHubDetails = GitHubReply<{ snapshot: GitHubSnapshot }>;

export interface GitHubTransport {
  repositories: (page: number) => Promise<GitHubRepositoriesPage>;
  details: (repository: string) => Promise<GitHubDetails>;
  openRepository?: (url: string) => Promise<void>;
}

const problems: Record<GitHubProblem, string> = {
  missingCredential: "Configure OVERLAY_FORGE_GITHUB_TOKEN for the host, or select a Dashlane credential in the Windows desktop workspace.",
  invalidCredential: "GitHub rejected the token. Check its expiration and permissions.",
  inaccessible: "The token cannot read this resource. Check the repository owner and token access.",
  rateLimited: "GitHub is temporarily limiting requests. Try again later.",
  unavailable: "The GitHub API is unavailable. Try again.",
};

export function githubProblem(problem: GitHubProblem) {
  return problems[problem] ?? problems.unavailable;
}

export function githubTileStatus(snapshot?: GitHubStatus): AdminTileStatus {
  if (!snapshot) return { status: "Checking connection…", tone: "attention" };
  if (snapshot.state === "connected") return { status: "Connected", tone: "connected", detail: snapshot.login };
  return {
    status: snapshot.state === "missingCredential" ? "Not connected" : "Problem",
    tone: snapshot.state === "missingCredential" ? "attention" : "problem",
    detail: githubProblem(snapshot.state),
  };
}

export function GitHubRepositories({ transport }: { transport: GitHubTransport }) {
  const [page, setPage] = useState(1);
  const [revision, setRevision] = useState(0);
  const [catalog, setCatalog] = useState<GitHubRepositoriesPage>();
  const [selected, setSelected] = useState<string>();
  const [details, setDetails] = useState<GitHubDetails>();
  const [linkError, setLinkError] = useState("");
  const [credentialError, setCredentialError] = useState("");

  useEffect(() => {
    let current = true;
    setCatalog(undefined);
    setCredentialError("");
    setSelected(undefined);
    void transport.repositories(page).then(
      result => { if (current) setCatalog(result); },
      cause => { if (current) { setCatalog({ state: "unavailable" }); setCredentialError(errorMessage(cause, "GitHub is unavailable.")); } },
    );
    return () => { current = false; };
  }, [transport, page, revision]);

  useEffect(() => {
    if (!selected) return;
    let current = true;
    setDetails(undefined);
    setCredentialError("");
    void transport.details(selected).then(
      result => { if (current) setDetails(result); },
      cause => { if (current) { setDetails({ state: "unavailable" }); setCredentialError(errorMessage(cause, "GitHub is unavailable.")); } },
    );
    return () => { current = false; };
  }, [transport, selected]);

  async function openRepository(name: string) {
    try {
      setLinkError("");
      await transport.openRepository?.(`https://github.com/${name}`);
    } catch {
      setLinkError("Could not open the repository.");
    }
  }

  return <section className="panel" aria-label="GitHub repositories">
    <header className="row">
      <h1>GitHub repositories</h1>
      <button type="button" onClick={() => { setPage(1); setRevision(value => value + 1); }}>Refresh repositories</button>
    </header>
    {linkError && <p className="error" role="alert">{linkError}</p>}
    {credentialError && <p className="error" role="alert">{credentialError}</p>}
    {!catalog && <p role="status">Loading repositories…</p>}
    {catalog?.state === "missingCredential" && <p role="status">{githubProblem(catalog.state)}</p>}
    {!credentialError && catalog && catalog.state !== "connected" && catalog.state !== "missingCredential" &&
      <p className="error" role="alert">{githubProblem(catalog.state)}</p>}
    {catalog?.state === "connected" && <>
      {catalog.repositories.length === 0 && <p>No personal repositories are visible to this token on this page.</p>}
      {catalog.repositories.map(repo => <article className="account" key={repo.name}>
        <div className="row">
          {transport.openRepository
            ? <button type="button" onClick={() => void openRepository(repo.name)}>{repo.name}</button>
            : <a href={`https://github.com/${repo.name}`} target="_blank" rel="noreferrer">{repo.name}</a>}
          <button type="button" aria-pressed={selected === repo.name}
            onClick={() => { setDetails(undefined); setSelected(selected === repo.name ? undefined : repo.name); }}>Repository details</button>
        </div>
        <p>{repo.private ? "Private" : "Public"}{repo.archived ? " · Archived" : ""} · {repo.defaultBranch}</p>
        {repo.description && <small>{repo.description}</small>}
        {selected === repo.name && (
          !details ? <p role="status">Loading repository details…</p>
          : details.state !== "connected" ? <p role="alert">{githubProblem(details.state)}</p>
          : <dl>
            <dt>Latest default-branch commit</dt>
            <dd>{details.snapshot.latestCommit ? <>
              <code>{details.snapshot.latestCommit.sha.slice(0, 7)}</code> {details.snapshot.latestCommit.subject}
            </> : "This repository has no commits."}</dd>
            <dt>Open pull requests</dt><dd>{details.snapshot.openPullRequests}</dd>
          </dl>
        )}
      </article>)}
      <nav className="row" aria-label="GitHub repository pages">
        <button type="button" disabled={page === 1} onClick={() => setPage(page - 1)}>Previous</button>
        <span>Page {page}</span>
        <button type="button" disabled={!catalog.hasMore || page >= 1_000} onClick={() => setPage(page + 1)}>Next</button>
      </nav>
    </>}
  </section>;
}
