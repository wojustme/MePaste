use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use chrono::{Duration, Utc};
use mepaste_core::ipc::{
    events, ClipboardRecordDto, HistoryStateDto, HotKeyDto, RunningApplicationDto,
    SelectRecordResultDto, SettingsDto,
};
use mepaste_core::*;
use tempfile::TempDir;
use uuid::Uuid;

// ============================================================================
// Test Helpers & Mock Backends
// ============================================================================

fn text_record(text: &str) -> ClipboardRecord {
    text_record_at(text, Utc::now())
}

fn text_record_at(text: &str, created_at: chrono::DateTime<Utc>) -> ClipboardRecord {
    ClipboardRecord::with_metadata(
        Uuid::new_v4(),
        created_at,
        vec![ClipboardPayload::utf8_text(0, text)],
        false,
        None,
    )
}

/// Builds a minimal valid PNG header with arbitrary `(width, height)` pixel dimensions.
fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(33);
    bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    bytes.extend_from_slice(&13u32.to_be_bytes()); // IHDR length
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]); // bit depth, color type, compression, filter, interlace
    bytes.extend_from_slice(&[0, 0, 0, 0]); // placeholder CRC
    bytes
}

fn image_payload(width: u32, height: u32) -> ClipboardPayload {
    ClipboardPayload::new(0, payload_types::PNG, png_bytes(width, height))
}

#[derive(Default)]
struct MockClipboard {
    seq: AtomicU32,
    written_text: Mutex<Option<String>>,
    written_record: Mutex<Option<ClipboardRecord>>,
    fail_writes: AtomicBool,
}

impl MockClipboard {
    fn new(initial_text: &str) -> Self {
        Self {
            seq: AtomicU32::new(1),
            written_text: Mutex::new(Some(initial_text.to_string())),
            written_record: Mutex::new(None),
            fail_writes: AtomicBool::new(false),
        }
    }

    fn current_text(&self) -> Option<String> {
        self.written_text.lock().unwrap().clone()
    }

    fn current_record(&self) -> Option<ClipboardRecord> {
        self.written_record.lock().unwrap().clone()
    }

    fn simulate_external_change(&self, text: &str) -> u32 {
        *self.written_text.lock().unwrap() = Some(text.to_string());
        *self.written_record.lock().unwrap() = None;
        self.seq.fetch_add(1, Ordering::SeqCst) + 1
    }
}

impl ClipboardBackend for MockClipboard {
    fn sequence_number(&self) -> u32 {
        self.seq.load(Ordering::SeqCst)
    }

    fn read_current(&self) -> CoreResult<Option<RawClipboardSnapshot>> {
        Ok(None)
    }

