use crate::keychain;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use futures_util::StreamExt;
use rrule::{RRuleSet, Tz as RRuleTz};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use url::Url;

const MAX_ICS_BYTES: usize = 10 * 1024 * 1024; // 10 MB
const MAX_REDIRECTS: usize = 3;
const MAX_RRULE_INSTANCES: u16 = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSource {
    pub id: String,
    pub name: String,
    /// "ics_url" | "ics_file" | "local"
    pub kind: String,
    pub color: String,
    pub enabled: bool,
    /// For "ics_file", path on disk. Never used for "ics_url" (URL is in Windows Credential Manager).
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    #[serde(default)]
    pub last_updated_ms: Option<u64>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub fail_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub uid: String,
    pub calendar_id: String,
    pub calendar_name: String,
    pub calendar_color: String,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    pub all_day: bool,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub description: String,
    /// Validated HTTPS meeting join URL (Meet, Zoom, Teams, Webex only)
    #[serde(default)]
    pub join_url: Option<String>,
    /// Any other https link from URL/LOCATION/DESCRIPTION (shown only in details, never on Join)
    #[serde(default)]
    pub other_url: Option<String>,
    #[serde(default)]
    pub declined: bool,
    #[serde(default)]
    pub local: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CalendarStoreData {
    pub sources: Vec<CalendarSource>,
    pub local_events: Vec<CalendarEvent>,
    pub cached_events: HashMap<String, Vec<CalendarEvent>>,
}

pub struct CalendarStore {
    pub data_dir: PathBuf,
    pub current: CalendarStoreData,
    pub read_only_due_to_damage: bool,
    pub loaded_from_backup: bool,
}

fn ensure_local_source(current: &mut CalendarStoreData) {
    if !current.sources.iter().any(|s| s.id == "local") {
        current.sources.insert(
            0,
            CalendarSource {
                id: "local".into(),
                name: "My calendar".into(),
                kind: "local".into(),
                color: "#7dd3fc".into(),
                enabled: true,
                file_path: None,
                etag: None,
                last_modified: None,
                last_updated_ms: None,
                last_error: None,
                fail_count: 0,
            },
        );
    }
}

impl CalendarStore {
    pub fn load_from_dir(data_dir: PathBuf) -> Self {
        let path = data_dir.join("calendars.json");
        let backup = data_dir.join("calendars.bak.json");

        if path.exists() {
            let mut raw_res = fs::read_to_string(&path);
            if raw_res.is_err() {
                std::thread::sleep(std::time::Duration::from_millis(60));
                raw_res = fs::read_to_string(&path);
            }
            match raw_res {
                Ok(raw) => match serde_json::from_str::<CalendarStoreData>(&raw) {
                    Ok(mut parsed) => {
                        ensure_local_source(&mut parsed);
                        return Self {
                            data_dir,
                            current: parsed,
                            read_only_due_to_damage: false,
                            loaded_from_backup: false,
                        };
                    }
                    Err(_) => {
                        // Preserve damaged file and try backup
                        let damaged = data_dir.join("calendars.damaged.json");
                        if !damaged.exists() {
                            let _ = fs::copy(&path, &damaged);
                        }
                        if let Ok(bak_raw) = fs::read_to_string(&backup) {
                            if let Ok(mut parsed) = serde_json::from_str::<CalendarStoreData>(&bak_raw) {
                                ensure_local_source(&mut parsed);
                                return Self {
                                    data_dir,
                                    current: parsed,
                                    read_only_due_to_damage: false,
                                    loaded_from_backup: true,
                                };
                            }
                        }
                        // Both primary and backup are damaged/missing: do not overwrite damaged files
                        let mut fallback = CalendarStoreData::default();
                        ensure_local_source(&mut fallback);
                        return Self {
                            data_dir,
                            current: fallback,
                            read_only_due_to_damage: true,
                            loaded_from_backup: false,
                        };
                    }
                },
                Err(_) => {
                    let mut fallback = CalendarStoreData::default();
                    ensure_local_source(&mut fallback);
                    return Self {
                        data_dir,
                        current: fallback,
                        read_only_due_to_damage: true,
                        loaded_from_backup: false,
                    };
                }
            }
        }

        if backup.exists() {
            if let Ok(bak_raw) = fs::read_to_string(&backup) {
                if let Ok(mut parsed) = serde_json::from_str::<CalendarStoreData>(&bak_raw) {
                    ensure_local_source(&mut parsed);
                    return Self {
                        data_dir,
                        current: parsed,
                        read_only_due_to_damage: false,
                        loaded_from_backup: true,
                    };
                }
            }
        }

        let mut current = CalendarStoreData::default();
        ensure_local_source(&mut current);
        Self {
            data_dir,
            current,
            read_only_due_to_damage: false,
            loaded_from_backup: false,
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        if self.read_only_due_to_damage {
            return Err("calendars.json was damaged or locked at startup; refusing to overwrite.".into());
        }
        let _ = fs::create_dir_all(&self.data_dir);
        let path = self.data_dir.join("calendars.json");
        let backup = self.data_dir.join("calendars.bak.json");
        let tmp = self.data_dir.join("calendars.json.tmp");
        let json = serde_json::to_string_pretty(&self.current).map_err(|e| e.to_string())?;
        fs::write(&tmp, json).map_err(|e| e.to_string())?;

        // Only rotate primary into backup when primary was NOT damaged
        if path.exists() && !self.loaded_from_backup {
            let _ = fs::copy(&path, &backup);
        }

        if fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&path);
            fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        }
        self.loaded_from_backup = false;
        Ok(())
    }

    pub fn credential_key(calendar_id: &str) -> String {
        format!("calendar-ics:{calendar_id}")
    }

    pub fn all_events(&self) -> Vec<CalendarEvent> {
        let enabled: HashSet<&str> = self
            .current
            .sources
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.as_str())
            .collect();
        let mut out = Vec::new();
        if enabled.contains("local") {
            out.extend(self.current.local_events.iter().cloned());
        }
        for (cal_id, evs) in &self.current.cached_events {
            if enabled.contains(cal_id.as_str()) {
                out.extend(evs.iter().cloned());
            }
        }
        out.sort_by_key(|e| (e.start_ms, e.end_ms));
        out
    }

    pub fn add_ics_url_source(
        &mut self,
        name: String,
        raw_url: String,
        color: String,
    ) -> Result<CalendarSource, String> {
        let normalized = normalize_ics_url(&raw_url)?;
        // Validate non-local before saving
        validate_public_https_url(&normalized)?;
        let id = format!(
            "cal-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        );
        // Secret URL stored ONLY in Windows Credential Manager
        keychain::save_api_key(&Self::credential_key(&id), &normalized)?;
        let src = CalendarSource {
            id: id.clone(),
            name: if name.trim().is_empty() {
                "Calendar".into()
            } else {
                name.trim().into()
            },
            kind: "ics_url".into(),
            color: if color.trim().is_empty() {
                "#86efac".into()
            } else {
                color
            },
            enabled: true,
            file_path: None,
            etag: None,
            last_modified: None,
            last_updated_ms: None,
            last_error: None,
            fail_count: 0,
        };
        self.current.sources.push(src.clone());
        self.save()?;
        Ok(src)
    }

    pub fn add_ics_file_source(
        &mut self,
        name: String,
        file_path: String,
        color: String,
    ) -> Result<CalendarSource, String> {
        let meta = fs::metadata(&file_path).map_err(|e| format!("Cannot read calendar file: {e}"))?;
        if meta.len() as usize > MAX_ICS_BYTES {
            return Err("Calendar file exceeds the 10 MB limit.".into());
        }
        let raw = fs::read_to_string(&file_path).map_err(|e| format!("Cannot read calendar file: {e}"))?;
        let id = format!(
            "calfile-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        );
        let src_name: String = if name.trim().is_empty() {
            "Imported calendar".to_string()
        } else {
            name.trim().to_string()
        };
        let src_color: String = if color.trim().is_empty() {
            "#c4b5fd".to_string()
        } else {
            color
        };
        let parsed = parse_ics_with_warnings(&raw, &id, &src_name, &src_color, Utc::now());
        let events = parsed.events;
        let warning_str = if parsed.warnings.is_empty() {
            None
        } else {
            Some(parsed.warnings.join(" "))
        };
        let now_ms = now_unix_ms();
        let src = CalendarSource {
            id: id.clone(),
            name: src_name,
            kind: "ics_file".into(),
            color: src_color,
            enabled: true,
            file_path: Some(file_path),
            etag: None,
            last_modified: None,
            last_updated_ms: Some(now_ms),
            last_error: warning_str,
            fail_count: 0,
        };
        self.current.sources.push(src.clone());
        self.current.cached_events.insert(id, events);
        self.save()?;
        Ok(src)
    }

    pub fn remove_source(&mut self, id: &str) -> Result<(), String> {
        if id == "local" {
            return Err("Par's local calendar cannot be removed.".into());
        }
        let _ = keychain::delete_api_key(&Self::credential_key(id));
        self.current.sources.retain(|s| s.id != id);
        self.current.cached_events.remove(id);
        self.save()
    }

    pub fn add_local_event(&mut self, mut ev: CalendarEvent) -> Result<CalendarEvent, String> {
        if ev.id.trim().is_empty() {
            ev.id = format!("local-{}", now_unix_ms());
        }
        if ev.uid.trim().is_empty() {
            ev.uid = ev.id.clone();
        }
        ev.calendar_id = "local".into();
        ev.calendar_name = "My calendar".into();
        ev.local = true;
        if let Some(local_src) = self.current.sources.iter().find(|s| s.id == "local") {
            ev.calendar_color = local_src.color.clone();
        }
        // Validate join link if user typed one
        let (join, other) = extract_meeting_links(&[&ev.location, &ev.description]);
        ev.join_url = join;
        ev.other_url = other;
        self.current.local_events.retain(|e| e.id != ev.id);
        self.current.local_events.push(ev.clone());
        self.save()?;
        Ok(ev)
    }

    pub fn delete_local_event(&mut self, event_id: &str) -> Result<(), String> {
        self.current.local_events.retain(|e| e.id != event_id);
        self.save()
    }
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn normalize_ics_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a calendar address.".into());
    }
    let rewritten = if let Some(rest) = trimmed.strip_prefix("webcal://") {
        format!("https://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("WEBCAL://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    };
    let parsed = Url::parse(&rewritten).map_err(|_| "That doesn't look like a valid calendar address.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Calendar links must use HTTPS (or webcal://).".into());
    }
    Ok(parsed.to_string())
}

pub fn is_private_or_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64) // CGNAT 100.64.0.0/10
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_private_or_local_ip(IpAddr::V4(v4));
            }
            if let Some(v4) = v6.to_ipv4() {
                return is_private_or_local_ip(IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
        }
    }
}

