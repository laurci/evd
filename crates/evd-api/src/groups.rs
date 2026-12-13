use std::collections::HashMap;
use std::str::FromStr;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Html;
use evd_proto::v1::attendee_groups_server::AttendeeGroups;
use evd_proto::v1::{
    AddByCodeRequest, AttendeeGroup, BlackjackScore, CreateAttendeeGroupRequest, GroupInvite, GroupMember, GroupRole,
    InviteToGroupRequest, JoinGroupRequest, LastSeen, LeaveGroupRequest, LeaveGroupResponse, ListAttendeeGroupsRequest,
    ListAttendeeGroupsResponse, MyCodeRequest, MyCodeResponse, RemoveGroupMemberRequest, SetGroupRoleRequest, Subject,
};
use evd_protocol::BraceletId;
use sqlx::{SqliteConnection, SqlitePool};
use tonic::{Request, Response, Status};

use crate::attendees::{AttendeeId, SessionToken, authenticate};
use crate::festivals::{AppId, FestivalId};
use crate::grpc::{Api, internal};
use crate::locate::Seen;
use crate::photos::{self, Photo};
use crate::state::AppState;

const INVITE_PAGE: &str = include_str!("invite.html");

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[repr(i32)]
enum Role {
    Member = 1,
    Admin = 2,
}

#[derive(Debug, PartialEq, Eq)]
enum InvalidGroup {
    Name,
    Role,
}

impl From<InvalidGroup> for Status {
    fn from(invalid: InvalidGroup) -> Self {
        Status::invalid_argument(match invalid {
            InvalidGroup::Name => "Use a group name between 1 and 40 characters",
            InvalidGroup::Role => "People in a group are either members or admins",
        })
    }
}

impl TryFrom<GroupRole> for Role {
    type Error = InvalidGroup;

    fn try_from(role: GroupRole) -> Result<Self, InvalidGroup> {
        match role {
            GroupRole::Unspecified => Err(InvalidGroup::Role),
            GroupRole::Member => Ok(Self::Member),
            GroupRole::Admin => Ok(Self::Admin),
        }
    }
}

impl From<Role> for GroupRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Member => Self::Member,
            Role::Admin => Self::Admin,
        }
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct GroupName(String);

impl FromStr for GroupName {
    type Err = InvalidGroup;

    fn from_str(raw: &str) -> Result<Self, InvalidGroup> {
        let name = raw.trim();
        (1..=40).contains(&name.chars().count()).ok_or(InvalidGroup::Name)?;
        Ok(Self(name.to_owned()))
    }
}

#[derive(sqlx::FromRow)]
struct MemberRow {
    group_id: u32,
    group_name: String,
    group_photo: Option<String>,
    attendee_id: AttendeeId,
    display_name: String,
    photo: Option<String>,
    role: Role,
}

pub(crate) async fn whereabouts(
    state: &AppState,
    attendee: AttendeeId,
) -> Result<HashMap<AttendeeId, LastSeen>, Status> {
    let festival: FestivalId = sqlx::query_scalar("SELECT festival_id FROM attendees WHERE id = ?")
        .bind(attendee)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    let places: Vec<(u16, String)> = sqlx::query_as("SELECT id, name FROM places WHERE festival_id = ?")
        .bind(festival)
        .fetch_all(&state.db)
        .await
        .map_err(internal)?;
    let places: HashMap<u16, String> = places.into_iter().collect();
    let rows: Vec<(AttendeeId, String)> = sqlx::query_as(
        "SELECT attendee_id, id FROM bracelets WHERE attendee_id IN (
             SELECT theirs.attendee_id FROM group_members AS mine JOIN group_members AS theirs USING (group_id)
             WHERE mine.attendee_id = ?
         )",
    )
    .bind(attendee)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let worn: Vec<(AttendeeId, BraceletId)> =
        rows.into_iter().filter_map(|(attendee, id)| Some((attendee, id.parse().ok()?))).collect();
    let bracelets: Vec<BraceletId> = worn.iter().map(|(_, bracelet)| *bracelet).collect();
    let seen = state.last_seen(festival, &bracelets).await;
    let mut sightings: Vec<(AttendeeId, Seen)> =
        worn.iter().filter_map(|(attendee, bracelet)| Some((*attendee, *seen.get(bracelet)?))).collect();
    sightings.sort_by_key(|(_, seen)| seen.at);
    let last_seen = sightings.into_iter().filter_map(|(attendee, seen)| {
        let place = places.get(&seen.station.0)?.clone();
        Some((attendee, LastSeen { place, at: Some(seen.at.into()) }))
    });
    Ok(last_seen.collect())
}

