use super::{
    collection,
    http::{Error, Result},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{blocking::Client, redirect::Policy, Url};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::{
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
const MAX_IMAGE: usize = 5 * 1024 * 1024;
fn failure() -> Error {
    Error::new(
        "image_unavailable",
        "Card image is unavailable. Metadata has been kept; retry images later.",
    )
}
pub fn canonical_url(input: &str) -> Result<String> {
    let mut url = Url::parse(input).map_err(|_| failure())?;
    let path = url.path();
    let name = path
        .strip_prefix("/upperdeck/")
        .or_else(|| path.strip_prefix("/upperdeck-back/"))
        .ok_or_else(failure)?;
    if url.scheme() != "https"
        || url.host_str() != Some("img.comc.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || name.len() > 160
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.')
        || ![".jpg", ".jpeg", ".png", ".webp"]
            .iter()
            .any(|ext| name.ends_with(ext))
    {
        return Err(failure());
    }
    if url
        .query_pairs()
        .any(|(key, value)| key != "w" || value.parse::<u32>().is_err())
    {
        return Err(failure());
    }
    url.set_query(None);
    Ok(url.into())
}
pub struct ImageResponse {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub unchanged: bool,
    pub cache_seconds: Option<u32>,
}
pub trait Transport {
    fn fetch(
        &mut self,
        url: &str,
        etag: Option<&str>,
        modified: Option<&str>,
    ) -> Result<ImageResponse>;
}
fn cache_seconds(header: Option<&str>) -> Option<u32> {
    let directives = header.unwrap_or("").to_ascii_lowercase();
    if directives.split(',').any(|p| p.trim() == "no-store") {
        return None;
    }
    if directives.split(',').any(|p| p.trim() == "no-cache") {
        return Some(0);
    }
    Some(
        directives
            .split(',')
            .find_map(|p| {
                p.trim()
                    .strip_prefix("max-age=")
                    .and_then(|n| n.trim_matches('"').parse::<u32>().ok())
            })
            .unwrap_or(86400)
            .min(86400),
    )
}
pub struct ImageClient(Client);
impl ImageClient {
    pub fn new() -> Result<Self> {
        Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .referer(false)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("HockeyCardCompanion/", env!("CARGO_PKG_VERSION")))
            .build()
            .map(Self)
            .map_err(|_| failure())
    }
}
impl Transport for ImageClient {
    fn fetch(
        &mut self,
        url: &str,
        etag: Option<&str>,
        modified: Option<&str>,
    ) -> Result<ImageResponse> {
        let url = canonical_url(url)?;
        let mut request = self.0.get(url);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(modified) = modified {
            request = request.header("If-Modified-Since", modified);
        }
        let response = crate::diagnostics::send_private(request).map_err(|_| failure())?;
        let lifetime = cache_seconds(
            response
                .headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok()),
        );
        if response.status().as_u16() == 304 {
            return Ok(ImageResponse {
                bytes: vec![],
                mime: String::new(),
                etag: None,
                modified: None,
                unchanged: true,
                cache_seconds: lifetime,
            });
        }
        if response.status().as_u16() != 200
            || response
                .content_length()
                .is_some_and(|n| n > MAX_IMAGE as u64)
        {
            return Err(failure());
        }
        let header = |key| {
            response
                .headers()
                .get(key)
                .and_then(|v| v.to_str().ok())
                .filter(|s| s.len() <= 1024)
                .map(str::to_owned)
        };
        let mime = header("content-type")
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let etag = header("etag");
        let modified = header("last-modified");
        let mut bytes = Vec::new();
        response
            .take((MAX_IMAGE + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| failure())?;
        validate(&mime, &bytes)?;
        Ok(ImageResponse {
            bytes,
            mime,
            etag,
            modified,
            unchanged: false,
            cache_seconds: lifetime,
        })
    }
}
fn validate(mime: &str, bytes: &[u8]) -> Result<()> {
    let valid = match mime {
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    if !valid || bytes.len() > MAX_IMAGE {
        return Err(failure());
    }
    Ok(())
}
struct Cached {
    url: String,
    mime: String,
    bytes: Vec<u8>,
    etag: Option<String>,
    modified: Option<String>,
    fresh: bool,
}
#[derive(Serialize)]
pub struct DisplayImage {
    pub data_url: String,
    pub cached: bool,
}
pub fn load(
    db: &Mutex<rusqlite::Connection>,
    client: &mut impl Transport,
    account: &str,
    template: &str,
    side: &str,
    persist: bool,
) -> Result<DisplayImage> {
    let (url, cached) = {
        let db = collection::lock(db)?;
        let url = collection::image_url(&db, account, template, side)?.ok_or_else(failure)?;
        let cached = db.query_row("SELECT source_url,mime,bytes,etag,last_modified,checked_at>datetime('now','-'||max_age||' seconds') FROM collection_images WHERE account_key=?1 AND template_id=?2 AND side=?3",params![account,template,side],|r| Ok(Cached { url:r.get(0)?,mime:r.get(1)?,bytes:r.get(2)?,etag:r.get(3)?,modified:r.get(4)?,fresh:r.get(5)? })).optional().map_err(|_|failure())?;
        (url, cached)
    };
    let cached = cached.filter(|c| c.url == url);
    if let Some(cache) = &cached {
        if !persist || cache.fresh {
            validate(&cache.mime, &cache.bytes)?;
            return Ok(DisplayImage {
                data_url: format!(
                    "data:{};base64,{}",
                    cache.mime,
                    STANDARD.encode(&cache.bytes)
                ),
                cached: true,
            });
        }
    }
    let response = client.fetch(
        &url,
        cached.as_ref().and_then(|c| c.etag.as_deref()),
        cached.as_ref().and_then(|c| c.modified.as_deref()),
    )?;
    let image = if response.unchanged {
        let c = cached.ok_or_else(failure)?;
        ImageResponse {
            bytes: c.bytes,
            mime: c.mime,
            etag: c.etag,
            modified: c.modified,
            unchanged: true,
            cache_seconds: response.cache_seconds,
        }
    } else {
        response
    };
    validate(&image.mime, &image.bytes)?;
    if persist && image.cache_seconds.is_none() {
        collection::lock(db)?
            .execute(
                "DELETE FROM collection_images WHERE account_key=?1 AND template_id=?2 AND side=?3",
                params![account, template, side],
            )
            .map_err(|_| failure())?;
    }
    if persist && image.cache_seconds.is_some() {
        let db = collection::lock(db)?;
        // Do not attach an image to a URL that changed while a metadata sync ran.
        if collection::image_url(&db, account, template, side)?.as_deref() != Some(url.as_str()) {
            return Err(failure());
        }
        db.execute("INSERT INTO collection_images(account_key,template_id,side,source_url,mime,bytes,etag,last_modified,max_age) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(account_key,template_id,side) DO UPDATE SET source_url=excluded.source_url,mime=excluded.mime,bytes=excluded.bytes,etag=excluded.etag,last_modified=excluded.last_modified,max_age=excluded.max_age,checked_at=CURRENT_TIMESTAMP",params![account,template,side,url,image.mime,image.bytes,image.etag,image.modified,image.cache_seconds]).map_err(|_|failure())?;
    }
    Ok(DisplayImage {
        data_url: format!(
            "data:{};base64,{}",
            image.mime,
            STANDARD.encode(&image.bytes)
        ),
        cached: persist && image.cache_seconds.is_some(),
    })
}
#[derive(Default, Serialize, Clone)]
pub struct CacheProgress {
    pub processed: usize,
    pub total: usize,
    pub errors: usize,
    pub status: String,
}
pub fn cache_all(
    db: &Mutex<rusqlite::Connection>,
    account: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(&CacheProgress),
) -> Result<CacheProgress> {
    if !collection::valid_account(account) {
        return Err(failure());
    }
    let ids = {
        let db = collection::lock(db)?;
        let mut stmt=db.prepare("SELECT template_id FROM collection_cards WHERE account_key=?1 AND missing_since IS NULL ORDER BY template_id").map_err(|_|failure())?;
        let rows = stmt
            .query_map([account], |r| r.get::<_, String>(0))
            .map_err(|_| failure())?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| failure())?;
        rows
    };
    let mut progress = CacheProgress {
        total: ids.len() * 2,
        status: "downloading".into(),
        ..Default::default()
    };
    let mut client = ImageClient::new()?;
    emit(&progress);
    for id in ids {
        for side in ["front", "back"] {
            if cancel.load(Ordering::SeqCst) {
                progress.status = "cancelled".into();
                emit(&progress);
                return Ok(progress);
            }
            if load(db, &mut client, account, &id, side, true).is_err() {
                progress.errors += 1;
            }
            progress.processed += 1;
            emit(&progress);
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    progress.status = "complete".into();
    emit(&progress);
    Ok(progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake {
        calls: usize,
        unchanged: bool,
    }
    impl Transport for Fake {
        fn fetch(&mut self, _: &str, etag: Option<&str>, _: Option<&str>) -> Result<ImageResponse> {
            self.calls += 1;
            if self.unchanged {
                assert_eq!(etag, Some("fixture-etag"));
            }
            Ok(ImageResponse {
                bytes: vec![0xff, 0xd8, 0xff, 0x01],
                mime: "image/jpeg".into(),
                etag: Some("fixture-etag".into()),
                modified: None,
                unchanged: self.unchanged,
                cache_seconds: Some(86400),
            })
        }
    }
    #[test]
    fn both_v4_cache_schemas_upgrade_without_losing_cards_or_images() {
        for legacy in [true, false] {
            let db = rusqlite::Connection::open_in_memory().unwrap();
            crate::store::initialize(&db).unwrap();
            let key = collection::account_key("fixture");
            let raw = serde_json::json!({"TemplateId":"a","FrontImage":"https://img.comc.com/upperdeck/a.jpg","CardTemplate":{"Owned":2}});
            let card = collection::normalize(&raw).unwrap();
            db.execute(
                "INSERT INTO collection_runs(id,account_key,status,completed_at) VALUES(1,?1,'complete',CURRENT_TIMESTAMP)",
                [&key],
            )
            .unwrap();
            db.execute("INSERT INTO collection_cards(account_key,template_id,record_json,last_run_id) VALUES(?1,'a',?2,1)", params![key,serde_json::to_string(&card).unwrap()]).unwrap();
            db.execute("INSERT INTO collection_images(account_key,template_id,side,source_url,mime,bytes) VALUES(?1,'a','front',?2,'image/jpeg',?3)", params![key,card.front_image_url,vec![0xff_u8,0xd8,0xff,0x01]]).unwrap();
            if legacy {
                db.execute_batch("ALTER TABLE collection_images DROP COLUMN max_age;")
                    .unwrap();
            }
            db.execute_batch("DROP TABLE comc_collection_changes; DROP TABLE comc_collection_items; DROP TABLE comc_collection_scans;").unwrap();
            db.execute_batch("DROP TABLE catalogue_sale_sources; DROP TABLE catalogue_saved_results; DROP TABLE catalogue_history; DROP TABLE catalogue_evidence; DROP TABLE catalogue_sources; DROP TABLE catalogue_card_subjects; DROP TABLE catalogue_cards; DROP TABLE catalogue_variants; DROP TABLE catalogue_families; DROP TABLE catalogue_products; DROP TABLE catalogue_aliases; DROP TABLE catalogue_subjects; DROP TABLE catalogue_settings; DROP TABLE resale_research_links; DROP TABLE resale_events; DROP TABLE resale_holdings; DROP TABLE resale_imports; DROP TABLE resale_history; DROP TRIGGER collection_research_target; DROP TABLE market_scans; DROP TABLE auction_scans; DROP TABLE sold_evidence; DROP TABLE product_links; DROP TABLE research_targets; DROP TABLE candidate_reviews; DROP TABLE search_overrides; DROP TABLE candidate_review_history; DROP TABLE watches; DROP TABLE deal_alerts; DROP TABLE comc_snapshots; DROP TABLE comc_research; DROP TABLE comc_products; DROP TABLE monitoring_settings; PRAGMA user_version=4;")
                .unwrap();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("collection.sqlite3");
            db.backup(rusqlite::DatabaseName::Main, &path, None)
                .unwrap();
            let migrated = rusqlite::Connection::open(&path).unwrap();
            crate::store::initialize(&migrated).unwrap();
            crate::store::initialize(&migrated).unwrap();
            assert_eq!(
                migrated
                    .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                    .unwrap(),
                10
            );
            assert_eq!(
                migrated
                    .query_row("SELECT max_age FROM collection_images", [], |r| r
                        .get::<_, u32>(0))
                    .unwrap(),
                86400
            );
            assert_eq!(
                collection::snapshot(&migrated, Some(&key), "", 0).unwrap()["total"],
                1
            );
            let before = rusqlite::Connection::open(path.with_extension("pre-v5.sqlite3")).unwrap();
            assert_eq!(
                before
                    .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                    .unwrap(),
                4
            );
            assert_eq!(before.query_row("SELECT count(*) FROM pragma_table_info('collection_images') WHERE name='max_age'", [], |r| r.get::<_,u32>(0)).unwrap(), u32::from(!legacy));
            let db = Mutex::new(migrated);
            let mut client = Fake {
                calls: 0,
                unchanged: false,
            };
            assert!(
                load(&db, &mut client, &key, "a", "front", false)
                    .unwrap()
                    .cached
            );
            assert_eq!(client.calls, 0);
            db.lock()
                .unwrap()
                .execute("DELETE FROM collection_images", [])
                .unwrap();
            assert!(
                load(&db, &mut client, &key, "a", "front", true)
                    .unwrap()
                    .cached
            );
            assert_eq!(client.calls, 1);
        }
    }
    #[test]
    fn allowlist_and_image_bytes_fail_closed() {
        assert_eq!(cache_seconds(Some("no-store")), None);
        assert_eq!(cache_seconds(Some("private, no-cache")), Some(0));
        assert_eq!(cache_seconds(Some("max-age=600")), Some(600));
        for url in [
            "http://img.comc.com/upperdeck/a.jpg",
            "https://elsewhere.invalid/upperdeck/a.jpg",
            "https://user@img.comc.com/upperdeck/a.jpg",
            "https://img.comc.com/upperdeck/a.jpg?token=private",
            "https://img.comc.com/upperdeck/../secret.jpg",
            "https://img.comc.com/upperdeck/a.svg",
        ] {
            assert!(canonical_url(url).is_err());
        }
        assert_eq!(
            canonical_url("https://img.comc.com/upperdeck/a.jpg?w=170").unwrap(),
            "https://img.comc.com/upperdeck/a.jpg"
        );
        assert!(validate("image/jpeg", b"<html>not an image").is_err());
        assert!(validate("image/svg+xml", b"<svg/>").is_err());
    }
    #[test]
    fn cache_reuses_data_revalidates_and_does_not_hide_url_changes() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        crate::store::initialize(&db).unwrap();
        let key = collection::account_key("fixture");
        db.execute(
            "INSERT INTO collection_runs(id,account_key,status) VALUES(1,?1,'complete')",
            [&key],
        )
        .unwrap();
        let raw = serde_json::json!({"TemplateId":"a","FrontImage":"https://img.comc.com/upperdeck/a.jpg","CardTemplate":{"Owned":1}});
        let mut card = collection::normalize(&raw).unwrap();
        db.execute("INSERT INTO collection_cards(account_key,template_id,record_json,last_run_id) VALUES(?1,'a',?2,1)",params![key,serde_json::to_string(&card).unwrap()]).unwrap();
        let db = Mutex::new(db);
        let mut client = Fake {
            calls: 0,
            unchanged: false,
        };
        assert!(
            !load(&db, &mut client, &key, "a", "front", false)
                .unwrap()
                .cached
        );
        assert_eq!(
            db.lock()
                .unwrap()
                .query_row("SELECT count(*) FROM collection_images", [], |r| r
                    .get::<_, u64>(0))
                .unwrap(),
            0
        );
        assert!(
            load(&db, &mut client, &key, "a", "front", true)
                .unwrap()
                .cached
        );
        assert!(
            load(&db, &mut client, &key, "a", "front", false)
                .unwrap()
                .cached
        );
        assert_eq!(client.calls, 2);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("images-backup.sqlite3");
        db.lock()
            .unwrap()
            .backup(rusqlite::DatabaseName::Main, &path, None)
            .unwrap();
        let restored = Mutex::new(rusqlite::Connection::open(path).unwrap());
        assert!(
            load(&restored, &mut client, &key, "a", "front", false)
                .unwrap()
                .cached
        );
        assert_eq!(client.calls, 2);

        db.lock()
            .unwrap()
            .execute("UPDATE collection_images SET checked_at='2000-01-01'", [])
            .unwrap();
        client.unchanged = true;
        load(&db, &mut client, &key, "a", "front", true).unwrap();
        assert_eq!(client.calls, 3);
        card.front_image_url = Some("https://img.comc.com/upperdeck/new.jpg".into());
        db.lock()
            .unwrap()
            .execute(
                "UPDATE collection_cards SET record_json=?1",
                [serde_json::to_string(&card).unwrap()],
            )
            .unwrap();
        client.unchanged = false;
        load(&db, &mut client, &key, "a", "front", true).unwrap();
        assert_eq!(client.calls, 4);
        assert!(load(&db, &mut client, &key, "a", "back", true).is_err());
        assert_eq!(
            db.lock()
                .unwrap()
                .query_row("SELECT count(*) FROM collection_cards", [], |r| r
                    .get::<_, u64>(0))
                .unwrap(),
            1
        );
    }
}