    fn write_record(&self, record: &ClipboardRecord) -> CoreResult<()> {
        if self.fail_writes.load(Ordering::SeqCst) {
            return Err(CoreError::Clipboard("simulated failure".into()));
        }
        *self.written_text.lock().unwrap() = record.plain_text().map(ToString::to_string);
        *self.written_record.lock().unwrap() = Some(record.clone());
        self.seq.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn write_plain_text(&self, text: &str) -> CoreResult<()> {
        if self.fail_writes.load(Ordering::SeqCst) {
            return Err(CoreError::Clipboard("simulated failure".into()));
        }
        *self.written_text.lock().unwrap() = Some(text.to_string());
        *self.written_record.lock().unwrap() = None;
        self.seq.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct MockHotKeyBackend {
    reject_key_codes: Mutex<HashSet<u32>>,
    registered: Mutex<Vec<HotKey>>,
}

impl MockHotKeyBackend {
    fn new() -> Self {
        Self {
            reject_key_codes: Mutex::new(HashSet::new()),
            registered: Mutex::new(Vec::new()),
        }
    }
}

impl HotKeyBackend for MockHotKeyBackend {
    fn register(&self, hot_key: &HotKey) -> CoreResult<()> {
        if self
            .reject_key_codes
            .lock()
            .unwrap()
            .contains(&hot_key.key_code)
        {
            return Err(CoreError::HotKeyRegistrationFailed("in use".into()));
        }
        self.registered.lock().unwrap().push(hot_key.clone());
        Ok(())
    }

    fn unregister(&self) -> CoreResult<()> {
        Ok(())
    }
}

struct MockDirectPasteBackend {
    authorized: AtomicBool,
    own_pid: u32,
    foreground: Mutex<Option<WindowIdentity>>,
    modifiers_released: AtomicBool,
    focus_checks: AtomicUsize,
    pasted_targets: Mutex<Vec<WindowIdentity>>,
}

impl MockDirectPasteBackend {
    fn new(own_pid: u32, foreground: Option<WindowIdentity>) -> Self {
        Self {
            authorized: AtomicBool::new(true),
            own_pid,
            foreground: Mutex::new(foreground),
            modifiers_released: AtomicBool::new(true),
            focus_checks: AtomicUsize::new(0),
            pasted_targets: Mutex::new(Vec::new()),
        }
    }
}

impl DirectPasteBackend for MockDirectPasteBackend {
    fn is_authorized(&self) -> bool {
        self.authorized.load(Ordering::SeqCst)
    }

    fn own_process_id(&self) -> u32 {
        self.own_pid
    }

    fn foreground_window(&self) -> Option<WindowIdentity> {
        self.focus_checks.fetch_add(1, Ordering::SeqCst);
        *self.foreground.lock().unwrap()
    }

    fn are_modifiers_released(&self) -> bool {
        self.modifiers_released.load(Ordering::SeqCst)
    }

    fn restore_focus(&self, _target: WindowIdentity) -> CoreResult<()> {
        Ok(())
    }

    fn send_paste_shortcut(&self, target: WindowIdentity) -> CoreResult<()> {
        self.pasted_targets.lock().unwrap().push(target);
        Ok(())
    }
}

// ============================================================================
// 1. ClipboardRecord Tests (parity with ClipboardRecordTests.swift)
// ============================================================================

#[test]
fn test_search_ignores_case_diacritics_and_surrounding_whitespace() {
    let record = text_record("CAFÉ résumé\n剪贴板历史");
    assert!(record.matches_search_str("  cafe  "));
    assert!(record.matches_search_str("RESUME"));
    assert!(record.matches_search_str("剪贴板"));
    assert!(record.matches_search_str(" \n "));
    assert!(!record.matches_search_str("missing"));
}

#[test]
fn test_long_text_preview_is_bounded_without_truncating_payload_or_search() {
    let text = "长文本🙂".repeat(10_000) + "unique-search-tail";
    let record = text_record(&text);
    assert!(record.is_preview_truncated());
    assert_eq!(
        record.preview_text().unwrap().chars().count(),
        ClipboardRecord::PREVIEW_CHARACTER_LIMIT + 1
    );
    assert!(record.title().chars().count() <= 161);
    assert_eq!(record.plain_text(), Some(text.as_str()));
    assert_eq!(
        record.payload_for(payload_types::UTF8_TEXT),
        Some(text.as_bytes())
    );
    assert!(record.matches_search_str("UNIQUE-search-TAIL"));
    assert_eq!(record.subtitle(), format!("{} 个字符", text.chars().count()));
}

#[test]
fn test_text_title_uses_first_nonempty_line_and_short_preview_unchanged() {
    let record = text_record(" \n标题\n正文\n");
    assert_eq!(record.kind(), ClipboardKind::Text);
    assert_eq!(record.title(), "标题");
    assert_eq!(record.preview_text(), record.plain_text());
    assert!(!record.is_preview_truncated());
    assert_eq!(text_record("\n \t").title(), "空文本");
}

#[test]
fn test_image_metadata_does_not_require_full_decode() {
    let record = ClipboardRecord::new(vec![image_payload(1200, 600)]);
    assert_eq!(record.kind(), ClipboardKind::Image);
    assert_eq!(record.title(), "图片");
    assert_eq!(record.subtitle(), "1200 × 600");
    assert!(record.image_data().is_some());
    assert!(record.matches_search_str("1200"));
    assert!(record.matches_search_str("PUBLIC.PNG"));
    let data_url = record.image_data_url().unwrap();
    assert!(data_url.starts_with("data:image/png;base64,"));
}

#[test]
fn test_invalid_image_falls_back_to_text() {
    let record = ClipboardRecord::new(vec![
        ClipboardPayload::new(0, payload_types::PNG, vec![]),
        ClipboardPayload::utf8_text(0, "fallback"),
    ]);
    assert_eq!(record.kind(), ClipboardKind::Text);
    assert!(record.image_data().is_none());
    assert_eq!(record.title(), "fallback");
}

#[test]
fn test_file_names_remain_searchable() {
    let record = ClipboardRecord::new(vec![
        ClipboardPayload::new(
            0,
            payload_types::FILE_URL,
            b"file:///tmp/Caf%C3%A9.txt".to_vec(),
        ),
        ClipboardPayload::new(
            1,
            payload_types::FILE_URL,
            b"file:///tmp/report.pdf".to_vec(),
        ),
    ]);
    assert_eq!(record.kind(), ClipboardKind::Files);
    assert_eq!(record.file_urls().len(), 2);
    assert_eq!(record.subtitle(), "2 个文件");
    assert!(record.matches_search_str("CAFE.TXT"));
    assert!(record.matches_search_str("report.pdf"));
}

#[test]
fn test_legacy_macos_json_round_trip_excludes_derived_caches() {
    let original = text_record("历史数据 Café");
    let apple_secs = (original.created_at.timestamp() as f64
        + original.created_at.timestamp_subsec_nanos() as f64 / 1_000_000_000.0)
        - models::APPLE_REFERENCE_EPOCH_OFFSET_SECS;

    let legacy_json = serde_json::json!([
        {
            "id": original.id.to_string(),
            "createdAt": apple_secs,
            "payloads": [
                {
                    "itemIndex": 0,
                    "type": payload_types::UTF8_TEXT,
                    "data": BASE64_STANDARD.encode("历史数据 Café".as_bytes())
                }
            ]
        }
    ]);
    let legacy_bytes = serde_json::to_vec(&legacy_json).unwrap();
    let decoded: Vec<ClipboardRecord> = serde_json::from_slice(&legacy_bytes).unwrap();
    assert_eq!(decoded, vec![original.clone()]);
    assert!(decoded[0].matches_search_str("CAFE"));

    let reencoded = serde_json::to_value(&decoded).unwrap();
    let obj = reencoded[0].as_object().unwrap();
    let keys: HashSet<&str> = obj.keys().map(String::as_str).collect();
    assert_eq!(keys, HashSet::from(["id", "createdAt", "payloads"]));

    // Also verify ISO-8601 string timestamps decode cleanly
    let iso_json = serde_json::json!({
        "id": original.id.to_string(),
        "createdAt": original.created_at.to_rfc3339(),
        "payloads": [
            {
                "itemIndex": 0,
                "type": payload_types::UTF8_TEXT,
                "data": BASE64_STANDARD.encode("历史数据 Café".as_bytes())
            }
        ],
        "isFavorite": true
    });
    let from_iso: ClipboardRecord = serde_json::from_value(iso_json).unwrap();
    assert!(from_iso.is_favorite);
    assert_eq!(from_iso.plain_text(), Some("历史数据 Café"));
}

#[test]
fn test_deduplication_ignores_payload_ordering_but_not_item_indexes() {
    let first = ClipboardPayload::utf8_text(0, "text");
    let second = ClipboardPayload::new(0, payload_types::HTML, b"<p>text</p>".to_vec());
    let record = ClipboardRecord::new(vec![first.clone(), second.clone()]);

    assert!(record.has_same_content(&ClipboardRecord::new(vec![second.clone(), first.clone()])));
    assert!(!record.has_same_content(&ClipboardRecord::new(vec![
        ClipboardPayload::new(1, first.payload_type, first.data),
        second,
    ])));
}

#[test]
fn test_multi_token_search_matches_out_of_order_terms() {
    let record = text_record("swift build --configuration release");
    assert!(record.matches_search_str("swift release"));
    assert!(record.matches_search_str("release swift"));
    assert!(!record.matches_search_str("swift debug"));
}

#[test]
fn test_detects_web_urls_hex_colors_and_code_snippets() {
    let link = text_record("https://apple.com/macos");
    assert_eq!(link.detected_url(), Some("https://apple.com/macos"));
    assert!(link.detected_color().is_none());

    let color = text_record("#3b82f6");
    assert_eq!(color.detected_color().unwrap().hex, "#3B82F6");
    assert!(color.detected_url().is_none());

    let short_color = text_record("#f0a");
    assert_eq!(short_color.detected_color().unwrap().hex, "#F0A");

    let code = text_record("func greet() -> String { return \"hi\" }");
    assert!(code.is_code_like());
}

// ============================================================================
// 2. PlainTextConverter Tests (parity with PlainTextTests.swift)
// ============================================================================

#[test]
fn test_multiple_text_items_become_newline_separated_in_original_order() {
    let payloads = vec![
        ClipboardPayload::utf8_text(2, "third"),
        ClipboardPayload::utf8_text(0, "first"),
        ClipboardPayload::new(0, payload_types::HTML, b"<b>first</b>".to_vec()),
        ClipboardPayload::utf8_text(1, "second"),
    ];
    let record = ClipboardRecord::new(payloads);
    assert_eq!(record.plain_text_for_pasting(), Some("first\nsecond\nthird"));
    assert_eq!(record.plain_text(), record.plain_text_for_pasting());
    assert!(record.matches_search_str("third"));
}

#[test]
fn test_rtf_only_record_can_be_pasted_and_searched_as_plain_text() {
    let rtf = br#"{\rtf1\ansi Hello \b world\b0 !}"#.to_vec();
    let record = ClipboardRecord::new(vec![ClipboardPayload::new(
        0,
        payload_types::RTF,
        rtf.clone(),
    )]);
    assert_eq!(record.plain_text_for_pasting(), Some("Hello world!"));
    assert!(record.matches_search_str("hello world"));
    assert_eq!(record.payload_for(payload_types::RTF), Some(rtf.as_slice()));

    // Richer RTF with skipped font table, Unicode escape, and paragraph break
    let rich_rtf =
        br#"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\*\generator Test;}Line 1\par \u20013?\u25991? caf\'e9}"#;
    let decoded = decode_rtf_to_plain_text(rich_rtf).unwrap();
    assert_eq!(decoded, "Line 1\n中文 café");

    // Non-RTF bytes return None
    assert!(decode_rtf_to_plain_text(b"not rtf at all").is_none());
}

#[test]
fn test_utf16_plain_text_conversion() {
    let mut utf16_le = vec![0xFF, 0xFE];
    for unit in "Hello 世界".encode_utf16() {
        utf16_le.extend_from_slice(&unit.to_le_bytes());
    }
    let record = ClipboardRecord::new(vec![ClipboardPayload::new(
        0,
        payload_types::UTF16_TEXT,
        utf16_le,
    )]);
    assert_eq!(record.plain_text_for_pasting(), Some("Hello 世界"));
}

#[test]
fn test_empty_text_remains_valid_plain_text() {
    assert_eq!(text_record("").plain_text_for_pasting(), Some(""));
    assert_eq!(text_record(" \n ").plain_text_for_pasting(), Some(" \n "));
}

#[test]
fn test_mixed_text_and_file_cannot_silently_drop_file() {
    let record = ClipboardRecord::new(vec![
        ClipboardPayload::utf8_text(0, "text"),
        ClipboardPayload::new(
            1,
            payload_types::FILE_URL,
            b"file:///tmp/example.txt".to_vec(),
        ),
    ]);
    assert!(record.plain_text_for_pasting().is_none());
}

#[test]
fn test_unsupported_html_only_record_returns_none() {
    let record = ClipboardRecord::new(vec![ClipboardPayload::new(
        0,
        payload_types::HTML,
        b"<img src='https://example.invalid/secret'><p>text</p>".to_vec(),
    )]);
    assert!(record.plain_text_for_pasting().is_none());
}

#[test]
fn test_favorite_metadata_round_trips_without_persisting_derived_text() {
    let mut record = text_record("favorite");
    record.is_favorite = true;
    let data = serde_json::to_vec(&record).unwrap();
    let decoded: ClipboardRecord = serde_json::from_slice(&data).unwrap();
    assert_eq!(decoded, record);
    assert!(decoded.is_favorite);
    assert_eq!(decoded.plain_text_for_pasting(), Some("favorite"));

    let obj: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&data).unwrap();
    let keys: HashSet<&str> = obj.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        HashSet::from(["id", "createdAt", "payloads", "isFavorite"])
    );
}

// ============================================================================
// 3. HistoryStore & SettingsStore Tests (parity with ServiceTests.swift)
// ============================================================================

#[test]
fn test_history_store_round_trip_and_empty_history() {
    let temp = TempDir::new().unwrap();
    let store = HistoryStore::new(temp.path().to_path_buf());
    assert!(store.load().unwrap().is_empty());

    let records = vec![
        text_record("Café"),
        ClipboardRecord::new(vec![image_payload(1200, 600)]),
    ];
    store.save(&records).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded, records);
    assert!(loaded[0].matches_search_str("cafe"));
    assert_eq!(loaded[1].subtitle(), "1200 × 600");