async fn scores(state: &AppState, attendee: AttendeeId) -> Result<HashMap<AttendeeId, BlackjackScore>, Status> {
    let rows: Vec<(AttendeeId, FestivalId, String)> = sqlx::query_as(
        "SELECT attendee_id, festival_id, id FROM bracelets WHERE attendee_id IN (
             SELECT theirs.attendee_id FROM group_members AS mine JOIN group_members AS theirs USING (group_id)
             WHERE mine.attendee_id = ?
         )",
    )
    .bind(attendee)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let Some((_, festival, _)) = rows.first() else { return Ok(HashMap::new()) };
    let worn: HashMap<BraceletId, AttendeeId> =
        rows.iter().filter_map(|(attendee, _, id)| Some((id.parse().ok()?, *attendee))).collect();
    let bracelets: Vec<BraceletId> = worn.keys().copied().collect();
    let scores = state.analytics.scores(*festival, &bracelets).await.unwrap_or_else(|error| {
        tracing::warn!(%error, "loading blackjack scores failed");
        Vec::new()
    });
    Ok(scores
        .into_iter()
        .filter_map(|(bracelet, score)| {
            let score = BlackjackScore { won: score.won.into(), played: score.played.into() };
            Some((*worn.get(&bracelet)?, score))
        })
        .collect())
}

async fn load(state: &AppState, attendee: AttendeeId, only: Option<u32>) -> Result<Vec<AttendeeGroup>, Status> {
    let rows: Vec<MemberRow> = sqlx::query_as(
        "SELECT groups.id AS group_id, groups.name AS group_name, emblems.id AS group_photo, members.attendee_id,
                display_name, portraits.id AS photo, members.role
         FROM group_members AS mine
         JOIN groups ON groups.id = mine.group_id
         JOIN group_members AS members ON members.group_id = groups.id
         JOIN profiles ON profiles.attendee_id = members.attendee_id
         LEFT JOIN photos AS emblems ON emblems.group_id = groups.id
         LEFT JOIN photos AS portraits ON portraits.attendee_id = members.attendee_id
         WHERE mine.attendee_id = ?1 AND (?2 IS NULL OR groups.id = ?2)
         ORDER BY mine.joined_at, groups.id, members.joined_at, members.attendee_id",
    )
    .bind(attendee)
    .bind(only)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let last_seen = whereabouts(state, attendee).await?;
    let scores = scores(state, attendee).await?;
    let member = |row: &MemberRow| GroupMember {
        attendee_id: row.attendee_id.public(),
        display_name: row.display_name.clone(),
        photo_id: row.photo.clone(),
        role: GroupRole::from(row.role).into(),
        last_seen: last_seen.get(&row.attendee_id).cloned(),
        is_you: row.attendee_id == attendee,
        blackjack: scores.get(&row.attendee_id).copied(),
    };
    let groups = rows.chunk_by(|a, b| a.group_id == b.group_id).filter_map(|rows| {
        let MemberRow { group_id, group_name, group_photo, .. } = rows.first()?;
        Some(AttendeeGroup {
            id: *group_id,
            name: group_name.clone(),
            photo_id: group_photo.clone(),
            members: rows.iter().map(member).collect(),
        })
    });
    Ok(groups.collect())
}

fn not_in_group() -> Status {
    Status::not_found("You aren't in this group anymore")
}

async fn reply(state: &AppState, attendee: AttendeeId, group: u32) -> Result<Response<AttendeeGroup>, Status> {
    load(state, attendee, Some(group)).await?.pop().map(Response::new).ok_or_else(not_in_group)
}

async fn require_admin(db: &mut SqliteConnection, attendee: AttendeeId, group: u32) -> Result<(), Status> {
    let role: Option<Role> =
        sqlx::query_scalar("SELECT role FROM group_members WHERE group_id = ? AND attendee_id = ?")
            .bind(group)
            .bind(attendee)
            .fetch_optional(db)
            .await
            .map_err(internal)?;
    match role.ok_or_else(not_in_group)? {
        Role::Admin => Ok(()),
        Role::Member => Err(Status::permission_denied("Only the group's admins can do this")),
    }
}

async fn add(db: &mut SqliteConnection, group: u32, attendee: AttendeeId, role: Role) -> Result<(), Status> {
    sqlx::query("INSERT OR IGNORE INTO group_members (group_id, attendee_id, role) VALUES (?, ?, ?)")
        .bind(group)
        .bind(attendee)
        .bind(role)
        .execute(db)
        .await
        .map_err(internal)?;
    Ok(())
}

