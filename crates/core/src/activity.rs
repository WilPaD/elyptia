//! Registro de actividad y bandeja de entrada.
//!
//! Cada cambio relevante de una tarea queda en `activity`. Se notifica a sus responsables y a
//! quien la creó, salvo a quien hizo el cambio desde la interfaz; si el cambio lo hizo un agente
//! en nombre del usuario, el propio usuario también lo recibe ("mi agente completó…").

use std::collections::BTreeSet;

use serde_json::Value;
use sqlx::{QueryBuilder, Sqlite};

use crate::models::*;
use crate::{Db, Error, Result};

#[derive(sqlx::FromRow)]
struct ActivityRow {
    id: i64,
    space_id: i64,
    task_id: Option<i64>,
    task_title: String,
    user_name: Option<String>,
    via: Option<String>,
    kind: String,
    data: String,
    created_at: String,
}

impl From<ActivityRow> for Activity {
    fn from(r: ActivityRow) -> Self {
        Activity {
            id: r.id,
            space_id: r.space_id,
            task_id: r.task_id,
            task_title: r.task_title,
            user_name: r.user_name,
            via: r.via,
            kind: r.kind,
            data: serde_json::from_str(&r.data).unwrap_or(Value::Null),
            created_at: r.created_at,
        }
    }
}

const ACTIVITY_SELECT: &str = "SELECT a.id, a.space_id, a.task_id, a.task_title, u.name AS user_name, a.via,
       a.kind, a.data, a.created_at
FROM activity a LEFT JOIN users u ON u.id = a.user_id";

impl Db {
    /// Registra un cambio y notifica a quien corresponda.
    pub(crate) async fn log_activity(
        &self,
        a: &Actor,
        space_id: i64,
        task_id: Option<i64>,
        task_title: &str,
        kind: &str,
        data: Value,
    ) -> Result<i64> {
        let activity_id: i64 = sqlx::query_scalar(
            "INSERT INTO activity (space_id, task_id, task_title, user_id, via, kind, data)
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(space_id)
        .bind(task_id)
        .bind(task_title)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(kind)
        .bind(data.to_string())
        .fetch_one(&self.pool)
        .await?;

        let mut recipients: BTreeSet<i64> = BTreeSet::new();
        if a.is_importing() {
            return Ok(activity_id);
        }
        if let Some(tid) = task_id {
            let ids: Vec<i64> = sqlx::query_scalar(
                "SELECT user_id FROM task_assignees WHERE task_id = ?1
                 UNION SELECT created_by FROM tasks WHERE id = ?1 AND created_by IS NOT NULL",
            )
            .bind(tid)
            .fetch_all(&self.pool)
            .await?;
            recipients.extend(ids);
        }
        if a.via.is_some() {
            recipients.insert(a.user_id);
        } else {
            recipients.remove(&a.user_id);
        }
        for user_id in recipients {
            // Solo miembros actuales del espacio.
            sqlx::query(
                "INSERT OR IGNORE INTO notifications (user_id, activity_id)
                 SELECT ?, ? WHERE EXISTS (SELECT 1 FROM effective_space_members WHERE space_id = ? AND user_id = ?)",
            )
            .bind(user_id)
            .bind(activity_id)
            .bind(space_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(activity_id)
    }

    pub(crate) async fn task_activity_raw(&self, task_id: i64) -> Result<Vec<Activity>> {
        let rows: Vec<ActivityRow> =
            sqlx::query_as(&format!("{ACTIVITY_SELECT} WHERE a.task_id = ? ORDER BY a.id"))
                .bind(task_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(Activity::from).collect())
    }

    pub async fn task_activity(&self, a: &Actor, task_id: i64) -> Result<Vec<Activity>> {
        self.get_task(a, task_id).await?;
        self.task_activity_raw(task_id).await
    }

    /// Bandeja de entrada del usuario (más reciente primero).
    pub async fn inbox(&self, a: &Actor, unread_only: bool, limit: i64) -> Result<Vec<Notification>> {
        let mut qb = QueryBuilder::<Sqlite>::new(
            "SELECT n.id AS nid, n.read_at IS NOT NULL AS is_read, a.id, a.space_id, a.task_id, a.task_title,
                    u.name AS user_name, a.via, a.kind, a.data, a.created_at
             FROM notifications n
             JOIN activity a ON a.id = n.activity_id
             LEFT JOIN users u ON u.id = a.user_id
             WHERE n.user_id = ",
        );
        qb.push_bind(a.user_id).push(
            " AND a.space_id IN (SELECT space_id FROM effective_space_members WHERE user_id = ",
        );
        qb.push_bind(a.user_id)
            .push(")")
            .push(a.scope.space_sql("a.space_id"))
            .push(a.workspace_space_sql("a.space_id"));
        if unread_only {
            qb.push(" AND n.read_at IS NULL");
        }
        qb.push(" ORDER BY n.id DESC LIMIT ").push_bind(limit.clamp(1, 500));

        #[derive(sqlx::FromRow)]
        struct Row {
            nid: i64,
            is_read: bool,
            #[sqlx(flatten)]
            activity: ActivityRow,
        }
        let rows: Vec<Row> = qb.build_query_as().fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .map(|r| Notification { id: r.nid, read: r.is_read, activity: r.activity.into() })
            .collect())
    }

    pub async fn unread_count(&self, a: &Actor) -> Result<i64> {
        Ok(sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM notifications n JOIN activity a ON a.id = n.activity_id
             WHERE n.user_id = ?1 AND n.read_at IS NULL
               AND a.space_id IN (SELECT space_id FROM effective_space_members WHERE user_id = ?1){}{}",
            a.scope.space_sql("a.space_id"),
            a.workspace_space_sql("a.space_id")
        ))
        .bind(a.user_id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Marca como leídas las indicadas, o todas si `ids` es `None`.
    pub async fn mark_read(&self, a: &Actor, ids: Option<&[i64]>) -> Result<u64> {
        let mut qb = QueryBuilder::<Sqlite>::new(
            "UPDATE notifications SET read_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE read_at IS NULL AND user_id = ",
        );
        qb.push_bind(a.user_id);
        if a.workspace_id.is_some() {
            qb.push(format!(
                " AND activity_id IN (SELECT id FROM activity WHERE 1{})",
                a.workspace_space_sql("space_id")
            ));
        }
        if a.scope.spaces.is_some() {
            qb.push(format!(" AND activity_id IN (SELECT id FROM activity WHERE 1{})", a.scope.space_sql("space_id")));
        }
        if let Some(ids) = ids {
            if ids.is_empty() {
                return Ok(0);
            }
            if ids.len() > 1000 {
                return Err(Error::Invalid("demasiados ids".into()));
            }
            qb.push(" AND id IN (");
            let mut sep = qb.separated(", ");
            for id in ids {
                sep.push_bind(*id);
            }
            qb.push(")");
        }
        Ok(qb.build().execute(&self.pool).await?.rows_affected())
    }
}
