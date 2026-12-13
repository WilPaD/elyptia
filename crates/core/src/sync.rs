//! Cambios hechos sin conexión: gana el último cambio, campo a campo, y las creaciones no se
//! duplican al reintentar.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};

use crate::auth::ts;
use crate::models::*;
use crate::{Db, Result};

impl Db {
    /// Aplica un parche a una tarea. Con `client_time` (cuándo se hizo el cambio en un dispositivo
    /// sin conexión), cada campo solo se aplica si nadie lo cambió después; los descartados se
    /// devuelven. Siempre anota la hora de cada campo cambiado.
    pub async fn update_task_at(&self, a: &Actor, id: i64, mut patch: TaskPatch, client_time: Option<DateTime<Utc>>) -> Result<(Task, Vec<String>)> {
        let now = Utc::now();
        let current = self.get_task(a, id).await?;
        // Campos personalizados por id (aunque lleguen por nombre), para comparar bien.
        if let Some(fields) = patch.fields.take() {
            let defs = self.fields_raw(current.space_id).await?;
            let by_id: BTreeMap<String, serde_json::Value> = fields
                .into_iter()
                .map(|(k, v)| {
                    let key = defs
                        .iter()
                        .find(|f| f.id.to_string() == k || f.name.eq_ignore_ascii_case(k.trim()))
                        .map(|f| f.id.to_string())
                        .unwrap_or(k);
                    (key, v)
                })
                .collect();
            patch.fields = Some(by_id);
        }
        let mut ignored = Vec::new();
        let at = client_time.map(|t| t.min(now)).unwrap_or(now);
        if client_time.is_some() {
            let clocks: HashMap<String, String> = sqlx::query_as::<_, (String, String)>("SELECT field, at FROM task_field_clock WHERE task_id = ?")
                .bind(id)
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .collect();
            let stamp = ts(at);
            for name in patch.field_names() {
                if clocks.get(&name).is_some_and(|c| c.as_str() > stamp.as_str()) {
                    ignored.push(name);
                }
            }
            for name in &ignored {
                patch.drop_field(name);
            }
        }
        let names = patch.field_names();
        let task = if names.is_empty() { current } else { self.update_task_inner(a, id, patch).await? };
        let stamp = ts(at);
        for name in names {
            sqlx::query(
                "INSERT INTO task_field_clock (task_id, field, at) VALUES (?, ?, ?)
                 ON CONFLICT(task_id, field) DO UPDATE SET at = MAX(at, excluded.at)",
            )
            .bind(id)
            .bind(&name)
            .bind(&stamp)
            .execute(&self.pool)
            .await?;
        }
        Ok((task, ignored))
    }

    /// Resultado de una creación anterior con la misma clave (si la hubo).
    /// Respuesta guardada de una creación con esta clave (estado HTTP y cuerpo).
    pub async fn idempotent_response(&self, user_id: i64, key: &str) -> Result<Option<(u16, Vec<u8>)>> {
        Ok(sqlx::query_as::<_, (i64, Vec<u8>)>("SELECT status, body FROM idempotent_responses WHERE user_id = ? AND key = ?")
            .bind(user_id)
            .bind(key)
            .fetch_optional(&self.pool)
            .await?
            .map(|(s, b)| (s as u16, b)))
    }

