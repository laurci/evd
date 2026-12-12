use std::str::FromStr;

use evd_proto::v1::festivals_server::Festivals;
use evd_proto::v1::{CreateFestivalRequest, Festival, ListFestivalsRequest, ListFestivalsResponse};
use sqlx::SqlitePool;
use tonic::{Request, Response, Status};

use crate::grpc::{Api, internal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InvalidName;

impl From<InvalidName> for Status {
    fn from(InvalidName: InvalidName) -> Self {
        Status::invalid_argument("Use a name between 1 and 40 characters")
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct FestivalName(String);

impl FromStr for FestivalName {
    type Err = InvalidName;

    fn from_str(raw: &str) -> Result<Self, InvalidName> {
        let name = raw.trim();
        (1..=40).contains(&name.chars().count()).ok_or(InvalidName)?;
        Ok(Self(name.to_owned()))
    }
}

pub async fn name_first(db: &SqlitePool, name: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE festivals SET name = ? WHERE id = 1").bind(name).execute(db).await?;
    Ok(())
}

#[tonic::async_trait]
impl Festivals for Api {
    async fn create(&self, request: Request<CreateFestivalRequest>) -> Result<Response<Festival>, Status> {
        let name: FestivalName = request.into_inner().name.parse()?;
        let (id, name) = sqlx::query_as("INSERT INTO festivals (name) VALUES (?) RETURNING id, name")
            .bind(name)
            .fetch_one(&self.0.db)
            .await
            .map_err(internal)?;
        Ok(Response::new(Festival { id, name }))
    }

    async fn list(&self, _: Request<ListFestivalsRequest>) -> Result<Response<ListFestivalsResponse>, Status> {
        let rows: Vec<(u32, String)> = sqlx::query_as("SELECT id, name FROM festivals ORDER BY id")
            .fetch_all(&self.0.db)
            .await
            .map_err(internal)?;
        let festivals = rows.into_iter().map(|(id, name)| Festival { id, name }).collect();
        Ok(Response::new(ListFestivalsResponse { festivals }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_need_1_to_40_characters() {
        let check = |name: &str| name.parse().map(|FestivalName(name)| name);
        assert_eq!(check(" Sea Please "), Ok("Sea Please".into()));
        assert_eq!(check("  "), Err(InvalidName));
        assert_eq!(check(&"é".repeat(40)), Ok("é".repeat(40)));
        assert_eq!(check(&"é".repeat(41)), Err(InvalidName));
    }
}
