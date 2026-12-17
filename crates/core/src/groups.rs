//! Grupos de usuarios dentro de un workspace, para conceder permisos por equipo.

use sqlx::FromRow;
use serde::{Deserialize, Serialize};

use crate::db::required_name;
use crate::models::{Actor, UserRef};
use crate::permissions::Permission;
use crate::{Db, Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub id: i64,
    pub workspace_id: i64,
    pub name: String,
    pub created_at: String,
    pub members: Vec<UserRef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewGroup {
    pub name: String,
    #[serde(default)]
    pub member_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GroupPatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub member_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, FromRow)]
struct GroupRow {
    id: i64,
    workspace_id: i64,
    name: String,
    created_at: String,
}

impl Db {
    async fn group_row(&self, workspace_id: i64, group_id: i64) -> Result<GroupRow> {
        sqlx::query_as::<_, GroupRow>("SELECT id, workspace_id, name, created_at FROM workspace_groups WHERE id = ? AND workspace_id = ?")
            .bind(group_id)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("grupo {group_id}")))
    }

    async fn group_members(&self, group_id: i64) -> Result<Vec<UserRef>> {
        Ok(sqlx::query_as(
            "SELECT u.id, u.username, u.name FROM group_members gm JOIN users u ON u.id = gm.user_id
             WHERE gm.group_id = ? ORDER BY u.name, u.id",
        )
        .bind(group_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn map_group(&self, row: GroupRow) -> Result<Group> {
        let members = self.group_members(row.id).await?;
        Ok(Group { id: row.id, workspace_id: row.workspace_id, name: row.name, created_at: row.created_at, members })
    }

    async fn validate_group_members(&self, workspace_id: i64, member_ids: &[i64]) -> Result<Vec<i64>> {
        let mut ids: Vec<i64> = member_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        for uid in &ids {
            if self.workspace_role(*uid, workspace_id).await?.is_none() {
                return Err(Error::Invalid(format!("el usuario {uid} no es miembro de este workspace")));
            }
        }
        Ok(ids)
    }

    /// Grupos del workspace (visibles para sus miembros).
    pub async fn list_groups(&self, a: &Actor, workspace_id: i64) -> Result<Vec<Group>> {
        if self.workspace_role(a.user_id, workspace_id).await?.is_none() {
            return Err(Error::NotFound(format!("workspace {workspace_id}")));
        }
        let rows: Vec<GroupRow> = sqlx::query_as(
            "SELECT id, workspace_id, name, created_at FROM workspace_groups WHERE workspace_id = ? ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(self.map_group(row).await?);
        }
        Ok(out)
    }

    /// Crea un grupo con sus miembros iniciales (requiere members.manage).
    pub async fn create_group(&self, a: &Actor, workspace_id: i64, new: NewGroup) -> Result<Group> {
        self.require_permission(a, workspace_id, Permission::MembersManage).await?;
        let name = required_name(&new.name)?;
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM workspace_groups WHERE workspace_id = ? AND lower(name) = lower(?)",
        )
        .bind(workspace_id)
        .bind(&name)
        .fetch_optional(&self.pool)
        .await?;
        if exists.is_some() {
            return Err(Error::Invalid(format!("ya existe un grupo '{name}' en este workspace")));
        }
        let ids = self.validate_group_members(workspace_id, &new.member_ids).await?;
        let mut tx = self.pool.begin().await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO workspace_groups (workspace_id, name, created_by) VALUES (?, ?, ?) RETURNING id",
        )
        .bind(workspace_id)
        .bind(&name)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await?;
        for uid in ids {
            sqlx::query("INSERT OR IGNORE INTO group_members (group_id, user_id) VALUES (?, ?)")
                .bind(id)
                .bind(uid)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        let row = self.group_row(workspace_id, id).await?;
        self.map_group(row).await
    }

    /// Cambia el nombre y/o los miembros de un grupo (requiere members.manage).
    pub async fn update_group(&self, a: &Actor, workspace_id: i64, group_id: i64, patch: GroupPatch) -> Result<Group> {
        self.require_permission(a, workspace_id, Permission::MembersManage).await?;
        let cur = self.group_row(workspace_id, group_id).await?;
        let name = match patch.name {
            Some(n) => {
                let n = required_name(&n)?;
                let clash: Option<i64> = sqlx::query_scalar(
                    "SELECT 1 FROM workspace_groups WHERE workspace_id = ? AND lower(name) = lower(?) AND id != ?",
                )
                .bind(workspace_id)
                .bind(&n)
                .bind(group_id)
                .fetch_optional(&self.pool)
                .await?;
                if clash.is_some() {
                    return Err(Error::Invalid(format!("ya existe un grupo '{n}' en este workspace")));
                }
                n
            }
            None => cur.name,
        };
        let ids = match patch.member_ids {
            Some(ids) => Some(self.validate_group_members(workspace_id, &ids).await?),
            None => None,
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE workspace_groups SET name = ? WHERE id = ?").bind(&name).bind(group_id).execute(&mut *tx).await?;
        if let Some(ids) = ids {
            sqlx::query("DELETE FROM group_members WHERE group_id = ?").bind(group_id).execute(&mut *tx).await?;
            for uid in ids {
                sqlx::query("INSERT OR IGNORE INTO group_members (group_id, user_id) VALUES (?, ?)")
                    .bind(group_id)
                    .bind(uid)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        let row = self.group_row(workspace_id, group_id).await?;
        self.map_group(row).await
    }

    /// Elimina un grupo y las concesiones de permisos que tuviera (requiere members.manage).
    pub async fn delete_group(&self, a: &Actor, workspace_id: i64, group_id: i64) -> Result<()> {
        self.require_permission(a, workspace_id, Permission::MembersManage).await?;
        self.group_row(workspace_id, group_id).await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM permission_grants WHERE workspace_id = ? AND subject_type = 'group' AND subject_id = ?")
            .bind(workspace_id)
            .bind(group_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM workspace_groups WHERE id = ?").bind(group_id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}