    /// Guarda la respuesta de una creación (y olvida las de hace más de 30 días).
    pub async fn remember_response(&self, user_id: i64, key: &str, status: u16, body: &[u8]) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO idempotent_responses (user_id, key, status, body) VALUES (?, ?, ?, ?)")
            .bind(user_id)
            .bind(key)
            .bind(status as i64)
            .bind(body)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM idempotent_responses WHERE created_at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-30 days')")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn idempotent_result(&self, user_id: i64, key: &str, kind: &str) -> Result<Option<i64>> {
        Ok(sqlx::query_scalar("SELECT result_id FROM idempotency_keys WHERE user_id = ? AND key = ? AND kind = ?")
            .bind(user_id)
            .bind(key)
            .bind(kind)
            .fetch_optional(&self.pool)
            .await?)
    }

    pub async fn remember_idempotent(&self, user_id: i64, key: &str, kind: &str, result_id: i64) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO idempotency_keys (user_id, key, kind, result_id) VALUES (?, ?, ?, ?)")
            .bind(user_id)
            .bind(key.chars().take(100).collect::<String>())
            .bind(kind)
            .bind(result_id)
            .execute(&self.pool)
            .await?;
        // Se olvidan las de hace más de 30 días.
        sqlx::query("DELETE FROM idempotency_keys WHERE created_at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-30 days')")
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    async fn setup() -> (Db, Actor, Task) {
        let db = Db::open_in_memory().await.unwrap();
        let u = db.create_user(NewUser { username: "yo".into(), name: "Yo".into(), password: "contraseña-segura".into() }).await.unwrap();
        let a = Actor::user(u.id);
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Original".into(), ..Default::default() }).await.unwrap();
        (db, a, t)
    }

    #[tokio::test]
    async fn gana_el_ultimo_cambio_campo_a_campo() {
        let (db, a, t) = setup().await;
        let before = Utc::now() - Duration::minutes(10);
        // Alguien cambia el título ahora (en línea)
        db.update_task(&a, t.id, TaskPatch { title: Some("De otro dispositivo".into()), ..Default::default() }).await.unwrap();
        // Llega un cambio hecho sin conexión hace 10 minutos: título y prioridad
        let (task, ignored) = db
            .update_task_at(&a, t.id, TaskPatch { title: Some("Mío, más viejo".into()), priority: Some(1), ..Default::default() }, Some(before))
            .await
            .unwrap();
        assert_eq!(ignored, ["title"], "el título se cambió después");
        assert_eq!((task.title.as_str(), task.priority), ("De otro dispositivo", 1), "la prioridad sí se aplica");

        // Un cambio sin conexión posterior sí gana
        let later = Utc::now() + Duration::seconds(1);
        let (task, ignored) = db.update_task_at(&a, t.id, TaskPatch { title: Some("Más nuevo".into()), ..Default::default() }, Some(later)).await.unwrap();
        assert!(ignored.is_empty());
        assert_eq!(task.title, "Más nuevo");
    }

    #[tokio::test]
    async fn campos_personalizados_por_nombre_o_id() {
        let (db, a, t) = setup().await;
        let f = db.create_field(&a, 1, NewField { name: "Horas".into(), kind: FieldKind::Number, options: vec![], ..Default::default() }).await.unwrap();
        db.update_task(&a, t.id, TaskPatch { fields: Some(BTreeMap::from([(f.id.to_string(), serde_json::json!(5))])), ..Default::default() }).await.unwrap();
        let old = Utc::now() - Duration::minutes(5);
        let (task, ignored) = db
            .update_task_at(&a, t.id, TaskPatch { fields: Some(BTreeMap::from([("horas".to_string(), serde_json::json!(1))])), ..Default::default() }, Some(old))
            .await
            .unwrap();
        assert_eq!(ignored, [format!("cf:{}", f.id)]);
        assert_eq!(task.fields[&f.id.to_string()], serde_json::json!(5.0));
    }

    #[tokio::test]
    async fn claves_de_idempotencia() {
        let (db, a, t) = setup().await;
        assert_eq!(db.idempotent_result(a.user_id, "k1", "task").await.unwrap(), None);
        db.remember_idempotent(a.user_id, "k1", "task", t.id).await.unwrap();
        db.remember_idempotent(a.user_id, "k1", "task", 999).await.unwrap();
        assert_eq!(db.idempotent_result(a.user_id, "k1", "task").await.unwrap(), Some(t.id), "la primera gana");
        assert_eq!(db.idempotent_result(a.user_id, "k1", "comment").await.unwrap(), None);
    }
}
