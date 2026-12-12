//! Usuarios, contraseñas, sesiones y tokens de API.
//!
//! - Contraseñas: Argon2id con sal aleatoria.
//! - Sesiones y tokens: secretos aleatorios de 256 bits; solo se guarda su SHA-256.
//! - Inicios de sesión fallidos: 5 seguidos bloquean el usuario 30 s, el doble cada vez (máx. 15 min).

use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use sha2::{Digest, Sha256};

use crate::db::{required_name, DEFAULT_STATUSES};
use crate::models::*;
use crate::{Db, Error, Result};

const SESSION_DAYS: i64 = 30;
const MAX_FAILURES: i64 = 5;
const BASE_LOCK_SECS: i64 = 30;
const MAX_LOCK_SECS: i64 = 15 * 60;
const MIN_PASSWORD: usize = 8;
pub const TOKEN_PREFIX: &str = "orb_";

const USER_COLUMNS: &str = "id, username, name, is_admin, created_at";

/// Secreto aleatorio en hexadecimal (`bytes` bytes de entropía).
pub fn random_secret(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("el sistema no dio números aleatorios");
    hex::encode(buf)
}

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// Código legible para crear la primera cuenta, p. ej. `K7QM-2XPA-9FTR`.
pub fn setup_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut buf = [0u8; 12];
    getrandom::fill(&mut buf).expect("el sistema no dio números aleatorios");
    let chars: Vec<char> = buf
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect();
    chars.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

fn now() -> DateTime<Utc> {
    Utc::now()
}

/// Mismo formato que `strftime('%Y-%m-%dT%H:%M:%fZ')` de SQLite, para poder comparar como texto.
pub(crate) fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| Error::Internal(format!("no se pudo cifrar la contraseña: {e}")))
}

fn password_matches(password: &str, hash: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), hash)
        .is_ok()
}

fn validate_username(username: &str) -> Result<String> {
    let u = username.trim().to_lowercase();
    let ok = (2..=32).contains(&u.len())
        && u.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'));
    if ok {
        Ok(u)
    } else {
        Err(Error::Invalid(
            "el usuario debe tener 2-32 caracteres: letras, números, '.', '_' o '-'".into(),
        ))
    }
}

fn validate_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(Error::Invalid(format!(
            "la contraseña debe tener al menos {MIN_PASSWORD} caracteres"
        )));
    }
    Ok(())
}

impl Db {
    // ---------- Usuarios ----------