    store.save(&[]).unwrap();
    assert!(store.load().unwrap().is_empty());
}

#[test]
fn test_history_store_rejects_cancelled_save_without_overwriting() {
    let temp = TempDir::new().unwrap();
    let store = HistoryStore::new(temp.path().to_path_buf());
    let original = vec![text_record("keep")];
    store.save(&original).unwrap();

    let cancelled = AtomicBool::new(true);
    let err = store.save_cancellable(&[], Some(&cancelled)).unwrap_err();
    assert!(matches!(err, CoreError::Cancelled));
    assert_eq!(store.load().unwrap(), original);
}

#[test]
fn test_history_store_offloads_large_payloads_to_blobs_and_prunes_orphans() {
    let temp = TempDir::new().unwrap();
    let store = HistoryStore::new(temp.path().to_path_buf());

    let large_data = vec![0xAB; HistoryStore::EXTERNAL_BLOB_THRESHOLD_BYTES + 4_096];
    let large_record = ClipboardRecord::new(vec![ClipboardPayload::new(
        0,
        "public.data",
        large_data,
    )]);
    let small_record = text_record("small inline payload");

    store
        .save(&[large_record.clone(), small_record.clone()])
        .unwrap();

    let blob_count = std::fs::read_dir(store.blobs_directory()).unwrap().count();
    assert_eq!(blob_count, 1);

    let index_size = std::fs::metadata(store.index_path()).unwrap().len() as usize;
    assert!(index_size < HistoryStore::EXTERNAL_BLOB_THRESHOLD_BYTES);

    let loaded = store.load().unwrap();
    assert_eq!(loaded, vec![large_record, small_record.clone()]);

    // Removing the large record should prune its orphan blob.
    store.save(std::slice::from_ref(&small_record)).unwrap();
    let remaining_blobs = std::fs::read_dir(store.blobs_directory()).unwrap().count();
    assert_eq!(remaining_blobs, 0);
    assert_eq!(store.load().unwrap(), vec![small_record]);
}

