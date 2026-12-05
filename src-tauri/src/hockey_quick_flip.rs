//! Native owner-only adapter for the temporary COMC Quick Flip trial.
use crate::{profiles::ProfileService, AppState};
use hockey_comc_inventory::{
    market::MarketStore,
    quick_flip::{
        Decision, PaperCopy, PaperReview, Reason, TrialInput, TrialWindow, YoungGun, MAX_WATCHLIST,
    },
    sales::SalesHistory,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use tauri::{AppHandle, Manager, WebviewWindow};

pub(super) fn enabled() -> bool {
    cfg!(target_os = "linux")
        && std::env::var("OVERLAY_FORGE_COMC_QUICK_FLIP").as_deref() == Ok("1")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seed {
    source_url: String,
    title: String,
    cached_rows: usize,
}

fn seeds(app: &AppHandle, window: &TrialWindow) -> Result<Vec<Seed>, String> {
    let mut cached = app
        .try_state::<SalesHistory>()
        .map(|history| history.quick_flip_seeds(window))
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    if let Some(market) = app.try_state::<MarketStore>() {
        let catalogue = market
            .quick_flip_catalogue()
            .map_err(|error| error.to_string())?;
        cached.extend(catalogue.into_iter().map(|card| (card, 0)));
    }
    let mut seen = HashSet::new();
    Ok(cached
        .into_iter()
        .filter(|(card, _)| seen.insert(card.clone()))
        .map(|(card, cached_rows)| Seed {
            source_url: card.url().into(),
            title: card.label(),
            cached_rows,
        })
        .collect())
}

#[tauri::command]
pub async fn hockey_quick_flip_catalogue(
    window: WebviewWindow,
    session_id: String,
    day: String,
) -> Result<Vec<Seed>, String> {
    if !enabled() {
        return Err("The Quick Flip trial is disabled.".into());
    }
    crate::hockey_inventory::query_saved(window, session_id, move |app| {
        let dates = TrialWindow::new(&day).map_err(|error| error.to_string())?;
        seeds(app, &dates)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RankedCard {
    title: String,
    sales_count: usize,
    last_sale: String,
    pricing_issue: Option<Reason>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PaperResult {
    sample: PaperCopy,
    review: PaperReview,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialReport {
    pages: usize,
    scanned: usize,
    selected: usize,
    reviewed: usize,
    passed: Vec<Decision>,
    examples: Vec<Decision>,
    rejections: BTreeMap<Reason, usize>,
    seed_rejections: BTreeMap<Reason, usize>,
    watchlist: Vec<RankedCard>,
    paper: Vec<PaperResult>,
    interruption: Option<String>,
}

#[tauri::command]
pub async fn hockey_quick_flip_run(
    window: WebviewWindow,
    session_id: String,
    input: TrialInput,
) -> Result<TrialReport, String> {
    if !enabled() || window.label() != "main" {
        return Err(
            "The Quick Flip trial is available in the Ubuntu main app when enabled.".into(),
        );
    }
    #[cfg(target_os = "linux")]
    {
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || linux::run(&app, &session_id, input))
            .await
            .map_err(|_| "The Quick Flip run was interrupted.".to_owned())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (session_id, input);
        Err("Quick Flip requires Ubuntu.".into())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::windows::ComcPageError;
    use hockey_comc_inventory::quick_flip::{self, MAX_PAGES, PAPER_LIMIT};
    use std::{
        fs::{self, OpenOptions},
        io::{ErrorKind, Write},
        os::unix::fs::OpenOptionsExt,
        path::Path,
        sync::Mutex,
        time::{Duration, Instant},
    };

    static RUN: Mutex<()> = Mutex::new(());
    const CARD_BUDGET: Duration = Duration::from_secs(100);

    fn message(error: ComcPageError) -> String {
        match error {
            ComcPageError::NeedsSignIn => {
                "COMC needs sign-in. Connect COMC in the desktop app before running the trial."
                    .into()
            }
            ComcPageError::Unavailable(message) => message,
        }
    }

    pub(super) fn run(
        app: &AppHandle,
        session_id: &str,
        input: TrialInput,
    ) -> Result<TrialReport, String> {
        let state = app.state::<AppState>();
        drop(ProfileService::require_admin(&state, session_id)?);
        let _run = RUN
            .try_lock()
            .map_err(|_| "A Quick Flip run is already in progress.")?;
        let window = input.validate().map_err(|error| error.to_string())?;
        let selected = if input.selected_urls.is_empty() {
            seeds(app, &window)?
                .into_iter()
                .filter(|seed| seed.cached_rows >= 3)
                .take(MAX_WATCHLIST)
                .map(|seed| seed.source_url)
                .collect()
        } else {
            input
                .selected_urls
                .iter()
                .filter_map(|url| YoungGun::from_url(url))
                .map(|card| card.url().to_owned())
                .collect::<Vec<_>>()
        };
        let mut seen = HashSet::new();
        let selected = selected
            .into_iter()
            .filter(|url| seen.insert(url.clone()))
            .collect::<Vec<_>>();
        let paper_path = app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())?
            .join("comc-quick-flip-paper.json");
        let mut sample = load_paper(&paper_path)?;
        let browser = state.windows.open_comc_watch(app)?;

        let mut pages = Vec::new();
        let mut interruption = None;
        eprintln!("comc-quick-flip started with {} seed cards", selected.len());
        for number in 1..=MAX_PAGES {
            match browser.read_trial_page(number) {
                Ok(page) => {
                    pages.push(page);
                    eprintln!("comc-quick-flip verified Recently Added page {number}/{MAX_PAGES}");
                }
                Err(error) => {
                    interruption =
                        Some(format!("Recently Added page {number}: {}", message(error)));
                    break;
                }
            }
        }

        let mut evidence = BTreeMap::new();
        if interruption.is_none() {
            let deadline = Instant::now() + CARD_BUDGET;
            // Review open paper samples first. Each URL gets one card read per run.
            let sources = sample
                .iter()
                .filter(|sample| sample.day < window.day)
                .map(|sample| sample.source_url.as_str())
                .chain(selected.iter().map(String::as_str));
            for source in sources.filter(|url| YoungGun::from_url(url).is_some()) {
                if evidence.contains_key(source) {
                    continue;
                }
                if Instant::now() >= deadline {
                    interruption = Some("The card evidence time budget ended. Remaining seed cards were not verified.".into());
                    break;
                }
                if let Err(error) = ProfileService::require_admin(&state, session_id) {
                    return Err(error);
                }
                match browser.read_trial_card(source, &window.since) {
                    Ok(card) => {
                        evidence.insert(source.to_owned(), card);
                    }
                    Err(error) => {
                        interruption =
                            Some(format!("Recent Sales and competition: {}", message(error)));
                        break;
                    }
                }
            }
        }
        let mut watchlist = Vec::new();
        let mut seed_rejections = BTreeMap::new();
        let mut reviewed = 0;
        for url in &selected {
            let Some(card) = evidence.get(url) else {
                *seed_rejections.entry(Reason::Coverage).or_insert(0) += 1;
                continue;
            };
            reviewed += 1;
            match card.activity(&window) {
                Ok((sales_count, last_sale)) => watchlist.push(RankedCard {
                    title: YoungGun::from_url(url)
                        .map(|card| card.label())
                        .unwrap_or_default(),
                    sales_count,
                    last_sale,
                    pricing_issue: card.target(&window).err(),
                }),
                Err(reason) => *seed_rejections.entry(reason).or_insert(0) += 1,
            }
        }
        watchlist.sort_by(|left, right| {
            right
                .sales_count
                .cmp(&left.sales_count)
                .then_with(|| right.last_sale.cmp(&left.last_sale))
                .then_with(|| left.title.cmp(&right.title))
        });

        let paper_evidence = sample
            .iter()
            .map(|entry| {
                let card = evidence
                    .get(&entry.source_url)
                    .filter(|_| entry.day >= window.since);
                entry.review(&window.day, card).map(|review| PaperResult {
                    sample: entry.clone(),
                    review,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        let analysis_evidence = selected
            .iter()
            .map(|url| (url.clone(), evidence.remove(url).unwrap_or_default()))
            .collect();
        let decisions = quick_flip::decisions(&pages, &analysis_evidence, &window, &input);
        let scanned = decisions.len();
        let mut passed = Vec::new();
        let mut examples = Vec::new();
        let mut rejections = BTreeMap::new();
        for decision in decisions {
            if let Some(reason) = decision.reason {
                let count = rejections.entry(reason).or_insert(0);
                *count += 1;
                if *count <= 2 && examples.len() < 12 {
                    examples.push(decision);
                }
            } else {
                passed.push(decision);
            }
        }
        // Keep the original first ten qualifying copies across runs, in discovery order.
        let _profile = ProfileService::require_admin(&state, session_id)?;
        let old_count = sample.len();
        let mut paper = paper_evidence;
        for decision in &passed {
            if sample.len() >= PAPER_LIMIT {
                break;
            }
            if let Some(row) = PaperCopy::from_decision(decision, &window.day) {
                if !sample.iter().any(|other| other.item_id == row.item_id) {
                    let review = row
                        .review(&window.day, None)
                        .map_err(|error| error.to_string())?;
                    paper.push(PaperResult {
                        sample: row.clone(),
                        review,
                    });
                    sample.push(row);
                }
            }
        }
        if sample.len() > old_count {
            save_paper(&paper_path, &sample)?;
        }
        eprintln!("comc-quick-flip finished pages={} scanned={scanned} reviewed={reviewed} passed={} paper={} partial={}",
            pages.len(), passed.len(), paper.len(), interruption.is_some());
        eprintln!(
            "comc-quick-flip reasons {}",
            serde_json::to_string(&rejections).unwrap_or_default()
        );
        eprintln!(
            "comc-quick-flip seed reasons {}",
            serde_json::to_string(&seed_rejections).unwrap_or_default()
        );
        if let Some(message) = &interruption {
            eprintln!(
                "comc-quick-flip partial: {}",
                serde_json::to_string(message).unwrap_or_default()
            );
        }
        for example in passed.iter().take(3).chain(examples.iter().take(5)) {
            eprintln!(
                "comc-quick-flip example {}",
                serde_json::to_string(example).unwrap_or_default()
            );
        }
        Ok(TrialReport {
            pages: pages.len(),
            scanned,
            selected: selected.len(),
            reviewed,
            passed,
            examples,
            rejections,
            seed_rejections,
            watchlist,
            paper,
            interruption,
        })
    }

    fn load_paper(path: &Path) -> Result<Vec<PaperCopy>, String> {
        match fs::read(path) {
            Ok(bytes) if bytes.len() <= 64 * 1024 => {
                let paper: Vec<PaperCopy> = serde_json::from_slice(&bytes)
                    .map_err(|_| "The Quick Flip paper sample could not be read.")?;
                if paper.len() <= PAPER_LIMIT {
                    return Ok(paper);
                }
                Err("The Quick Flip paper sample exceeds ten copies.".into())
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            _ => Err("The Quick Flip paper sample could not be read.".into()),
        }
    }

    fn save_paper(path: &Path, sample: &[PaperCopy]) -> Result<(), String> {
        let staged = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staged)
            .map_err(|_| "Could not save the Quick Flip paper sample.")?;
        let write = serde_json::to_writer(&mut file, sample)
            .map_err(std::io::Error::other)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all());
        drop(file);
        if write.and_then(|()| fs::rename(&staged, path)).is_err() {
            let _ = fs::remove_file(&staged);
            return Err("Could not save the Quick Flip paper sample.".into());
        }
        Ok(())
    }
}
