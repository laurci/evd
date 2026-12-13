use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::response::IntoResponse;
use evd_proto::v1::MapFormat;
use sqlx::{SqliteConnection, SqlitePool};
use tonic::Status;

use crate::attendees::AttendeeId;
use crate::festivals::FestivalId;
use crate::grpc::internal;
use crate::organizers::database_error;
use crate::places::parse_format;
use crate::state::AppState;

const MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, sqlx::Type)]
#[sqlx(transparent)]
pub(crate) struct Photo(Vec<u8>);

impl Photo {
    pub(crate) fn jpeg(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Debug)]
pub(crate) struct NotAPhoto;

impl From<NotAPhoto> for Status {
    fn from(_: NotAPhoto) -> Self {
        Status::invalid_argument("Use a JPEG picture of up to 512 KiB")
    }
}

impl TryFrom<Vec<u8>> for Photo {
    type Error = NotAPhoto;

    fn try_from(image: Vec<u8>) -> Result<Self, NotAPhoto> {
        (image.len() <= MAX_BYTES && parse_format(&image) == Some(MapFormat::Jpeg)).ok_or(NotAPhoto)?;
        Ok(Self(image))
    }
}

pub(crate) async fn replace(db: &SqlitePool, attendee: AttendeeId, photo: Option<Photo>) -> Result<FestivalId, Status> {
    let mut tx = db.begin().await.map_err(internal)?;
    sqlx::query("DELETE FROM photos WHERE attendee_id = ?").bind(attendee).execute(&mut *tx).await.map_err(internal)?;
    if let Some(photo) = photo {
        sqlx::query("INSERT INTO photos (attendee_id, jpeg) VALUES (?, ?)")
            .bind(attendee)
            .bind(photo)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    let festival = sqlx::query_scalar("SELECT festival_id FROM attendees WHERE id = ?")
        .bind(attendee)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(festival)
}

pub(crate) async fn add_to_group(db: &mut SqliteConnection, group: u32, photo: Photo) -> Result<(), Status> {
    sqlx::query("INSERT INTO photos (group_id, jpeg) VALUES (?, ?)")
        .bind(group)
        .bind(photo)
        .execute(db)
        .await
        .map_err(internal)?;
    Ok(())
}

pub(crate) async fn seen_by(db: &SqlitePool, attendee: AttendeeId, id: &str) -> Result<Vec<u8>, Status> {
    sqlx::query_scalar(
        "SELECT jpeg FROM photos WHERE id = ?1 AND (
             attendee_id = ?2
             OR group_id IN (SELECT group_id FROM group_members WHERE attendee_id = ?2)
             OR attendee_id IN (
                 SELECT theirs.attendee_id FROM group_members AS mine JOIN group_members AS theirs USING (group_id)
                 WHERE mine.attendee_id = ?2
             )
         )",
    )
    .bind(id)
    .bind(attendee)
    .fetch_optional(db)
    .await
    .map_err(internal)?
    .ok_or_else(|| Status::not_found("This picture doesn't exist"))
}

/// For organizers, who see everyone. An ID always stands for the same picture, so a browser can keep it.
pub async fn show(State(state): State<AppState>, Path(id): Path<String>) -> Result<impl IntoResponse, StatusCode> {
    let jpeg: Vec<u8> = sqlx::query_scalar("SELECT jpeg FROM photos WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let headers = [
        (CONTENT_TYPE, "image/jpeg"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (CACHE_CONTROL, "private, max-age=86400, immutable"),
    ];
    Ok((headers, jpeg))
}