#[test]
fn test_history_store_loads_legacy_inline_json_without_migration_errors() {
    let temp = TempDir::new().unwrap();
    let legacy = text_record("legacy inline");
    let raw = serde_json::to_vec(&vec![legacy.clone()]).unwrap();
    std::fs::write(temp.path().join("history.json"), raw).unwrap();

    let store = HistoryStore::new(temp.path().to_path_buf());
    assert_eq!(store.load().unwrap(), vec![legacy]);
}

#[test]
fn test_search_finds_full_content_in_large_history() {
    let records: Vec<ClipboardRecord> = (0..500)
        .map(|i| text_record(&format!("{}needle-{i}", "preview ".repeat(300))))
        .collect();
    let query = SearchQuery::new("needle-499");
    let results = HistorySearch::filter(&records, &query);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, records[499].id);
}

#[test]
fn test_settings_store_round_trip() {
    let temp = TempDir::new().unwrap();
    let store = SettingsStore::new(temp.path().to_path_buf());
    assert_eq!(store.load().unwrap(), AppSettings::default());

    let settings = AppSettings {
        maximum_record_count: 250,
        maximum_age_days: 14,
        paste_to_active_application: false,
        is_capture_paused: true,
        launch_at_login: true,
        excluded_applications: vec![
            ExcludedApplication::new("KeePassXC.exe", "KeePassXC").unwrap(),
        ],
        ..Default::default()
    };

    store.save(&settings).unwrap();
    assert_eq!(store.load().unwrap(), settings);
}

// ============================================================================
// 4. AppState Workflow, Retention, Favorites & Navigation Tests
// ============================================================================

#[test]
fn test_move_selection_skips_outside_filtered_records() {
    let mut state = AppState::default();
    let now = Utc::now();
    let first = text_record_at("match first", now);
    let hidden = text_record_at("unrelated", now + Duration::seconds(1));
    let last = text_record_at("match last", now + Duration::seconds(2));

    state.insert_record(first.clone(), now + Duration::seconds(3));
    state.insert_record(hidden, now + Duration::seconds(3));
    state.insert_record(last.clone(), now + Duration::seconds(3));

    state.set_search_text("match".into());
    assert_eq!(state.filtered_ids(), &[last.id, first.id]);
    assert_eq!(state.selected_record_id(), Some(last.id));

    state.move_selection(1);
    assert_eq!(state.selected_record_id(), Some(first.id));
    state.move_selection(1);
    assert_eq!(state.selected_record_id(), Some(first.id));
    state.move_selection(-1);
    assert_eq!(state.selected_record_id(), Some(last.id));
}

#[test]
fn test_deleting_selected_search_result_selects_remaining_record() {
    let mut state = AppState::default();
    let now = Utc::now();
    let first = text_record_at("match first", now);
    let second = text_record_at("match second", now + Duration::seconds(1));
    state.insert_record(first.clone(), now + Duration::seconds(2));
    state.insert_record(second.clone(), now + Duration::seconds(2));
    state.set_search_text("match".into());
    assert_eq!(state.selected_record_id(), Some(second.id));

    state.delete_record(second.id);
    assert_eq!(state.filtered_ids(), &[first.id]);
    assert_eq!(state.selected_record_id(), Some(first.id));
}

#[test]
fn test_out_of_order_preparation_keeps_newest_duplicate_and_chronological_order() {
    let mut state = AppState::default();
    let now = Utc::now();
    let newest = text_record_at("duplicate", now);
    let oldest = text_record_at("oldest", now - Duration::seconds(2));
    state.insert_record(newest.clone(), now);
    state.insert_record(oldest.clone(), now);

    // Out-of-order older duplicate must be dropped
    let stale_dup = text_record_at("duplicate", now - Duration::seconds(1));
    assert!(!state.insert_record(stale_dup, now));

    let ids: Vec<Uuid> = state.records().iter().map(|r| r.id).collect();
    assert_eq!(ids, vec![newest.id, oldest.id]);
    assert_eq!(state.selected_record_id(), Some(newest.id));
}

#[test]
fn test_nonmatching_copy_preserves_selection_within_search_results() {
    let mut state = AppState::default();
    let now = Utc::now();
    let first = text_record_at("match first", now);
    let second = text_record_at("match second", now + Duration::seconds(1));
    state.insert_record(first.clone(), now + Duration::seconds(2));
    state.insert_record(second, now + Duration::seconds(2));
    state.set_search_text("match".into());
    state.move_selection(1);
    assert_eq!(state.selected_record_id(), Some(first.id));

    state.insert_record(
        text_record_at("unrelated new copy", now + Duration::seconds(3)),
        now + Duration::seconds(3),
    );
    assert_eq!(state.selected_record_id(), Some(first.id));
}

#[test]
fn test_favorites_survive_age_and_do_not_consume_ordinary_capacity() {
    let mut state = AppState::default();
    let now = Utc::now();
    state.set_retention_policy(1, 1, now);

    let mut fav = text_record_at("permanent", now - Duration::days(365));
    fav.is_favorite = true;
    state.insert_record(fav.clone(), now);
    state.insert_record(text_record_at("older ordinary", now - Duration::seconds(10)), now);
    let latest = text_record_at("latest", now);
    state.insert_record(latest.clone(), now);

    let ids: Vec<Uuid> = state.records().iter().map(|r| r.id).collect();
    assert_eq!(ids, vec![latest.id, fav.id]);
    assert_eq!(state.favorite_count(), 1);
    assert_eq!(state.ordinary_record_count(), 1);
}