pub fn validate_public_https_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|_| "Invalid calendar URL.".to_string())?;
    if url.scheme() != "https" {
        return Err("Only HTTPS calendar addresses are allowed.".into());
    }
    let host = url.host_str().ok_or("Calendar address has no host.")?.to_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") || host.ends_with(".internal") {
        return Err("Local network addresses are not allowed for calendar links.".into());
    }
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_private_or_local_ip(ip) {
            return Err("Local network addresses are not allowed for calendar links.".into());
        }
    }
    Ok(url)
}

async fn resolve_public_addrs(url: &Url) -> Result<(String, Vec<SocketAddr>), String> {
    let host = url.host_str().ok_or("Missing host")?.to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| "Could not resolve the calendar server address.".to_string())?
        .collect();
    if addrs.is_empty() {
        return Err("Calendar server address resolved to no IP addresses.".into());
    }
    for addr in &addrs {
        if is_private_or_local_ip(addr.ip()) {
            return Err("Refused redirect or connection to a local network address.".into());
        }
    }
    Ok((host, addrs))
}

pub struct FetchIcsResult {
    pub not_modified: bool,
    pub body: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// Fetches an .ics URL over HTTPS with 15s timeout, 10 MB streaming cap,
/// ETag/If-Modified-Since, async DNS resolution with pinned IPs per hop (preventing
/// DNS rebinding), and manual redirect loop (max 3) refusing local/private addresses.
pub async fn fetch_ics_url(
    url_str: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<FetchIcsResult, String> {
    let mut current_url = validate_public_https_url(url_str)?;

    for hop in 0..=MAX_REDIRECTS {
        let (host, pinned_addrs) = resolve_public_addrs(&current_url).await?;
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .resolve_to_addrs(&host, &pinned_addrs)
            .user_agent("Par-Browser/0.1")
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        let mut req = client.get(current_url.clone());
        if hop == 0 {
            if let Some(tag) = etag {
                req = req.header("If-None-Match", tag);
            }
            if let Some(lm) = last_modified {
                req = req.header("If-Modified-Since", lm);
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|_| "Could not reach the calendar server.".to_string())?;

        let status = resp.status();
        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchIcsResult {
                not_modified: true,
                body: None,
                etag: etag.map(String::from),
                last_modified: last_modified.map(String::from),
            });
        }

        if status.is_redirection() {
            if hop >= MAX_REDIRECTS {
                return Err("Calendar link redirected too many times.".into());
            }
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or("Calendar redirect missing Location header.")?;
            let next = current_url
                .join(loc)
                .map_err(|_| "Calendar redirect address is invalid.".to_string())?;
            current_url = validate_public_https_url(next.as_str())?;
            continue;
        }

        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::NOT_FOUND {
            return Err("Calendar link stopped working. Reconnect it in settings.".into());
        }
        if !status.is_success() {
            return Err(format!("Calendar server returned HTTP {}.", status.as_u16()));
        }

        if let Some(cl) = resp.content_length() {
            if cl as usize > MAX_ICS_BYTES {
                return Err("Calendar exceeds the 10 MB size limit.".into());
            }
        }

        let new_etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let new_lm = resp
            .headers()
            .get(reqwest::header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        let mut buf: Vec<u8> = Vec::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res.map_err(|_| "Interrupted while downloading calendar.".to_string())?;
            if buf.len() + chunk.len() > MAX_ICS_BYTES {
                return Err("Calendar exceeds the 10 MB size limit.".into());
            }
            buf.extend_from_slice(&chunk);
        }

        let body = String::from_utf8_lossy(&buf).into_owned();
        return Ok(FetchIcsResult {
            not_modified: false,
            body: Some(body),
            etag: new_etag,
            last_modified: new_lm,
        });
    }

    Err("Calendar link redirected too many times.".into())
}

/// Validates a meeting join URL strictly by parsed scheme (`https`) and exact host allowlist:
/// `meet.google.com`, `*.zoom.us`, `teams.microsoft.com`, `teams.live.com`, `*.webex.com`.
pub fn is_allowed_join_url(candidate: &str) -> Option<String> {
    let trimmed = candidate.trim().trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | ')' | ',' | '.'));
    let parsed = Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_lowercase();
    let allowed = host == "meet.google.com"
        || host == "zoom.us"
        || host.ends_with(".zoom.us")
        || host == "teams.microsoft.com"
        || host == "teams.live.com"
        || host == "webex.com"
        || host.ends_with(".webex.com");
    if allowed {
        Some(parsed.to_string())
    } else {
        None
    }
}

