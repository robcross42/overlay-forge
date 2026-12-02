use reqwest::{header, Client, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;
use zeroize::Zeroizing;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryName(String);

impl RepositoryName {
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let path = if let Some((scheme, rest)) = value.split_once("://") {
            let (host, path) = rest.split_once('/')?;
            if !scheme.eq_ignore_ascii_case("https") || !host.eq_ignore_ascii_case("github.com") {
                return None;
            }
            path.strip_suffix('/').unwrap_or(path)
        } else {
            value
        };
        let (owner, repo) = path.split_once('/')?;
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        if !(1..=39).contains(&owner.len())
            || !owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || owner.starts_with('-')
            || owner.ends_with('-')
            || !(1..=100).contains(&repo.len())
            || matches!(repo, "." | "..")
            || !repo
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return None;
        }
        Some(Self(format!("{owner}/{repo}").to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    default_branch: String,
    latest_commit: Option<CommitSummary>,
    open_pull_requests: u64,
    fetched_at: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommitSummary {
    sha: String,
    subject: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FetchError {
    MissingCredential,
    InvalidCredential,
    Inaccessible,
    RateLimited,
    Unavailable,
}

pub struct GitHub {
    http: Client,
    token: Option<Zeroizing<String>>,
    api_base: String,
    pub refresh_slot: Semaphore,
}

#[derive(Deserialize)]
struct Repo {
    default_branch: String,
}

#[derive(Deserialize)]
struct Commit {
    sha: String,
    commit: CommitDetail,
}

#[derive(Deserialize)]
struct CommitDetail {
    message: String,
}

#[derive(Deserialize, Serialize)]
pub struct Account {
    pub login: String,
}

#[derive(Deserialize)]
struct ListedRepository {
    full_name: String,
    description: Option<String>,
    default_branch: String,
    private: bool,
    archived: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositorySummary {
    name: String,
    description: Option<String>,
    default_branch: String,
    private: bool,
    archived: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryPage {
    pub repositories: Vec<RepositorySummary>,
    pub has_more: bool,
}

impl GitHub {
    pub fn new() -> Result<Self, reqwest::Error> {
        let token = std::env::var("OVERLAY_FORGE_GITHUB_TOKEN")
            .ok()
            .map(Zeroizing::new);
        Self::with_token(token)
    }

    pub fn with_token(token: Option<Zeroizing<String>>) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: Client::builder()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(4))
                .timeout(Duration::from_secs(8))
                .user_agent("Overlay-Forge")
                .build()?,
            token,
            api_base: "https://api.github.com".into(),
            refresh_slot: Semaphore::new(1),
        })
    }

    async fn get(
        &self,
        url: &str,
        query: &[(&str, &str)],
        token: &str,
    ) -> Result<reqwest::Response, FetchError> {
        self.http
            .get(url)
            .query(query)
            .bearer_auth(token)
            .header(header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2026-03-10")
            .send()
            .await
            .map_err(|_| FetchError::Unavailable)
    }

    #[cfg(any(test, feature = "fixtures"))]
    pub fn mocked(api_base: String, token: Option<&str>) -> Self {
        Self {
            http: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            token: token.map(|token| Zeroizing::new(token.into())),
            api_base,
            refresh_slot: Semaphore::new(1),
        }
    }

    fn token(&self) -> Result<&str, FetchError> {
        let token = self.token.as_deref().ok_or(FetchError::MissingCredential)?;
        if token.is_empty() {
            return Err(FetchError::MissingCredential);
        }
        if token.len() > 512
            || !token.starts_with("github_pat_")
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err(FetchError::InvalidCredential);
        }
        Ok(token)
    }

    pub async fn account(&self) -> Result<Account, FetchError> {
        let url = format!("{}/user", self.api_base);
        body(self.get(&url, &[], self.token()?).await?).await
    }

    pub async fn repositories(&self, page: u16) -> Result<RepositoryPage, FetchError> {
        let url = format!("{}/user/repos", self.api_base);
        let page_number = page.to_string();
        let reply = check_status(
            self.get(
                &url,
                &[
                    ("affiliation", "owner"),
                    ("visibility", "all"),
                    ("sort", "full_name"),
                    ("direction", "asc"),
                    ("per_page", "100"),
                    ("page", &page_number),
                ],
                self.token()?,
            )
            .await?,
        )
        .await?;
        // Only the relation controls pagination. Each request targets the fixed API origin.
        let has_more = reply.headers().get_all(header::LINK).iter().any(|header| {
            header.to_str().ok().is_some_and(|value| {
                value.split(',').any(|entry| {
                    entry
                        .split(';')
                        .skip(1)
                        .any(|part| part.trim() == "rel=\"next\"")
                })
            })
        });
        let repositories = reply
            .json::<Vec<ListedRepository>>()
            .await
            .map_err(|_| FetchError::Unavailable)?
            .into_iter()
            .map(|repo| {
                let name = RepositoryName::parse(&repo.full_name).ok_or(FetchError::Unavailable)?;
                Ok(RepositorySummary {
                    name: name.0,
                    description: repo.description,
                    default_branch: repo.default_branch,
                    private: repo.private,
                    archived: repo.archived,
                })
            })
            .collect::<Result<Vec<_>, FetchError>>()?;
        Ok(RepositoryPage {
            repositories,
            has_more,
        })
    }

    pub async fn owned_snapshot(&self, name: &RepositoryName) -> Result<Snapshot, FetchError> {
        let account = self.account().await?;
        let owner = name
            .as_str()
            .split_once('/')
            .ok_or(FetchError::Inaccessible)?
            .0;
        if !owner.eq_ignore_ascii_case(&account.login) {
            return Err(FetchError::Inaccessible);
        }
        self.fetch(name).await
    }

    pub async fn fetch(&self, name: &RepositoryName) -> Result<Snapshot, FetchError> {
        let token = self.token()?;
        let url = format!("{}/repos/{}", self.api_base, name.as_str());
        let repo: Repo = body(self.get(&url, &[], token).await?).await?;
        let commits = self
            .get(
                &format!("{url}/commits"),
                &[("sha", &repo.default_branch), ("per_page", "1")],
                token,
            )
            .await?;
        let latest_commit = if commits.status() == StatusCode::CONFLICT {
            // GitHub returns 409 when a repository has no commits.
            None
        } else {
            let commits: Vec<Commit> = body(commits).await?;
            commits.into_iter().next().map(|item| CommitSummary {
                sha: item.sha,
                subject: item
                    .commit
                    .message
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(240)
                    .collect(),
            })
        };
        let pulls = self
            .get(
                &format!("{url}/pulls"),
                &[("state", "open"), ("per_page", "1")],
                token,
            )
            .await?;
        let pulls = check_status(pulls).await?;
        let last_page = last_page(pulls.headers())?;
        let pulls: Vec<serde::de::IgnoredAny> = body(pulls).await?;
        Ok(Snapshot {
            default_branch: repo.default_branch,
            latest_commit,
            open_pull_requests: last_page.unwrap_or(pulls.len() as u64),
            fetched_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        })
    }
}

async fn body<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, FetchError> {
    check_status(response)
        .await?
        .json()
        .await
        .map_err(|_| FetchError::Unavailable)
}

async fn check_status(response: reqwest::Response) -> Result<reqwest::Response, FetchError> {
    #[derive(Deserialize)]
    struct Denial {
        message: String,
    }

    let headers = response.headers();
    match response.status() {
        StatusCode::OK => Ok(response),
        StatusCode::UNAUTHORIZED => Err(FetchError::InvalidCredential),
        StatusCode::TOO_MANY_REQUESTS => Err(FetchError::RateLimited),
        StatusCode::FORBIDDEN
            if headers.contains_key(header::RETRY_AFTER)
                || headers
                    .get("x-ratelimit-remaining")
                    .is_some_and(|value| value == "0") =>
        {
            Err(FetchError::RateLimited)
        }
        StatusCode::FORBIDDEN => {
            let rate_limited =
                response.json::<Denial>().await.ok().is_some_and(|denial| {
                    denial.message.to_ascii_lowercase().contains("rate limit")
                });
            Err(if rate_limited {
                FetchError::RateLimited
            } else {
                FetchError::Inaccessible
            })
        }
        StatusCode::NOT_FOUND | StatusCode::MOVED_PERMANENTLY => Err(FetchError::Inaccessible),
        _ => Err(FetchError::Unavailable),
    }
}
// GitHub's last page number equals the count when requesting one pull per page.
// We only read the page number and never follow a URL supplied in a response.
fn last_page(headers: &header::HeaderMap) -> Result<Option<u64>, FetchError> {
    let mut has_next = false;
    for header in headers.get_all(header::LINK) {
        for link in header
            .to_str()
            .map_err(|_| FetchError::Unavailable)?
            .split(',')
        {
            let (url, relation) = link.trim().split_once(';').ok_or(FetchError::Unavailable)?;
            match relation.trim() {
                "rel=\"next\"" => has_next = true,
                "rel=\"last\"" => {
                    let url = url
                        .strip_prefix('<')
                        .and_then(|url| url.strip_suffix('>'))
                        .and_then(|url| Url::parse(url).ok())
                        .ok_or(FetchError::Unavailable)?;
                    let count = url
                        .query_pairs()
                        .find(|(key, _)| key == "page")
                        .and_then(|(_, page)| page.parse::<u64>().ok())
                        .filter(|count| *count > 0)
                        .ok_or(FetchError::Unavailable)?;
                    return Ok(Some(count));
                }
                _ => {}
            }
        }
    }
    if has_next {
        Err(FetchError::Unavailable)
    } else {
        Ok(None)
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Query {
    Status,
    Repositories { page: u16 },
    Details { repository: String },
}

#[derive(Debug)]
pub enum QueryError {
    Invalid(&'static str),
    Unavailable,
}

impl GitHub {
    pub async fn query(&self, input: Query) -> Result<serde_json::Value, QueryError> {
        use serde_json::json;
        let _permit = self
            .refresh_slot
            .acquire()
            .await
            .map_err(|_| QueryError::Unavailable)?;
        let result = match input {
            Query::Status => self.account().await.map(|account| {
                json!({
                    "state": "connected", "login": account.login,
                })
            }),
            Query::Repositories { page } => {
                if !(1..=1_000).contains(&page) {
                    return Err(QueryError::Invalid("Invalid GitHub page."));
                }
                self.repositories(page).await.map(|page| json!({
                    "state": "connected", "repositories": page.repositories, "hasMore": page.has_more,
                }))
            }
            Query::Details { repository } => {
                let repository = RepositoryName::parse(&repository)
                    .ok_or(QueryError::Invalid("Invalid GitHub repository name."))?;
                self.owned_snapshot(&repository).await.map(|snapshot| {
                    json!({
                        "state": "connected", "snapshot": snapshot,
                    })
                })
            }
        };
        Ok(result.unwrap_or_else(|error| json!({ "state": error })))
    }
}