#[test]
fn test_unfavoriting_immediately_applies_retention() {
    let mut state = AppState::default();
    let now = Utc::now();
    let mut fav = text_record_at("expired", now - Duration::days(365));
    fav.is_favorite = true;
    state.insert_record(fav.clone(), now);
    assert_eq!(state.records().len(), 1);

    state.toggle_favorite(fav.id, now);
    assert!(state.records().is_empty());
    assert_eq!(state.selected_record_id(), None);
}

#[test]
fn test_recopying_favorite_preserves_favorite_without_duplicates() {
    let mut state = AppState::default();
    let now = Utc::now();
    let original = text_record_at("snippet", now - Duration::seconds(10));
    state.insert_record(original.clone(), now);
    state.toggle_favorite(original.id, now);

    let new_copy = text_record_at("snippet", now);
    state.insert_record(new_copy.clone(), now);
    assert_eq!(state.records().len(), 1);
    assert_eq!(state.records()[0].created_at, new_copy.created_at);
    assert!(state.records()[0].is_favorite);

    // Older re-insert ignored
    assert!(!state.insert_record(original, now));
    assert_eq!(state.favorite_count(), 1);
}

#[test]
fn test_clear_history_preserves_favorites_unless_explicitly_requested() {
    let mut state = AppState::default();
    let now = Utc::now();
    let fav = text_record_at("keep favorite", now);
    state.insert_record(fav.clone(), now);
    state.toggle_favorite(fav.id, now);
    state.insert_record(text_record_at("ordinary", now + Duration::seconds(1)), now + Duration::seconds(1));

    state.clear_history(false);
    assert_eq!(state.records().len(), 1);
    assert_eq!(state.records()[0].id, fav.id);

    state.clear_history(true);
    assert!(state.records().is_empty());
    assert!(state.filtered_ids().is_empty());
}

#[test]
fn test_flush_without_changes_does_not_overwrite_existing_history() {
    let temp = TempDir::new().unwrap();
    let store = HistoryStore::new(temp.path().to_path_buf());
    let existing = vec![text_record("on disk, not loaded yet")];
    store.save(&existing).unwrap();

    let mut state = AppState::default();
    assert!(!state.flush_pending_history(&store).unwrap());
    assert_eq!(store.load().unwrap(), existing);
}

#[test]
fn test_kind_filter_scope_and_quick_paste_index_compose() {
    let mut state = AppState::default();
    let now = Utc::now();
    let text = text_record_at("hello", now);
    let image = ClipboardRecord::with_metadata(
        Uuid::new_v4(),
        now + Duration::seconds(1),
        vec![image_payload(800, 400)],
        false,
        None,
    );
    state.insert_record(text.clone(), now + Duration::seconds(2));
    state.insert_record(image.clone(), now + Duration::seconds(2));

    assert_eq!(state.quick_paste_number(image.id), Some(1));
    assert_eq!(state.quick_paste_number(text.id), Some(2));

    state.set_kind_filter(Some(ClipboardKind::Text));
    assert_eq!(state.filtered_ids(), &[text.id]);
    assert_eq!(state.quick_paste_number(text.id), Some(1));
    assert_eq!(state.quick_paste_number(image.id), None);
    assert_eq!(state.selected_record_id(), Some(text.id));

    state.set_kind_filter(Some(ClipboardKind::Image));
    assert_eq!(state.filtered_ids(), &[image.id]);
    assert_eq!(state.quick_paste_number(image.id), Some(1));
}

#[test]
fn test_plain_text_selection_and_unsupported_plain_text_safety() {
    let mut state = AppState::default();
    let now = Utc::now();
    let clipboard = MockClipboard::new("do not erase");

    let rich = ClipboardRecord::with_metadata(
        Uuid::new_v4(),
        now,
        vec![
            ClipboardPayload::utf8_text(0, "hello"),
            ClipboardPayload::new(0, payload_types::HTML, b"<b>hello</b>".to_vec()),
        ],
        false,
        None,
    );
    let img = ClipboardRecord::with_metadata(
        Uuid::new_v4(),
        now + Duration::seconds(1),
        vec![image_payload(100, 100)],
        false,
        None,
    );
    state.insert_record(rich.clone(), now + Duration::seconds(2));
    state.insert_record(img.clone(), now + Duration::seconds(2));

    // Image is index 0 -> quick paste #1 as plain text must fail without touching clipboard
    let img_outcome = state.quick_paste(1, true, &clipboard, now + Duration::seconds(3));
    assert!(matches!(img_outcome, SelectOutcome::UnsupportedPlainText(_)));
    assert_eq!(clipboard.current_text().as_deref(), Some("do not erase"));
    assert!(state.action_error_message().is_some());

    // Rich text is quick paste #2 -> succeeds as plain text while keeping original HTML in history
    let text_outcome = state.quick_paste(2, true, &clipboard, now + Duration::seconds(4));
    assert!(matches!(
        text_outcome,
        SelectOutcome::Copied {
            should_direct_paste: true,
            ..
        }
    ));
    assert_eq!(clipboard.current_text().as_deref(), Some("hello"));
    assert!(clipboard.current_record().is_none()); // plain text write, no HTML
    assert_eq!(
        state.record_by_id(rich.id).unwrap().payload_for(payload_types::HTML),
        Some(b"<b>hello</b>".as_slice())
    );
}

#[test]
fn test_selecting_older_record_promotes_to_front_and_persists_order() {
    let temp = TempDir::new().unwrap();
    let store = HistoryStore::new(temp.path().to_path_buf());
    let clipboard = MockClipboard::new("");
    let mut state = AppState::default();
    let now = Utc::now();

    let oldest = text_record_at("oldest item", now - Duration::seconds(30));
    let middle = text_record_at("middle item", now - Duration::seconds(20));
    let newest = text_record_at("newest item", now - Duration::seconds(10));
    for r in [&oldest, &middle, &newest] {
        state.insert_record(r.clone(), now);
    }

    assert_eq!(state.filtered_ids(), &[newest.id, middle.id, oldest.id]);

    let outcome = state.select_record(oldest.id, false, true, &clipboard, now);
    assert!(matches!(
        outcome,
        SelectOutcome::Copied {
            should_direct_paste: false,
            ..
        }
    ));
    assert_eq!(clipboard.current_text().as_deref(), Some("oldest item"));
    assert_eq!(state.filtered_ids(), &[oldest.id, newest.id, middle.id]);
    assert_eq!(state.quick_paste_number(oldest.id), Some(1));

    state.open_panel();
    assert_eq!(state.selected_record_id(), Some(oldest.id));

    assert!(state.flush_pending_history(&store).unwrap());
    let saved = store.load().unwrap();
    let saved_ids: Vec<Uuid> = saved.iter().map(|r| r.id).collect();
    assert_eq!(saved_ids, vec![oldest.id, newest.id, middle.id]);
}