pub fn extract_meeting_links(fields: &[&str]) -> (Option<String>, Option<String>) {
    let mut join_url: Option<String> = None;
    let mut other_url: Option<String> = None;

    for field in fields {
        for token in field.split_whitespace() {
            let clean = token.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';'));
            if !clean.starts_with("https://") {
                continue;
            }
            if join_url.is_none() {
                if let Some(j) = is_allowed_join_url(clean) {
                    join_url = Some(j);
                    continue;
                }
            }
            if other_url.is_none() {
                if let Ok(u) = Url::parse(clean) {
                    if u.scheme() == "https" {
                        other_url = Some(u.to_string());
                    }
                }
            }
        }
    }
    (join_url, other_url)
}

/// Maps Windows / Outlook timezone names to IANA Tz names.
/// Returns None if `tzid` is unknown (caller should warn and use local time).
pub fn resolve_timezone_checked(tzid: &str) -> Option<Tz> {
    let clean = tzid.trim().trim_matches('"');
    if let Ok(tz) = Tz::from_str(clean) {
        return Some(tz);
    }
    let mapped = match clean {
        "UTC" | "Coordinated Universal Time" | "Greenwich Standard Time" => "UTC",
        "GMT Standard Time" => "Europe/London",
        "W. Europe Standard Time" => "Europe/Berlin",
        "Central European Standard Time" => "Europe/Warsaw",
        "Romance Standard Time" => "Europe/Paris",
        "E. Europe Standard Time" | "FLE Standard Time" => "Europe/Helsinki",
        "Russian Standard Time" => "Europe/Moscow",
        "Turkey Standard Time" => "Europe/Istanbul",
        "Iran Standard Time" => "Asia/Tehran",
        "Arabian Standard Time" => "Asia/Dubai",
        "India Standard Time" => "Asia/Kolkata",
        "China Standard Time" => "Asia/Shanghai",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "Korea Standard Time" => "Asia/Seoul",
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "Pacific Standard Time" => "America/Los_Angeles",
        "Alaskan Standard Time" => "America/Anchorage",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "SA Eastern Standard Time" | "E. South America Standard Time" => "America/Sao_Paulo",
        _ => return None,
    };
    Tz::from_str(mapped).ok()
}

