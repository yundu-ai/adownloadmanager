use adm_ipc::{SiteRule, SubtitleProtocolKind};
use rusqlite::{params, Connection};

use crate::{unix_now, Result};

pub fn default_site_rules() -> Vec<SiteRule> {
    vec![
        SiteRule {
            id: "generic_json_player".into(),
            name: "Generic JSON Media & Subtitle API".into(),
            host_patterns: vec!["*".into()],
            title_selector: Some("h1, meta[property='og:title']".into()),
            response_url_patterns: vec![
                "playinfo".into(),
                "manifest".into(),
                "playlist".into(),
                "playback".into(),
            ],
            media_json_paths: vec![
                "data.play_url".into(),
                "data.hls_url".into(),
                "data.dash_url".into(),
                "sources.*.src".into(),
                "streams.*.url".into(),
            ],
            media_regexes: vec![r#"https?://[^\s"'<>]+\.(?:m3u8|mpd)(?:\?[^\s"'<>]*)?"#.into()],
            subtitle_url_patterns: vec![
                "playinfo".into(),
                "manifest".into(),
                "subtitle".into(),
                "caption".into(),
            ],
            subtitle_json_paths: vec![
                "data.subtitles.*.url".into(),
                "subtitles.*.url".into(),
                "captions.*.url".into(),
            ],
            subtitle_regexes: vec![
                r#"https?://[^\s"'<>]+\.(?:vtt|srt|ass|ssa|ttml|dfxp)(?:\?[^\s"'<>]*)?"#.into(),
            ],
            subtitle_protocol: SubtitleProtocolKind::Generic,
            enabled: true,
        },
        SiteRule {
            id: "youtube_subtitles".into(),
            name: "YouTube Captions & Auto-Translate".into(),
            host_patterns: vec![
                "youtube.com".into(),
                "*.youtube.com".into(),
                "youtu.be".into(),
            ],
            title_selector: Some(
                "h1.ytd-watch-metadata yt-formatted-string, meta[property='og:title']".into(),
            ),
            response_url_patterns: vec![],
            media_json_paths: vec![],
            media_regexes: vec![],
            subtitle_url_patterns: vec!["/youtubei/v1/player".into(), "/api/timedtext".into()],
            subtitle_json_paths: vec!["captions.playerCaptionsTracklistRenderer".into()],
            subtitle_regexes: vec![],
            subtitle_protocol: SubtitleProtocolKind::YoutubeTimedtext,
            enabled: true,
        },
        SiteRule {
            id: "bilibili_subtitles".into(),
            name: "Bilibili CC & AI Subtitles".into(),
            host_patterns: vec!["bilibili.com".into(), "*.bilibili.com".into()],
            title_selector: Some("h1.video-title, meta[property='og:title']".into()),
            response_url_patterns: vec![],
            media_json_paths: vec![],
            media_regexes: vec![],
            subtitle_url_patterns: vec!["/x/player/wbi/v2".into(), "/x/player/v2".into()],
            subtitle_json_paths: vec!["data.subtitle.subtitles".into()],
            subtitle_regexes: vec![],
            subtitle_protocol: SubtitleProtocolKind::BilibiliBcc,
            enabled: true,
        },
    ]
}

pub(crate) fn init_site_rules_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS site_rules (
            id TEXT PRIMARY KEY,
            version INTEGER NOT NULL DEFAULT 1,
            rules_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )?;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM site_rules", [], |r| r.get(0))?;
    if count == 0 {
        let json = serde_json::to_string(&default_site_rules())?;
        conn.execute(
            "INSERT INTO site_rules (id, version, rules_json, updated_at) VALUES ('active', 1, ?1, ?2)",
            params![json, unix_now()],
        )?;
    }
    Ok(())
}

pub(crate) fn load_site_rules_from_conn(conn: &Connection) -> Result<(u64, Vec<SiteRule>)> {
    let mut stmt = conn.prepare("SELECT version, rules_json FROM site_rules WHERE id = 'active'")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let version = row.get::<_, i64>(0)?.max(1) as u64;
        let json: String = row.get(1)?;
        let rules: Vec<SiteRule> = serde_json::from_str(&json).unwrap_or_else(|_| default_site_rules());
        Ok((version, rules))
    } else {
        Ok((1, default_site_rules()))
    }
}

pub(crate) fn save_site_rules_to_conn(conn: &Connection, rules: &[SiteRule]) -> Result<u64> {
    let (cur_ver, _) = load_site_rules_from_conn(conn)?;
    let next_ver = cur_ver.saturating_add(1);
    let json = serde_json::to_string(rules)?;
    conn.execute(
        "INSERT INTO site_rules (id, version, rules_json, updated_at)
         VALUES ('active', ?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET
            version = excluded.version,
            rules_json = excluded.rules_json,
            updated_at = excluded.updated_at",
        params![next_ver as i64, json, unix_now()],
    )?;
    Ok(next_ver)
}

/// Merge newly introduced built-in declarative Site Rules into existing databases during migration
/// without overwriting any user-customized rules with the same ID.
pub(crate) fn ensure_builtin_subtitle_site_rules(conn: &Connection) -> Result<()> {
    init_site_rules_table(conn)?;
    let (_, mut existing) = load_site_rules_from_conn(conn)?;
    let mut changed = false;
    for builtin in default_site_rules() {
        if !existing.iter().any(|r| r.id == builtin.id) {
            existing.push(builtin);
            changed = true;
        }
    }
    if changed {
        let _ = save_site_rules_to_conn(conn, &existing)?;
    }
    Ok(())
}
