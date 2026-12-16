//! Equipo: miembros de cada workspace, acceso a sus espacios e invitaciones por enlace.
//!
//! - El workspace es la unidad de equipo: propietario, administrador o miembro.
//! - Los propietarios/administradores ven todos los espacios del workspace; un miembro solo los
//!   espacios con acceso explícito o si tiene marcado «todos los espacios».
//! - Los espacios conservan sus propios miembros explícitos (propietario/editor) para compatibilidad
//!   y para dar acceso concreto dentro de un workspace.
//! - Una invitación es un enlace de un solo uso que caduca. Quien la abre entra en el workspace
//!   (con su cuenta, o creando una). Si es para una persona sin acceso (traída de otra
//!   herramienta), se queda con esa cuenta: sus tareas, tiempo y comentarios.

use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::auth::{random_secret, sha256_hex, ts};
use crate::models::*;
use crate::{Db, Error, Result};

// ---------- Invitaciones antiguas por espacio (compatibilidad de la API) ----------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewInvite {
    /// "owner" o "editor" (por defecto) dentro del espacio.
    #[serde(default)]
    pub role: Option<String>,
    /// Días de validez (1-30; 7 por defecto).
    #[serde(default)]
    pub days: Option<i64>,
    /// Persona sin acceso del espacio que reclamará su cuenta.
    #[serde(default)]
    pub person_id: Option<i64>,
}

