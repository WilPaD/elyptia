//! Edición colaborativa de docs con Yjs (yrs).
//!
//! Cada doc tiene un documento Yjs (columna `docs.ydoc`) con el contenido del editor en el
//! fragmento `default`, con el mismo formato que usa TipTap (`@tiptap/y-tiptap`):
//! - cada nodo es un `XmlElement` con el nombre del tipo y sus atributos no nulos;
//! - los textos seguidos son un `XmlText` cuyas marcas son atributos de formato `{marca: attrs}`.
//!
//! Los docs abiertos se guardan en memoria (`LiveDoc`): los navegadores se conectan por WebSocket
//! (ver el servidor) y los cambios de la API o del MCP (Markdown) entran en el mismo documento y se
//! reparten a los editores abiertos. El JSON de ProseMirror (`docs.content`), el texto buscable y las
//! menciones se recalculan al guardar, así los agentes siguen leyendo Markdown.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use serde_json::{json, Map, Value};
use tokio::sync::broadcast;
use yrs::types::text::YChange;
use yrs::types::xml::{XmlElementPrelim, XmlFragment, XmlOut, XmlTextPrelim};
use yrs::types::Attrs;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Any, Doc, Number, ReadTxn, StateVector, Text, Transact, Update, Xml, XmlFragmentRef};

use crate::models::*;
use crate::{markdown, Db, Error, Result};

const FIELD: &str = "default";

/// Un doc abierto: su documento Yjs y el canal por el que se reparten los cambios
/// (con el id de la conexión que los hizo, para no devolvérselos).
pub struct LiveDoc {
    pub id: i64,
    pub doc: Doc,
    pub tx: broadcast::Sender<(u64, Vec<u8>)>,
    dirty: AtomicBool,
    editor: Mutex<Option<Actor>>,
}

impl LiveDoc {
    fn fragment(&self) -> XmlFragmentRef {
        self.doc.get_or_insert_xml_fragment(FIELD)
    }

    /// Estado completo (para guardar).
    pub fn state(&self) -> Vec<u8> {
        self.doc.transact().encode_state_as_update_v1(&StateVector::default())
    }

    pub fn state_vector(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    /// Lo que le falta a un cliente con ese vector de estado.
    pub fn diff(&self, state_vector: &[u8]) -> Result<Vec<u8>> {
        let sv = StateVector::decode_v1(state_vector).map_err(|e| Error::Invalid(format!("vector de estado no válido: {e}")))?;
        Ok(self.doc.transact().encode_diff_v1(&sv))
    }

    /// Contenido actual como JSON de ProseMirror.
    pub fn to_json(&self) -> Value {
        // El fragmento antes que la transacción: pedirlo con una abierta bloquea el documento.
        let fragment = self.fragment();
        let txn = self.doc.transact();
        fragment_to_json(&txn, &fragment)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst)
    }
}

// =====================================================================
// JSON de ProseMirror ↔ Yjs
// =====================================================================

/// JSON → valor de Yjs. Los enteros se codifican como los de JavaScript (no como BigInt).
fn to_any(v: &Value) -> Any {
    match v {
        Value::Null => Any::Null,
        Value::Bool(b) => Any::Bool(*b),
        Value::Number(n) => Any::Number(match n.as_i64() {
            Some(i) => Number::Int(i),
            None => Number::try_i64(n.as_f64().unwrap_or(0.0)),
        }),
        Value::String(s) => Any::String(s.as_str().into()),
        Value::Array(a) => Any::Array(a.iter().map(to_any).collect::<Vec<_>>().into()),
        Value::Object(o) => Any::Map(Arc::new(o.iter().map(|(k, v)| (k.clone(), to_any(v))).collect())),
    }
}

/// Valor de Yjs → JSON (los números enteros sin decimales, como los escribe ProseMirror).
fn from_any(a: &Any) -> Value {
    match a {
        Any::Null | Any::Undefined => Value::Null,
        Any::Bool(b) => json!(b),
        Any::Number(Number::Int(i)) => json!(i),
        Any::Number(Number::Float(f)) if f.fract() == 0.0 && f.abs() < 9e15 => json!(*f as i64),
        Any::Number(Number::Float(f)) => json!(f),
        Any::String(s) => json!(s.as_ref()),
        Any::Buffer(_) => Value::Null,
        Any::Array(a) => Value::Array(a.iter().map(from_any).collect()),
        Any::Map(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), from_any(v))).collect()),
    }
}