pub fn resolve_timezone(tzid: Option<&str>) -> Tz {
    tzid.and_then(resolve_timezone_checked).unwrap_or(Tz::UTC)
}

fn unfold_ics_lines(raw: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        lines.push(line.to_string());
    }
    lines
}

fn unescape_ics_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_prop_line(line: &str) -> Option<(String, HashMap<String, String>, String)> {
    let mut in_quotes = false;
    let mut colon_idx = None;
    for (i, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => {
                colon_idx = Some(i);
                break;
            }
            _ => {}
        }
    }
    let idx = colon_idx?;
    let lhs = &line[..idx];
    let val = line[idx + 1..].to_string();
    let mut parts = lhs.split(';');
    let name = parts.next()?.trim().to_uppercase();
    let mut params = HashMap::new();
    for p in parts {
        if let Some((k, v)) = p.split_once('=') {
            params.insert(k.trim().to_uppercase(), v.trim().trim_matches('"').to_string());
        }
    }
    Some((name, params, val))
}

#[derive(Debug, Clone)]
enum ParsedIcsTime {
    AllDay {
        date: NaiveDate,
        utc: DateTime<Utc>,
    },
    Zoned {
        dt: DateTime<Tz>,
    },
    Floating {
        naive: NaiveDateTime,
        utc: DateTime<Utc>,
    },
}

impl ParsedIcsTime {
    fn to_utc(&self) -> DateTime<Utc> {
        match self {
            ParsedIcsTime::AllDay { utc, .. } => *utc,
            ParsedIcsTime::Zoned { dt } => dt.with_timezone(&Utc),
            ParsedIcsTime::Floating { utc, .. } => *utc,
        }
    }

    fn is_all_day(&self) -> bool {
        matches!(self, ParsedIcsTime::AllDay { .. })
    }

    fn plain_date(&self) -> Option<String> {
        match self {
            ParsedIcsTime::AllDay { date, .. } => Some(date.format("%Y-%m-%d").to_string()),
            _ => None,
        }
    }
}

fn local_naive_to_utc(ndt: NaiveDateTime) -> DateTime<Utc> {
    Local
        .from_local_datetime(&ndt)
        .earliest()
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&ndt))
}

fn parse_ics_datetime(
    val: &str,
    params: &HashMap<String, String>,
    warnings: &mut Vec<String>,
) -> Option<ParsedIcsTime> {
    let clean = val.trim();
    let is_date_only = params
        .get("VALUE")
        .map(|v| v.eq_ignore_ascii_case("DATE"))
        .unwrap_or(false)
        || (clean.len() == 8 && clean.chars().all(|c| c.is_ascii_digit()));

    if is_date_only && clean.len() >= 8 {
        let d = NaiveDate::parse_from_str(&clean[..8], "%Y%m%d").ok()?;
        let ndt = d.and_hms_opt(0, 0, 0)?;
        return Some(ParsedIcsTime::AllDay {
            date: d,
            utc: local_naive_to_utc(ndt),
        });
    }

    if let Some(stripped) = clean.strip_suffix('Z') {
        let ndt = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S").ok()?;
        return Some(ParsedIcsTime::Zoned {
            dt: Tz::UTC.from_utc_datetime(&ndt),
        });
    }

    let ndt = NaiveDateTime::parse_from_str(clean, "%Y%m%dT%H%M%S").ok()?;
    if let Some(tzid) = params.get("TZID") {
        if let Some(tz) = resolve_timezone_checked(tzid) {
            let dt = tz
                .from_local_datetime(&ndt)
                .earliest()
                .unwrap_or_else(|| Tz::UTC.from_utc_datetime(&ndt));
            return Some(ParsedIcsTime::Zoned { dt });
        } else {
            let msg = format!("Unknown timezone \"{tzid}\"; shown in local time.");
            if !warnings.contains(&msg) {
                warnings.push(msg);
            }
            return Some(ParsedIcsTime::Floating {
                naive: ndt,
                utc: local_naive_to_utc(ndt),
            });
        }
    }

    // Floating datetime (no Z, no TZID): RFC 5545 specifies local wall-clock time
    Some(ParsedIcsTime::Floating {
        naive: ndt,
        utc: local_naive_to_utc(ndt),
    })
}