// ---------- Equipo a nivel de workspace ----------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AddWorkspaceMember {
    pub username: String,
    /// "owner", "admin" o "member" (por defecto).
    #[serde(default)]
    pub role: Option<String>,
    /// Acceso a todos los espacios del workspace (para el rol miembro).
    #[serde(default)]
    pub all_spaces: bool,
    /// Espacios concretos cuando no es `all_spaces`.
    #[serde(default)]
    pub space_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkspaceMemberPatch {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub all_spaces: Option<bool>,
    #[serde(default)]
    pub space_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceMember {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub role: String,
    pub can_login: bool,
    pub all_spaces: bool,
    /// Espacios accesibles actualmente dentro del workspace (incluye los implícitos de owner/admin).
    pub space_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewWorkspaceInvite {
    /// "owner", "admin" o "member" (por defecto).
    #[serde(default)]
    pub role: Option<String>,
    /// Días de validez (1-30; 7 por defecto).
    #[serde(default)]
    pub days: Option<i64>,
    /// Persona sin acceso del workspace que reclamará su cuenta.
    #[serde(default)]
    pub person_id: Option<i64>,
    /// Acceso a todos los espacios del workspace (para el rol miembro).
    #[serde(default)]
    pub all_spaces: Option<bool>,
    /// Espacios concretos cuando no es `all_spaces`.
    #[serde(default)]
    pub space_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Invite {
    pub id: i64,
    pub workspace_id: i64,
    pub role: String,
    pub all_spaces: bool,
    pub space_ids: Vec<i64>,
    pub space_names: Vec<String>,
    pub person_id: Option<i64>,
    pub person_name: Option<String>,
    pub created_by_name: Option<String>,
    pub expires_at: String,
    pub created_at: String,
}

/// Invitación recién creada: el enlace solo se ve ahora.
#[derive(Debug, Clone, Serialize)]
pub struct CreatedInvite {
    #[serde(flatten)]
    pub invite: Invite,
    pub token: String,
}

/// Lo que ve quien abre el enlace (sin entrar).
#[derive(Debug, Clone, Serialize)]
pub struct InviteInfo {
    pub workspace_name: String,
    pub role: String,
    pub all_spaces: bool,
    pub space_names: Vec<String>,
    pub invited_by: Option<String>,
    /// Si es para reclamar una cuenta: el nombre de esa persona.
    pub person_name: Option<String>,
    pub expires_at: String,
}

/// Resultado de aceptar una invitación: workspace y primer espacio accesible (si lo hay).
#[derive(Debug, Clone, Serialize)]
pub struct InviteResult {
    pub workspace_id: i64,
    pub space_id: Option<i64>,
}

/// Datos para crear la cuenta al aceptar (o el usuario y la contraseña de la cuenta reclamada).
#[derive(Debug, Clone, Deserialize)]
pub struct InviteSignup {
    pub username: String,
    pub name: String,
    pub password: String,
}

#[derive(Debug, Clone, FromRow)]
struct InviteDbRow {
    id: i64,
    workspace_id: i64,
    role: String,
    all_spaces: bool,
    person_id: Option<i64>,
    person_name: Option<String>,
    created_by_name: Option<String>,
    expires_at: String,
    created_at: String,
    used_at: Option<String>,
}

const INVITE_SELECT: &str = "SELECT i.id, i.workspace_id, i.role, i.all_spaces, i.person_id, p.name AS person_name,
       c.name AS created_by_name, i.expires_at, i.created_at, i.used_at
FROM workspace_invites i LEFT JOIN users p ON p.id = i.person_id LEFT JOIN users c ON c.id = i.created_by";

fn parse_role(role: Option<&str>) -> Result<Role> {
    match role.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(Role::Editor),
        Some(r) => Role::parse(r).ok_or_else(|| Error::Invalid(format!("rol desconocido '{r}' (owner o editor)"))),
    }
}

fn parse_workspace_role(role: Option<&str>) -> Result<WorkspaceRole> {
    match role.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(WorkspaceRole::Member),
        Some(r) => WorkspaceRole::parse(r)
            .ok_or_else(|| Error::Invalid(format!("rol desconocido '{r}' (owner, admin o member)"))),
    }
}

fn clean_ids(ids: &[i64]) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    for id in ids {
        if !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

impl Db {
    // ---------- Helpers de workspace ----------

    async fn workspace_owners(&self, workspace_id: i64) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM workspace_members WHERE workspace_id = ? AND role = 'owner'")
            .bind(workspace_id)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn require_workspace_admin(&self, a: &Actor, workspace_id: i64) -> Result<WorkspaceRole> {
        let role = self
            .workspace_role(a.user_id, workspace_id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("workspace {workspace_id}")))?;
        if role == WorkspaceRole::Member {
            return Err(Error::Forbidden("solo los administradores del workspace pueden gestionar el equipo".into()));
        }
        Ok(role)
    }

    async fn validate_workspace_spaces(&self, workspace_id: i64, ids: &[i64]) -> Result<Vec<i64>> {
        let ids = clean_ids(ids);
        for id in &ids {
            let ws: Option<i64> = sqlx::query_scalar("SELECT workspace_id FROM spaces WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
            if ws != Some(workspace_id) {
                return Err(Error::Invalid(format!("el espacio {id} no es de este workspace")));
            }
        }
        Ok(ids)
    }

    async fn workspace_member(&self, workspace_id: i64, user_id: i64) -> Result<WorkspaceMember> {
        let row: Option<(i64, String, String, String, bool, bool)> = sqlx::query_as(
            "SELECT u.id, u.username, u.name, m.role, u.can_login, m.all_spaces
             FROM workspace_members m JOIN users u ON u.id = m.user_id
             WHERE m.workspace_id = ? AND m.user_id = ?",
        )
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let (id, username, name, role, can_login, all_spaces) =
            row.ok_or_else(|| Error::NotFound("miembro del workspace".into()))?;
        let space_ids: Vec<i64> = if role == "owner" || role == "admin" || all_spaces {
            sqlx::query_scalar("SELECT id FROM spaces WHERE workspace_id = ? ORDER BY id")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await?
        } else {
            sqlx::query_scalar(
                "SELECT sm.space_id FROM space_members sm JOIN spaces s ON s.id = sm.space_id
                 WHERE s.workspace_id = ? AND sm.user_id = ? ORDER BY sm.space_id",
            )
            .bind(workspace_id)
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?
        };
        Ok(WorkspaceMember { id, username, name, role, can_login, all_spaces, space_ids })
    }

    /// Miembros del workspace con su rol y espacios accesibles.
    pub async fn workspace_members(&self, a: &Actor, workspace_id: i64) -> Result<Vec<WorkspaceMember>> {
        if self.workspace_role(a.user_id, workspace_id).await?.is_none() {
            return Err(Error::NotFound(format!("workspace {workspace_id}")));
        }
        let rows: Vec<(i64, String, String, String, bool, bool)> = sqlx::query_as(
            "SELECT u.id, u.username, u.name, m.role, u.can_login, m.all_spaces
             FROM workspace_members m JOIN users u ON u.id = m.user_id
             WHERE m.workspace_id = ? ORDER BY CASE m.role WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 ELSE 2 END, u.id",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::new();
        for (id, ..) in rows {
            out.push(self.workspace_member(workspace_id, id).await?);
        }
        Ok(out)
    }

    /// Añade a alguien que ya tiene cuenta al workspace.
    pub async fn add_workspace_member(&self, a: &Actor, workspace_id: i64, new: AddWorkspaceMember) -> Result<WorkspaceMember> {
        let actor_role = self.require_workspace_admin(a, workspace_id).await?;
        let role = parse_workspace_role(new.role.as_deref())?;
        if role == WorkspaceRole::Owner && actor_role != WorkspaceRole::Owner {
            return Err(Error::Forbidden("solo un propietario puede añadir otro propietario".into()));
        }
        let user = self
            .find_user(new.username.trim())
            .await?
            .ok_or_else(|| Error::Invalid(format!("no hay ninguna cuenta '{}' en este servidor", new.username.trim())))?;
        if self.workspace_role(user.id, workspace_id).await?.is_some() {
            return Err(Error::Invalid(format!("{} ya es miembro del workspace", user.name)));
        }
        let all_spaces = role != WorkspaceRole::Member || new.all_spaces;
        let ids = self.validate_workspace_spaces(workspace_id, new.space_ids.as_deref().unwrap_or(&[])).await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO workspace_members (workspace_id, user_id, role, all_spaces) VALUES (?, ?, ?, ?)")
            .bind(workspace_id)
            .bind(user.id)
            .bind(role.as_str())
            .bind(all_spaces)
            .execute(&mut *tx)
            .await?;
        if role == WorkspaceRole::Member && !all_spaces {
            for sid in ids {
                sqlx::query("INSERT OR IGNORE INTO space_members (space_id, user_id, role) VALUES (?, ?, 'editor')")
                    .bind(sid)
                    .bind(user.id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        self.workspace_member(workspace_id, user.id).await
    }

    /// Cambia el rol, el acceso a todos los espacios o los espacios concretos de un miembro.
    pub async fn update_workspace_member(
        &self,
        a: &Actor,
        workspace_id: i64,
        user_id: i64,
        patch: WorkspaceMemberPatch,
    ) -> Result<WorkspaceMember> {
        let actor_role = self.require_workspace_admin(a, workspace_id).await?;
        let (cur_role, cur_all): (String, bool) = sqlx::query_as(
            "SELECT role, all_spaces FROM workspace_members WHERE workspace_id = ? AND user_id = ?",
        )
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| Error::NotFound("miembro del workspace".into()))?;
        let new_role = match patch.role.as_deref() {
            Some(r) => parse_workspace_role(Some(r))?,
            None => WorkspaceRole::parse(&cur_role).unwrap_or(WorkspaceRole::Member),
        };
        if (cur_role == "owner" || new_role == WorkspaceRole::Owner) && actor_role != WorkspaceRole::Owner {
            return Err(Error::Forbidden("solo un propietario puede cambiar el rol de un propietario".into()));
        }
        if cur_role == "owner" && new_role != WorkspaceRole::Owner && self.workspace_owners(workspace_id).await? <= 1 {
            return Err(Error::Invalid("el workspace necesita al menos un propietario".into()));
        }
        let new_all = if new_role == WorkspaceRole::Member {
            patch.all_spaces.unwrap_or(cur_all)
        } else {
            true
        };
        let ids = match patch.space_ids.as_deref() {
            Some(raw) => Some(self.validate_workspace_spaces(workspace_id, raw).await?),
            None => None,
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE workspace_members SET role = ?, all_spaces = ? WHERE workspace_id = ? AND user_id = ?")
            .bind(new_role.as_str())
            .bind(new_all)
            .bind(workspace_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        if new_role == WorkspaceRole::Member {
            if let Some(ids) = ids {
                if !new_all {
                    let ws_spaces: Vec<i64> = sqlx::query_scalar("SELECT id FROM spaces WHERE workspace_id = ?")
                        .bind(workspace_id)
                        .fetch_all(&mut *tx)
                        .await?;
                    for sid in ws_spaces {
                        if !ids.contains(&sid) {
                            sqlx::query("DELETE FROM space_members WHERE space_id = ? AND user_id = ?")
                                .bind(sid)
                                .bind(user_id)
                                .execute(&mut *tx)
                                .await?;
                        }
                    }
                    for sid in ids {
                        sqlx::query("INSERT OR IGNORE INTO space_members (space_id, user_id, role) VALUES (?, ?, 'editor')")
                            .bind(sid)
                            .bind(user_id)
                            .execute(&mut *tx)
                            .await?;
                    }
                }
            }
        }
        tx.commit().await?;
        self.workspace_member(workspace_id, user_id).await
    }

    /// Quita a alguien del workspace (y de todos sus espacios). Un propietario solo puede salir
    /// o ser quitado si queda otro propietario.
    pub async fn remove_workspace_member(&self, a: &Actor, workspace_id: i64, user_id: i64) -> Result<()> {
        let actor_role = match self.workspace_role(a.user_id, workspace_id).await? {
            Some(r) => r,
            None => return Err(Error::NotFound(format!("workspace {workspace_id}"))),
        };
        if user_id != a.user_id && actor_role == WorkspaceRole::Member {
            return Err(Error::Forbidden("solo los administradores del workspace pueden quitar miembros".into()));
        }
        let target_role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM workspace_members WHERE workspace_id = ? AND user_id = ?",
        )
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let target_role = target_role.ok_or_else(|| Error::NotFound("miembro del workspace".into()))?;
        if target_role == "owner" && actor_role != WorkspaceRole::Owner && user_id != a.user_id {
            return Err(Error::Forbidden("solo un propietario puede quitar a otro propietario".into()));
        }
        if target_role == "owner" && self.workspace_owners(workspace_id).await? <= 1 {
            return Err(Error::Invalid("el workspace necesita al menos un propietario".into()));
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM space_members WHERE user_id = ? AND space_id IN (SELECT id FROM spaces WHERE workspace_id = ?)",
        )
        .bind(user_id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM workspace_members WHERE workspace_id = ? AND user_id = ?")
            .bind(workspace_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    // ---------- Invitaciones de workspace ----------

    async fn invite_spaces(&self, invite_id: i64) -> Result<Vec<(i64, String, String)>> {
        Ok(sqlx::query_as(
            "SELECT s.id, s.name, isp.role FROM workspace_invite_spaces isp JOIN spaces s ON s.id = isp.space_id
             WHERE isp.invite_id = ? ORDER BY s.id",
        )
        .bind(invite_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn map_invite(&self, row: InviteDbRow) -> Result<Invite> {
        let spaces = self.invite_spaces(row.id).await?;
        Ok(Invite {
            id: row.id,
            workspace_id: row.workspace_id,
            role: row.role,
            all_spaces: row.all_spaces,
            space_ids: spaces.iter().map(|(id, _, _)| *id).collect(),
            space_names: spaces.into_iter().map(|(_, n, _)| n).collect(),
            person_id: row.person_id,
            person_name: row.person_name,
            created_by_name: row.created_by_name,
            expires_at: row.expires_at,
            created_at: row.created_at,
        })
    }

    async fn get_invite(&self, id: i64) -> Result<Invite> {
        let row: InviteDbRow = sqlx::query_as(&format!("{INVITE_SELECT} WHERE i.id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("invitación {id}")))?;
        self.map_invite(row).await
    }

    async fn insert_workspace_invite(
        &self,
        a: &Actor,
        workspace_id: i64,
        role: WorkspaceRole,
        all_spaces: bool,
        person_id: Option<i64>,
        days: Option<i64>,
        grants: Vec<(i64, Role)>,
    ) -> Result<CreatedInvite> {
        if let Some(p) = person_id {
            let ok: Option<i64> = sqlx::query_scalar(
                "SELECT u.id FROM users u JOIN workspace_members m ON m.user_id = u.id
                 WHERE u.id = ? AND m.workspace_id = ? AND u.can_login = 0",
            )
            .bind(p)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await?;
            ok.ok_or_else(|| Error::Invalid("esa persona no es del workspace o ya tiene acceso".into()))?;
        }
        let token = format!("inv_{}", random_secret(24));
        let expires = Utc::now() + Duration::days(days.unwrap_or(7).clamp(1, 30));
        let mut tx = self.pool.begin().await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO workspace_invites (token_hash, workspace_id, role, all_spaces, person_id, created_by, expires_at)
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(sha256_hex(&token))
        .bind(workspace_id)
        .bind(role.as_str())
        .bind(all_spaces)
        .bind(person_id)
        .bind(a.user_id)
        .bind(ts(expires))
        .fetch_one(&mut *tx)
        .await?;
        for (sid, space_role) in grants {
            sqlx::query("INSERT INTO workspace_invite_spaces (invite_id, space_id, role) VALUES (?, ?, ?)")
                .bind(id)
                .bind(sid)
                .bind(space_role.as_str())
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        let invite = self.get_invite(id).await?;
        Ok(CreatedInvite { invite, token })
    }

    /// Crea una invitación por enlace al workspace (rol y acceso a todos o algunos espacios).
    pub async fn create_workspace_invite(&self, a: &Actor, workspace_id: i64, new: NewWorkspaceInvite) -> Result<CreatedInvite> {
        let actor_role = self.require_workspace_admin(a, workspace_id).await?;
        let role = parse_workspace_role(new.role.as_deref())?;
        if role == WorkspaceRole::Owner && actor_role != WorkspaceRole::Owner {
            return Err(Error::Forbidden("solo un propietario puede invitar otro propietario".into()));
        }
        let all_spaces = role != WorkspaceRole::Member || new.all_spaces.unwrap_or(false);
        let ids = self.validate_workspace_spaces(workspace_id, new.space_ids.as_deref().unwrap_or(&[])).await?;
        let grants = if role == WorkspaceRole::Member && !all_spaces {
            ids.into_iter().map(|id| (id, Role::Editor)).collect()
        } else {
            Vec::new()
        };
        self.insert_workspace_invite(a, workspace_id, role, all_spaces, new.person_id, new.days, grants).await
    }

    /// Invitaciones pendientes de un workspace.
    pub async fn list_workspace_invites(&self, a: &Actor, workspace_id: i64) -> Result<Vec<Invite>> {
        self.require_workspace_admin(a, workspace_id).await?;
        let rows: Vec<InviteDbRow> = sqlx::query_as(&format!(
            "{INVITE_SELECT} WHERE i.workspace_id = ? AND i.used_at IS NULL AND i.expires_at > ? ORDER BY i.id DESC"
        ))
        .bind(workspace_id)
        .bind(ts(Utc::now()))
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::new();
        for r in rows {
            out.push(self.map_invite(r).await?);
        }
        Ok(out)
    }

    async fn valid_invite(&self, token: &str) -> Result<InviteDbRow> {
        let row: Option<InviteDbRow> = sqlx::query_as(&format!("{INVITE_SELECT} WHERE i.token_hash = ?"))
            .bind(sha256_hex(token.trim()))
            .fetch_optional(&self.pool)
            .await?;
        let row = row.ok_or_else(|| Error::NotFound("invitación no válida".into()))?;
        if row.used_at.is_some() {
            return Err(Error::Invalid("esta invitación ya se usó: pide otra".into()));
        }
        if row.expires_at <= ts(Utc::now()) {
            return Err(Error::Invalid("esta invitación caducó: pide otra".into()));
        }
        Ok(row)
    }

    /// Lo que se muestra al abrir el enlace.
    pub async fn invite_info(&self, token: &str) -> Result<InviteInfo> {
        let row = self.valid_invite(token).await?;
        let workspace_name: String = sqlx::query_scalar("SELECT name FROM workspaces WHERE id = ?")
            .bind(row.workspace_id)
            .fetch_one(&self.pool)
            .await?;
        let spaces = self.invite_spaces(row.id).await?;
        Ok(InviteInfo {
            workspace_name,
            role: row.role,
            all_spaces: row.all_spaces,
            space_names: spaces.into_iter().map(|(_, n, _)| n).collect(),
            invited_by: row.created_by_name,
            person_name: row.person_name,
            expires_at: row.expires_at,
        })
    }

    async fn use_invite(&self, row: &InviteDbRow, user_id: i64) -> Result<InviteResult> {
        let grants = self.invite_spaces(row.id).await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO workspace_members (workspace_id, user_id, role, all_spaces) VALUES (?, ?, ?, ?)
             ON CONFLICT(workspace_id, user_id) DO UPDATE SET
               role = CASE
                   WHEN workspace_members.role = 'owner' THEN 'owner'
                   WHEN excluded.role = 'owner' THEN 'owner'
                   WHEN workspace_members.role = 'admin' THEN 'admin'
                   WHEN excluded.role = 'admin' THEN 'admin'
                   ELSE workspace_members.role END,
               all_spaces = CASE WHEN workspace_members.all_spaces = 1 OR excluded.all_spaces = 1 THEN 1 ELSE 0 END",
        )
        .bind(row.workspace_id)
        .bind(user_id)
        .bind(&row.role)
        .bind(row.all_spaces)
        .execute(&mut *tx)
        .await?;
        for (sid, _, space_role) in grants {
            sqlx::query(
                "INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, ?)
                 ON CONFLICT(space_id, user_id) DO UPDATE SET role = CASE WHEN excluded.role = 'owner' THEN 'owner' ELSE role END",
            )
            .bind(sid)
            .bind(user_id)
            .bind(space_role)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("UPDATE workspace_invites SET used_by = ?, used_at = ? WHERE id = ?")
            .bind(user_id)
            .bind(ts(Utc::now()))
            .bind(row.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let space_id: Option<i64> = sqlx::query_scalar(
            "SELECT m.space_id FROM effective_space_members m JOIN spaces s ON s.id = m.space_id
             WHERE m.user_id = ? AND s.workspace_id = ? ORDER BY m.space_id LIMIT 1",
        )
        .bind(user_id)
        .bind(row.workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(InviteResult { workspace_id: row.workspace_id, space_id })
    }

    /// Acepta una invitación con una cuenta que ya existe.
    pub async fn accept_invite(&self, user_id: i64, token: &str) -> Result<InviteResult> {
        let row = self.valid_invite(token).await?;
        if let Some(p) = row.person_id.filter(|p| *p != user_id) {
            self.merge_person(p, user_id).await?;
        }
        self.use_invite(&row, user_id).await
    }

    /// Acepta creando la cuenta (o reclamando la de la persona sin acceso, con su historial).
    pub async fn accept_invite_signup(&self, token: &str, s: InviteSignup) -> Result<(User, InviteResult)> {
        let row = self.valid_invite(token).await?;
        let user = match row.person_id {
            Some(p) => {
                let username = crate::auth::validate_username(&s.username)?;
                if self.find_user(&username).await?.is_some_and(|u| u.id != p) {
                    return Err(Error::Invalid(format!("el usuario '{username}' ya existe")));
                }
                sqlx::query("UPDATE users SET username = ?, name = ? WHERE id = ?")
                    .bind(&username)
                    .bind(crate::db::required_name(&s.name)?)
                    .bind(p)
                    .execute(&self.pool)
                    .await?;
                self.set_password(p, &s.password, None).await?;
                self.get_user(p).await?
            }
            None => self.create_user(NewUser { username: s.username, name: s.name, password: s.password }).await?,
        };
        let res = self.use_invite(&row, user.id).await?;
        Ok((self.get_user(user.id).await?, res))
    }

    /// Revoca una invitación (administradores del workspace o propietario del espacio enlazado).
    pub async fn revoke_invite(&self, a: &Actor, id: i64) -> Result<()> {
        let workspace_id: i64 = sqlx::query_scalar("SELECT workspace_id FROM workspace_invites WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("invitación {id}")))?;
        let ws_role = self.workspace_role(a.user_id, workspace_id).await?;
        let mut allowed = matches!(ws_role, Some(WorkspaceRole::Owner | WorkspaceRole::Admin));
        if !allowed {
            let spaces: Vec<i64> = sqlx::query_scalar("SELECT space_id FROM workspace_invite_spaces WHERE invite_id = ?")
                .bind(id)
                .fetch_all(&self.pool)
                .await?;
            for sid in spaces {
                if self.member_role(a.user_id, sid).await? == Some(Role::Owner) {
                    allowed = true;
                    break;
                }
            }
        }
        if !allowed {
            return Err(Error::NotFound(format!("invitación {id}")));
        }
        sqlx::query("DELETE FROM workspace_invites WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    // ---------- API de espacios (compatibilidad y acceso concreto) ----------

    async fn owners(&self, space_id: i64) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM effective_space_members WHERE space_id = ? AND role = 'owner'")
            .bind(space_id)
            .fetch_one(&self.pool)
            .await?)
    }

    /// Añade al espacio a alguien que ya tiene cuenta (por su usuario).
    pub async fn add_member(&self, a: &Actor, space_id: i64, username: &str, role: Option<&str>) -> Result<Member> {
        self.require_owner(a, space_id).await?;
        let role = parse_role(role)?;
        let user = self
            .find_user(username.trim())
            .await?
            .ok_or_else(|| Error::Invalid(format!("no hay ninguna cuenta '{}' en este servidor", username.trim())))?;
        let explicit: Option<i64> = sqlx::query_scalar("SELECT 1 FROM space_members WHERE space_id = ? AND user_id = ?")
            .bind(space_id)
            .bind(user.id)
            .fetch_optional(&self.pool)
            .await?;
        if explicit.is_some() {
            return Err(Error::Invalid(format!("{} ya es miembro del espacio", user.name)));
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, ?)")
            .bind(space_id)
            .bind(user.id)
            .bind(role.as_str())
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role)
             SELECT s.workspace_id, ?, CASE WHEN EXISTS
                 (SELECT 1 FROM workspace_members w WHERE w.workspace_id = s.workspace_id AND w.role = 'owner')
                 THEN 'member' ELSE 'owner' END
             FROM spaces s WHERE s.id = ?",
        )
        .bind(user.id)
        .bind(space_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Member { id: user.id, username: user.username, name: user.name, role: role.as_str().into(), can_login: user.can_login })
    }

    /// Cambia el rol explícito de un miembro en un espacio. Siempre queda al menos un propietario.
    pub async fn set_member_role(&self, a: &Actor, space_id: i64, user_id: i64, role: &str) -> Result<()> {
        self.require_owner(a, space_id).await?;
        let role = parse_role(Some(role))?;
        let cur: Option<String> = sqlx::query_scalar("SELECT role FROM space_members WHERE space_id = ? AND user_id = ?")
            .bind(space_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        let cur = cur.ok_or_else(|| Error::NotFound("miembro".into()))?;
        if Role::parse(&cur) == Some(Role::Owner) && role == Role::Editor && self.owners(space_id).await? <= 1 {
            return Err(Error::Invalid("el espacio necesita al menos un propietario".into()));
        }
        sqlx::query("UPDATE space_members SET role = ? WHERE space_id = ? AND user_id = ?")
            .bind(role.as_str())
            .bind(space_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Quita a un miembro del espacio (los propietarios a cualquiera; cada uno puede salir).
    pub async fn remove_member(&self, a: &Actor, space_id: i64, user_id: i64) -> Result<()> {
        if user_id != a.user_id {
            self.require_owner(a, space_id).await?;
        } else {
            self.require_space(a, space_id).await?;
        }
        let cur: Option<String> = sqlx::query_scalar("SELECT role FROM space_members WHERE space_id = ? AND user_id = ?")
            .bind(space_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        let cur = cur.ok_or_else(|| Error::NotFound("miembro".into()))?;
        if Role::parse(&cur) == Some(Role::Owner) && self.owners(space_id).await? <= 1 {
            return Err(Error::Invalid("el espacio necesita al menos un propietario: nombra otro antes".into()));
        }
        sqlx::query("DELETE FROM space_members WHERE space_id = ? AND user_id = ?")
            .bind(space_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Invitación por enlace a un espacio concreto (compatibilidad): crea una invitación de
    /// workspace que da acceso a ese espacio con el rol indicado.
    pub async fn create_invite(&self, a: &Actor, space_id: i64, new: NewInvite) -> Result<CreatedInvite> {
        self.require_owner(a, space_id).await?;
        let role = parse_role(new.role.as_deref())?;
        let workspace_id: i64 = sqlx::query_scalar("SELECT workspace_id FROM spaces WHERE id = ?")
            .bind(space_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("espacio {space_id}")))?;
        if let Some(p) = new.person_id {
            let ok: Option<i64> = sqlx::query_scalar(
                "SELECT u.id FROM users u JOIN space_members m ON m.user_id = u.id WHERE u.id = ? AND m.space_id = ? AND u.can_login = 0",
            )
            .bind(p)
            .bind(space_id)
            .fetch_optional(&self.pool)
            .await?;
            ok.ok_or_else(|| Error::Invalid("esa persona no es del espacio o ya tiene acceso".into()))?;
        }
        self.insert_workspace_invite(
            a,
            workspace_id,
            WorkspaceRole::Member,
            false,
            new.person_id,
            new.days,
            vec![(space_id, role)],
        )
        .await
    }

    /// Invitaciones pendientes de un espacio (las que dan acceso a ese espacio).
    pub async fn list_invites(&self, a: &Actor, space_id: i64) -> Result<Vec<Invite>> {
        self.require_owner(a, space_id).await?;
        let workspace_id: i64 = sqlx::query_scalar("SELECT workspace_id FROM spaces WHERE id = ?")
            .bind(space_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("espacio {space_id}")))?;
        let rows: Vec<InviteDbRow> = sqlx::query_as(&format!(
            "{INVITE_SELECT} WHERE i.workspace_id = ? AND i.used_at IS NULL AND i.expires_at > ?
             AND EXISTS (SELECT 1 FROM workspace_invite_spaces s WHERE s.invite_id = i.id AND s.space_id = ?)
             ORDER BY i.id DESC"
        ))
        .bind(workspace_id)
        .bind(ts(Utc::now()))
        .bind(space_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::new();
        for r in rows {
            out.push(self.map_invite(r).await?);
        }
        Ok(out)
    }

    /// Pasa lo de una persona sin acceso a una cuenta: responsables, tiempo, comentarios,
    /// recordatorios, espacios y pertenencia al workspace. Después se borra la persona.
    async fn merge_person(&self, person: i64, into: i64) -> Result<()> {
        let can_login: Option<bool> = sqlx::query_scalar("SELECT can_login FROM users WHERE id = ?")
            .bind(person)
            .fetch_optional(&self.pool)
            .await?;
        if can_login != Some(false) {
            return Ok(());
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO task_assignees (task_id, user_id) SELECT task_id, ? FROM task_assignees WHERE user_id = ?")
            .bind(into)
            .bind(person)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT OR IGNORE INTO space_members (space_id, user_id, role) SELECT space_id, ?, role FROM space_members WHERE user_id = ?")
            .bind(into)
            .bind(person)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role, all_spaces)
             SELECT workspace_id, ?, role, all_spaces FROM workspace_members WHERE user_id = ?",
        )
        .bind(into)
        .bind(person)
        .execute(&mut *tx)
        .await?;
        for table in ["comments", "time_entries", "reminders"] {
            sqlx::query(&format!("UPDATE {table} SET user_id = ? WHERE user_id = ?"))
                .bind(into)
                .bind(person)
                .execute(&mut *tx)
                .await?;
        }
        let name: String = sqlx::query_scalar("SELECT name FROM users WHERE id = ?")
            .bind(into)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query("UPDATE comments SET author = ? WHERE user_id = ?")
            .bind(name)
            .bind(into)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM users WHERE id = ?").bind(person).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> (Db, Actor) {
        let db = Db::open_in_memory().await.unwrap();
        let u = db
            .create_user(NewUser { username: "ana".into(), name: "Ana".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        (db, Actor::user(u.id))
    }
    fn signup(u: &str, n: &str) -> InviteSignup {
        InviteSignup { username: u.into(), name: n.into(), password: "otra-contraseña".into() }
    }

    #[tokio::test]
    async fn miembros_y_roles() {
        let (db, ana) = setup().await;
        let luis = db
            .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let luis_a = Actor::user(luis.id);
        let sees = |a: Actor| {
            let db = db.clone();
            async move { db.tree(&a).await.unwrap().iter().any(|s| s.space.id == 1) }
        };
        assert!(!sees(luis_a.clone()).await);
        db.add_member(&ana, 1, "luis", None).await.unwrap();
        assert!(sees(luis_a.clone()).await, "ya ve el espacio");
        assert!(db.add_member(&ana, 1, "luis", None).await.is_err(), "ya es miembro");
        assert!(db.add_member(&ana, 1, "nadie", None).await.is_err());
        // Un editor no gestiona el equipo
        assert!(db.create_invite(&luis_a, 1, NewInvite::default()).await.is_err());
        assert!(db.set_member_role(&luis_a, 1, luis.id, "owner").await.is_err());
        // Siempre un propietario
        assert!(db.set_member_role(&ana, 1, ana.user_id, "editor").await.is_err());
        assert!(db.remove_member(&ana, 1, ana.user_id).await.is_err());
        db.set_member_role(&ana, 1, luis.id, "owner").await.unwrap();
        db.set_member_role(&ana, 1, ana.user_id, "editor").await.unwrap();
        // Salir del espacio explícito no quita el acceso si sigues siendo propietario del workspace
        db.remove_member(&ana, 1, ana.user_id).await.unwrap();
        assert!(sees(ana.clone()).await);
    }

    #[tokio::test]
    async fn invitaciones() {
        let (db, ana) = setup().await;
        // Cuenta nueva por enlace (wrapper a un espacio)
        let inv = db.create_invite(&ana, 1, NewInvite { role: Some("editor".into()), ..Default::default() }).await.unwrap();
        assert!(inv.token.starts_with("inv_"));
        let info = db.invite_info(&inv.token).await.unwrap();
        assert_eq!((info.role.as_str(), info.invited_by.as_deref()), ("member", Some("Ana")));
        assert_eq!(db.list_invites(&ana, 1).await.unwrap().len(), 1);
        let (marta, accepted) = db.accept_invite_signup(&inv.token, signup("marta", "Marta")).await.unwrap();
        assert_eq!(accepted.workspace_id, 1);
        assert_eq!(accepted.space_id, Some(1));
        assert_eq!(db.member_role(marta.id, 1).await.unwrap(), Some(Role::Editor));
        assert!(db.verify_login("marta", "otra-contraseña").await.is_ok());
        // Un solo uso
        assert!(db.invite_info(&inv.token).await.unwrap_err().to_string().contains("ya se usó"));
        assert!(db.list_invites(&ana, 1).await.unwrap().is_empty());
        assert!(db.invite_info("inv_falsa").await.is_err());

        // Reclamar la cuenta de una persona importada: conserva sus tareas
        let pedro = db.person_without_access("Pedro Ruiz", 1).await.unwrap();
        let t = db
            .create_task(&ana, NewTask { list_id: Some(1), title: "De Pedro".into(), assignees: Some(vec![pedro.id]), ..Default::default() })
            .await
            .unwrap();
        let claim = db.create_invite(&ana, 1, NewInvite { person_id: Some(pedro.id), ..Default::default() }).await.unwrap();
        assert_eq!(db.invite_info(&claim.token).await.unwrap().person_name.as_deref(), Some("Pedro Ruiz"));
        let (p, _) = db.accept_invite_signup(&claim.token, signup("pedro", "Pedro Ruiz")).await.unwrap();
        assert_eq!(p.id, pedro.id, "es la misma cuenta");
        assert!(p.can_login);
        assert_eq!(db.get_task(&ana, t.id).await.unwrap().assignees[0].username, "pedro");

        // Aceptar con una cuenta existente: lo de la persona pasa a esa cuenta
        let sara_p = db.person_without_access("Sara", 1).await.unwrap();
        let t2 = db
            .create_task(&ana, NewTask { list_id: Some(1), title: "De Sara".into(), assignees: Some(vec![sara_p.id]), ..Default::default() })
            .await
            .unwrap();
        db.add_comment(&Actor::user(sara_p.id), t2.id, NewComment { body: "hola".into() }).await.unwrap();
        let sara = db
            .create_user(NewUser { username: "sara.g".into(), name: "Sara G.".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let inv2 = db.create_invite(&ana, 1, NewInvite { person_id: Some(sara_p.id), ..Default::default() }).await.unwrap();
        assert_eq!(db.accept_invite(sara.id, &inv2.token).await.unwrap().space_id, Some(1));
        let task = db.task_detail(&ana, t2.id).await.unwrap();
        assert_eq!(task.task.assignees[0].id, sara.id);
        assert_eq!((task.comments[0].user_id, task.comments[0].author.as_str()), (Some(sara.id), "Sara G."));
        assert!(db.get_user(sara_p.id).await.is_err(), "la persona sin acceso ya no existe");

        // Solo para personas sin acceso del espacio
        assert!(db.create_invite(&ana, 1, NewInvite { person_id: Some(sara.id), ..Default::default() }).await.is_err());
        // Revocar
        let inv3 = db.create_invite(&ana, 1, NewInvite::default()).await.unwrap();
        db.revoke_invite(&ana, inv3.invite.id).await.unwrap();
        assert!(db.invite_info(&inv3.token).await.is_err());
    }

    #[tokio::test]
    async fn equipo_de_workspace_y_acceso_por_espacio() {
        let (db, ana) = setup().await;
        let luis = db
            .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let m = db
            .add_workspace_member(
                &ana,
                1,
                AddWorkspaceMember { username: "luis".into(), role: None, all_spaces: false, space_ids: Some(vec![1]) },
            )
            .await
            .unwrap();
        assert_eq!((m.role.as_str(), m.all_spaces, m.space_ids.clone()), ("member", false, vec![1]));
        let luis_a = Actor::user(luis.id).in_workspace(Some(1));
        assert_eq!(db.tree(&luis_a).await.unwrap().iter().map(|s| s.space.id).collect::<Vec<_>>(), vec![1]);

        // Un espacio nuevo no lo ve el miembro hasta darle acceso
        let secreto = db
            .create_space(&Actor::user(ana.user_id).in_workspace(Some(1)), NewSpace { name: "Secreto".into(), color: None })
            .await
            .unwrap();
        assert!(!db.tree(&luis_a).await.unwrap().iter().any(|s| s.space.id == secreto.id));
        // «Todos los espacios» sí se lo da (incluidos los futuros)
        let m = db
            .update_workspace_member(&ana, 1, luis.id, WorkspaceMemberPatch { all_spaces: Some(true), ..Default::default() })
            .await
            .unwrap();
        assert!(m.all_spaces && m.space_ids.contains(&secreto.id));
        assert!(db.tree(&luis_a).await.unwrap().iter().any(|s| s.space.id == secreto.id));
        // Solo espacios concretos
        let m = db
            .update_workspace_member(
                &ana,
                1,
                luis.id,
                WorkspaceMemberPatch { all_spaces: Some(false), space_ids: Some(vec![secreto.id]), ..Default::default() },
            )
            .await
            .unwrap();
        assert_eq!(m.space_ids, vec![secreto.id]);
        assert_eq!(db.tree(&luis_a).await.unwrap().iter().map(|s| s.space.id).collect::<Vec<_>>(), vec![secreto.id]);

        // Un administrador gestiona el equipo, pero no puede tocar a un propietario
        db.update_workspace_member(&ana, 1, luis.id, WorkspaceMemberPatch { role: Some("admin".into()), ..Default::default() })
            .await
            .unwrap();
        assert!(db
            .update_workspace_member(
                &luis_a,
                1,
                ana.user_id,
                WorkspaceMemberPatch { role: Some("member".into()), ..Default::default() }
            )
            .await
            .is_err());
        assert!(db.remove_workspace_member(&luis_a, 1, ana.user_id).await.is_err());

        // Invitación a un espacio concreto
        let inv = db
            .create_workspace_invite(
                &ana,
                1,
                NewWorkspaceInvite {
                    role: Some("member".into()),
                    all_spaces: Some(false),
                    space_ids: Some(vec![secreto.id]),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let info = db.invite_info(&inv.token).await.unwrap();
        assert_eq!((info.role.as_str(), info.all_spaces), ("member", false));
        assert_eq!(info.space_names, vec!["Secreto".to_string()]);
        let (marta, res) = db.accept_invite_signup(&inv.token, signup("marta", "Marta")).await.unwrap();
        assert_eq!((res.workspace_id, res.space_id), (1, Some(secreto.id)));
        let marta_a = Actor::user(marta.id).in_workspace(Some(1));
        assert_eq!(db.tree(&marta_a).await.unwrap().iter().map(|s| s.space.id).collect::<Vec<_>>(), vec![secreto.id]);
        assert_eq!(db.workspace_members(&ana, 1).await.unwrap().len(), 3, "ana, luis y marta");
        // Invitación como administrador: todos los espacios
        let inv2 = db
            .create_workspace_invite(&ana, 1, NewWorkspaceInvite { role: Some("admin".into()), ..Default::default() })
            .await
            .unwrap();
        assert!(db.invite_info(&inv2.token).await.unwrap().all_spaces);
        let (pedro, res2) = db.accept_invite_signup(&inv2.token, signup("pedro", "Pedro")).await.unwrap();
        assert_eq!(res2.space_id, Some(1));
        assert_eq!(db.tree(&Actor::user(pedro.id).in_workspace(Some(1))).await.unwrap().len(), 2);
        // Invitaciones pendientes y revocar
        let inv3 = db.create_workspace_invite(&ana, 1, NewWorkspaceInvite::default()).await.unwrap();
        assert_eq!(db.list_workspace_invites(&ana, 1).await.unwrap().len(), 1);
        db.revoke_invite(&ana, inv3.invite.id).await.unwrap();
        assert!(db.invite_info(&inv3.token).await.is_err());
        // Quitar del workspace quita también el acceso a sus espacios
        db.remove_workspace_member(&ana, 1, luis.id).await.unwrap();
        assert!(db.tree(&luis_a).await.unwrap().is_empty());
    }
}