/// Escribe los nodos (hijos de un nodo de ProseMirror) al final de un fragmento o elemento.
fn write_children<F: XmlFragment>(txn: &mut yrs::TransactionMut, parent: &F, nodes: &[Value]) {
    let mut i = 0;
    while i < nodes.len() {
        if nodes[i].get("type").and_then(Value::as_str) == Some("text") {
            // Textos seguidos → un solo XmlText con formato
            let text = parent.push_back(txn, XmlTextPrelim::new(""));
            let mut at = 0u32;
            while i < nodes.len() && nodes[i].get("type").and_then(Value::as_str) == Some("text") {
                let n = &nodes[i];
                let s = n.get("text").and_then(Value::as_str).unwrap_or("");
                let mut attrs = Attrs::new();
                for m in n.get("marks").and_then(Value::as_array).into_iter().flatten() {
                    if let Some(name) = m.get("type").and_then(Value::as_str) {
                        let a = m.get("attrs").cloned().unwrap_or_else(|| json!({}));
                        attrs.insert(name.into(), to_any(&a));
                    }
                }
                text.insert_with_attributes(txn, at, s, attrs);
                at += s.encode_utf16().count() as u32;
                i += 1;
            }
            continue;
        }
        let n = &nodes[i];
        let tag = n.get("type").and_then(Value::as_str).unwrap_or("paragraph");
        let el = parent.push_back(txn, XmlElementPrelim::empty(tag));
        if let Some(attrs) = n.get("attrs").and_then(Value::as_object) {
            for (k, v) in attrs {
                if !v.is_null() {
                    el.insert_attribute(txn, k.as_str(), to_any(v));
                }
            }
        }
        if let Some(children) = n.get("content").and_then(Value::as_array) {
            write_children(txn, &el, children);
        }
        i += 1;
    }
}

/// Hijos de un fragmento o elemento → nodos de ProseMirror.
fn read_children<T: ReadTxn, F: XmlFragment>(txn: &T, parent: &F) -> Vec<Value> {
    let mut out = Vec::new();
    for i in 0..parent.len(txn) {
        match parent.get(txn, i) {
            Some(XmlOut::Element(el)) => {
                let mut node = Map::new();
                node.insert("type".into(), json!(el.tag().as_ref()));
                let mut attrs = Map::new();
                for (k, v) in el.attributes(txn) {
                    if let yrs::Out::Any(a) = v {
                        attrs.insert(k.to_string(), from_any(&a));
                    }
                }
                if !attrs.is_empty() {
                    node.insert("attrs".into(), Value::Object(attrs));
                }
                let children = read_children(txn, &el);
                if !children.is_empty() {
                    node.insert("content".into(), Value::Array(children));
                }
                out.push(Value::Object(node));
            }
            Some(XmlOut::Text(text)) => {
                for d in text.diff(txn, YChange::identity) {
                    let s = match &d.insert {
                        yrs::Out::Any(Any::String(s)) => s.to_string(),
                        other => yrs::Out::to_string(other.clone(), txn),
                    };
                    if s.is_empty() {
                        continue;
                    }
                    let mut node = Map::new();
                    node.insert("type".into(), json!("text"));
                    node.insert("text".into(), json!(s));
                    if let Some(attrs) = &d.attributes {
                        let mut marks: Vec<Value> = attrs
                            .iter()
                            .map(|(name, a)| {
                                // Marcas que se pueden solapar: «nombre--hash»
                                let name = name.split("--").next().unwrap_or(name);
                                let attrs = from_any(a);
                                match attrs.as_object() {
                                    Some(o) if !o.is_empty() => json!({ "type": name, "attrs": attrs }),
                                    _ => json!({ "type": name }),
                                }
                            })
                            .collect();
                        marks.sort_by(|a, b| a["type"].as_str().cmp(&b["type"].as_str()));
                        if !marks.is_empty() {
                            node.insert("marks".into(), Value::Array(marks));
                        }
                    }
                    out.push(Value::Object(node));
                }
            }
            _ => {}
        }
    }
    out
}