struct RawVEvent {
    uid: String,
    summary: String,
    description: String,
    location: String,
    url: String,
    conference: String,
    x_google_conference: String,
    status: String,
    declined_emails: Vec<String>,
    dtstart: Option<ParsedIcsTime>,
    dtend: Option<ParsedIcsTime>,
    rrule: Option<String>,
    exdates: Vec<DateTime<Utc>>,
    recurrence_id: Option<DateTime<Utc>>,
}

pub struct ParsedIcsOutput {
    pub events: Vec<CalendarEvent>,
    pub warnings: Vec<String>,
}

/// Parses an RFC 5545 iCalendar document and expands recurring events
/// from 1 month before `now` to 3 months after `now` (capped).
pub fn parse_ics(
    raw: &str,
    calendar_id: &str,
    calendar_name: &str,
    calendar_color: &str,
    now: DateTime<Utc>,
) -> Vec<CalendarEvent> {
    parse_ics_with_warnings(raw, calendar_id, calendar_name, calendar_color, now).events
}

pub fn parse_ics_with_warnings(
    raw: &str,
    calendar_id: &str,
    calendar_name: &str,
    calendar_color: &str,
    now: DateTime<Utc>,
) -> ParsedIcsOutput {
    let window_start = now - Duration::days(31);
    let window_end = now + Duration::days(93);

    let lines = unfold_ics_lines(raw);
    let mut in_vevent = false;
    let mut in_valarm = false;
    let mut raw_events: Vec<RawVEvent> = Vec::new();
    let mut cur: Option<RawVEvent> = None;
    let mut warnings: Vec<String> = Vec::new();
    let mut owner_email: Option<String> = if calendar_name.contains('@') {
        Some(calendar_name.trim().to_ascii_lowercase())
    } else {
        None
    };

    for line in lines {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VALARM") {
            in_valarm = true;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VALARM") {
            in_valarm = false;
            continue;
        }
        if in_valarm {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_vevent = true;
            cur = Some(RawVEvent {
                uid: String::new(),
                summary: String::new(),
                description: String::new(),
                location: String::new(),
                url: String::new(),
                conference: String::new(),
                x_google_conference: String::new(),
                status: String::new(),
                declined_emails: Vec::new(),
                dtstart: None,
                dtend: None,
                rrule: None,
                exdates: Vec::new(),
                recurrence_id: None,
            });
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VEVENT") {
            in_vevent = false;
            if let Some(ev) = cur.take() {
                raw_events.push(ev);
            }
            continue;
        }
        if !in_vevent {
            if let Some((name, _params, val)) = parse_prop_line(&line) {
                if name == "X-WR-CALNAME" && owner_email.is_none() && val.contains('@') {
                    owner_email = Some(val.trim().to_ascii_lowercase());
                }
            }
            continue;
        }
        let Some(ev) = cur.as_mut() else { continue };
        let Some((name, params, val)) = parse_prop_line(&line) else {
            continue;
        };
        match name.as_str() {
            "UID" => ev.uid = val.trim().to_string(),
            "SUMMARY" => ev.summary = unescape_ics_text(&val),
            "DESCRIPTION" => ev.description = unescape_ics_text(&val),
            "LOCATION" => ev.location = unescape_ics_text(&val),
            "URL" => ev.url = val.trim().to_string(),
            "CONFERENCE" => ev.conference = val.trim().to_string(),
            "X-GOOGLE-CONFERENCE" => ev.x_google_conference = val.trim().to_string(),
            "STATUS" => ev.status = val.trim().to_uppercase(),
            "ATTENDEE" => {
                if params
                    .get("PARTSTAT")
                    .map(|p| p.eq_ignore_ascii_case("DECLINED"))
                    .unwrap_or(false)
                {
                    let email = val
                        .trim()
                        .strip_prefix("mailto:")
                        .or_else(|| val.trim().strip_prefix("MAILTO:"))
                        .unwrap_or(val.trim())
                        .to_ascii_lowercase();
                    if !email.is_empty() {
                        ev.declined_emails.push(email);
                    }
                }
            }
            "DTSTART" => ev.dtstart = parse_ics_datetime(&val, &params, &mut warnings),
            "DTEND" => ev.dtend = parse_ics_datetime(&val, &params, &mut warnings),
            "RRULE" => ev.rrule = Some(val.trim().to_string()),
            "EXDATE" => {
                for piece in val.split(',') {
                    if let Some(dt) = parse_ics_datetime(piece, &params, &mut warnings) {
                        ev.exdates.push(dt.to_utc());
                    }
                }
            }
            "RECURRENCE-ID" => {
                if let Some(dt) = parse_ics_datetime(&val, &params, &mut warnings) {
                    ev.recurrence_id = Some(dt.to_utc());
                }
            }
            _ => {}
        }
    }

    // Collect overrides (RECURRENCE-ID) by UID so we suppress the master occurrence
    let mut overridden: HashMap<String, HashSet<i64>> = HashMap::new();
    for ev in &raw_events {
        if let Some(rec_id) = ev.recurrence_id {
            overridden
                .entry(ev.uid.clone())
                .or_default()
                .insert(rec_id.timestamp());
        }
    }

    let mut out = Vec::new();
    for (idx, ev) in raw_events.into_iter().enumerate() {
        if ev.status == "CANCELLED" {
            continue;
        }
        let Some(start_parsed) = ev.dtstart else {
            continue;
        };
        let all_day = start_parsed.is_all_day();
        let start_utc = start_parsed.to_utc();
        let duration = match &ev.dtend {
            Some(end_parsed) if end_parsed.to_utc() > start_utc => {
                end_parsed.to_utc().signed_duration_since(start_utc)
            }
            _ => {
                if all_day {
                    Duration::days(1)
                } else {
                    Duration::minutes(30)
                }
            }
        };
        let uid = if ev.uid.is_empty() {
            format!("evt-{idx}")
        } else {
            ev.uid.clone()
        };
        let title = if ev.summary.trim().is_empty() {
            "(No title)".to_string()
        } else {
            ev.summary.trim().to_string()
        };
        let is_declined = match &owner_email {
            Some(me) => ev.declined_emails.iter().any(|e| e == me),
            None => false,
        };
        let (join_url, other_url) = extract_meeting_links(&[
            &ev.conference,
            &ev.x_google_conference,
            &ev.url,
            &ev.location,
            &ev.description,
        ]);

        if let Some(ref rrule_str) = ev.rrule {
            let spec = match &start_parsed {
                ParsedIcsTime::Zoned { dt } => format!(
                    "DTSTART;TZID={}:{}\nRRULE:{}",
                    dt.timezone().name(),
                    dt.format("%Y%m%dT%H%M%S"),
                    rrule_str
                ),
                ParsedIcsTime::Floating { naive, .. } => format!(
                    "DTSTART:{}Z\nRRULE:{}",
                    naive.format("%Y%m%dT%H%M%S"),
                    rrule_str
                ),
                ParsedIcsTime::AllDay { date, .. } => format!(
                    "DTSTART:{}T000000Z\nRRULE:{}",
                    date.format("%Y%m%d"),
                    rrule_str
                ),
            };
            match RRuleSet::from_str(&spec) {
                Ok(mut set) => {
                    for ex in &ev.exdates {
                        set = set.exdate(ex.with_timezone(&RRuleTz::UTC));
                    }
                    let after = window_start.with_timezone(&RRuleTz::UTC);
                    let before = window_end.with_timezone(&RRuleTz::UTC);
                    let result = set.after(after).before(before).all(MAX_RRULE_INSTANCES);
                    let ov_set = overridden.get(&uid);
                    for (occ_i, occ) in result.dates.into_iter().enumerate() {
                        let (occ_utc, occ_start_date, occ_end_date) = match &start_parsed {
                            ParsedIcsTime::Zoned { .. } => (occ.with_timezone(&Utc), None, None),
                            ParsedIcsTime::Floating { .. } => {
                                let ndt = occ.naive_utc();
                                (local_naive_to_utc(ndt), None, None)
                            }
                            ParsedIcsTime::AllDay { .. } => {
                                let d = occ.date_naive();
                                let days = (duration.num_days()).max(1);
                                let end_d = d + Duration::days(days);
                                (
                                    local_naive_to_utc(d.and_hms_opt(0, 0, 0).unwrap()),
                                    Some(d.format("%Y-%m-%d").to_string()),
                                    Some(end_d.format("%Y-%m-%d").to_string()),
                                )
                            }
                        };
                        if let Some(set_ts) = ov_set {
                            if set_ts.contains(&occ_utc.timestamp()) {
                                continue;
                            }
                        }
                        let occ_end = occ_utc + duration;
                        out.push(CalendarEvent {
                            id: format!("{calendar_id}:{uid}:{occ_i}"),
                            uid: uid.clone(),
                            calendar_id: calendar_id.to_string(),
                            calendar_name: calendar_name.to_string(),
                            calendar_color: calendar_color.to_string(),
                            title: title.clone(),
                            start_ms: occ_utc.timestamp_millis(),
                            end_ms: occ_end.timestamp_millis(),
                            start_date: occ_start_date,
                            end_date: occ_end_date,
                            all_day,
                            location: ev.location.clone(),
                            description: ev.description.clone(),
                            join_url: join_url.clone(),
                            other_url: other_url.clone(),
                            declined: is_declined,
                            local: false,
                        });
                    }
                    continue;
                }
                Err(_) => {
                    let msg = format!("Could not expand repeat rule for \"{title}\".");
                    if !warnings.contains(&msg) {
                        warnings.push(msg);
                    }
                }
            }
        }

        // Single event or RECURRENCE-ID override
        let end_utc = start_utc + duration;
        if end_utc < window_start || start_utc > window_end {
            continue;
        }
        let start_date = start_parsed.plain_date();
        let end_date = if all_day {
            ev.dtend
                .as_ref()
                .and_then(|e| e.plain_date())
                .or_else(|| {
                    if let ParsedIcsTime::AllDay { date, .. } = &start_parsed {
                        Some((*date + Duration::days(1)).format("%Y-%m-%d").to_string())
                    } else {
                        None
                    }
                })
        } else {
            None
        };
        out.push(CalendarEvent {
            id: format!("{calendar_id}:{uid}:{}", start_utc.timestamp()),
            uid,
            calendar_id: calendar_id.to_string(),
            calendar_name: calendar_name.to_string(),
            calendar_color: calendar_color.to_string(),
            title,
            start_ms: start_utc.timestamp_millis(),
            end_ms: end_utc.timestamp_millis(),
            start_date,
            end_date,
            all_day,
            location: ev.location,
            description: ev.description,
            join_url,
            other_url,
            declined: is_declined,
            local: false,
        });
    }

    out.sort_by_key(|e| (e.start_ms, e.end_ms));
    let _ = now.year();
    ParsedIcsOutput {
        events: out,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_url_rejects_lookalike_hosts_and_http() {
        assert!(is_allowed_join_url("https://meet.google.com/abc-defg-hij").is_some());
        assert!(is_allowed_join_url("https://us02web.zoom.us/j/123456").is_some());
        assert!(is_allowed_join_url("https://teams.microsoft.com/l/meetup-join/xyz").is_some());
        assert!(is_allowed_join_url("https://company.webex.com/meet/room").is_some());

        // Must be rejected!
        assert!(is_allowed_join_url("https://meet.google.com.example.com/abc").is_none());
        assert!(is_allowed_join_url("http://meet.google.com/abc").is_none());
        assert!(is_allowed_join_url("https://evilzoom.us/j/123").is_none());
    }

    #[test]
    fn blocks_local_network_and_redirects() {
        assert!(validate_public_https_url("https://localhost/cal.ics").is_err());
        assert!(validate_public_https_url("https://127.0.0.1/cal.ics").is_err());
        assert!(validate_public_https_url("https://192.168.1.5/cal.ics").is_err());
        assert!(validate_public_https_url("https://10.0.0.1/cal.ics").is_err());
        assert!(validate_public_https_url("http://calendar.google.com/cal.ics").is_err());
        assert!(normalize_ics_url("webcal://calendar.google.com/a.ics")
            .unwrap()
            .starts_with("https://"));
    }

    #[test]
    fn parses_rrule_dst_exdate_override_outlook_tz_and_persian() {
        let ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:standup-1\r\n\
SUMMARY:جلسه روزانه تیم\r\n\
DTSTART;TZID=Eastern Standard Time:20260306T090000\r\n\
DTEND;TZID=Eastern Standard Time:20260306T093000\r\n\
RRULE:FREQ=DAILY;COUNT=5\r\n\
EXDATE;TZID=Eastern Standard Time:20260307T090000\r\n\
X-GOOGLE-CONFERENCE:https://meet.google.com/aaa-bbbb-ccc\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:standup-1\r\n\
RECURRENCE-ID;TZID=Eastern Standard Time:20260308T090000\r\n\
SUMMARY:Moved standup\r\n\
DTSTART;TZID=Eastern Standard Time:20260308T110000\r\n\
DTEND;TZID=Eastern Standard Time:20260308T113000\r\n\
DESCRIPTION:Fake link https://meet.google.com.example.com/phish\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:allday-1\r\n\
SUMMARY:Holiday\r\n\
DTSTART;VALUE=DATE:20260310\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:cancelled-1\r\n\
STATUS:CANCELLED\r\n\
SUMMARY:Cancelled event\r\n\
DTSTART:20260311T100000Z\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

        let now = Utc.with_ymd_and_hms(2026, 3, 5, 12, 0, 0).unwrap();
        let events = parse_ics(ics, "c1", "Work", "#86efac", now);

        // 5 daily occurrences - 1 EXDATE (Mar 7) - 1 overridden (Mar 8) + 1 moved override (Mar 8 11:00) + 1 all-day = 5
        // Cancelled event must be excluded
        assert!(!events.iter().any(|e| e.title == "Cancelled event"));
        assert!(events.iter().any(|e| e.title == "جلسه روزانه تیم" && e.join_url.as_deref() == Some("https://meet.google.com/aaa-bbbb-ccc")));
        let moved = events.iter().find(|e| e.title == "Moved standup").expect("moved override");
        assert!(moved.join_url.is_none(), "lookalike host must not get Join button");
        assert!(events.iter().any(|e| e.title == "Holiday" && e.all_day));

        // Verify DST shift on America/New_York (Mar 8 2026 is DST spring-forward):
        // Mar 6 09:00 EST = 14:00 UTC; Mar 9 09:00 EDT = 13:00 UTC
        let mar6 = events.iter().find(|e| e.start_ms == Utc.with_ymd_and_hms(2026, 3, 6, 14, 0, 0).unwrap().timestamp_millis());
        let mar9 = events.iter().find(|e| e.start_ms == Utc.with_ymd_and_hms(2026, 3, 9, 13, 0, 0).unwrap().timestamp_millis());
        assert!(mar6.is_some(), "Mar 6 should be 14:00 UTC (EST)");
        assert!(mar9.is_some(), "Mar 9 should be 13:00 UTC (EDT after DST)");
    }

    #[test]
    fn blocks_ipv4_mapped_ipv6_private_addresses() {
        let mapped_loopback: IpAddr = "::ffff:127.0.0.1".parse().unwrap();
        let mapped_lan: IpAddr = "::ffff:192.168.1.10".parse().unwrap();
        let mapped_public: IpAddr = "::ffff:93.184.216.34".parse().unwrap();
        assert!(is_private_or_local_ip(mapped_loopback));
        assert!(is_private_or_local_ip(mapped_lan));
        assert!(!is_private_or_local_ip(mapped_public));
    }

    #[test]
    fn warns_on_unknown_tz_and_bad_rrule_and_scopes_declined_to_owner() {
        let ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
X-WR-CALNAME:owner@example.com\r\n\
BEGIN:VEVENT\r\n\
UID:u1\r\n\
SUMMARY:Unknown TZ meeting\r\n\
DTSTART;TZID=Mars/Olympus_Mons:20260306T100000\r\n\
ATTENDEE;PARTSTAT=DECLINED:mailto:other@example.com\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:u2\r\n\
SUMMARY:Owner declined\r\n\
DTSTART:20260306T120000Z\r\n\
ATTENDEE;PARTSTAT=DECLINED:mailto:owner@example.com\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:u3\r\n\
SUMMARY:Broken repeat\r\n\
DTSTART:20260306T140000Z\r\n\
RRULE:FREQ=BOGUS_FREQ;COUNT=5\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:u4\r\n\
SUMMARY:Multi-day retreat\r\n\
DTSTART;VALUE=DATE:20260310\r\n\
DTEND;VALUE=DATE:20260313\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

        let now = Utc.with_ymd_and_hms(2026, 3, 5, 12, 0, 0).unwrap();
        let res = parse_ics_with_warnings(ics, "c1", "Work", "#86efac", now);
        assert!(res.warnings.iter().any(|w| w.contains("Mars/Olympus_Mons")));
        assert!(res.warnings.iter().any(|w| w.contains("Broken repeat")));

        let other_declined = res.events.iter().find(|e| e.uid == "u1").unwrap();
        assert!(!other_declined.declined, "another attendee declining must not mark event declined");

        let owner_declined = res.events.iter().find(|e| e.uid == "u2").unwrap();
        assert!(owner_declined.declined, "owner declining must mark event declined");

        let allday = res.events.iter().find(|e| e.uid == "u4").unwrap();
        assert_eq!(allday.start_date.as_deref(), Some("2026-03-10"));
        assert_eq!(allday.end_date.as_deref(), Some("2026-03-13"));
    }

    #[test]
    fn damaged_calendars_json_recovers_backup_and_preserves_files() {
        let dir = std::env::temp_dir().join(format!("par-cal-dmg-{}", now_unix_ms()));
        let _ = fs::create_dir_all(&dir);
        let mut store = CalendarStore::load_from_dir(dir.clone());
        store
            .add_local_event(CalendarEvent {
                id: "ev1".into(),
                uid: "ev1".into(),
                calendar_id: "local".into(),
                calendar_name: "My calendar".into(),
                calendar_color: "#7dd3fc".into(),
                title: "Dentist".into(),
                start_ms: 1_700_000_000_000,
                end_ms: 1_700_001_800_000,
                start_date: None,
                end_date: None,
                all_day: false,
                location: String::new(),
                description: String::new(),
                join_url: None,
                other_url: None,
                declined: false,
                local: true,
            })
            .unwrap();
        // Second save creates calendars.bak.json
        store.save().unwrap();

        // Corrupt primary
        fs::write(dir.join("calendars.json"), "{ corrupted").unwrap();
        let mut recovered = CalendarStore::load_from_dir(dir.clone());
        assert!(recovered.loaded_from_backup);
        assert!(recovered.current.local_events.iter().any(|e| e.title == "Dentist"));
        assert!(dir.join("calendars.damaged.json").exists());
        // Saving after backup recovery must NOT overwrite calendars.bak.json with corrupted data
        recovered.save().unwrap();
        let bak_ok = serde_json::from_str::<CalendarStoreData>(
            &fs::read_to_string(dir.join("calendars.bak.json")).unwrap(),
        )
        .is_ok();
        assert!(bak_ok);

        // Corrupt BOTH primary and backup: must refuse to overwrite with defaults
        fs::write(dir.join("calendars.json"), "{ corrupted1").unwrap();
        fs::write(dir.join("calendars.bak.json"), "{ corrupted2").unwrap();
        let mut locked = CalendarStore::load_from_dir(dir.clone());
        assert!(locked.read_only_due_to_damage);
        assert!(locked.save().is_err());

        let _ = fs::remove_dir_all(dir);
    }
}