#[test]
fn test_deleted_record_cannot_be_used_from_stale_card() {
    let mut state = AppState::default();
    let now = Utc::now();
    let clipboard = MockClipboard::new("unchanged");
    let rec = text_record_at("deleted", now);
    state.insert_record(rec.clone(), now);
    state.delete_record(rec.id);

    let outcome = state.select_record(rec.id, false, false, &clipboard, now);
    assert_eq!(outcome, SelectOutcome::NotFound);
    assert_eq!(clipboard.current_text().as_deref(), Some("unchanged"));
}

#[test]
fn test_hotkey_validation_update_conflict_and_reset() {
    let mut state = AppState::default();
    let backend = MockHotKeyBackend::new();

    // Default is Ctrl+Shift+V
    assert_eq!(state.settings().hot_key.display_name(), "Ctrl+Shift+V");
    assert!(state.settings().hot_key.is_default());

    // Modifier-only or no-modifier keys are rejected
    let bad = HotKey::new(0x56, 0, Some("V".into()));
    assert!(state.update_hot_key(bad, &backend).is_err());
    let mod_only = HotKey::new(0x11, hotkey_modifiers::MOD_CONTROL, None);
    assert!(state.update_hot_key(mod_only, &backend).is_err());

    // Conflict keeps old hotkey and restores registration
    backend.reject_key_codes.lock().unwrap().insert(0x43); // 'C'
    let conflict = HotKey::new(0x43, hotkey_modifiers::MOD_CONTROL | hotkey_modifiers::MOD_ALT, None);
    assert!(state.update_hot_key(conflict, &backend).is_err());
    assert!(state.hot_key_error_message().is_some());
    assert_eq!(state.settings().hot_key, HotKey::default());

    // Valid new hotkey succeeds
    let custom = HotKey::new(0x48, hotkey_modifiers::MOD_ALT | hotkey_modifiers::MOD_SHIFT, None);
    assert!(state.update_hot_key(custom.clone(), &backend).is_ok());
    assert!(state.hot_key_error_message().is_none());
    assert_eq!(state.settings().hot_key.display_name(), "Alt+Shift+H");

    // Reset returns to Ctrl+Shift+V
    assert!(state.reset_hot_key(&backend).is_ok());
    assert_eq!(state.settings().hot_key, HotKey::default());
}

// ============================================================================
// 5. Privacy, Exclusions, and Marker Tests (parity with ClipboardPrivacyTests.swift)
// ============================================================================

#[test]
fn test_private_markers_skip_entire_copy_including_unmarked_items() {
    let markers = [
        (privacy_markers::EXCLUDE_FROM_MONITOR, None),
        (privacy_markers::CAN_INCLUDE_IN_CLIPBOARD_HISTORY, Some(0u32.to_le_bytes().to_vec())),
        (privacy_markers::CAN_INCLUDE_IN_CLIPBOARD_HISTORY, None),
        (privacy_markers::CLIPBOARD_VIEWER_IGNORE, None),
        (privacy_markers::CONCEALED, None),
        (privacy_markers::TRANSIENT, None),
        (privacy_markers::AUTO_GENERATED, None),
    ];

    for (idx, (marker_name, marker_data)) in markers.iter().enumerate() {
        let mut state = AppState::default();
        let session = state.capture_session();
        let snapshot = RawClipboardSnapshot {
            sequence_number: (idx + 10) as u32,
            payloads: vec![
                ClipboardPayload::utf8_text(0, "ordinary item"),
                ClipboardPayload::utf8_text(1, "secret item"),
            ],
            markers: vec![ClipboardFormatMarker::new(*marker_name, marker_data.clone())],
            source_app: None,
        };
        let outcome = state.process_clipboard_snapshot(snapshot, session, Utc::now());
        assert_eq!(
            outcome,
            CaptureOutcome::SkippedPrivateMarker,
            "marker {marker_name} should block capture"
        );
        assert!(state.records().is_empty());
    }

    // CanIncludeInClipboardHistory = 1 (explicit opt-in) should NOT block capture
    let mut state = AppState::default();
    let session = state.capture_session();
    let snapshot = RawClipboardSnapshot {
        sequence_number: 100,
        payloads: vec![ClipboardPayload::utf8_text(0, "allowed text")],
        markers: vec![ClipboardFormatMarker::new(
            privacy_markers::CAN_INCLUDE_IN_CLIPBOARD_HISTORY,
            Some(1u32.to_le_bytes().to_vec()),
        )],
        source_app: None,
    };
    let outcome = state.process_clipboard_snapshot(snapshot, session, Utc::now());
    assert!(matches!(outcome, CaptureOutcome::Captured(_)));
    assert_eq!(state.records().len(), 1);
}

