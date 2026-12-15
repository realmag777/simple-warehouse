//! Lots and expiry dates (stage 4). Until then a document moves no lots.

use rusqlite::Connection;

use crate::db::docs::DocInput;
use crate::web::ApiError;

pub fn after_create(_conn: &Connection, _doc_id: i64, _kind: &str, _input: &DocInput) -> Result<(), ApiError> {
    Ok(())
}

pub fn before_replace(_conn: &Connection, _doc_id: i64) -> Result<(), ApiError> {
    Ok(())
}

pub fn after_cancel(_conn: &Connection, _doc_id: i64, _reversal_id: i64) -> Result<(), ApiError> {
    Ok(())
}