fn fragment_to_json<T: ReadTxn>(txn: &T, fragment: &XmlFragmentRef) -> Value {
    let content = read_children(txn, fragment);
    if content.is_empty() {
        markdown::empty_doc()
    } else {
        json!({ "type": "doc", "content": content })
    }
}

/// Documento Yjs que mide el texto en unidades UTF-16, como Yjs en el navegador (si no, las
/// posiciones no coinciden con letras como «í»).
pub fn new_doc() -> Doc {
    Doc::with_options(yrs::Options { offset_kind: yrs::OffsetKind::Utf16, ..Default::default() })
}

/// Un documento Yjs nuevo con este contenido.
pub fn doc_from_json(content: &Value) -> Doc {
    let doc = new_doc();
    let fragment = doc.get_or_insert_xml_fragment(FIELD);
    let mut txn = doc.transact_mut();
    write_children(&mut txn, &fragment, content.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default());
    drop(txn);
    doc
}

/// Contenido actual de un documento Yjs como JSON de ProseMirror.
pub fn doc_json(doc: &Doc) -> Value {
    let fragment = doc.get_or_insert_xml_fragment(FIELD);
    let txn = doc.transact();
    fragment_to_json(&txn, &fragment)
}

/// Documento Yjs desde un estado en base64 (de un dispositivo).
pub fn doc_from_state_b64(b64: &str) -> Result<Doc> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| Error::Invalid("estado Yjs no válido (base64)".into()))?;
    let doc = new_doc();
    doc.get_or_insert_xml_fragment(FIELD);
    {
        let mut txn = doc.transact_mut();
        let update = Update::decode_v1(&bytes).map_err(|e| Error::Invalid(format!("estado Yjs no válido: {e}")))?;
        txn.apply_update(update).map_err(|e| Error::Invalid(format!("estado Yjs no válido: {e}")))?;
    }
    Ok(doc)
}

/// Contenido JSON de un estado Yjs guardado.
pub fn json_from_state(state: &[u8]) -> Result<Value> {
    let doc = new_doc();
    let fragment = doc.get_or_insert_xml_fragment(FIELD);
    {
        let mut txn = doc.transact_mut();
        let update = Update::decode_v1(state).map_err(|e| Error::Invalid(format!("estado Yjs no válido: {e}")))?;
        txn.apply_update(update).map_err(|e| Error::Invalid(format!("estado Yjs no válido: {e}")))?;
    }
    let txn = doc.transact();
    Ok(fragment_to_json(&txn, &fragment))
}

// =====================================================================
// Docs abiertos
// =====================================================================

impl Db {
    /// El doc abierto (lo carga si hace falta). Comprueba el acceso.
    pub async fn live_doc(&self, a: &Actor, id: i64) -> Result<Arc<LiveDoc>> {
        self.get_doc(a, id).await?;
        self.live_doc_raw(id).await
    }

