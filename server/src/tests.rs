use crate::{
    config::{Config, GoogleClient},
    github::GitHub,
    oauth::Attempts,
    projects::BrowserProjects,
    repository::AccessRepository,
    routes,
    security::{random_token, seconds, token_hash},
    ServerState,
};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use overlay_forge_google_identity::GoogleIdentity;
use overlay_forge_media_lib::runtime::MediaRuntime;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU16, Ordering},
        Arc,
    },
};

const OWNER: &str = "owner@gmail.com";
const FAMILY: &str = "family@gmail.com";
const TOKEN: &str = "github_pat_test_only";

struct TestFiles(PathBuf);
impl Drop for TestFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct App {
    url: String,
    http: reqwest::Client,
    state: crate::Shared,
    task: tokio::task::JoinHandle<()>,
    _files: TestFiles,
}
impl Drop for App {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl App {
    async fn new(github: GitHub) -> Self {
        let root = std::env::temp_dir().join(format!("overlay-forge-projects-{}", random_token()));
        std::fs::create_dir(&root).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bind = listener.local_addr().unwrap();
        let url = format!("http://{bind}");
        let state = Arc::new(ServerState {
            config: Config {
                public_origin: url.clone(),
                google_client_file: root.join("unused"),
                data_dir: root.clone(),
                frontend_dir: root.clone(),
                media_database: None,
                browser_admin_email: Some(OWNER.into()),
                browser_chatgpt: false,
                hockey_inventory_owner_email: None,
                hockey_inventory_database: None,
                hockey_catalogue_database: None,
                hockey_sales_database: None,
                hockey_market_snapshot: None,
                local_llm_owner_email: None,
                projects_owner_email: Some(OWNER.into()),
                projects_database: None,
                bind,
                allow_http_localhost: true,
            },
            google: GoogleClient {
                client_id: String::new(),
                client_secret: String::new(),
                redirect_uris: vec![],
            },
            repository: AccessRepository::new(&root.join("access.sqlite3")).unwrap(),
            media: MediaRuntime::new(root.join("media.sqlite3")).unwrap(),
            local_llm: None,
            chatgpt: None,
            hockey_inventory: None,
            hockey_market: crate::hockey_inventory::MarketServices {
                sales: None,
                snapshot: None,
                watch: None,
            },
            hockey_research: Default::default(),
            hockey_physical: None,
            projects: Some(BrowserProjects::open(&root.join("projects.sqlite3")).unwrap()),
            github: Some(github),
            http: tokio::task::spawn_blocking(reqwest::blocking::Client::new)
                .await
                .unwrap(),
            attempts: Attempts::new(),
            workers: Arc::new(tokio::sync::Semaphore::new(8)),
        });
        let router = routes::router(state.clone());
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            url,
            http: reqwest::Client::new(),
            state,
            task,
            _files: TestFiles(root),
        }
    }

    fn login(&self, email: &str) -> String {
        self.state.repository.approve(email).unwrap();
        let token = random_token();
        let now = seconds();
        let identity = GoogleIdentity {
            issuer: "https://accounts.google.com".into(),
            subject: format!("fake-subject-{email}"),
            email: Some(email.into()),
            name: None,
            expires_at: now + 3600,
        };
        assert!(self
            .state
            .repository
            .create_session(&identity, &token_hash(&token), "test-csrf", now)
            .unwrap());
        format!("of-dev-session={token}")
    }

    async fn command(&self, session: &str, input: Value) -> (StatusCode, Value) {
        let response = self
            .http
            .post(format!("{}/api/projects", self.url))
            .header("Origin", &self.url)
            .header("Cookie", session)
            .header("X-OF-CSRF", "test-csrf")
            .json(&input)
            .send()
            .await
            .unwrap();
        (response.status(), response.json().await.unwrap())
    }

