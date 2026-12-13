use std::collections::HashSet;
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;
use std::{fmt, io};

use evd_proto::v1::media_server::Media;
use evd_proto::v1::{
    DeleteMediaRequest, DeleteMediaResponse, ListMediaRequest, ListMediaResponse, MapFormat, MediaFiles, MediaItem,
    Subject, UploadMediaRequest, media_files, upload_media_request,
};
use sqlx::SqlitePool;
use tokio::fs;
use tonic::{Request, Response, Status};

use crate::festivals::FestivalId;
use crate::grpc::{Api, internal};
use crate::photos::Photo;
use crate::places::parse_format;
use crate::state::AppState;

pub const PATH: &str = "/uploads";
const MAX_PHOTO: usize = 4 * 1024 * 1024;
const MAX_VIDEO: usize = 64 * 1024 * 1024;
pub const MAX_REQUEST: usize = MAX_VIDEO + 1024 * 1024;
const TIDY_EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Jpeg,
    Mp4,
    QuickTime,
}

impl Format {
    const ALL: [Self; 3] = [Self::Jpeg, Self::Mp4, Self::QuickTime];

    const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => ".jpg",
            Self::Mp4 => ".mp4",
            Self::QuickTime => ".mov",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key(u128);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaFile {
    key: Key,
    format: Format,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("not the name of an uploaded file")]
pub struct NotMedia;

impl FromStr for Key {
    type Err = NotMedia;

    fn from_str(raw: &str) -> Result<Self, NotMedia> {
        let is_key = raw.len() == 32 && raw.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        is_key.ok_or(NotMedia)?;
        u128::from_str_radix(raw, 16).map(Self).map_err(|_| NotMedia)
    }
}

impl MediaFile {
    fn new(format: Format) -> Self {
        Self { key: Key(rand::random()), format }
    }

    fn cover(self) -> String {
        format!("{:032x}-cover.jpg", self.key.0)
    }
}

impl fmt::Display for MediaFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}{}", self.key.0, self.format.extension())
    }
}

impl FromStr for MediaFile {
    type Err = NotMedia;

    fn from_str(name: &str) -> Result<Self, NotMedia> {
        let named = |format: Format| Some(Self { key: name.strip_suffix(format.extension())?.parse().ok()?, format });
        Format::ALL.into_iter().find_map(named).ok_or(NotMedia)
    }
}

impl From<MediaFile> for MediaFiles {
    fn from(file: MediaFile) -> Self {
        let path = format!("{PATH}/{file}");
        let kind = match file.format {
            Format::Jpeg => media_files::Kind::Photo(path),
            Format::Mp4 | Format::QuickTime => media_files::Kind::Video(path),
        };
        Self { kind: Some(kind), cover: format!("{PATH}/{}", file.cover()) }
    }
}

struct Upload {
    format: Format,
    bytes: Vec<u8>,
}

impl TryFrom<Option<upload_media_request::File>> for Upload {
    type Error = Status;

    fn try_from(file: Option<upload_media_request::File>) -> Result<Self, Status> {
        match file {
            Some(upload_media_request::File::Photo(bytes)) => {
                let is_jpeg = bytes.len() <= MAX_PHOTO && parse_format(&bytes) == Some(MapFormat::Jpeg);
                is_jpeg.ok_or_else(|| Status::invalid_argument("Use a JPEG picture of up to 4 MiB"))?;
                Ok(Self { format: Format::Jpeg, bytes })
            }
            Some(upload_media_request::File::Video(bytes)) => {
                let format = match bytes.get(4..12) {
                    Some(b"ftypqt  ") => Some(Format::QuickTime),
                    Some([b'f', b't', b'y', b'p', ..]) => Some(Format::Mp4),
                    _ => None,
                };
                let format = format.filter(|_| bytes.len() <= MAX_VIDEO);
                let format =
                    format.ok_or_else(|| Status::invalid_argument("Use an MP4 or MOV video of up to 64 MiB"))?;
                Ok(Self { format, bytes })
            }
            None => Err(Status::invalid_argument("Pick a photo or a video")),
        }
    }
}