    pub(crate) async fn live_doc_raw(&self, id: i64) -> Result<Arc<LiveDoc>> {
        if let Some(live) = self.live.lock().unwrap().get(&id).and_then(Weak::upgrade) {
            return Ok(live);
        }
        let (state, content): (Option<Vec<u8>>, String) = sqlx::query_as("SELECT ydoc, content FROM docs WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("doc {id}")))?;
        let doc = match state {
            Some(s) => {
                let doc = new_doc();
                doc.get_or_insert_xml_fragment(FIELD);
                {
                    let mut txn = doc.transact_mut();
                    let update = Update::decode_v1(&s).map_err(|e| Error::Invalid(format!("estado Yjs no válido: {e}")))?;
                    txn.apply_update(update).map_err(|e| Error::Invalid(format!("estado Yjs no válido: {e}")))?;
                }
                doc
            }
            // Docs anteriores a la colaboración: se crea desde el JSON.
            None => {
                let content: Value = serde_json::from_str(&content).unwrap_or_else(|_| markdown::empty_doc());
                let doc = doc_from_json(&content);
                let state = doc.transact().encode_state_as_update_v1(&StateVector::default());
                // Historia nueva: época nueva (los dispositivos descartan su copia anterior).
                sqlx::query("UPDATE docs SET ydoc = ?, yepoch = ? WHERE id = ?")
                    .bind(state)
                    .bind(crate::auth::random_secret(8))
                    .bind(id)
                    .execute(&self.pool)
                    .await?;
                doc
            }
        };
        let (tx, _) = broadcast::channel(256);
        let live = Arc::new(LiveDoc { id, doc, tx, dirty: AtomicBool::new(false), editor: Mutex::new(None) });
        let mut map = self.live.lock().unwrap();
        // Otro lo cargó a la vez: se usa el suyo.
        if let Some(existing) = map.get(&id).and_then(Weak::upgrade) {
            return Ok(existing);
        }
        map.retain(|_, w| w.strong_count() > 0);
        map.insert(id, Arc::downgrade(&live));
        Ok(live)
    }

    /// Estado Yjs completo de un doc y su época, para editarlo sin conexión en un dispositivo.
    pub async fn doc_sync_state(&self, a: &Actor, id: i64) -> Result<(Vec<u8>, String)> {
        self.get_doc(a, id).await?;
        let live = self.live_doc_raw(id).await?;
        let epoch: Option<String> = sqlx::query_scalar("SELECT yepoch FROM docs WHERE id = ?").bind(id).fetch_one(&self.pool).await?;
        let epoch = match epoch {
            Some(e) => e,
            None => {
                let e = crate::auth::random_secret(8);
                sqlx::query("UPDATE docs SET yepoch = ? WHERE id = ?").bind(&e).bind(id).execute(&self.pool).await?;
                e
            }
        };
        Ok((live.state(), epoch))
    }

    /// Aplica un cambio de un editor (actualización Yjs) y lo reparte a los demás.
    pub fn apply_doc_update(&self, live: &LiveDoc, a: &Actor, origin: u64, update: &[u8]) -> Result<()> {
        {
            let mut txn = live.doc.transact_mut();
            let u = Update::decode_v1(update).map_err(|e| Error::Invalid(format!("cambio no válido: {e}")))?;
            txn.apply_update(u).map_err(|e| Error::Invalid(format!("cambio no válido: {e}")))?;
        }
        live.dirty.store(true, Ordering::SeqCst);
        *live.editor.lock().unwrap() = Some(a.clone());
        let _ = live.tx.send((origin, update.to_vec()));
        Ok(())
    }

    /// Guarda un doc abierto si cambió: estado Yjs, JSON, texto buscable, menciones y autor.
    pub async fn persist_live(&self, live: &LiveDoc) -> Result<()> {
        if !live.dirty.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        let state = live.state();
        let content = live.to_json();
        let editor = live.editor.lock().unwrap().clone();
        // Borrado mientras estaba abierto: no hay nada que guardar.
        let Some(space_id): Option<i64> = sqlx::query_scalar("SELECT space_id FROM docs WHERE id = ?").bind(live.id).fetch_optional(&self.pool).await? else {
            return Ok(());
        };
        sqlx::query(&format!(
            "UPDATE docs SET ydoc = ?, content = ?, updated_by = COALESCE(?, updated_by), updated_via = ?, updated_at = {} WHERE id = ?",
            crate::db::NOW
        ))
        .bind(state)
        .bind(content.to_string())
        .bind(editor.as_ref().map(|e| e.user_id))
        .bind(editor.as_ref().and_then(|e| e.via.clone()))
        .bind(live.id)
        .execute(&self.pool)
        .await?;
        self.index_doc_pub(live.id, space_id, &content).await
    }

    /// Guarda todos los docs abiertos con cambios (lo llama el servidor cada segundo).
    pub async fn persist_dirty_docs(&self) -> Result<usize> {
        let lives: Vec<Arc<LiveDoc>> = self.live.lock().unwrap().values().filter_map(Weak::upgrade).filter(|l| l.is_dirty()).collect();
        for l in &lives {
            self.persist_live(l).await?;
        }
        Ok(lives.len())
    }

    /// Lleva un contenido nuevo (de la API o del MCP) al documento Yjs y lo reparte a los editores
    /// abiertos. `append`: solo añade los bloques al final (no toca lo que otros están escribiendo).
    pub(crate) async fn set_doc_content(&self, id: i64, content: &Value, append: Option<&Value>) -> Result<()> {
        let live = self.live_doc_raw(id).await?;
        let update = {
            let fragment = live.fragment();
            let mut txn = live.doc.transact_mut();
            match append {
                Some(extra) => {
                    let nodes = extra.get("content").and_then(Value::as_array).cloned().unwrap_or_default();
                    write_children(&mut txn, &fragment, &nodes);
                }
                None => {
                    let len = fragment.len(&txn);
                    if len > 0 {
                        fragment.remove_range(&mut txn, 0, len);
                    }
                    write_children(&mut txn, &fragment, content.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default());
                }
            }
            txn.encode_update_v1()
        };
        let _ = live.tx.send((0, update));
        let state = live.state();
        sqlx::query("UPDATE docs SET ydoc = ? WHERE id = ?").bind(state).bind(id).execute(&self.pool).await?;
        Ok(())
    }
}

/// Registro de docs abiertos (en `Db`).
pub(crate) type LiveRegistry = Arc<Mutex<HashMap<i64, Weak<LiveDoc>>>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        markdown::from_markdown(
            "# Plan del lanzamiento\n\nObjetivo: **publicar** la *beta* el `viernes`. Ver [la guía](https://example.com) y [@Preparar propuesta](elyptia://task/12).\n\n## Pendiente\n\n- [x] Diseño\n- [ ] Pruebas\n  - [ ] Unitarias\n\n1. Uno\n2. Dos\n\n> Cita importante\n\n```rust\nfn main() {}\n```\n\n---\n\nFin ~~borrado~~.",
        )
    }

    #[test]
    fn ida_y_vuelta_json_yjs() {
        let content = sample();
        let doc = doc_from_json(&content);
        let state = doc.transact().encode_state_as_update_v1(&StateVector::default());
        let back = json_from_state(&state).unwrap();
        assert_eq!(markdown::to_markdown(&back), markdown::to_markdown(&content));
        // Números como en ProseMirror (sin decimales)
        assert_eq!(back["content"][0]["attrs"]["level"], json!(1));
        assert_eq!(back["content"][0]["type"], "heading");
        let mention = &back["content"][1]["content"].as_array().unwrap().iter().find(|n| n["type"] == "mention").unwrap()["attrs"];
        assert_eq!(mention["id"], "12");
    }

    #[test]
    fn formato_como_tiptap() {
        let doc = doc_from_json(&json!({ "type": "doc", "content": [
            { "type": "heading", "attrs": { "level": 2, "id": null }, "content": [{ "type": "text", "text": "Hola " }, { "type": "text", "text": "mundo", "marks": [{ "type": "bold" }] }] }
        ] }));
        let f = doc.get_or_insert_xml_fragment(FIELD);
        let txn = doc.transact();
        let Some(XmlOut::Element(h)) = f.get(&txn, 0) else { panic!("elemento") };
        assert_eq!(h.tag().as_ref(), "heading");
        assert!(matches!(h.get_attribute(&txn, "level"), Some(yrs::Out::Any(Any::Number(Number::Int(2))))));
        assert!(h.get_attribute(&txn, "id").is_none(), "los atributos nulos no se guardan");
        // Un solo XmlText para los dos textos, con «bold» como formato
        assert_eq!(h.len(&txn), 1);
        let Some(XmlOut::Text(t)) = h.get(&txn, 0) else { panic!("texto") };
        let d = t.diff(&txn, YChange::identity);
        assert_eq!(d.len(), 2);
        assert!(d[1].attributes.as_ref().unwrap().contains_key("bold"));
    }

    async fn setup() -> (Db, Actor, i64) {
        let db = Db::open_in_memory().await.unwrap();
        let u = db.create_user(NewUser { username: "yo".into(), name: "Yo".into(), password: "contraseña-segura".into() }).await.unwrap();
        let a = Actor::user(u.id);
        let d = db.create_doc(&a, NewDoc { space_id: 1, title: "Plan".into(), markdown: Some("Hola".into()), ..Default::default() }).await.unwrap();
        (db, a, d.summary.id)
    }

    /// Un «navegador» que se sincroniza con el doc abierto.
    fn client_from(live: &LiveDoc) -> Doc {
        let client = new_doc();
        client.get_or_insert_xml_fragment(FIELD);
        let sv = client.transact().state_vector().encode_v1();
        let diff = live.diff(&sv).unwrap();
        client.transact_mut().apply_update(Update::decode_v1(&diff).unwrap()).unwrap();
        client
    }

    #[tokio::test]
    async fn editor_y_agente_a_la_vez() {
        let (db, a, id) = setup().await;
        let live = db.live_doc(&a, id).await.unwrap();
        let mut rx = live.tx.subscribe();
        let client = client_from(&live);

        // El editor escribe al final del primer párrafo
        let update = {
            let f = client.get_or_insert_xml_fragment(FIELD);
            let mut txn = client.transact_mut();
            let Some(XmlOut::Element(p)) = f.get(&txn, 0) else { panic!() };
            let Some(XmlOut::Text(t)) = p.get(&txn, 0) else { panic!() };
            let len = t.len(&txn);
            t.insert(&mut txn, len, " mundo");
            txn.encode_update_v1()
        };
        let editor = a.clone();
        db.apply_doc_update(&live, &editor, 7, &update).unwrap();
        assert_eq!(rx.recv().await.unwrap().0, 7, "se reparte con su origen");
        db.persist_live(&live).await.unwrap();
        assert_eq!(db.get_doc(&a, id).await.unwrap().markdown, "Hola mundo");

        // Un agente añade Markdown por la API: llega al editor abierto
        db.update_doc(&a.clone(), id, DocPatch { append_markdown: Some("- [ ] Siguiente paso".into()), ..Default::default() }).await.unwrap();
        let (origin, upd) = rx.recv().await.unwrap();
        assert_eq!(origin, 0);
        client.transact_mut().apply_update(Update::decode_v1(&upd).unwrap()).unwrap();
        let f = client.get_or_insert_xml_fragment(FIELD);
        let txn = client.transact();
        let seen = markdown::to_markdown(&fragment_to_json(&txn, &f));
        assert_eq!(seen, "Hola mundo\n\n- [ ] Siguiente paso");
        assert_eq!(db.get_doc(&a, id).await.unwrap().markdown, seen, "servidor y editor iguales");
    }

    #[tokio::test]
    async fn docs_antiguos_y_reemplazo() {
        let (db, a, id) = setup().await;
        // Simula un doc anterior a la colaboración (sin estado Yjs)
        sqlx::query("UPDATE docs SET ydoc = NULL WHERE id = ?").bind(id).execute(&db.pool).await.unwrap();
        let live = db.live_doc(&a, id).await.unwrap();
        assert_eq!(markdown::to_markdown(&live.to_json()), "Hola");
        db.update_doc(&a, id, DocPatch { markdown: Some("# Nuevo".into()), ..Default::default() }).await.unwrap();
        assert_eq!(markdown::to_markdown(&live.to_json()), "# Nuevo", "el doc abierto ve el reemplazo");
        // Borrado con un editor abierto: guardar después no falla
        let other = db.create_doc(&a, NewDoc { space_id: 1, title: "Otro".into(), ..Default::default() }).await.unwrap().summary.id;
        let open = db.live_doc(&a, other).await.unwrap();
        db.delete_doc(&a, other).await.unwrap();
        open.dirty.store(true, Ordering::SeqCst);
        db.persist_live(&open).await.unwrap();
        drop(live);
        // Un segundo acceso carga del estado guardado
        let again = db.live_doc(&a, id).await.unwrap();
        assert_eq!(markdown::to_markdown(&again.to_json()), "# Nuevo");
    }
}
