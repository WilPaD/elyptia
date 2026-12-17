//! Catálogo de permisos y comprobaciones centralizadas.
//!
//! Los roles de workspace (`owner`, `admin`, `member`) dan permisos de base. Además, algunas
//! funcionalidades se pueden conceder a todo el workspace o a miembros concretos mediante
//! `permission_grants` (por ejemplo, crear espacios). Toda la API, el MCP y la CLI pasan por
//! `has_permission` / `require_permission`.

use serde::{Deserialize, Serialize};

use crate::models::{Actor, WorkspaceRole};
use crate::{Db, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permission {
    /// Renombrar/ajustar el workspace y gestionar sus permisos.
    WorkspaceManage,
    /// Gestionar miembros, roles e invitaciones del workspace.
    MembersManage,
    /// Crear espacios nuevos dentro del workspace.
    SpacesCreate,
}

impl Permission {
    pub const ALL: [Permission; 3] = [Permission::WorkspaceManage, Permission::MembersManage, Permission::SpacesCreate];

    pub fn as_str(self) -> &'static str {
        match self {
            Permission::WorkspaceManage => "workspace.manage",
            Permission::MembersManage => "members.manage",
            Permission::SpacesCreate => "spaces.create",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s.trim())
    }

    pub fn label(self) -> &'static str {
        match self {
            Permission::WorkspaceManage => "Gestionar el espacio de trabajo",
            Permission::MembersManage => "Gestionar miembros e invitaciones",
            Permission::SpacesCreate => "Crear espacios",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Permission::WorkspaceManage => "Cambiar el nombre del espacio de trabajo y sus permisos.",
            Permission::MembersManage => "Añadir, quitar y cambiar roles de miembros y crear invitaciones.",
            Permission::SpacesCreate => "Crear nuevos espacios dentro de este espacio de trabajo.",
        }
    }

    /// ¿Se puede conceder a miembros concretos además de los roles?
    pub fn grantable(self) -> bool {
        matches!(self, Permission::SpacesCreate)
    }

    /// Permisos que ya tienen los roles de workspace sin concesión explícita.
    pub fn allowed_for_role(self, role: WorkspaceRole) -> bool {
        match role {
            WorkspaceRole::Owner | WorkspaceRole::Admin => true,
            WorkspaceRole::Member => false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PermissionInfo {
    pub key: String,
    pub label: String,
    pub description: String,
    pub grantable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PermissionState {
    pub permission: String,
    pub label: String,
    pub description: String,
    pub grantable: bool,
    /// Concedido a todo el workspace (o ya incluido en el rol de propietario/administrador).
    pub all_members: bool,
    /// Miembros concretos con la concesión explícita.
    pub member_ids: Vec<i64>,
    /// Grupos concretos con la concesión explícita.
    pub group_ids: Vec<i64>,
}

pub fn catalog() -> Vec<PermissionInfo> {
    Permission::ALL
        .into_iter()
        .map(|p| PermissionInfo {
            key: p.as_str().to_string(),
            label: p.label().to_string(),
            description: p.description().to_string(),
            grantable: p.grantable(),
        })
        .collect()
}

impl Db {
    /// Permisos efectivos de un usuario en un workspace (teniendo en cuenta su rol y concesiones).
    pub async fn effective_permissions(
        &self,
        user_id: i64,
        workspace_id: i64,
        role: WorkspaceRole,
    ) -> Result<Vec<String>> {
        let grants: Vec<(String, String, i64)> =
            sqlx::query_as("SELECT permission, subject_type, subject_id FROM permission_grants WHERE workspace_id = ? AND space_id IS NULL")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await?;
        let groups: Vec<i64> = sqlx::query_scalar(
            "SELECT gm.group_id FROM group_members gm JOIN workspace_groups g ON g.id = gm.group_id
             WHERE gm.user_id = ? AND g.workspace_id = ?",
        )
        .bind(user_id)
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::new();
        for p in Permission::ALL {
            let by_role = p.allowed_for_role(role);
            let granted = p.grantable()
                && grants.iter().any(|(perm, kind, id)| {
                    perm == p.as_str()
                        && ((kind == "workspace" && *id == 0)
                            || (kind == "member" && *id == user_id)
                            || (kind == "group" && groups.contains(id)))
                });
            if by_role || granted {
                out.push(p.as_str().to_string());
            }
        }
        Ok(out)
    }

    pub async fn permissions_for_role(&self, user_id: i64, workspace_id: i64) -> Result<Vec<String>> {
        let Some(role) = self.workspace_role(user_id, workspace_id).await? else {
            return Ok(Vec::new());
        };
        self.effective_permissions(user_id, workspace_id, role).await
    }

    pub async fn has_permission(&self, user_id: i64, workspace_id: i64, permission: Permission) -> Result<bool> {
        let Some(role) = self.workspace_role(user_id, workspace_id).await? else {
            return Ok(false);
        };
        if permission.allowed_for_role(role) {
            return Ok(true);
        }
        if !permission.grantable() {
            return Ok(false);
        }
        let ok: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM permission_grants pg
             WHERE pg.workspace_id = ? AND pg.permission = ? AND pg.space_id IS NULL
               AND ((pg.subject_type = 'workspace' AND pg.subject_id = 0)
                 OR (pg.subject_type = 'member' AND pg.subject_id = ?)
                 OR (pg.subject_type = 'group' AND pg.subject_id IN (
                        SELECT gm.group_id FROM group_members gm JOIN workspace_groups g ON g.id = gm.group_id
                        WHERE gm.user_id = ? AND g.workspace_id = ?)))
             LIMIT 1",
        )
        .bind(workspace_id)
        .bind(permission.as_str())
        .bind(user_id)
        .bind(user_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(ok.is_some())
    }

    /// Comprueba de forma centralizada que el actor puede hacer `permission` en el workspace.
    pub(crate) async fn require_permission(&self, a: &Actor, workspace_id: i64, permission: Permission) -> Result<()> {
        if self.workspace_role(a.user_id, workspace_id).await?.is_none() {
            return Err(Error::NotFound(format!("workspace {workspace_id}")));
        }
        if self.has_permission(a.user_id, workspace_id, permission).await? {
            Ok(())
        } else {
            Err(Error::Forbidden(format!(
                "no tienes permiso para {} en este espacio de trabajo",
                permission.label().to_lowercase()
            )))
        }
    }

    /// Estado de los permisos del workspace para la pantalla de administración.
    pub async fn permission_states(&self, a: &Actor, workspace_id: i64) -> Result<Vec<PermissionState>> {
        if self.workspace_role(a.user_id, workspace_id).await?.is_none() {
            return Err(Error::NotFound(format!("workspace {workspace_id}")));
        }
        let grants: Vec<(String, String, i64)> =
            sqlx::query_as("SELECT permission, subject_type, subject_id FROM permission_grants WHERE workspace_id = ? AND space_id IS NULL")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(Permission::ALL
            .into_iter()
            .map(|p| {
                let all_members = grants.iter().any(|(perm, kind, id)| perm == p.as_str() && kind == "workspace" && *id == 0);
                let mut member_ids: Vec<i64> = grants
                    .iter()
                    .filter(|(perm, kind, _)| perm == p.as_str() && kind == "member")
                    .map(|(_, _, id)| *id)
                    .collect();
                member_ids.sort_unstable();
                member_ids.dedup();
                let mut group_ids: Vec<i64> = grants
                    .iter()
                    .filter(|(perm, kind, _)| perm == p.as_str() && kind == "group")
                    .map(|(_, _, id)| *id)
                    .collect();
                group_ids.sort_unstable();
                group_ids.dedup();
                PermissionState {
                    permission: p.as_str().to_string(),
                    label: p.label().to_string(),
                    description: p.description().to_string(),
                    grantable: p.grantable(),
                    all_members,
                    member_ids,
                    group_ids,
                }
            })
            .collect())
    }

    /// Sustituye la concesión de un permiso concedible (a todo el workspace o a miembros concretos).
    pub async fn set_permission(
        &self,
        a: &Actor,
        workspace_id: i64,
        permission: &str,
        all_members: bool,
        member_ids: &[i64],
        group_ids: &[i64],
    ) -> Result<PermissionState> {
        self.require_permission(a, workspace_id, Permission::WorkspaceManage).await?;
        let p = Permission::parse(permission).ok_or_else(|| Error::Invalid(format!("permiso desconocido '{permission}'")))?;
        if !p.grantable() {
            return Err(Error::Invalid(format!(
                "el permiso '{}' depende del rol y no se concede aparte",
                p.as_str()
            )));
        }
        let mut ids: Vec<i64> = member_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        for uid in &ids {
            if self.workspace_role(*uid, workspace_id).await?.is_none() {
                return Err(Error::Invalid(format!("el usuario {uid} no es miembro de este workspace")));
            }
        }
        let mut gids: Vec<i64> = group_ids.to_vec();
        gids.sort_unstable();
        gids.dedup();
        for gid in &gids {
            let ok: Option<i64> = sqlx::query_scalar("SELECT 1 FROM workspace_groups WHERE id = ? AND workspace_id = ?")
                .bind(gid)
                .bind(workspace_id)
                .fetch_optional(&self.pool)
                .await?;
            if ok.is_none() {
                return Err(Error::Invalid(format!("el grupo {gid} no es de este workspace")));
            }
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM permission_grants WHERE workspace_id = ? AND permission = ? AND space_id IS NULL")
            .bind(workspace_id)
            .bind(p.as_str())
            .execute(&mut *tx)
            .await?;
        if all_members {
            sqlx::query(
                "INSERT INTO permission_grants (workspace_id, permission, subject_type, subject_id, created_by)
                 VALUES (?, ?, 'workspace', 0, ?)",
            )
            .bind(workspace_id)
            .bind(p.as_str())
            .bind(a.user_id)
            .execute(&mut *tx)
            .await?;
        } else {
            for uid in &ids {
                sqlx::query(
                    "INSERT INTO permission_grants (workspace_id, permission, subject_type, subject_id, created_by)
                     VALUES (?, ?, 'member', ?, ?)",
                )
                .bind(workspace_id)
                .bind(p.as_str())
                .bind(uid)
                .bind(a.user_id)
                .execute(&mut *tx)
                .await?;
            }
            for gid in &gids {
                sqlx::query(
                    "INSERT INTO permission_grants (workspace_id, permission, subject_type, subject_id, created_by)
                     VALUES (?, ?, 'group', ?, ?)",
                )
                .bind(workspace_id)
                .bind(p.as_str())
                .bind(gid)
                .bind(a.user_id)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        let states = self.permission_states(a, workspace_id).await?;
        states
            .into_iter()
            .find(|s| s.permission == p.as_str())
            .ok_or_else(|| Error::Invalid("permiso no encontrado".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{NewSpace, NewUser, SpacePatch};
    use crate::team::AddWorkspaceMember;

    #[tokio::test]
    async fn permisos_centralizados_y_concesiones() {
        let db = Db::open_in_memory().await.unwrap();
        let ana = db
            .create_user(NewUser { username: "ana".into(), name: "Ana".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let luis = db
            .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let a_ana = Actor::user(ana.id).in_workspace(Some(1));
        let a_luis = Actor::user(luis.id).in_workspace(Some(1));
        db.add_workspace_member(
            &a_ana,
            1,
            AddWorkspaceMember { username: "luis".into(), role: None, all_spaces: false, space_ids: Some(vec![1]) },
        )
        .await
        .unwrap();

        // Un miembro no crea espacios por defecto; el propietario sí
        assert!(!db.has_permission(luis.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(matches!(db.create_space(&a_luis, NewSpace { name: "X".into(), color: None }).await, Err(Error::Forbidden(_))));
        // El rol efetivo del espacio no permite editar el espacio (solo gestión)
        assert!(matches!(
            db.update_space(&a_luis, 1, SpacePatch { name: Some("Otro".into()), ..Default::default() }).await,
            Err(Error::Forbidden(_))
        ));
        assert_eq!(db.update_space(&a_ana, 1, SpacePatch { name: Some("Renombrado".into()), ..Default::default() }).await.unwrap().name, "Renombrado");

        // El propietario concede crear espacios a todo el workspace
        let state = db.set_permission(&a_ana, 1, "spaces.create", true, &[], &[]).await.unwrap();
        assert!(state.all_members && state.grantable);
        assert!(db.has_permission(luis.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(db.create_space(&a_luis, NewSpace { name: "De Luis".into(), color: None }).await.is_ok());
        let list = db.workspace_list(luis.id).await.unwrap();
        assert!(list.iter().find(|w| w.id == 1).unwrap().permissions.contains(&"spaces.create".to_string()));

        // Luego solo a un miembro concreto, y después a ninguno
        let state = db.set_permission(&a_ana, 1, "spaces.create", false, &[luis.id], &[]).await.unwrap();
        assert!(!state.all_members && state.member_ids == vec![luis.id]);
        assert!(db.has_permission(luis.id, 1, Permission::SpacesCreate).await.unwrap());
        db.set_permission(&a_ana, 1, "spaces.create", false, &[], &[]).await.unwrap();
        assert!(!db.has_permission(luis.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(matches!(db.create_space(&a_luis, NewSpace { name: "No".into(), color: None }).await, Err(Error::Forbidden(_))));

        // Un miembro no puede gestionar permisos; los no concedibles dependen del rol
        assert!(matches!(db.set_permission(&a_luis, 1, "spaces.create", true, &[], &[]).await, Err(Error::Forbidden(_))));
        assert!(matches!(db.set_permission(&a_ana, 1, "workspace.manage", true, &[], &[]).await, Err(Error::Invalid(_))));
        assert!(db.has_permission(ana.id, 1, Permission::WorkspaceManage).await.unwrap());
        assert!(!db.has_permission(luis.id, 1, Permission::WorkspaceManage).await.unwrap());
        assert_eq!(db.permission_states(&a_ana, 1).await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn grupos_y_permisos_por_grupo() {
        use crate::groups::{GroupPatch, NewGroup};
        let db = Db::open_in_memory().await.unwrap();
        let ana = db
            .create_user(NewUser { username: "ana".into(), name: "Ana".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let luis = db
            .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let maria = db
            .create_user(NewUser { username: "maria".into(), name: "María".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let a_ana = Actor::user(ana.id).in_workspace(Some(1));
        let a_luis = Actor::user(luis.id).in_workspace(Some(1));
        let a_maria = Actor::user(maria.id).in_workspace(Some(1));
        for u in ["luis", "maria"] {
            db.add_workspace_member(
                &a_ana,
                1,
                AddWorkspaceMember { username: u.into(), role: None, all_spaces: false, space_ids: Some(vec![1]) },
            )
            .await
            .unwrap();
        }
        let g = db.create_group(&a_ana, 1, NewGroup { name: "Desarrollo".into(), member_ids: vec![luis.id] }).await.unwrap();
        assert_eq!((g.name.as_str(), g.members.len()), ("Desarrollo", 1));
        assert_eq!(db.list_groups(&a_luis, 1).await.unwrap().len(), 1);
        // Nombres únicos sin distinguir mayúsculas; solo administradores gestionan grupos
        assert!(matches!(
            db.create_group(&a_ana, 1, NewGroup { name: "desarrollo".into(), member_ids: vec![] }).await,
            Err(Error::Invalid(_))
        ));
        assert!(matches!(db.create_group(&a_luis, 1, NewGroup { name: "Otro".into(), member_ids: vec![] }).await, Err(Error::Forbidden(_))));
        assert!(matches!(
            db.update_group(&a_ana, 1, g.id, GroupPatch { name: Some("Desarrollo".into()), member_ids: None }).await,
            Ok(_)
        ));
        assert!(matches!(
            db.update_group(&a_ana, 1, g.id, GroupPatch { member_ids: Some(vec![9999]), ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));

        // Permiso concedido al grupo: Luis lo hereda; María no
        let state = db.set_permission(&a_ana, 1, "spaces.create", false, &[], &[g.id]).await.unwrap();
        assert_eq!(state.group_ids, vec![g.id]);
        assert!(db.has_permission(luis.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(!db.has_permission(maria.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(db.create_space(&a_luis, NewSpace { name: "De Luis".into(), color: None }).await.is_ok());
        assert!(matches!(db.create_space(&a_maria, NewSpace { name: "No".into(), color: None }).await, Err(Error::Forbidden(_))));

        // Cambiar miembros del grupo mueve el permiso
        db.update_group(&a_ana, 1, g.id, GroupPatch { member_ids: Some(vec![maria.id]), ..Default::default() }).await.unwrap();
        assert!(!db.has_permission(luis.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(db.has_permission(maria.id, 1, Permission::SpacesCreate).await.unwrap());
        // Borrar el grupo limpia sus concesiones
        db.delete_group(&a_ana, 1, g.id).await.unwrap();
        assert!(db.list_groups(&a_ana, 1).await.unwrap().is_empty());
        assert!(!db.has_permission(maria.id, 1, Permission::SpacesCreate).await.unwrap());
        assert!(db.permission_states(&a_ana, 1).await.unwrap().iter().all(|s| s.group_ids.is_empty()));
    }
}