#[test]
fn test_excluded_application_case_insensitive_and_boundary_safety() {
    let mut state = AppState::default();
    let now = Utc::now();

    let keepass = ExcludedApplication::new("KeePassXC.exe", "KeePassXC").unwrap();
    assert!(state.exclude_application(keepass.clone(), 1));
    // Duplicate (different casing) is ignored
    assert!(!state.exclude_application(
        ExcludedApplication::new("keepassxc.exe", "KeePassXC").unwrap(),
        1
    ));
    assert_eq!(state.settings().excluded_applications.len(), 1);

    // Matches bare exe, full Windows path, and stem case-insensitively
    assert!(state.is_application_excluded("KEEPASSXC.EXE"));
    assert!(state.is_application_excluded(r"C:\Program Files\KeePassXC\KeePassXC.exe"));
    assert!(state.is_application_excluded("keepassxc"));
    assert!(!state.is_application_excluded("notepad.exe"));

    // Copy made in excluded app is skipped AND its sequence number is consumed
    let session = state.capture_session();
    let excluded_snap = RawClipboardSnapshot {
        sequence_number: 2,
        payloads: vec![ClipboardPayload::utf8_text(0, "master-password")],
        markers: vec![],
        source_app: Some(ActiveApplicationInfo {
            identifier: "keepassxc.exe".into(),
            name: "KeePassXC".into(),
            process_id: 900,
            executable_path: Some(r"C:\Program Files\KeePassXC\KeePassXC.exe".into()),
        }),
    };
    assert_eq!(
        state.process_clipboard_snapshot(excluded_snap, session, now),
        CaptureOutcome::SkippedExcludedApp
    );

    // Switching apps with the same clipboard sequence number must NOT recapture
    let switched_snap = RawClipboardSnapshot {
        sequence_number: 2,
        payloads: vec![ClipboardPayload::utf8_text(0, "master-password")],
        markers: vec![],
        source_app: Some(ActiveApplicationInfo {
            identifier: "notepad.exe".into(),
            name: "Notepad".into(),
            process_id: 901,
            executable_path: None,
        }),
    };
    assert_eq!(
        state.process_clipboard_snapshot(switched_snap, session, now),
        CaptureOutcome::SkippedDuplicateSequence
    );

    // Pause -> copy while paused -> resume must NOT backfill
    state.set_capture_paused(true, 2);
    let stale_session = session; // from before pause
    state.set_capture_paused(false, 3); // seq 3 was copied while paused
    let stale_inflight = RawClipboardSnapshot {
        sequence_number: 3,
        payloads: vec![ClipboardPayload::utf8_text(0, "copied while paused")],
        markers: vec![],
        source_app: None,
    };
    assert_eq!(
        state.process_clipboard_snapshot(stale_inflight, stale_session, now),
        CaptureOutcome::SkippedStaleSession
    );
    let after_resume_same_seq = RawClipboardSnapshot {
        sequence_number: 3,
        payloads: vec![ClipboardPayload::utf8_text(0, "copied while paused")],
        markers: vec![],
        source_app: None,
    };
    assert_eq!(
        state.process_clipboard_snapshot(after_resume_same_seq, state.capture_session(), now),
        CaptureOutcome::SkippedDuplicateSequence
    );

    // New copy after resume succeeds
    let allowed_snap = RawClipboardSnapshot {
        sequence_number: 4,
        payloads: vec![ClipboardPayload::utf8_text(0, "after resume")],
        markers: vec![],
        source_app: None,
    };
    assert!(matches!(
        state.process_clipboard_snapshot(allowed_snap, state.capture_session(), now),
        CaptureOutcome::Captured(_)
    ));
    assert_eq!(state.records().len(), 1);
    assert_eq!(state.records()[0].plain_text(), Some("after resume"));

    // macOS bundleIdentifier alias deserialization works
    let from_macos: ExcludedApplication = serde_json::from_str(
        r#"{"bundleIdentifier":"com.1password.1password","name":"1Password"}"#,
    )
    .unwrap();
    assert_eq!(from_macos.identifier, "com.1password.1password");
}

// ============================================================================
// 6. DirectPaste Safety State Machine Tests (parity with DirectPasteTests.swift)
// ============================================================================