pub fn broken(error: NotMedia) -> Status {
    tracing::error!(%error, "saved media can't be read");
    Status::internal("internal error")
}

fn not_saved(error: io::Error) -> Status {
    tracing::error!(%error, "saving an uploaded file failed");
    Status::internal("The file couldn't be saved")
}

async fn delete_files(folder: &Path, file: MediaFile) {
    for name in [file.to_string(), file.cover()] {
        if let Err(error) = fs::remove_file(folder.join(&name)).await {
            tracing::warn!(%error, name, "an uploaded file wasn't deleted");
        }
    }
}

#[tonic::async_trait]
impl Media for Api {
    async fn list(&self, request: Request<ListMediaRequest>) -> Result<Response<ListMediaResponse>, Status> {
        let rows: Vec<(u32, u32, String)> = sqlx::query_as(
            "SELECT media.id, performance_id, file FROM media JOIN performances ON performances.id = performance_id
             WHERE festival_id = ? ORDER BY media.id DESC",
        )
        .bind(request.into_inner().festival_id)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let item = |(id, performance_id, file): (u32, u32, String)| {
            let file: MediaFile = file.parse().map_err(broken)?;
            Ok(MediaItem { id, performance_id, files: Some(file.into()) })
        };
        Ok(Response::new(ListMediaResponse { items: rows.into_iter().map(item).collect::<Result<_, Status>>()? }))
    }

    async fn upload(&self, request: Request<UploadMediaRequest>) -> Result<Response<MediaItem>, Status> {
        let UploadMediaRequest { performance_id, file, cover } = request.into_inner();
        let Upload { format, bytes } = file.try_into()?;
        let cover = Photo::try_from(cover)?;

        let file = MediaFile::new(format);
        let folder = &self.0.media_dir;
        fs::write(folder.join(file.cover()), cover.jpeg()).await.map_err(not_saved)?;
        fs::write(folder.join(file.to_string()), bytes).await.map_err(not_saved)?;
        let saved: Option<(u32, FestivalId)> = sqlx::query_as(
            "INSERT INTO media (performance_id, file) SELECT id, ? FROM performances WHERE id = ?
             RETURNING id, (SELECT festival_id FROM performances WHERE id = performance_id)",
        )
        .bind(file.to_string())
        .bind(performance_id)
        .fetch_optional(&self.0.db)
        .await
        .map_err(internal)?;
        let Some((id, festival)) = saved else {
            delete_files(folder, file).await;
            return Err(Status::not_found("This isn't on the schedule any more"));
        };
        self.0.changed(festival, &[Subject::Media]);
        Ok(Response::new(MediaItem { id, performance_id, files: Some(file.into()) }))
    }

    async fn delete(&self, request: Request<DeleteMediaRequest>) -> Result<Response<DeleteMediaResponse>, Status> {
        let deleted: Option<(String, FestivalId)> = sqlx::query_as(
            "DELETE FROM media WHERE id = ?
             RETURNING file, (SELECT festival_id FROM performances WHERE id = performance_id)",
        )
        .bind(request.into_inner().id)
        .fetch_optional(&self.0.db)
        .await
        .map_err(internal)?;
        if let Some((file, festival)) = deleted {
            delete_files(&self.0.media_dir, file.parse().map_err(broken)?).await;
            self.0.changed(festival, &[Subject::Media]);
        }
        Ok(Response::new(DeleteMediaResponse {}))
    }
}