async fn announce(state: &AppState, attendee: AttendeeId) -> Result<(), Status> {
    let festival = sqlx::query_scalar("SELECT festival_id FROM attendees WHERE id = ?")
        .bind(attendee)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    state.changed(festival, &[Subject::Bracelets, Subject::Groups]);
    Ok(())
}

#[tonic::async_trait]
impl AttendeeGroups for Api {
    async fn list(
        &self,
        request: Request<ListAttendeeGroupsRequest>,
    ) -> Result<Response<ListAttendeeGroupsResponse>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(ListAttendeeGroupsResponse { groups: load(&self.0, me, None).await? }))
    }

    async fn create(&self, request: Request<CreateAttendeeGroupRequest>) -> Result<Response<AttendeeGroup>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let CreateAttendeeGroupRequest { name, photo } = request.into_inner();
        let name: GroupName = name.parse()?;
        let photo = photo.map(Photo::try_from).transpose()?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        let group: u32 = sqlx::query_scalar(
            "INSERT INTO groups (festival_id, name)
             SELECT festival_id, ? FROM attendees JOIN profiles ON attendee_id = attendees.id WHERE attendees.id = ?
             RETURNING id",
        )
        .bind(name)
        .bind(me)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::failed_precondition("Finish your profile before creating a group"))?;
        add(&mut tx, group, me, Role::Admin).await?;
        if let Some(photo) = photo {
            photos::add_to_group(&mut tx, group, photo).await?;
        }
        tx.commit().await.map_err(internal)?;
        announce(&self.0, me).await?;
        reply(&self.0, me, group).await
    }

    async fn my_code(&self, request: Request<MyCodeRequest>) -> Result<Response<MyCodeResponse>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let code = SessionToken::new()?;
        sqlx::query("INSERT OR REPLACE INTO attendee_codes (attendee_id, code_hash) VALUES (?, ?)")
            .bind(me)
            .bind(code.hash())
            .execute(&self.0.db)
            .await
            .map_err(internal)?;
        Ok(Response::new(MyCodeResponse { code: code.0 }))
    }

    async fn add_by_code(&self, request: Request<AddByCodeRequest>) -> Result<Response<AttendeeGroup>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let AddByCodeRequest { group_id, code } = request.into_inner();
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        require_admin(&mut tx, me, group_id).await?;
        let friend: AttendeeId = sqlx::query_scalar(
            "SELECT attendees.id FROM attendee_codes
             JOIN attendees ON attendees.id = attendee_codes.attendee_id
             JOIN profiles ON profiles.attendee_id = attendees.id
             WHERE code_hash = ? AND attendee_codes.created_at > datetime('now', '-10 minutes')
                 AND festival_id = (SELECT festival_id FROM groups WHERE id = ?)",
        )
        .bind(SessionToken(code).hash())
        .bind(group_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::not_found("This code is too old. Ask them to open it again."))?;
        add(&mut tx, group_id, friend, Role::Member).await?;
        tx.commit().await.map_err(internal)?;
        announce(&self.0, me).await?;
        reply(&self.0, me, group_id).await
    }

    async fn invite(&self, request: Request<InviteToGroupRequest>) -> Result<Response<GroupInvite>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let group = request.into_inner().group_id;
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        require_admin(&mut tx, me, group).await?;
        sqlx::query("DELETE FROM group_invites WHERE created_at <= datetime('now', '-7 days')")
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        let code = SessionToken::new()?;
        sqlx::query("INSERT INTO group_invites (code_hash, group_id) VALUES (?, ?)")
            .bind(code.hash())
            .bind(group)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(GroupInvite { code: code.0 }))
    }

    async fn join(&self, request: Request<JoinGroupRequest>) -> Result<Response<AttendeeGroup>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let code = SessionToken(request.into_inner().code);
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let group: u32 = sqlx::query_scalar(
            "SELECT groups.id FROM group_invites
             JOIN groups ON groups.id = group_id
             JOIN attendees ON attendees.festival_id = groups.festival_id
             JOIN profiles ON profiles.attendee_id = attendees.id
             WHERE code_hash = ? AND group_invites.created_at > datetime('now', '-7 days') AND attendees.id = ?",
        )
        .bind(code.hash())
        .bind(me)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::not_found("This invite doesn't work anymore. Ask for a new one."))?;
        add(&mut tx, group, me, Role::Member).await?;
        tx.commit().await.map_err(internal)?;
        announce(&self.0, me).await?;
        reply(&self.0, me, group).await
    }

    async fn set_role(&self, request: Request<SetGroupRoleRequest>) -> Result<Response<AttendeeGroup>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let request = request.into_inner();
        let role = Role::try_from(request.role())?;
        let SetGroupRoleRequest { group_id, attendee_id, .. } = request;
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        require_admin(&mut tx, me, group_id).await?;
        sqlx::query("UPDATE group_members SET role = ? WHERE group_id = ? AND attendee_id = ?")
            .bind(role)
            .bind(group_id)
            .bind(attendee_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        let has_admin: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM group_members WHERE group_id = ? AND role = ?)")
                .bind(group_id)
                .bind(Role::Admin)
                .fetch_one(&mut *tx)
                .await
                .map_err(internal)?;
        has_admin.ok_or_else(|| {
            Status::failed_precondition("A group needs at least one admin. Make someone else an admin first.")
        })?;
        tx.commit().await.map_err(internal)?;
        reply(&self.0, me, group_id).await
    }

    async fn remove_member(
        &self,
        request: Request<RemoveGroupMemberRequest>,
    ) -> Result<Response<AttendeeGroup>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let RemoveGroupMemberRequest { group_id, attendee_id } = request.into_inner();
        (attendee_id != me.public()).ok_or_else(|| Status::invalid_argument("Leave the group instead"))?;
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        require_admin(&mut tx, me, group_id).await?;
        sqlx::query("DELETE FROM group_members WHERE group_id = ? AND attendee_id = ?")
            .bind(group_id)
            .bind(attendee_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        sqlx::query("DELETE FROM group_invites WHERE group_id = ?")
            .bind(group_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        announce(&self.0, me).await?;
        reply(&self.0, me, group_id).await
    }

    async fn leave(&self, request: Request<LeaveGroupRequest>) -> Result<Response<LeaveGroupResponse>, Status> {
        let me = authenticate(&self.0.db, request.metadata()).await?;
        let group = request.into_inner().group_id;
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let left = sqlx::query("DELETE FROM group_members WHERE group_id = ? AND attendee_id = ?")
            .bind(group)
            .bind(me)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        if left.rows_affected() == 0 {
            return Ok(Response::new(LeaveGroupResponse {}));
        }
        sqlx::query(
            "UPDATE group_members SET role = ?2 WHERE group_id = ?1
                 AND attendee_id =
                     (SELECT attendee_id FROM group_members WHERE group_id = ?1 ORDER BY joined_at, attendee_id LIMIT 1)
                 AND NOT EXISTS (SELECT 1 FROM group_members WHERE group_id = ?1 AND role = ?2)",
        )
        .bind(group)
        .bind(Role::Admin)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        sqlx::query(
            "DELETE FROM groups WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM group_members WHERE group_id = ?1)",
        )
        .bind(group)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        announce(&self.0, me).await?;
        Ok(Response::new(LeaveGroupResponse {}))
    }
}