#[test]
fn test_direct_paste_waits_for_focus_and_modifier_release() {
    let guard = DirectPasteGuard::new();
    let target = WindowIdentity::new(0x1234, 42);
    let own = WindowIdentity::new(0x9999, 7);

    let mut session = guard
        .begin_session(target, own.window_handle, own.process_id, 10, 5)
        .unwrap();

    // Still focused on own window, modifiers still held -> WaitRetry
    assert_eq!(
        guard.evaluate_step(
            &mut session,
            DirectPasteSnapshot {
                active_window: Some(own),
                modifiers_released: false,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::WaitRetry
    );

    // Target focused, modifiers still held -> WaitRetry
    assert_eq!(
        guard.evaluate_step(
            &mut session,
            DirectPasteSnapshot {
                active_window: Some(target),
                modifiers_released: false,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::WaitRetry
    );

    // Target focused AND modifiers released -> ExecutePaste
    assert_eq!(
        guard.evaluate_step(
            &mut session,
            DirectPasteSnapshot {
                active_window: Some(target),
                modifiers_released: true,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::ExecutePaste
    );

    // Re-evaluating the completed session cannot paste a second time
    assert_eq!(
        guard.evaluate_step(
            &mut session,
            DirectPasteSnapshot {
                active_window: Some(target),
                modifiers_released: true,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::Cancel(DirectPasteCancelReason::SupersededOrCancelled)
    );
}

#[test]
fn test_direct_paste_rejects_invalid_or_own_target() {
    let guard = DirectPasteGuard::new();
    assert!(guard
        .begin_session(WindowIdentity::new(0, 42), 0x100, 7, 1, 5)
        .is_none());
    assert!(guard
        .begin_session(WindowIdentity::new(0x100, 42), 0x100, 7, 1, 5)
        .is_none());
    assert!(guard
        .begin_session(WindowIdentity::new(0x200, 7), 0x100, 7, 1, 5)
        .is_none());
}

#[test]
fn test_direct_paste_cancels_on_unrelated_app_clipboard_change_panel_reopen_and_timeout() {
    let guard = DirectPasteGuard::new();
    let target = WindowIdentity::new(0x1234, 42);
    let unrelated = WindowIdentity::new(0x5555, 999);

    // Unrelated app focus cancels immediately
    let mut s1 = guard.begin_session(target, 0x9999, 7, 10, 5).unwrap();
    assert_eq!(
        guard.evaluate_step(
            &mut s1,
            DirectPasteSnapshot {
                active_window: Some(unrelated),
                modifiers_released: true,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::Cancel(DirectPasteCancelReason::FocusSwitchedToOtherApp)
    );

    // Clipboard change cancels immediately
    let mut s2 = guard.begin_session(target, 0x9999, 7, 10, 5).unwrap();
    assert_eq!(
        guard.evaluate_step(
            &mut s2,
            DirectPasteSnapshot {
                active_window: Some(target),
                modifiers_released: true,
                current_clipboard_seq: 11,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::Cancel(DirectPasteCancelReason::ClipboardChanged)
    );

    // Panel reopened cancels immediately
    let mut s3 = guard.begin_session(target, 0x9999, 7, 10, 5).unwrap();
    assert_eq!(
        guard.evaluate_step(
            &mut s3,
            DirectPasteSnapshot {
                active_window: Some(target),
                modifiers_released: true,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: true,
            }
        ),
        DirectPasteStep::Cancel(DirectPasteCancelReason::PanelReopened)
    );

    // Timeout falls back safely without pasting
    let mut s4 = guard.begin_session(target, 0x9999, 7, 10, 2).unwrap();
    let own = WindowIdentity::new(0x9999, 7);
    assert_eq!(
        guard.evaluate_step(
            &mut s4,
            DirectPasteSnapshot {
                active_window: Some(own),
                modifiers_released: true,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::WaitRetry
    );
    assert_eq!(
        guard.evaluate_step(
            &mut s4,
            DirectPasteSnapshot {
                active_window: Some(own),
                modifiers_released: true,
                current_clipboard_seq: 10,
                is_authorized: true,
                panel_is_visible: false,
            }
        ),
        DirectPasteStep::Cancel(DirectPasteCancelReason::TimedOut)
    );
}

#[test]
fn test_execute_direct_paste_loop_end_to_end() {
    let guard = DirectPasteGuard::new();
    let target = WindowIdentity::new(0xAAAA, 42);
    let backend = MockDirectPasteBackend::new(7, Some(target));
    let clipboard = MockClipboard::new("hello");
    let seq = clipboard.sequence_number();
    let panel_visible = Arc::new(AtomicBool::new(false));

    let session = guard.begin_session(target, 0xBBBB, 7, seq, 5).unwrap();
    let outcome = execute_direct_paste_loop(
        &guard,
        session,
        &backend,
        &clipboard,
        &panel_visible,
        StdDuration::ZERO,
    );
    assert_eq!(outcome, DirectPasteOutcome::Pasted);
    assert_eq!(*backend.pasted_targets.lock().unwrap(), vec![target]);

    // Clipboard mutated before loop runs -> cancelled without pasting
    let session2 = guard.begin_session(target, 0xBBBB, 7, seq, 5).unwrap();
    clipboard.simulate_external_change("other");
    let outcome2 = execute_direct_paste_loop(
        &guard,
        session2,
        &backend,
        &clipboard,
        &panel_visible,
        StdDuration::ZERO,
    );
    assert_eq!(
        outcome2,
        DirectPasteOutcome::Cancelled(DirectPasteCancelReason::ClipboardChanged)
    );
    assert_eq!(backend.pasted_targets.lock().unwrap().len(), 1);
}

// ============================================================================
// 7. AppVersion Tests (parity with AppVersionTests.swift)
// ============================================================================

#[test]
fn test_app_version_formatting_and_release_tag_validation() {
    assert_eq!(AppVersion::resolve("abc1234", None), "dev-abc1234");
    assert_eq!(AppVersion::resolve("abc1234", Some("v1.2.3")), "v1.2.3");
    assert_eq!(AppVersion::resolve("abc1234", Some(" \n ")), "dev-abc1234");
    assert_eq!(AppVersion::resolve("unknown", None), "dev-unknown");
    assert_eq!(AppVersion::resolve("", None), "dev-unknown");

    assert_eq!(
        AppVersion::validate_release_tag("1.2.3", "v1.2.3").unwrap(),
        "v1.2.3"
    );
    assert!(AppVersion::validate_release_tag("1.2.3", "v9.9.9").is_err());
    assert!(AppVersion::validate_release_tag("1.2.3", "1.2.3").is_err());
    assert!(AppVersion::validate_release_tag("1.2.3", "").is_err());
}

// ============================================================================
// 8. IPC DTO Contract Verification
// ============================================================================

#[test]
fn test_ipc_dtos_serialize_with_exact_camel_case_contract() {
    let mut state = AppState::default();
    let now = Utc::now();
    let rec = ClipboardRecord::with_metadata(
        Uuid::new_v4(),
        now,
        vec![ClipboardPayload::utf8_text(0, "hello")],
        true,
        Some("Notepad".into()),
    );
    state.insert_record(rec, now);

    let history_dto: HistoryStateDto = state.to_history_state_dto();
    let history_json = serde_json::to_value(&history_dto).unwrap();
    assert_eq!(history_json["totalCount"], 1);
    assert_eq!(history_json["favoriteCount"], 1);
    assert_eq!(history_json["ordinaryCount"], 0);
    assert_eq!(history_json["historyScope"], "all");
    assert!(history_json["kindFilter"].is_null());
    let first_record: &serde_json::Value = &history_json["records"][0];
    assert_eq!(first_record["kind"], "text");
    assert_eq!(first_record["canPastePlainText"], true);
    assert_eq!(first_record["quickPasteNumber"], 1);
    assert_eq!(first_record["sourceAppName"], "Notepad");
    assert!(first_record["createdAtMs"].is_i64());

    let settings_dto: SettingsDto = state.to_settings_dto(true, "dev-abc1234");
    let settings_json = serde_json::to_value(&settings_dto).unwrap();
    assert_eq!(settings_json["launchAtLogin"], true);
    assert_eq!(settings_json["hotKey"]["displayName"], "Ctrl+Shift+V");
    assert_eq!(settings_json["hotKey"]["isDefault"], true);
    assert_eq!(settings_json["appVersion"], "dev-abc1234");

    // Verify helper DTO types round-trip
    let _hk: HotKeyDto = serde_json::from_value(settings_json["hotKey"].clone()).unwrap();
    let _rec_dto: ClipboardRecordDto = serde_json::from_value(first_record.clone()).unwrap();
    let _run = RunningApplicationDto::from(ActiveApplicationInfo {
        identifier: "notepad.exe".into(),
        name: "Notepad".into(),
        process_id: 123,
        executable_path: Some(r"C:\Windows\notepad.exe".into()),
    });
    let _res = SelectRecordResultDto {
        success: true,
        pasted_directly: true,
        error_message: None,
    };
    assert_eq!(events::HISTORY_UPDATED, "mepaste://history-updated");
    assert_eq!(events::SETTINGS_UPDATED, "mepaste://settings-updated");
    assert_eq!(events::PANEL_SHOWN, "mepaste://panel-shown");
    assert_eq!(events::PANEL_HIDDEN, "mepaste://panel-hidden");
}
