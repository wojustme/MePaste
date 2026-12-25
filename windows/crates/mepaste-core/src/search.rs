use crate::models::{ClipboardKind, ClipboardRecord, HistoryScope, SearchQuery};

/// Filters clipboard history by scope (`all` / `favorites`), optional kind filter, and search query.
pub struct HistorySearch;

impl HistorySearch {
    /// Filters records matching a parsed `SearchQuery` (text, file names, content types, multi-token).
    pub fn filter<'a>(
        records: &'a [ClipboardRecord],
        query: &SearchQuery,
    ) -> Vec<&'a ClipboardRecord> {
        if query.is_empty() {
            return records.iter().collect();
        }
        records
            .iter()
            .filter(|record| record.matches_search(query))
            .collect()
    }

    /// Composes scope (`all` / `favorites`), optional `ClipboardKind` filter, and search query.
    pub fn filter_with_scope<'a>(
        records: &'a [ClipboardRecord],
        scope: HistoryScope,
        kind_filter: Option<ClipboardKind>,
        query: &SearchQuery,
    ) -> Vec<&'a ClipboardRecord> {
        records
            .iter()
            .filter(|record| match scope {
                HistoryScope::All => true,
                HistoryScope::Favorites => record.is_favorite,
            })
            .filter(|record| match kind_filter {
                Some(kind) => record.kind() == kind,
                None => true,
            })
            .filter(|record| record.matches_search(query))
            .collect()
    }
}
