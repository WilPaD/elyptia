//! Envío de recordatorios por canales externos: ntfy y Telegram.
//!
//! Ajustes del usuario (`/api/v1/settings`):
//! - `ntfy_url`: tema de ntfy, p. ej. `https://ntfy.sh/mi-tema-secreto` (o tu propio servidor)
//! - `telegram_token` y `telegram_chat_id`: un bot propio y el chat donde escribe

use std::time::Duration;

use serde_json::{json, Value};

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

fn ntfy(url: &str, title: &str, body: &str, link: Option<&str>) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("la dirección de ntfy debe empezar por http(s)://".into());
    }
    let mut req = agent().post(url).header("Title", title).header("Tags", "alarm_clock");
    if let Some(l) = link {
        req = req.header("Click", l);
    }
    req.send(body).map(|_| ()).map_err(|e| format!("ntfy: {e}"))
}

fn telegram(token: &str, chat_id: &str, text: &str) -> Result<(), String> {
    if token.is_empty() || token.contains('/') || chat_id.is_empty() {
        return Err("Telegram: falta el token del bot o el chat".into());
    }
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    agent()
        .post(&url)
        .send_json(json!({ "chat_id": chat_id, "text": text, "disable_web_page_preview": true }))
        .map(|_| ())
        .map_err(|e| format!("Telegram: {e}"))
}

/// Envía por todos los canales configurados. Devuelve los errores (vacío si todo fue bien o
/// no hay canales).
pub async fn send(settings: Value, title: String, body: String, link: Option<String>) -> Vec<String> {
    tokio::task::spawn_blocking(move || {
        let mut errors = Vec::new();
        let get = |k: &str| settings.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        if let Some(url) = get("ntfy_url") {
            if let Err(e) = ntfy(url, &title, &body, link.as_deref()) {
                errors.push(e);
            }
        }
        if let (Some(token), Some(chat)) = (get("telegram_token"), get("telegram_chat_id")) {
            let text = match &link {
                Some(l) => format!("⏰ {title}\n{body}\n{l}"),
                None => format!("⏰ {title}\n{body}"),
            };
            if let Err(e) = telegram(token, chat, &text) {
                errors.push(e);
            }
        }
        errors
    })
    .await
    .unwrap_or_else(|e| vec![e.to_string()])
}