pub async fn invite_page(
    State(db): State<SqlitePool>,
    Path((app, code)): Path<(AppId, String)>,
) -> Result<Html<String>, StatusCode> {
    let is_code = code.bytes().all(|byte| byte.is_ascii_hexdigit());
    let is_app: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM festival_apps WHERE bundle_id = ?)")
        .bind(&app)
        .fetch_one(&db)
        .await
        .map_err(|error| {
            tracing::error!(%error, "database error");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    (is_code && is_app).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Html(INVITE_PAGE.replace("{app}", &app.0).replace("{code}", &code)))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use axum::body::to_bytes;
    use axum::http::header::CONTENT_TYPE;
    use axum::response::IntoResponse;
    use evd_proto::v1::attendees_server::Attendees;
    use evd_proto::v1::bracelets_server::Bracelets;
    use evd_proto::v1::groups_server::Groups;
    use evd_proto::v1::payments_server::Payments;
    use evd_proto::v1::{
        ListAttendeesRequest, ListBraceletsRequest, ListChargesRequest, ListGroupsRequest, PhotoRequest,
        SavePhotoRequest, UnpairRequest,
    };
    use evd_protocol::BasestationId;
    use sqlx::AssertSqlSafe;
    use tonic::Code;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::Database;
    use crate::history::SimulatedHistory;

    const ANA: &str = "ana";
    const MIHAI: &str = "mihai";
    const IOANA: &str = "ioana";
    const VLAD: &str = "vlad";
    const STAGE: BasestationId = BasestationId(7);
    const BAR: BasestationId = BasestationId(8);
    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0];

    async fn run(api: &Api, statement: impl Into<String>) {
        sqlx::query(AssertSqlSafe(statement.into())).execute(&api.0.db).await.unwrap();
    }

    async fn api() -> (Api, SimulatedHistory) {
        let history = SimulatedHistory::new(FestivalId(1));
        let db = Database::Demo.open().await.unwrap();
        let api = Api(AppState::new(db, Analytics::Simulated(history.clone()), Apple::default(), Default::default()));
        run(&api, "INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").await;
        run(&api, "INSERT INTO places (id, name, kind, festival_id) VALUES (7, 'Stage', 1, 1), (8, 'Bar', 2, 1)").await;
        for (id, festival, name) in [(1, 1, ANA), (2, 1, MIHAI), (3, 1, IOANA), (4, 2, VLAD)] {
            run(&api, format!("INSERT INTO attendees (id, festival_id, apple_id) VALUES ({id}, {festival}, '{name}')"))
                .await;
            run(
                &api,
                format!(
                    "INSERT INTO profiles (attendee_id, display_name, gender, country) VALUES ({id}, '{name}', 0, '')"
                ),
            )
            .await;
            sqlx::query("INSERT INTO sessions (token_hash, attendee_id) VALUES (?, ?)")
                .bind(SessionToken(name.into()).hash())
                .bind(id)
                .execute(&api.0.db)
                .await
                .unwrap();
        }
        (api, history)
    }

    async fn wear(api: &Api, attendee: u32, bracelet: BraceletId) {
        run(
            api,
            format!(
                "INSERT INTO bracelets (festival_id, id, display_name, attendee_id)
                 VALUES (1, '{bracelet}', 'someone', {attendee})"
            ),
        )
        .await;
    }

    fn signed<T>(token: &str, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        request
    }

    async fn create(api: &Api, token: &str, name: &str) -> AttendeeGroup {
        let request = CreateAttendeeGroupRequest { name: name.into(), photo: None };
        AttendeeGroups::create(api, signed(token, request)).await.unwrap().into_inner()
    }

    async fn code(api: &Api, token: &str) -> String {
        api.my_code(signed(token, MyCodeRequest {})).await.unwrap().into_inner().code
    }

    async fn scan(api: &Api, token: &str, group_id: u32, code: String) -> Result<AttendeeGroup, Code> {
        let added = api.add_by_code(signed(token, AddByCodeRequest { group_id, code })).await;
        added.map(Response::into_inner).map_err(|refused| refused.code())
    }

    async fn invite(api: &Api, token: &str, group_id: u32) -> Result<String, Code> {
        let invite = api.invite(signed(token, InviteToGroupRequest { group_id })).await;
        invite.map(|invite| invite.into_inner().code).map_err(|refused| refused.code())
    }

    async fn join(api: &Api, token: &str, code: &str) -> Result<AttendeeGroup, Code> {
        let joined = api.join(signed(token, JoinGroupRequest { code: code.into() })).await;
        joined.map(Response::into_inner).map_err(|refused| refused.code())
    }

    async fn set_role(
        api: &Api,
        token: &str,
        group_id: u32,
        attendee_id: u32,
        role: Role,
    ) -> Result<AttendeeGroup, Code> {
        let request = SetGroupRoleRequest { group_id, attendee_id, role: GroupRole::from(role).into() };
        api.set_role(signed(token, request)).await.map(Response::into_inner).map_err(|refused| refused.code())
    }

    async fn remove(api: &Api, token: &str, group_id: u32, attendee_id: u32) -> Result<AttendeeGroup, Code> {
        let removed = api.remove_member(signed(token, RemoveGroupMemberRequest { group_id, attendee_id })).await;
        removed.map(Response::into_inner).map_err(|refused| refused.code())
    }

    async fn leave(api: &Api, token: &str, group_id: u32) {
        api.leave(signed(token, LeaveGroupRequest { group_id })).await.unwrap();
    }

    async fn groups(api: &Api, token: &str) -> Vec<AttendeeGroup> {
        let request = signed(token, ListAttendeeGroupsRequest {});
        AttendeeGroups::list(api, request).await.unwrap().into_inner().groups
    }

    fn people(group: &AttendeeGroup) -> Vec<(&str, GroupRole)> {
        group.members.iter().map(|member| (member.display_name.as_str(), member.role())).collect()
    }

    #[tokio::test]
    async fn whoever_creates_a_group_adds_people_by_scanning_their_code() {
        let (api, _) = api().await;
        assert_eq!(groups(&api, ANA).await, []);
        let refused = CreateAttendeeGroupRequest { name: "  ".into(), photo: None };
        let refused = AttendeeGroups::create(&api, signed(ANA, refused)).await.unwrap_err();
        assert_eq!(refused.code(), Code::InvalidArgument);

        let crew = create(&api, ANA, " Crew ").await;
        assert_eq!((crew.name.as_str(), people(&crew)), ("Crew", vec![(ANA, GroupRole::Admin)]));
        let shown = code(&api, MIHAI).await;
        assert_eq!(scan(&api, IOANA, crew.id, shown.clone()).await, Err(Code::NotFound));
        for _ in 0..2 {
            let crew = scan(&api, ANA, crew.id, shown.clone()).await.unwrap();
            assert_eq!(people(&crew), [(ANA, GroupRole::Admin), (MIHAI, GroupRole::Member)]);
            assert_eq!(crew.members.iter().map(|member| member.is_you).collect::<Vec<_>>(), [true, false]);
        }
        assert_eq!(groups(&api, MIHAI).await.len(), 1);
        let ioanas = code(&api, IOANA).await;
        assert_eq!(scan(&api, MIHAI, crew.id, ioanas.clone()).await, Err(Code::PermissionDenied));
        assert_eq!(invite(&api, MIHAI, crew.id).await, Err(Code::PermissionDenied));

        code(&api, IOANA).await;
        assert_eq!(scan(&api, ANA, crew.id, ioanas).await, Err(Code::NotFound));
        let late = code(&api, IOANA).await;
        run(&api, "UPDATE attendee_codes SET created_at = datetime('now', '-11 minutes')").await;
        assert_eq!(scan(&api, ANA, crew.id, late).await, Err(Code::NotFound));
        let elsewhere = code(&api, VLAD).await;
        assert_eq!(scan(&api, ANA, crew.id, elsewhere).await, Err(Code::NotFound));
    }

    #[tokio::test]
    async fn invites_let_people_in_until_they_are_too_old_or_someone_is_removed() {
        let (api, _) = api().await;
        let crew = create(&api, ANA, "Crew").await.id;
        let first = invite(&api, ANA, crew).await.unwrap();
        assert_eq!(people(&join(&api, MIHAI, &first).await.unwrap()).len(), 2);
        assert_eq!(join(&api, VLAD, &first).await, Err(Code::NotFound));

        let second = invite(&api, ANA, crew).await.unwrap();
        assert_eq!(people(&remove(&api, ANA, crew, 2).await.unwrap()), [(ANA, GroupRole::Admin)]);
        assert_eq!(groups(&api, MIHAI).await, []);
        for invite in [first, second] {
            assert_eq!(join(&api, MIHAI, &invite).await, Err(Code::NotFound));
        }

        let third = invite(&api, ANA, crew).await.unwrap();
        run(&api, "UPDATE group_invites SET created_at = datetime('now', '-8 days')").await;
        assert_eq!(join(&api, MIHAI, &third).await, Err(Code::NotFound));
    }

    #[tokio::test]
    async fn a_group_always_has_an_admin_and_is_gone_without_people() {
        let (api, _) = api().await;
        let crew = create(&api, ANA, "Crew").await.id;
        let link = invite(&api, ANA, crew).await.unwrap();
        for friend in [MIHAI, IOANA] {
            join(&api, friend, &link).await.unwrap();
        }
        run(&api, "UPDATE group_members SET joined_at = datetime('now', '+' || attendee_id || ' seconds')").await;

        assert_eq!(set_role(&api, MIHAI, crew, 2, Role::Admin).await, Err(Code::PermissionDenied));
        assert_eq!(remove(&api, MIHAI, crew, 1).await, Err(Code::PermissionDenied));
        assert_eq!(set_role(&api, ANA, crew, 1, Role::Member).await, Err(Code::FailedPrecondition));
        assert_eq!(remove(&api, ANA, crew, 1).await, Err(Code::InvalidArgument));
        let promoted = set_role(&api, ANA, crew, 3, Role::Admin).await.unwrap();
        assert_eq!(people(&promoted)[2], (IOANA, GroupRole::Admin));
        let demoted = set_role(&api, IOANA, crew, 1, Role::Member).await.unwrap();
        assert_eq!(people(&demoted)[0], (ANA, GroupRole::Member));

        leave(&api, IOANA, crew).await;
        assert_eq!(people(&groups(&api, MIHAI).await[0]), [(ANA, GroupRole::Admin), (MIHAI, GroupRole::Member)]);
        for _ in 0..2 {
            leave(&api, ANA, crew).await;
        }
        assert_eq!(people(&groups(&api, MIHAI).await[0]), [(MIHAI, GroupRole::Admin)]);
        leave(&api, MIHAI, crew).await;
        let left: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM groups").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn friends_see_where_everyone_was_last_also_after_a_restart() {
        let (api, history) = api().await;
        let (anas, mihais, spare) =
            (BraceletId::from_serial(1), BraceletId::from_serial(2), BraceletId::from_serial(3));
        let crew = create(&api, ANA, "Crew").await.id;
        join(&api, MIHAI, &invite(&api, ANA, crew).await.unwrap()).await.unwrap();
        wear(&api, 1, anas).await;
        wear(&api, 2, mihais).await;
        wear(&api, 2, spare).await;
        let seen = async || -> Vec<Option<(String, u64)>> {
            let last = |member: &GroupMember| {
                let LastSeen { place, at } = member.last_seen.clone()?;
                let at = SystemTime::try_from(at.unwrap()).unwrap();
                Some((place, at.duration_since(UNIX_EPOCH).unwrap().as_secs()))
            };
            groups(&api, ANA).await[0].members.iter().map(last).collect()
        };
        assert_eq!(seen().await, [None, None]);

        for (bracelet, station, arrived) in [(mihais, STAGE, 100), (spare, BAR, 500)] {
            history.arrive(bracelet, station, UNIX_EPOCH + Duration::from_secs(arrived));
            history.leave(bracelet, UNIX_EPOCH + Duration::from_secs(arrived + 60));
        }
        assert_eq!(seen().await, [None, Some(("Bar".into(), 560))]);

        let live = api.0.live(FestivalId(1));
        live.bracelet_heard(mihais, STAGE, -60);
        assert_eq!(seen().await[1].as_ref().unwrap().0, "Stage");
        live.end_second(SystemTime::now() + Duration::from_secs(180));
        assert_eq!(seen().await[1].as_ref().unwrap().0, "Stage");

        run(&api, "DELETE FROM places WHERE id = 7").await;
        assert_eq!(seen().await, [None, Some(("Bar".into(), 560))]);
        run(&api, "DELETE FROM places WHERE id = 8").await;
        assert_eq!(seen().await, [None, None]);
    }

    #[tokio::test]
    async fn only_friends_see_each_others_pictures() {
        let (api, _) = api().await;
        let save = async |token: &str, photo: Option<Vec<u8>>| {
            let saved = api.save_photo(signed(token, SavePhotoRequest { photo })).await;
            saved.map(|saved| saved.into_inner().photo_id).map_err(|refused| refused.code())
        };
        let photo = async |token: &str, id: &str| {
            let photo = api.photo(signed(token, PhotoRequest { id: id.into() })).await;
            photo.map(|photo| photo.into_inner().photo).map_err(|refused| refused.code())
        };
        assert_eq!(save(ANA, Some(b"\x89PNG\r\n\x1a\n".to_vec())).await, Err(Code::InvalidArgument));
        let first = save(ANA, Some(JPEG.to_vec())).await.unwrap().unwrap();
        let portrait = save(ANA, Some(JPEG.to_vec())).await.unwrap().unwrap();
        assert_ne!(first, portrait);
        assert_eq!(photo(ANA, &first).await, Err(Code::NotFound));
        assert_eq!(photo(ANA, &portrait).await, Ok(JPEG.to_vec()));

        let request = CreateAttendeeGroupRequest { name: "Crew".into(), photo: Some(JPEG.to_vec()) };
        let crew = AttendeeGroups::create(&api, signed(ANA, request)).await.unwrap().into_inner();
        let emblem = crew.photo_id.unwrap();
        for id in [&portrait, &emblem] {
            assert_eq!(photo(MIHAI, id).await, Err(Code::NotFound));
        }
        let crew = join(&api, MIHAI, &invite(&api, ANA, crew.id).await.unwrap()).await.unwrap();
        assert_eq!(crew.members[0].photo_id.as_ref(), Some(&portrait));
        for id in [&portrait, &emblem] {
            assert_eq!(photo(MIHAI, id).await, Ok(JPEG.to_vec()));
        }
        assert_eq!(save(ANA, None).await, Ok(None));
        assert_eq!(photo(ANA, &portrait).await, Err(Code::NotFound));
    }

    #[tokio::test]
    async fn organizers_see_the_picture_of_whoever_wears_a_bracelet() {
        let (api, _) = api().await;
        let [worn, other] = [1, 2].map(BraceletId::from_serial);
        wear(&api, 1, worn).await;
        wear(&api, 2, other).await;
        let pictures = async || {
            let listed = Bracelets::list(&api, Request::new(ListBraceletsRequest { festival_id: 1 })).await.unwrap();
            listed.into_inner().bracelets.into_iter().map(|worn| (worn.id, worn.photo_id)).collect::<HashMap<_, _>>()
        };
        let shown = async |id: &str| {
            let reply = photos::show(State(api.0.clone()), Path(id.into())).await.map(IntoResponse::into_response)?;
            Ok::<_, StatusCode>((
                reply.headers()[CONTENT_TYPE].to_str().unwrap().to_owned(),
                to_bytes(reply.into_body(), usize::MAX).await.unwrap(),
            ))
        };
        let nobody = HashMap::from([(worn.to_string(), None), (other.to_string(), None)]);
        assert_eq!(pictures().await, nobody);

        let saved = api.save_photo(signed(ANA, SavePhotoRequest { photo: Some(JPEG.to_vec()) })).await.unwrap();
        let photo = saved.into_inner().photo_id.unwrap();
        let only_ana = HashMap::from([(worn.to_string(), Some(photo.clone())), (other.to_string(), None)]);
        assert_eq!(pictures().await, only_ana);
        assert_eq!(shown(&photo).await, Ok(("image/jpeg".into(), JPEG.into())));
        assert_eq!(shown("1").await, Err(StatusCode::NOT_FOUND));

        api.save_photo(signed(ANA, SavePhotoRequest { photo: None })).await.unwrap();
        assert_eq!(pictures().await, nobody);
        assert_eq!(shown(&photo).await, Err(StatusCode::NOT_FOUND));
    }

    #[tokio::test]
    async fn organizers_see_the_bracelets_people_wear_now() {
        let (api, _) = api().await;
        let crew = create(&api, ANA, "Crew").await.id;
        let listed = async || {
            let listed = Groups::list(&api, Request::new(ListGroupsRequest { festival_id: 1 })).await.unwrap();
            listed.into_inner().groups.into_iter().map(|group| (group.id, group.members)).collect::<Vec<_>>()
        };
        assert_eq!(listed().await, [(crew, vec![])]);
        for bracelet in [1, 2].map(BraceletId::from_serial) {
            wear(&api, 1, bracelet).await;
            assert_eq!(listed().await, [(crew, vec![bracelet.to_string()])]);
            let unpair = UnpairRequest { id: bracelet.to_string(), festival_id: 1 };
            Bracelets::unpair(&api, Request::new(unpair)).await.unwrap();
        }
        assert_eq!(groups(&api, ANA).await.len(), 1);
    }

    #[tokio::test]
    async fn organizers_still_see_people_who_unpaired_their_bracelet() {
        let (api, _) = api().await;
        let crew = create(&api, ANA, "Crew").await.id;
        run(&api, "INSERT INTO merchants (id, festival_id, name) VALUES (1, 1, 'Bar')").await;
        run(&api, "INSERT INTO attendees (id, festival_id, apple_id) VALUES (9, 1, 'no profile')").await;
        let ana = async || {
            let listed = Attendees::list(&api, Request::new(ListAttendeesRequest { festival_id: 1 })).await.unwrap();
            let people = listed.into_inner().people;
            assert!(people.iter().all(|person| person.id != 9));
            let ana = people.into_iter().find(|person| person.id == 1).unwrap();
            assert_eq!(ana.profile.unwrap().display_name, ANA);
            assert_eq!(ana.group_ids, [crew]);
            ana.bracelets.into_iter().map(|worn| worn.id).collect::<Vec<_>>()
        };
        assert_eq!(ana().await, Vec::<String>::new());

        let bracelet = BraceletId::from_serial(1);
        wear(&api, 1, bracelet).await;
        assert_eq!(ana().await, [bracelet.to_string()]);
        run(
            &api,
            format!(
                "INSERT INTO charges (merchant_id, amount_cents, status, bracelet_id, attendee_id)
                 VALUES (1, 500, 1, '{bracelet}', 1), (1, 900, 1, NULL, 2)"
            ),
        )
        .await;

        let unpair = UnpairRequest { id: bracelet.to_string(), festival_id: 1 };
        Bracelets::unpair(&api, Request::new(unpair)).await.unwrap();
        assert_eq!(ana().await, Vec::<String>::new());
        let hers = ListChargesRequest { bracelet: None, festival_id: 1, attendee_id: Some(1) };
        let charges = api.list_charges(Request::new(hers)).await.unwrap().into_inner().charges;
        let paid: Vec<_> = charges.iter().map(|charge| (charge.attendee_id, charge.bracelet.as_deref())).collect();
        assert_eq!(paid, [(Some(1), None)]);
    }

    #[tokio::test]
    async fn an_invite_opens_the_app_it_is_for() {
        let (api, _) = api().await;
        let page = async |app: &str, code: &str| {
            let path = Path((AppId(app.into()), code.into()));
            invite_page(State(api.0.db.clone()), path).await.map(|Html(page)| page)
        };
        let app = "sh.deadlock.mountainplease";
        assert!(page(app, "c0de").await.unwrap().contains("href=\"sh.deadlock.mountainplease://join/c0de\""));
        assert_eq!(page("com.example.stranger", "c0de").await, Err(StatusCode::NOT_FOUND));
        assert_eq!(page(app, "\"><script>").await, Err(StatusCode::NOT_FOUND));
    }
}
