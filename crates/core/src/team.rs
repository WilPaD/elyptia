//! Equipo: miembros de cada espacio (propietarios y editores) e invitaciones por enlace.
//!
//! - Los propietarios añaden a personas que ya tienen cuenta, cambian roles y quitan miembros;
//!   un espacio nunca se queda sin propietario. Cualquiera puede salir de un espacio.
//! - Una invitación es un enlace de un solo uso que caduca. Quien la abre entra en el espacio
//!   (con su cuenta, o creando una). Si la invitación es para una persona sin acceso (traída de
//!   otra herramienta), se queda con esa cuenta: sus tareas, tiempo y comentarios.

use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::{random_secret, sha256_hex, ts};
use crate::models::*;
use crate::{Db, Error, Result};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewInvite {
    /// "owner" o "editor" (por defecto).
    #[serde(default)]
    pub role: Option<String>,
    /// Días de validez (1-30; 7 por defecto).
    #[serde(default)]
    pub days: Option<i64>,
    /// Persona sin acceso del espacio que reclamará su cuenta.
    #[serde(default)]
    pub person_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Invite {
    pub id: i64,
    pub space_id: i64,
    pub role: String,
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
    pub space_name: String,
    pub role: String,
    pub invited_by: Option<String>,
    /// Si es para reclamar una cuenta: el nombre de esa persona.
    pub person_name: Option<String>,
    pub expires_at: String,
}

/// Datos para crear la cuenta al aceptar (o el usuario y la contraseña de la cuenta reclamada).
#[derive(Debug, Clone, Deserialize)]
pub struct InviteSignup {
    pub username: String,
    pub name: String,
    pub password: String,
}

/// (id, espacio, rol, persona, caducidad, usada).
type InviteRow = (i64, i64, String, Option<i64>, String, Option<String>);

const INVITE_SELECT: &str = "SELECT i.id, i.space_id, i.role, i.person_id, p.name AS person_name, c.name AS created_by_name,
       i.expires_at, i.created_at
FROM invites i LEFT JOIN users p ON p.id = i.person_id LEFT JOIN users c ON c.id = i.created_by";

fn parse_role(role: Option<&str>) -> Result<Role> {
    match role.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(Role::Editor),
        Some(r) => Role::parse(r).ok_or_else(|| Error::Invalid(format!("rol desconocido '{r}' (owner o editor)"))),
    }
}

