//! Suscripciones push y ajustes del servidor.

use serde::{Deserialize, Serialize};

use crate::{Db, Error, Result};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PushSubscription {
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    pub endpoint: String,
    #[serde(skip)]
    pub p256dh: String,
    #[serde(skip)]
    pub auth: String,
    pub user_agent: String,
    pub created_at: String,
    pub last_ok_at: Option<String>,
}

/// Como la da el navegador (`PushSubscription.toJSON()`).
#[derive(Debug, Clone, Deserialize)]
pub struct NewPushSubscription {
    pub endpoint: String,
    pub keys: PushKeys,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PushKeys {
    pub p256dh: String,
    pub auth: String,
}

const SELECT: &str = "SELECT id, user_id, endpoint, p256dh, auth, user_agent, created_at, last_ok_at FROM push_subscriptions";

impl Db {
    pub async fn server_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT value FROM server_settings WHERE key = ?").bind(key).fetch_optional(&self.pool).await?)
    }

    pub async fn set_server_setting(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query("INSERT INTO server_settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
            .bind(key)
            .bind(value)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Guarda (o actualiza) la suscripción de este navegador para el usuario.
    pub async fn add_push_subscription(&self, user_id: i64, sub: &NewPushSubscription, user_agent: &str) -> Result<PushSubscription> {
        if sub.keys.p256dh.len() > 200 || sub.keys.auth.len() > 100 || sub.endpoint.len() > 2000 {
            return Err(Error::Invalid("suscripción no válida".into()));
        }
        // Si el navegador estaba suscrito con otra cuenta, pasa a esta.
        Ok(sqlx::query_as(
            "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth, user_agent) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(endpoint) DO UPDATE SET user_id = excluded.user_id, p256dh = excluded.p256dh,
               auth = excluded.auth, user_agent = excluded.user_agent
             RETURNING id, user_id, endpoint, p256dh, auth, user_agent, created_at, last_ok_at",
        )
        .bind(user_id)
        .bind(&sub.endpoint)
        .bind(&sub.keys.p256dh)
        .bind(&sub.keys.auth)
        .bind(user_agent.chars().take(300).collect::<String>())
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn push_subscriptions(&self, user_id: i64) -> Result<Vec<PushSubscription>> {
        Ok(sqlx::query_as(&format!("{SELECT} WHERE user_id = ? ORDER BY id")).bind(user_id).fetch_all(&self.pool).await?)
    }

    pub async fn delete_push_subscription(&self, user_id: i64, endpoint: &str) -> Result<()> {
        sqlx::query("DELETE FROM push_subscriptions WHERE user_id = ? AND endpoint = ?")
            .bind(user_id)
            .bind(endpoint)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_push_subscription_by_id(&self, user_id: i64, id: i64) -> Result<()> {
        let n = sqlx::query("DELETE FROM push_subscriptions WHERE user_id = ? AND id = ?")
            .bind(user_id)
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if n == 0 {
            return Err(Error::NotFound(format!("dispositivo {id}")));
        }
        Ok(())
    }

    /// El servicio de push dijo que ya no existe: se olvida.
    pub async fn drop_push_subscription(&self, id: i64) -> Result<()> {
        sqlx::query("DELETE FROM push_subscriptions WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn push_delivered(&self, id: i64) -> Result<()> {
        sqlx::query("UPDATE push_subscriptions SET last_ok_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