    async fn session(&self, session: &str) -> Value {
        self.http
            .get(format!("{}/api/session", self.url))
            .header("Cookie", session)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn project(&self, session: &str, archived: bool) -> Value {
        let (status, projects) = self
            .command(
                session,
                json!({"action":"list","query":{"archived":archived}}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        projects
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == "seed-core")
            .unwrap()
            .clone()
    }
}

#[tokio::test]
async fn projects_owner_and_csrf_permissions() {
    let app = App::new(GitHub::mocked(String::new(), None)).await;
    let owner = app.login(OWNER);
    let family = app.login(FAMILY);
    assert_eq!(app.session(&owner).await["projectsEnabled"], true);
    assert_eq!(app.session(&family).await["projectsEnabled"], false);
    let commands = [
        json!({"action":"list","query":{}}),
        json!({"action":"link","id":"seed-core","repository":"a/b"}),
        json!({"action":"unlink","id":"seed-core"}),
        json!({"action":"refresh","id":"seed-core"}),
        json!({"action":"archive","id":"seed-core","archived":true}),
    ];
    for command in commands {
        assert_eq!(
            app.command(&family, command.clone()).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(app.command("", command).await.0, StatusCode::UNAUTHORIZED);
    }
    for (origin, csrf) in [
        ("http://wrong.example", "test-csrf"),
        (app.url.as_str(), "wrong"),
    ] {
        assert_eq!(
            app.http
                .post(format!("{}/api/projects", app.url))
                .header("Origin", origin)
                .header("Cookie", &owner)
                .header("X-OF-CSRF", csrf)
                .json(&json!({"action":"list","query":{}}))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(app.project(&owner, false).await["github"], Value::Null);
    app.state.repository.revoke(OWNER).unwrap();
    assert_eq!(
        app.command(&owner, json!({"action":"list","query":{}}))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn projects_link_validation_and_missing_credential() {
    let app = App::new(GitHub::mocked(String::new(), None)).await;
    let owner = app.login(OWNER);
    for invalid in [
        "https://github.com.example/a/b",
        "http://github.com/a/b",
        "https://x@github.com/a/b",
        "https://github.com/a/b/issues",
        "https://github.com/a/../b",
        "a/%2e%2e",
        "a/b?query",
    ] {
        assert_eq!(
            app.command(
                &owner,
                json!({"action":"link","id":"seed-core","repository":invalid})
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        app.command(
            &owner,
            json!({"action":"link","id":"missing","repository":"a/b"})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(app.command(&owner, json!({"action":"link","id":"seed-core","repository":"https://github.com/Owner/Repo.git/"})).await.0, StatusCode::OK);
    assert_eq!(
        app.command(
            &owner,
            json!({"action":"link","id":"seed-core","repository":"a/b"})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        app.project(&owner, false).await["github"],
        json!({"repository":"owner/repo","snapshot":null,"error":null})
    );
    assert_eq!(
        app.command(&owner, json!({"action":"refresh","id":"seed-core"}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.project(&owner, false).await["github"],
        json!({"repository":"owner/repo","snapshot":null,"error":"missingCredential"})
    );
    assert_eq!(
        app.command(&owner, json!({"action":"unlink","id":"seed-core"}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(app.project(&owner, false).await["github"], Value::Null);
}

async fn mock_repo(State(mode): State<Arc<AtomicU16>>, headers: HeaderMap) -> Response {
    if headers
        .get("authorization")
        .and_then(|header| header.to_str().ok())
        != Some("Bearer github_pat_test_only")
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match mode.load(Ordering::Relaxed) {
        200 => Json(json!({"default_branch":"release/main"})).into_response(),
        403 => (
            StatusCode::FORBIDDEN,
            Json(json!({"message":"You exceeded a secondary rate limit."})),
        )
            .into_response(),
        429 => (StatusCode::FORBIDDEN, [("x-ratelimit-remaining", "0")]).into_response(),
        code => StatusCode::from_u16(code).unwrap().into_response(),
    }
}

#[tokio::test]
async fn projects_refresh_persists_snapshot_and_marks_failures_stale() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mode = Arc::new(AtomicU16::new(200));
    let router = Router::new()
        .route("/repos/owner/repo", get(mock_repo))
        .route("/repos/owner/repo/commits", get(|request: axum::extract::Request| async move {
            assert_eq!(request.uri().query(), Some("sha=release%2Fmain&per_page=1"));
            Json(json!([{"sha":"0123456789abcdef", "commit":{"message":"Latest change\nDetails"}}]))
        }))
        .route("/repos/owner/repo/pulls", get(|request: axum::extract::Request| async move {
            assert_eq!(request.uri().query(), Some("state=open&per_page=1"));
            ([("link", "<https://api.github.com/repositories/1/pulls?per_page=1&page=9>; rel=\"last\"")], Json(json!([{}])))
        }))
        .with_state(mode.clone());
    let mock = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let app = App::new(GitHub::mocked(url, Some(TOKEN))).await;
    let owner = app.login(OWNER);
    let original = app.project(&owner, false).await;
    assert_eq!(
        app.command(
            &owner,
            json!({"action":"link","id":"seed-core","repository":"owner/repo"})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        app.command(&owner, json!({"action":"refresh","id":"seed-core"}))
            .await
            .0,
        StatusCode::OK
    );
    let snapshot = app.project(&owner, false).await["github"]["snapshot"].clone();
    assert_eq!(snapshot["defaultBranch"], "release/main");
    assert_eq!(
        snapshot["latestCommit"],
        json!({"sha":"0123456789abcdef","subject":"Latest change"})
    );
    assert_eq!(snapshot["openPullRequests"], 9);
    assert!(snapshot["fetchedAt"]
        .as_u64()
        .is_some_and(|time| time <= seconds()));
    assert!(!snapshot.to_string().contains(TOKEN));
    for (code, error) in [
        (401, "invalidCredential"),
        (404, "inaccessible"),
        (403, "rateLimited"),
        (429, "rateLimited"),
        (503, "unavailable"),
    ] {
        mode.store(code, Ordering::Relaxed);
        assert_eq!(
            app.command(&owner, json!({"action":"refresh","id":"seed-core"}))
                .await
                .0,
            StatusCode::OK
        );
        let project = app.project(&owner, false).await;
        assert_eq!(
            project["github"],
            json!({"repository":"owner/repo","snapshot":snapshot,"error":error})
        );
        for field in ["stage", "description", "nextStep", "waitingOnRob"] {
            assert_eq!(project[field], original[field]);
        }
    }
    mode.store(200, Ordering::Relaxed);
    assert_eq!(
        app.command(&owner, json!({"action":"refresh","id":"seed-core"}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.project(&owner, false).await["github"]["error"],
        Value::Null
    );
    assert_eq!(
        app.command(
            &owner,
            json!({"action":"archive","id":"seed-core","archived":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        app.project(&owner, true).await["github"]["repository"],
        "owner/repo"
    );
    assert_eq!(
        app.command(
            &owner,
            json!({"action":"delete","id":"seed-core","confirmation":original["title"]})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        app.command(&owner, json!({"action":"refresh","id":"seed-core"}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    mock.abort();
}
