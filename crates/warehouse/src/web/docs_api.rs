//! Documents over HTTP (stage 2).

use rusqlite::Connection;

use crate::i18n::Dict;
use crate::pdf::Column;

/// Printable rows of the document list (filled in stage 2).
pub fn list_rows(_conn: &Connection, dict: &Dict, _ids: &[i64]) -> rusqlite::Result<(Vec<Column>, Vec<Vec<String>>)> {
    Ok((vec![Column { title: dict.t("pdf.col_document"), width: crate::pdf::CONTENT_W, right: false }], Vec::new()))
}
