import { useEffect, useState } from "react";
import type { BrowserClient, GitHubProblem, GitHubReply, GitHubRepository, GitHubSnapshot } from "./client";

const problems: Record<GitHubProblem, string> = {
  missingCredential: "Add a fine-grained personal access token to the Ubuntu provider settings as OVERLAY_FORGE_GITHUB_TOKEN.",
  invalidCredential: "GitHub rejected the token. Check its expiration and permissions.",
  inaccessible: "The token cannot read this resource. Check the repository owner and token access.",
  rateLimited: "GitHub is temporarily limiting requests. Try again later.",
  unavailable: "The GitHub API is unavailable. Try again.",
};

export function githubProblem(problem: GitHubProblem) {
  return problems[problem] ?? problems.unavailable;
}

export function GitHubRepositories({ client, csrf }: { client: BrowserClient; csrf: string }) {
  const [page, setPage] = useState(1);
  const [revision, setRevision] = useState(0);
  const [catalog, setCatalog] = useState<GitHubReply<{ repositories: GitHubRepository[]; hasMore: boolean }>>();
  const [selected, setSelected] = useState<string>();
  const [details, setDetails] = useState<GitHubReply<{ snapshot: GitHubSnapshot }>>();

  useEffect(() => {
    let current = true;
    setCatalog(undefined);
    setSelected(undefined);
    void client.githubRepositories(csrf, page).then(
      result => { if (current) setCatalog(result); },
      () => { if (current) setCatalog({ state: "unavailable" }); },
    );
    return () => { current = false; };
  }, [client, csrf, page, revision]);

  useEffect(() => {
    if (!selected) return;
    let current = true;
    setDetails(undefined);
    void client.githubDetails(csrf, selected).then(
      result => { if (current) setDetails(result); },
      () => { if (current) setDetails({ state: "unavailable" }); },
    );
    return () => { current = false; };
  }, [client, csrf, selected]);

  return <section className="panel" aria-label="GitHub repositories">
    <header className="row">
      <h1>GitHub repositories</h1>
      <button type="button" onClick={() => { setPage(1); setRevision(value => value + 1); }}>Refresh repositories</button>
    </header>
    {!catalog && <p role="status">Loading repositories…</p>}
    {catalog?.state === "missingCredential" && <p role="status">{githubProblem(catalog.state)}</p>}
    {catalog && catalog.state !== "connected" && catalog.state !== "missingCredential" &&
      <p className="error" role="alert">{githubProblem(catalog.state)}</p>}
    {catalog?.state === "connected" && <>
      {catalog.repositories.length === 0 && <p>No personal repositories are visible to this token on this page.</p>}
      {catalog.repositories.map(repo => <article className="account" key={repo.name}>
        <div className="row">
          <a href={`https://github.com/${repo.name}`} target="_blank" rel="noreferrer">{repo.name}</a>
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