    pub async fn user_count(&self) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?)
    }

    /// Crea un usuario. El primero administra el servidor y recibe los espacios sin miembros;
    /// los siguientes reciben un espacio "Personal" propio.
    pub async fn create_user(&self, new: NewUser) -> Result<User> {
        let username = validate_username(&new.username)?;
        let name = required_name(&new.name)?;
        validate_password(&new.password)?;
        if self.find_user(&username).await?.is_some() {
            return Err(Error::Invalid(format!("el usuario '{username}' ya existe")));
        }
        let hash = hash_password(&new.password)?;

        let mut tx = self.pool.begin().await?;
        let first: bool = sqlx::query_scalar("SELECT COUNT(*) = 0 FROM users")
            .fetch_one(&mut *tx)
            .await?;
        let user: User = sqlx::query_as(&format!(
            "INSERT INTO users (username, name, password_hash, is_admin) VALUES (?, ?, ?, ?)
             RETURNING {USER_COLUMNS}"
        ))
        .bind(&username)
        .bind(&name)
        .bind(&hash)
        .bind(first)
        .fetch_one(&mut *tx)
        .await?;

        let orphans: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM spaces WHERE id NOT IN (SELECT space_id FROM space_members)",
        )
        .fetch_one(&mut *tx)
        .await?;
        if first && orphans > 0 {
            sqlx::query(
                "INSERT INTO space_members (space_id, user_id, role)
                 SELECT id, ?, 'owner' FROM spaces WHERE id NOT IN (SELECT space_id FROM space_members)",
            )
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
        } else {
            let space_id: i64 = sqlx::query_scalar(
                "INSERT INTO spaces (name, color, position)
                 VALUES ('Personal', '#14b8a6', (SELECT COALESCE(MAX(position), 0) + 1 FROM spaces))
                 RETURNING id",
            )
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, 'owner')")
                .bind(space_id)
                .bind(user.id)
                .execute(&mut *tx)
                .await?;
            let list_id: i64 = sqlx::query_scalar(
                "INSERT INTO lists (space_id, name, position) VALUES (?, 'Tareas', 1) RETURNING id",
            )
            .bind(space_id)
            .fetch_one(&mut *tx)
            .await?;
            for (i, (name, color, done)) in DEFAULT_STATUSES.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO statuses (list_id, name, color, position, is_done) VALUES (?, ?, ?, ?, ?)",
                )
                .bind(list_id)
                .bind(name)
                .bind(color)
                .bind((i + 1) as f64)
                .bind(done)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(user)
    }

    pub async fn get_user(&self, id: i64) -> Result<User> {
        sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("usuario {id}")))
    }

    pub async fn find_user(&self, username: &str) -> Result<Option<User>> {
        Ok(
            sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users WHERE username = ?"))
                .bind(username.trim())
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn list_users(&self) -> Result<Vec<User>> {
        Ok(
            sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users ORDER BY id"))
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// El usuario más antiguo (el dueño de una instalación personal).
    pub async fn first_user(&self) -> Result<Option<User>> {
        Ok(
            sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users ORDER BY id LIMIT 1"))
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Para el modo "en este equipo": devuelve el primer usuario o lo crea con una
    /// contraseña aleatoria que nadie necesita conocer.
    pub async fn ensure_local_user(&self, system_name: &str) -> Result<User> {
        if let Some(u) = self.first_user().await? {
            return Ok(u);
        }
        let mut username: String = system_name
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            .take(32)
            .collect();
        if username.len() < 2 {
            username = "yo".into();
        }
        let name = {
            let mut c = system_name.trim().chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => "Yo".into(),
            }
        };
        self.create_user(NewUser {
            username,
            name,
            password: random_secret(24),
        })
        .await
    }

    pub async fn update_user_name(&self, id: i64, name: &str) -> Result<User> {
        let name = required_name(name)?;
        sqlx::query_as(&format!(
            "UPDATE users SET name = ? WHERE id = ? RETURNING {USER_COLUMNS}"
        ))
        .bind(name)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| Error::NotFound(format!("usuario {id}")))
    }

    /// Cambia la contraseña y cierra las demás sesiones (deja `keep_session` si se indica).
    pub async fn set_password(&self, id: i64, password: &str, keep_session: Option<&str>) -> Result<()> {
        validate_password(password)?;
        let hash = hash_password(password)?;
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = ? AND id != ?")
            .bind(id)
            .bind(keep_session.unwrap_or(""))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Comprueba la contraseña actual de un usuario (para cambiarla).
    pub async fn check_password(&self, id: i64, password: &str) -> Result<bool> {
        let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(hash.is_some_and(|h| password_matches(password, &h)))
    }

    /// Inicio de sesión con límite de intentos.
    pub async fn verify_login(&self, username: &str, password: &str) -> Result<User> {
        let username = username.trim().to_lowercase();
        let now = now();

        let failure: Option<(i64, Option<String>, String)> = sqlx::query_as(
            "SELECT count, locked_until, last_at FROM login_failures WHERE username = ?",
        )
        .bind(&username)
        .fetch_optional(&self.pool)
        .await?;
        let mut count = 0;
        if let Some((c, locked_until, last_at)) = failure {
            if let Some(until) = locked_until.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()) {
                let left = until.with_timezone(&Utc) - now;
                if left > Duration::zero() {
                    return Err(Error::TooManyAttempts(format!(
                        "demasiados intentos; espera {} s",
                        left.num_seconds().max(1)
                    )));
                }
            }
            // Tras un día sin fallos, el contador empieza de nuevo.
            let recent = DateTime::parse_from_rfc3339(&last_at)
                .map(|t| now - t.with_timezone(&Utc) < Duration::days(1))
                .unwrap_or(false);
            if recent {
                count = c;
            }
        }

        let row: Option<(i64, String)> =
            sqlx::query_as("SELECT id, password_hash FROM users WHERE username = ?")
                .bind(&username)
                .fetch_optional(&self.pool)
                .await?;
        // Sin usuario se verifica igual contra un hash real, para tardar lo mismo
        // y no revelar qué usuarios existen.
        let ok = match &row {
            Some((_, hash)) => password_matches(password, hash),
            None => {
                static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
                let dummy = DUMMY.get_or_init(|| hash_password(&random_secret(16)).unwrap_or_default());
                let _ = password_matches(password, dummy);
                false
            }
        };

        match (ok, row) {
            (true, Some((id, _))) => {
                sqlx::query("DELETE FROM login_failures WHERE username = ?")
                    .bind(&username)
                    .execute(&self.pool)
                    .await?;
                self.get_user(id).await
            }
            _ => {
                count += 1;
                let locked_until = (count >= MAX_FAILURES).then(|| {
                    let secs = (BASE_LOCK_SECS << (count - MAX_FAILURES).min(10)).min(MAX_LOCK_SECS);
                    ts(now + Duration::seconds(secs))
                });
                sqlx::query(
                    "INSERT INTO login_failures (username, count, locked_until, last_at) VALUES (?, ?, ?, ?)
                     ON CONFLICT(username) DO UPDATE SET count = excluded.count,
                         locked_until = excluded.locked_until, last_at = excluded.last_at",
                )
                .bind(&username)
                .bind(count)
                .bind(locked_until)
                .bind(ts(now))
                .execute(&self.pool)
                .await?;
                Err(Error::Unauthorized("usuario o contraseña incorrectos".into()))
            }
        }
    }

    // ---------- Sesiones ----------

    /// Crea una sesión y devuelve el secreto para la cookie (solo se guarda su hash).
    pub async fn create_session(&self, user_id: i64, user_agent: &str) -> Result<String> {
        let secret = random_secret(32);
        sqlx::query("INSERT INTO sessions (id, user_id, user_agent, expires_at) VALUES (?, ?, ?, ?)")
            .bind(sha256_hex(&secret))
            .bind(user_id)
            .bind(user_agent.chars().take(300).collect::<String>())
            .bind(ts(now() + Duration::days(SESSION_DAYS)))
            .execute(&self.pool)
            .await?;
        Ok(secret)
    }

    /// Usuario de una cookie de sesión válida, y el id interno de la sesión.
    /// La caducidad se desliza con el uso (se actualiza como mucho una vez por minuto).
    pub async fn session_user(&self, secret: &str) -> Result<Option<(User, String)>> {
        let id = sha256_hex(secret);
        let row: Option<(i64, String, String)> =
            sqlx::query_as("SELECT user_id, expires_at, last_seen_at FROM sessions WHERE id = ?")
                .bind(&id)
                .fetch_optional(&self.pool)
                .await?;
        let Some((user_id, expires_at, last_seen)) = row else {
            return Ok(None);
        };
        let now = now();
        if expires_at <= ts(now) {
            sqlx::query("DELETE FROM sessions WHERE id = ?").bind(&id).execute(&self.pool).await?;
            return Ok(None);
        }
        if last_seen < ts(now - Duration::minutes(1)) {
            sqlx::query("UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE id = ?")
                .bind(ts(now))
                .bind(ts(now + Duration::days(SESSION_DAYS)))
                .bind(&id)
                .execute(&self.pool)
                .await?;
        }
        Ok(Some((self.get_user(user_id).await?, id)))
    }

    pub async fn delete_session_by_secret(&self, secret: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE id = ?")
            .bind(sha256_hex(secret))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_sessions(&self, user_id: i64, current_id: Option<&str>) -> Result<Vec<SessionInfo>> {
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT id, user_agent, created_at, last_seen_at FROM sessions
             WHERE user_id = ? ORDER BY last_seen_at DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, user_agent, created_at, last_seen_at)| SessionInfo {
                current: Some(id.as_str()) == current_id,
                id: id[..16].to_string(),
                user_agent,
                created_at,
                last_seen_at,
            })
            .collect())
    }

    /// Cierra una sesión del usuario por su id corto (16 caracteres).
    pub async fn delete_session(&self, user_id: i64, short_id: &str) -> Result<()> {
        if short_id.len() != 16 || !short_id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::NotFound("sesión".into()));
        }
        let res = sqlx::query("DELETE FROM sessions WHERE user_id = ? AND substr(id, 1, 16) = ?")
            .bind(user_id)
            .bind(short_id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound("sesión".into()));
        }
        Ok(())
    }

    pub async fn delete_other_sessions(&self, user_id: i64, keep_id: &str) -> Result<u64> {
        Ok(sqlx::query("DELETE FROM sessions WHERE user_id = ? AND id != ?")
            .bind(user_id)
            .bind(keep_id)
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    // ---------- Tokens de API ----------

    /// Crea un token (`orb_…`). El secreto solo se devuelve aquí.
    pub async fn create_token(&self, user_id: i64, name: &str) -> Result<CreatedToken> {
        let name = required_name(name)?;
        let secret = format!("{TOKEN_PREFIX}{}", random_secret(24));
        let prefix: String = secret.chars().take(TOKEN_PREFIX.len() + 6).collect();
        let info: TokenInfo = sqlx::query_as(
            "INSERT INTO api_tokens (user_id, name, token_hash, prefix) VALUES (?, ?, ?, ?)
             RETURNING id, name, prefix, created_at, last_used_at",
        )
        .bind(user_id)
        .bind(name)
        .bind(sha256_hex(&secret))
        .bind(prefix)
        .fetch_one(&self.pool)
        .await?;
        Ok(CreatedToken { info, secret })
    }

    /// Usuario y nombre del token, si es válido.
    pub async fn token_user(&self, secret: &str) -> Result<Option<(User, String)>> {
        if !secret.starts_with(TOKEN_PREFIX) {
            return Ok(None);
        }
        let row: Option<(i64, i64, String, Option<String>)> = sqlx::query_as(
            "SELECT id, user_id, name, last_used_at FROM api_tokens WHERE token_hash = ?",
        )
        .bind(sha256_hex(secret))
        .fetch_optional(&self.pool)
        .await?;
        let Some((id, user_id, name, last_used)) = row else {
            return Ok(None);
        };
        let now = now();
        if last_used.is_none_or(|t| t < ts(now - Duration::minutes(1))) {
            sqlx::query("UPDATE api_tokens SET last_used_at = ? WHERE id = ?")
                .bind(ts(now))
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        Ok(Some((self.get_user(user_id).await?, name)))
    }

    pub async fn list_tokens(&self, user_id: i64) -> Result<Vec<TokenInfo>> {
        Ok(sqlx::query_as(
            "SELECT id, name, prefix, created_at, last_used_at FROM api_tokens
             WHERE user_id = ? ORDER BY id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Revoca cualquier token (comandos de administración del servidor).
    pub async fn revoke_token_by_id(&self, token_id: i64) -> Result<()> {
        let res = sqlx::query("DELETE FROM api_tokens WHERE id = ?")
            .bind(token_id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound(format!("token {token_id}")));
        }
        Ok(())
    }

    /// Revoca un token propio (los de otros usuarios no existen para él).
    pub async fn revoke_token(&self, user_id: i64, token_id: i64) -> Result<()> {
        let res = sqlx::query("DELETE FROM api_tokens WHERE id = ? AND user_id = ?")
            .bind(token_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound(format!("token {token_id}")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_user(username: &str) -> NewUser {
        NewUser {
            username: username.into(),
            name: username.into(),
            password: "contraseña-segura".into(),
        }
    }

    #[tokio::test]
    async fn primer_usuario_es_admin_y_recibe_los_espacios() {
        let db = Db::open_in_memory().await.unwrap();
        assert_eq!(db.user_count().await.unwrap(), 0);
        let ana = db.create_user(new_user("Ana")).await.unwrap();
        assert!(ana.is_admin);
        assert_eq!(ana.username, "ana");
        assert_eq!(db.member_role(ana.id, 1).await.unwrap(), Some(Role::Owner));

        let luis = db.create_user(new_user("luis")).await.unwrap();
        assert!(!luis.is_admin);
        assert_eq!(db.member_role(luis.id, 1).await.unwrap(), None);
        assert_eq!(db.tree(&Actor::user(luis.id)).await.unwrap()[0].lists.len(), 1);

        assert!(matches!(db.create_user(new_user("ANA")).await, Err(Error::Invalid(_))));
        assert!(matches!(
            db.create_user(NewUser { password: "corta".into(), ..new_user("pepe") }).await,
            Err(Error::Invalid(_))
        ));
        assert!(matches!(db.create_user(new_user("con espacio")).await, Err(Error::Invalid(_))));
    }

    #[tokio::test]
    async fn login_y_bloqueo_por_intentos() {
        let db = Db::open_in_memory().await.unwrap();
        db.create_user(new_user("ana")).await.unwrap();
        assert_eq!(db.verify_login("ANA", "contraseña-segura").await.unwrap().username, "ana");
        assert!(matches!(db.verify_login("ana", "mala").await, Err(Error::Unauthorized(_))));
        assert!(matches!(db.verify_login("nadie", "x").await, Err(Error::Unauthorized(_))));
        for _ in 0..4 {
            let _ = db.verify_login("ana", "mala").await;
        }
        // Bloqueada aunque ahora acierte
        assert!(matches!(
            db.verify_login("ana", "contraseña-segura").await,
            Err(Error::TooManyAttempts(_))
        ));
    }

    #[tokio::test]
    async fn sesiones() {
        let db = Db::open_in_memory().await.unwrap();
        let ana = db.create_user(new_user("ana")).await.unwrap();
        let s1 = db.create_session(ana.id, "Firefox").await.unwrap();
        let s2 = db.create_session(ana.id, "Orbita Desktop").await.unwrap();
        let (u, id1) = db.session_user(&s1).await.unwrap().unwrap();
        assert_eq!(u.id, ana.id);
        assert!(db.session_user("inventado").await.unwrap().is_none());

        let list = db.list_sessions(ana.id, Some(&id1)).await.unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list.iter().filter(|s| s.current).count(), 1);

        // Cambiar la contraseña cierra las otras sesiones
        db.set_password(ana.id, "nueva-contraseña", Some(&id1)).await.unwrap();
        assert!(db.session_user(&s1).await.unwrap().is_some());
        assert!(db.session_user(&s2).await.unwrap().is_none());
        assert!(db.check_password(ana.id, "nueva-contraseña").await.unwrap());

        db.delete_session_by_secret(&s1).await.unwrap();
        assert!(db.session_user(&s1).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn tokens() {
        let db = Db::open_in_memory().await.unwrap();
        let ana = db.create_user(new_user("ana")).await.unwrap();
        let luis = db.create_user(new_user("luis")).await.unwrap();
        let t = db.create_token(ana.id, "Claude Code").await.unwrap();
        assert!(t.secret.starts_with("orb_"));
        assert!(t.secret.starts_with(&t.info.prefix));

        let (u, name) = db.token_user(&t.secret).await.unwrap().unwrap();
        assert_eq!((u.id, name.as_str()), (ana.id, "Claude Code"));
        assert!(db.token_user("orb_falso").await.unwrap().is_none());
        assert!(db.list_tokens(ana.id).await.unwrap()[0].last_used_at.is_some());

        // Luis no puede revocar el token de Ana
        assert!(matches!(db.revoke_token(luis.id, t.info.id).await, Err(Error::NotFound(_))));
        db.revoke_token(ana.id, t.info.id).await.unwrap();
        assert!(db.token_user(&t.secret).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn usuario_local() {
        let db = Db::open_in_memory().await.unwrap();
        let u = db.ensure_local_user("wilpad").await.unwrap();
        assert_eq!((u.username.as_str(), u.name.as_str()), ("wilpad", "Wilpad"));
        assert_eq!(db.ensure_local_user("otro").await.unwrap().id, u.id);
    }

    #[test]
    fn codigo_de_configuracion() {
        let c = setup_code();
        assert_eq!(c.len(), 14);
        assert_eq!(c.matches('-').count(), 2);
    }
}