impl Db {
    async fn owners(&self, space_id: i64) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM space_members WHERE space_id = ? AND role = 'owner'")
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
        if self.member_role(user.id, space_id).await?.is_some() {
            return Err(Error::Invalid(format!("{} ya es miembro del espacio", user.name)));
        }
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, ?)")
            .bind(space_id)
            .bind(user.id)
            .bind(role.as_str())
            .execute(&self.pool)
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
        .execute(&self.pool)
        .await?;
        Ok(Member { id: user.id, username: user.username, name: user.name, role: role.as_str().into(), can_login: user.can_login })
    }

    /// Cambia el rol de un miembro. Siempre queda al menos un propietario.
    pub async fn set_member_role(&self, a: &Actor, space_id: i64, user_id: i64, role: &str) -> Result<()> {
        self.require_owner(a, space_id).await?;
        let role = parse_role(Some(role))?;
        let cur = self.member_role(user_id, space_id).await?.ok_or_else(|| Error::NotFound("miembro".into()))?;
        if cur == Role::Owner && role == Role::Editor && self.owners(space_id).await? <= 1 {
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

    /// Quita a un miembro (los propietarios a cualquiera; cada uno puede salir). Sus tareas
    /// asignadas siguen como están, pero deja de ver el espacio.
    pub async fn remove_member(&self, a: &Actor, space_id: i64, user_id: i64) -> Result<()> {
        if user_id != a.user_id {
            self.require_owner(a, space_id).await?;
        } else {
            self.require_space(a, space_id).await?;
        }
        let cur = self.member_role(user_id, space_id).await?.ok_or_else(|| Error::NotFound("miembro".into()))?;
        if cur == Role::Owner && self.owners(space_id).await? <= 1 {
            return Err(Error::Invalid("el espacio necesita al menos un propietario: nombra otro antes".into()));
        }
        sqlx::query("DELETE FROM space_members WHERE space_id = ? AND user_id = ?").bind(space_id).bind(user_id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn create_invite(&self, a: &Actor, space_id: i64, new: NewInvite) -> Result<CreatedInvite> {
        self.require_owner(a, space_id).await?;
        let role = parse_role(new.role.as_deref())?;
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
        let token = format!("inv_{}", random_secret(24));
        let expires = Utc::now() + Duration::days(new.days.unwrap_or(7).clamp(1, 30));
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO invites (token_hash, space_id, role, person_id, created_by, expires_at) VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(sha256_hex(&token))
        .bind(space_id)
        .bind(role.as_str())
        .bind(new.person_id)
        .bind(a.user_id)
        .bind(ts(expires))
        .fetch_one(&self.pool)
        .await?;
        let invite = sqlx::query_as(&format!("{INVITE_SELECT} WHERE i.id = ?")).bind(id).fetch_one(&self.pool).await?;
        Ok(CreatedInvite { invite, token })
    }

    /// Invitaciones pendientes (sin usar y sin caducar) de un espacio.
    pub async fn list_invites(&self, a: &Actor, space_id: i64) -> Result<Vec<Invite>> {
        self.require_owner(a, space_id).await?;
        Ok(sqlx::query_as(&format!("{INVITE_SELECT} WHERE i.space_id = ? AND i.used_at IS NULL AND i.expires_at > ? ORDER BY i.id DESC"))
            .bind(space_id)
            .bind(ts(Utc::now()))
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn revoke_invite(&self, a: &Actor, id: i64) -> Result<()> {
        let space_id: i64 = sqlx::query_scalar("SELECT space_id FROM invites WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("invitación {id}")))?;
        self.require_owner(a, space_id).await.map_err(|_| Error::NotFound(format!("invitación {id}")))?;
        sqlx::query("DELETE FROM invites WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Una invitación válida por su enlace: (id, espacio, rol, persona).
    async fn valid_invite(&self, token: &str) -> Result<(i64, i64, Role, Option<i64>)> {
        let row: Option<InviteRow> =
            sqlx::query_as("SELECT id, space_id, role, person_id, expires_at, used_at FROM invites WHERE token_hash = ?")
                .bind(sha256_hex(token.trim()))
                .fetch_optional(&self.pool)
                .await?;
        let (id, space, role, person, expires, used) = row.ok_or_else(|| Error::NotFound("invitación no válida".into()))?;
        if used.is_some() {
            return Err(Error::Invalid("esta invitación ya se usó: pide otra".into()));
        }
        if expires <= ts(Utc::now()) {
            return Err(Error::Invalid("esta invitación caducó: pide otra".into()));
        }
        Ok((id, space, Role::parse(&role).unwrap_or(Role::Editor), person))
    }

    /// Lo que se muestra al abrir el enlace.
    pub async fn invite_info(&self, token: &str) -> Result<InviteInfo> {
        let (id, ..) = self.valid_invite(token).await?;
        let (space_name, role, invited_by, person_name, expires_at): (String, String, Option<String>, Option<String>, String) = sqlx::query_as(
            "SELECT s.name, i.role, c.name, p.name, i.expires_at FROM invites i JOIN spaces s ON s.id = i.space_id
             LEFT JOIN users c ON c.id = i.created_by LEFT JOIN users p ON p.id = i.person_id WHERE i.id = ?",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        Ok(InviteInfo { space_name, role, invited_by, person_name, expires_at })
    }

    async fn use_invite(&self, id: i64, space_id: i64, role: Role, user_id: i64) -> Result<()> {
        sqlx::query(
            "INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, ?)
             ON CONFLICT(space_id, user_id) DO UPDATE SET role = CASE WHEN excluded.role = 'owner' THEN 'owner' ELSE role END",
        )
        .bind(space_id)
        .bind(user_id)
        .bind(role.as_str())
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role)
             SELECT s.workspace_id, ?, CASE WHEN EXISTS
                 (SELECT 1 FROM workspace_members w WHERE w.workspace_id = s.workspace_id AND w.role = 'owner')
                 THEN 'member' ELSE 'owner' END
             FROM spaces s WHERE s.id = ?",
        )
        .bind(user_id)
        .bind(space_id)
        .execute(&self.pool)
        .await?;
        sqlx::query("UPDATE invites SET used_by = ?, used_at = ? WHERE id = ?").bind(user_id).bind(ts(Utc::now())).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Acepta con una cuenta que ya existe. Si era para una persona sin acceso, lo suyo pasa a
    /// esta cuenta (y la persona desaparece).
    pub async fn accept_invite(&self, user_id: i64, token: &str) -> Result<i64> {
        let (id, space, role, person) = self.valid_invite(token).await?;
        if let Some(p) = person.filter(|p| *p != user_id) {
            self.merge_person(p, user_id).await?;
        }
        self.use_invite(id, space, role, user_id).await?;
        Ok(space)
    }

    /// Acepta creando la cuenta (o reclamando la de la persona sin acceso, con su historial).
    /// Devuelve la cuenta y el espacio de la invitación.
    pub async fn accept_invite_signup(&self, token: &str, s: InviteSignup) -> Result<(User, i64)> {
        let (id, space, role, person) = self.valid_invite(token).await?;
        let user = match person {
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
        self.use_invite(id, space, role, user.id).await?;
        Ok((self.get_user(user.id).await?, space))
    }

    /// Pasa lo de una persona sin acceso a una cuenta: responsables, tiempo, comentarios,
    /// recordatorios y espacios. Después se borra la persona.
    async fn merge_person(&self, person: i64, into: i64) -> Result<()> {
        let can_login: Option<bool> = sqlx::query_scalar("SELECT can_login FROM users WHERE id = ?").bind(person).fetch_optional(&self.pool).await?;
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
        sqlx::query("INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role) SELECT workspace_id, ?, role FROM workspace_members WHERE user_id = ?")
            .bind(into)
            .bind(person)
            .execute(&mut *tx)
            .await?;
        for table in ["comments", "time_entries", "reminders"] {
            sqlx::query(&format!("UPDATE {table} SET user_id = ? WHERE user_id = ?")).bind(into).bind(person).execute(&mut *tx).await?;
        }
        let name: String = sqlx::query_scalar("SELECT name FROM users WHERE id = ?").bind(into).fetch_one(&mut *tx).await?;
        sqlx::query("UPDATE comments SET author = ? WHERE user_id = ?").bind(name).bind(into).execute(&mut *tx).await?;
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
        let u = db.create_user(NewUser { username: "ana".into(), name: "Ana".into(), password: "contraseña-segura".into() }).await.unwrap();
        (db, Actor::user(u.id))
    }
    fn signup(u: &str, n: &str) -> InviteSignup {
        InviteSignup { username: u.into(), name: n.into(), password: "otra-contraseña".into() }
    }

    #[tokio::test]
    async fn miembros_y_roles() {
        let (db, ana) = setup().await;
        let luis = db.create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() }).await.unwrap();
        let luis_a = Actor::user(luis.id);
        let sees = |a: Actor| { let db = db.clone(); async move { db.tree(&a).await.unwrap().iter().any(|s| s.space.id == 1) } };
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
        // Salir del espacio
        db.remove_member(&ana, 1, ana.user_id).await.unwrap();
        assert!(!sees(ana.clone()).await);
    }

    #[tokio::test]
    async fn invitaciones() {
        let (db, ana) = setup().await;
        // Cuenta nueva por enlace
        let inv = db.create_invite(&ana, 1, NewInvite { role: Some("editor".into()), ..Default::default() }).await.unwrap();
        assert!(inv.token.starts_with("inv_"));
        let info = db.invite_info(&inv.token).await.unwrap();
        assert_eq!((info.role.as_str(), info.invited_by.as_deref()), ("editor", Some("Ana")));
        assert_eq!(db.list_invites(&ana, 1).await.unwrap().len(), 1);
        let (marta, space) = db.accept_invite_signup(&inv.token, signup("marta", "Marta")).await.unwrap();
        assert_eq!(space, 1);
        assert_eq!(db.member_role(marta.id, 1).await.unwrap(), Some(Role::Editor));
        assert!(db.verify_login("marta", "otra-contraseña").await.is_ok());
        // Un solo uso
        assert!(db.invite_info(&inv.token).await.unwrap_err().to_string().contains("ya se usó"));
        assert!(db.list_invites(&ana, 1).await.unwrap().is_empty());
        assert!(db.invite_info("inv_falsa").await.is_err());

        // Reclamar la cuenta de una persona importada: conserva sus tareas
        let pedro = db.person_without_access("Pedro Ruiz", 1).await.unwrap();
        let t = db.create_task(&ana, NewTask { list_id: Some(1), title: "De Pedro".into(), assignees: Some(vec![pedro.id]), ..Default::default() }).await.unwrap();
        let claim = db.create_invite(&ana, 1, NewInvite { person_id: Some(pedro.id), ..Default::default() }).await.unwrap();
        assert_eq!(db.invite_info(&claim.token).await.unwrap().person_name.as_deref(), Some("Pedro Ruiz"));
        let (p, _) = db.accept_invite_signup(&claim.token, signup("pedro", "Pedro Ruiz")).await.unwrap();
        assert_eq!(p.id, pedro.id, "es la misma cuenta");
        assert!(p.can_login);
        assert_eq!(db.get_task(&ana, t.id).await.unwrap().assignees[0].username, "pedro");

        // Aceptar con una cuenta existente: lo de la persona pasa a esa cuenta
        let sara_p = db.person_without_access("Sara", 1).await.unwrap();
        let t2 = db.create_task(&ana, NewTask { list_id: Some(1), title: "De Sara".into(), assignees: Some(vec![sara_p.id]), ..Default::default() }).await.unwrap();
        db.add_comment(&Actor::user(sara_p.id), t2.id, NewComment { body: "hola".into() }).await.unwrap();
        let sara = db.create_user(NewUser { username: "sara.g".into(), name: "Sara G.".into(), password: "contraseña-segura".into() }).await.unwrap();
        let inv2 = db.create_invite(&ana, 1, NewInvite { person_id: Some(sara_p.id), ..Default::default() }).await.unwrap();
        assert_eq!(db.accept_invite(sara.id, &inv2.token).await.unwrap(), 1);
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
}
