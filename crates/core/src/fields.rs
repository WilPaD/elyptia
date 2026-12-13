//! Campos personalizados: definición por espacio y valores por tarea.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::auth::random_secret;
use crate::db::required_name;
use crate::models::*;
use crate::{Db, Error, Result};

#[derive(sqlx::FromRow)]
struct FieldRow {
    id: i64,
    space_id: i64,
    name: String,
    kind: String,
    options: String,
    position: f64,
    list_id: Option<i64>,
    folder_id: Option<i64>,
}

impl From<FieldRow> for CustomField {
    fn from(r: FieldRow) -> Self {
        CustomField {
            id: r.id,
            space_id: r.space_id,
            name: r.name,
            kind: FieldKind::parse(&r.kind).unwrap_or(FieldKind::Text),
            options: serde_json::from_str(&r.options).unwrap_or_default(),
            position: r.position,
            list_id: r.list_id,
            folder_id: r.folder_id,
        }
    }
}

const FIELD_SELECT: &str = "SELECT id, space_id, name, kind, options, position, list_id, folder_id FROM custom_fields";

/// Da id a las opciones nuevas y comprueba que los nombres no estén vacíos ni repetidos.
fn normalize_options(kind: FieldKind, options: Vec<FieldOption>) -> Result<Vec<FieldOption>> {
    if kind != FieldKind::Select {
        return Ok(Vec::new());
    }
    let mut out: Vec<FieldOption> = Vec::new();
    for mut o in options {
        o.name = o.name.trim().to_string();
        if o.name.is_empty() {
            return Err(Error::Invalid("las opciones no pueden estar vacías".into()));
        }
        if out.iter().any(|x| x.name.eq_ignore_ascii_case(&o.name)) {
            return Err(Error::Invalid(format!("la opción '{}' está repetida", o.name)));
        }
        if o.id.trim().is_empty() {
            o.id = format!("opt_{}", random_secret(4));
        }
        out.push(o);
    }
    Ok(out)
}

impl Db {
    pub(crate) async fn fields_raw(&self, space_id: i64) -> Result<Vec<CustomField>> {
        let rows: Vec<FieldRow> =
            sqlx::query_as(&format!("{FIELD_SELECT} WHERE space_id = ? ORDER BY position, id"))
                .bind(space_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(CustomField::from).collect())
    }

    pub async fn list_fields(&self, a: &Actor, space_id: i64) -> Result<Vec<CustomField>> {
        self.require_space(a, space_id).await?;
        self.fields_raw(space_id).await
    }