async fn delete_orphans(db: &SqlitePool, folder: &Path, older_than: Duration) -> anyhow::Result<()> {
    let mut old = Vec::new();
    let mut entries = fs::read_dir(folder).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name();
        let Some(file) = name.to_str().and_then(|name| name.parse::<MediaFile>().ok()) else { continue };
        // An upload's row is saved after its files.
        if entry.metadata().await?.modified()?.elapsed().is_ok_and(|age| age >= older_than) {
            old.push(file);
        }
    }
    let files: Vec<String> = sqlx::query_scalar("SELECT file FROM media").fetch_all(db).await?;
    let kept: HashSet<Key> =
        files.iter().filter_map(|file| file.parse::<MediaFile>().ok()).map(|file| file.key).collect();
    for file in old.into_iter().filter(|file| !kept.contains(&file.key)) {
        delete_files(folder, file).await;
    }
    Ok(())
}

/// Rows also disappear together with their show or their event.
pub async fn tidy(state: AppState) {
    let mut checks = tokio::time::interval(TIDY_EVERY);
    loop {
        checks.tick().await;
        if let Err(error) = delete_orphans(&state.db, &state.media_dir, TIDY_EVERY).await {
            tracing::warn!(error = format!("{error:#}"), "deleting old uploads failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use tonic::Code;

    use super::*;
    use crate::stories::testing::{night, run};

    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0];

    async fn upload(api: &Api, show: u32, file: upload_media_request::File) -> Result<MediaItem, Code> {
        let request = UploadMediaRequest { performance_id: show, file: Some(file), cover: JPEG.into() };
        api.upload(Request::new(request)).await.map(Response::into_inner).map_err(|refused| refused.code())
    }

    fn files_in(folder: &Path) -> usize {
        std::fs::read_dir(folder).unwrap().count()
    }

    #[tokio::test]
    async fn uploads_are_kept_as_files_until_they_or_their_show_are_deleted() {
        let night = night().await;
        let api = Api(night.state.clone());
        let folder = api.0.media_dir.clone();
        let photo = upload(&api, 1, upload_media_request::File::Photo(JPEG.into())).await.unwrap();
        let movie = b"\0\0\0\x14ftypqt  \0\0\0\0".to_vec();
        let video = upload(&api, 2, upload_media_request::File::Video(movie.clone())).await.unwrap();
        let Some(media_files::Kind::Video(path)) = video.files.unwrap().kind else { panic!("a video") };
        let saved = folder.join(path.strip_prefix("/uploads/").unwrap());
        assert_eq!(saved.extension().unwrap(), "mov");
        assert_eq!(std::fs::read(saved).unwrap(), movie);
        assert_eq!(files_in(&folder), 4);

        let list = api.list(Request::new(ListMediaRequest { festival_id: 1 })).await.unwrap().into_inner().items;
        assert_eq!(list.iter().map(|item| item.performance_id).collect::<Vec<_>>(), [2, 1]);

        api.delete(Request::new(DeleteMediaRequest { id: photo.id })).await.unwrap();
        assert_eq!(files_in(&folder), 2);
        run(&api.0, "DELETE FROM performances WHERE id = 2").await;
        delete_orphans(&api.0.db, &folder, TIDY_EVERY).await.unwrap();
        assert_eq!(files_in(&folder), 2, "an upload may still be on its way");
        delete_orphans(&api.0.db, &folder, Duration::ZERO).await.unwrap();
        assert_eq!(files_in(&folder), 0);
    }

    #[tokio::test]
    async fn only_photos_and_videos_of_a_show_are_taken() {
        let night = night().await;
        let api = Api(night.state.clone());
        let refused = [
            upload(&api, 1, upload_media_request::File::Photo(b"<svg/>".into())).await,
            upload(&api, 1, upload_media_request::File::Video(JPEG.into())).await,
            upload(&api, 99, upload_media_request::File::Photo(JPEG.into())).await,
        ];
        assert_eq!(refused.map(Result::unwrap_err), [Code::InvalidArgument, Code::InvalidArgument, Code::NotFound]);
        assert_eq!(files_in(&api.0.media_dir), 0);
    }
}