    async fn require_field(&self, a: &Actor, id: i64) -> Result<CustomField> {
        let row: FieldRow = sqlx::query_as(&format!("{FIELD_SELECT} WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("campo {id}")))?;
        self.require_space(a, row.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("campo {id}")))?;
        Ok(row.into())
    }

    /// La lista o carpeta de un campo deben ser del espacio (y solo una de las dos).
    async fn check_field_scope(&self, space_id: i64, list_id: Option<i64>, folder_id: Option<i64>) -> Result<(Option<i64>, Option<i64>)> {
        if list_id.is_some() && folder_id.is_some() {
            return Err(Error::Invalid("un campo es de una lista o de una carpeta, no de las dos".into()));
        }
        if let Some(l) = list_id {
            let ok: Option<i64> = sqlx::query_scalar("SELECT id FROM lists WHERE id = ? AND space_id = ?").bind(l).bind(space_id).fetch_optional(&self.pool).await?;
            ok.ok_or_else(|| Error::Invalid("la lista no es de este espacio".into()))?;
        }
        if let Some(f) = folder_id {
            let ok: Option<i64> = sqlx::query_scalar("SELECT id FROM folders WHERE id = ? AND space_id = ?").bind(f).bind(space_id).fetch_optional(&self.pool).await?;
            ok.ok_or_else(|| Error::Invalid("la carpeta no es de este espacio".into()))?;
        }
        Ok((list_id, folder_id))
    }

    pub async fn create_field(&self, a: &Actor, space_id: i64, new: NewField) -> Result<CustomField> {
        self.require_space(a, space_id).await?;
        let name = required_name(&new.name)?;
        if self
            .fields_raw(space_id)
            .await?
            .iter()
            .any(|f| f.name.eq_ignore_ascii_case(&name))
        {
            return Err(Error::Invalid(format!("ya existe un campo '{name}' en este espacio")));
        }
        let options = normalize_options(new.kind, new.options)?;
        let (list_id, folder_id) = self.check_field_scope(space_id, new.list_id, new.folder_id).await?;
        let row: FieldRow = sqlx::query_as(
            "INSERT INTO custom_fields (space_id, name, kind, options, position, list_id, folder_id)
             VALUES (?, ?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM custom_fields WHERE space_id = ?), ?, ?)
             RETURNING id, space_id, name, kind, options, position, list_id, folder_id",
        )
        .bind(space_id)
        .bind(name)
        .bind(new.kind.as_str())
        .bind(serde_json::to_string(&options).unwrap_or_else(|_| "[]".into()))
        .bind(space_id)
        .bind(list_id)
        .bind(folder_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    pub async fn update_field(&self, a: &Actor, id: i64, patch: FieldPatch) -> Result<CustomField> {
        let cur = self.require_field(a, id).await?;
        let name = match patch.name {
            Some(n) => {
                let n = required_name(&n)?;
                if self
                    .fields_raw(cur.space_id)
                    .await?
                    .iter()
                    .any(|f| f.id != id && f.name.eq_ignore_ascii_case(&n))
                {
                    return Err(Error::Invalid(format!("ya existe un campo '{n}' en este espacio")));
                }
                n
            }
            None => cur.name.clone(),
        };
        let options = match patch.options {
            Some(o) => normalize_options(cur.kind, o)?,
            None => cur.options.clone(),
        };
        // Ámbito: indicar uno sustituye al otro (lista o carpeta).
        let scope = match (patch.list_id, patch.folder_id) {
            (None, None) => (cur.list_id, cur.folder_id),
            (l, f) => self.check_field_scope(cur.space_id, l.flatten(), f.flatten()).await?,
        };
        let row: FieldRow = sqlx::query_as(
            "UPDATE custom_fields SET name = ?, options = ?, position = ?, list_id = ?, folder_id = ? WHERE id = ?
             RETURNING id, space_id, name, kind, options, position, list_id, folder_id",
        )
        .bind(name)
        .bind(serde_json::to_string(&options).unwrap_or_else(|_| "[]".into()))
        .bind(patch.position.unwrap_or(cur.position))
        .bind(scope.0)
        .bind(scope.1)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        // Valores que apuntaban a opciones eliminadas.
        if cur.kind == FieldKind::Select {
            let valid: Vec<String> = options.iter().map(|o| json!(o.id).to_string()).collect();
            let existing: Vec<(i64, String)> =
                sqlx::query_as("SELECT task_id, value FROM task_field_values WHERE field_id = ?")
                    .bind(id)
                    .fetch_all(&self.pool)
                    .await?;
            for (task_id, value) in existing {
                if !valid.contains(&value) {
                    sqlx::query("DELETE FROM task_field_values WHERE task_id = ? AND field_id = ?")
                        .bind(task_id)
                        .bind(id)
                        .execute(&self.pool)
                        .await?;
                }
            }
        }
        Ok(row.into())
    }

    pub async fn delete_field(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_field(a, id).await?;
        sqlx::query("DELETE FROM custom_fields WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Valida un valor según el tipo del campo. `None` significa "borrar el valor".
    pub(crate) async fn normalize_field_value(&self, field: &CustomField, v: &Value) -> Result<Option<Value>> {
        let bad = |what: &str| Error::Invalid(format!("'{}': {what}", field.name));
        if v.is_null() {
            return Ok(None);
        }
        Ok(match field.kind {
            FieldKind::Text => {
                let s = v.as_str().ok_or_else(|| bad("debe ser texto"))?.trim();
                (!s.is_empty()).then(|| json!(s))
            }
            FieldKind::Number => {
                let n = match v {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) if s.trim().is_empty() => return Ok(None),
                    Value::String(s) => s.trim().replace(',', ".").parse::<f64>().ok(),
                    _ => None,
                }
                .filter(|n| n.is_finite())
                .ok_or_else(|| bad("debe ser un número"))?;
                Some(json!(n))
            }
            FieldKind::Date => {
                let s = v.as_str().ok_or_else(|| bad("debe ser una fecha AAAA-MM-DD"))?.trim();
                if s.is_empty() {
                    return Ok(None);
                }
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| bad("debe ser una fecha AAAA-MM-DD"))?;
                Some(json!(s))
            }
            FieldKind::Select => {
                let s = v.as_str().ok_or_else(|| bad("debe ser una opción"))?.trim();
                if s.is_empty() {
                    return Ok(None);
                }
                let opt = field
                    .options
                    .iter()
                    .find(|o| o.id == s || o.name.eq_ignore_ascii_case(s))
                    .ok_or_else(|| {
                        let names: Vec<&str> = field.options.iter().map(|o| o.name.as_str()).collect();
                        bad(&format!("opción desconocida '{s}'. Disponibles: {}", names.join(", ")))
                    })?;
                Some(json!(opt.id))
            }
            FieldKind::Checkbox => {
                let b = match v {
                    Value::Bool(b) => *b,
                    Value::String(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "sí" | "si" | "1" | "x"),
                    Value::Number(n) => n.as_i64() == Some(1),
                    _ => return Err(bad("debe ser verdadero o falso")),
                };
                b.then_some(json!(true))
            }
            FieldKind::Url => {
                let s = v.as_str().ok_or_else(|| bad("debe ser una URL"))?.trim();
                if s.is_empty() {
                    return Ok(None);
                }
                if !(s.starts_with("http://") || s.starts_with("https://") || s.starts_with("mailto:")) {
                    return Err(bad("la URL debe empezar por http://, https:// o mailto:"));
                }
                Some(json!(s))
            }
            FieldKind::Person => {
                let user_id = match v {
                    Value::Number(n) => n.as_i64().ok_or_else(|| bad("usuario no válido"))?,
                    Value::String(s) => self
                        .find_user(s)
                        .await?
                        .map(|u| u.id)
                        .ok_or_else(|| bad(&format!("no existe el usuario '{s}'")))?,
                    _ => return Err(bad("debe ser un usuario")),
                };
                if self.member_role(user_id, field.space_id).await?.is_none() {
                    return Err(bad("el usuario no es miembro del espacio"));
                }
                Some(json!(user_id))
            }
            FieldKind::Relation => {
                let ids: Vec<i64> = match v {
                    Value::Number(n) => vec![n.as_i64().ok_or_else(|| bad("tarea no válida"))?],
                    Value::Array(items) => items
                        .iter()
                        .map(|x| x.as_i64().ok_or_else(|| bad("debe ser una lista de ids de tareas")))
                        .collect::<Result<_>>()?,
                    _ => return Err(bad("debe ser una lista de ids de tareas")),
                };
                let mut out = Vec::new();
                for id in ids {
                    let space: Option<i64> = sqlx::query_scalar(
                        "SELECT l.space_id FROM tasks t JOIN lists l ON l.id = t.list_id WHERE t.id = ?",
                    )
                    .bind(id)
                    .fetch_optional(&self.pool)
                    .await?;
                    if space != Some(field.space_id) {
                        return Err(bad(&format!("la tarea {id} no existe en este espacio")));
                    }
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
                (!out.is_empty()).then(|| json!(out))
            }
        })
    }

    /// Valida los valores indicados (por id o nombre de campo) sin escribir nada.
    pub(crate) async fn resolve_field_values(
        &self,
        space_id: i64,
        list_id: i64,
        values: &BTreeMap<String, Value>,
    ) -> Result<Vec<(CustomField, Option<Value>)>> {
        if values.is_empty() {
            return Ok(Vec::new());
        }
        let fields = self.fields_raw(space_id).await?;
        let folder_id: Option<i64> = sqlx::query_scalar("SELECT folder_id FROM lists WHERE id = ?").bind(list_id).fetch_optional(&self.pool).await?.flatten();
        let mut out = Vec::new();
        for (key, value) in values {
            let field = fields
                .iter()
                .find(|f| f.id.to_string() == *key || f.name.eq_ignore_ascii_case(key.trim()))
                .ok_or_else(|| Error::Invalid(format!("no existe el campo '{key}' en este espacio")))?;
            if !field.applies_to(list_id, folder_id) {
                return Err(Error::Invalid(format!("el campo '{}' no se usa en esta lista", field.name)));
            }
            let v = self.normalize_field_value(field, value).await?;
            out.push((field.clone(), v));
        }
        Ok(out)
    }

    /// Escribe valores ya validados. Devuelve los nombres de los campos que cambiaron.
    pub(crate) async fn write_field_values(
        &self,
        task_id: i64,
        values: &[(CustomField, Option<Value>)],
    ) -> Result<Vec<String>> {
        let mut changed = Vec::new();
        for (field, value) in values {
            let current: Option<String> =
                sqlx::query_scalar("SELECT value FROM task_field_values WHERE task_id = ? AND field_id = ?")
                    .bind(task_id)
                    .bind(field.id)
                    .fetch_optional(&self.pool)
                    .await?;
            match value {
                Some(v) => {
                    let s = v.to_string();
                    if current.as_deref() != Some(s.as_str()) {
                        sqlx::query(
                            "INSERT INTO task_field_values (task_id, field_id, value) VALUES (?, ?, ?)
                             ON CONFLICT(task_id, field_id) DO UPDATE SET value = excluded.value",
                        )
                        .bind(task_id)
                        .bind(field.id)
                        .bind(s)
                        .execute(&self.pool)
                        .await?;
                        changed.push(field.name.clone());
                    }
                }
                None if current.is_some() => {
                    sqlx::query("DELETE FROM task_field_values WHERE task_id = ? AND field_id = ?")
                        .bind(task_id)
                        .bind(field.id)
                        .execute(&self.pool)
                        .await?;
                    changed.push(field.name.clone());
                }
                None => {}
            }
        }
        Ok(changed)
    }
}
