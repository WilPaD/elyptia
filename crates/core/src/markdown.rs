//! Conversión entre el documento del editor (JSON de ProseMirror/TipTap) y Markdown.
//!
//! Los agentes leen y escriben docs en Markdown; la interfaz usa el editor visual.
//! Las menciones a tareas se escriben `[@Título](elyptia://task/12)`.
//!
//! Admite: párrafos, títulos, listas (con viñetas, numeradas y de tareas, anidadas), citas,
//! bloques de código, separadores y, dentro del texto, negrita, cursiva, tachado, código,
//! enlaces y menciones.

use serde_json::{json, Value};

pub const MENTION_SCHEME: &str = "elyptia://task/";
/// El de cuando el proyecto se llamaba «Orbita»: se sigue leyendo.
const LEGACY_MENTION_SCHEME: &str = "orbita://task/";

// =====================================================================
// JSON → Markdown
// =====================================================================

pub fn to_markdown(doc: &Value) -> String {
    let blocks = children(doc);
    let mut out = String::new();
    write_blocks(&mut out, blocks, "");
    out.trim_end().to_string()
}

fn children(node: &Value) -> &[Value] {
    node.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn node_type(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

fn attr<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    node.get("attrs").and_then(|a| a.get(key))
}

/// Escribe bloques separados por una línea en blanco, con `prefix` en cada línea (citas, sangría).
fn write_blocks(out: &mut String, blocks: &[Value], prefix: &str) {
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            out.push_str(prefix.trim_end());
            out.push('\n');
        }
        write_block(out, b, prefix);
    }
}

fn push_lines(out: &mut String, text: &str, prefix: &str) {
    for line in text.split('\n') {
        out.push_str(prefix);
        out.push_str(line);
        out.push('\n');
    }
}

fn write_block(out: &mut String, node: &Value, prefix: &str) {
    match node_type(node) {
        "paragraph" => push_lines(out, &inline_md(children(node)), prefix),
        "heading" => {
            let level = attr(node, "level").and_then(Value::as_u64).unwrap_or(1).clamp(1, 6) as usize;
            push_lines(out, &format!("{} {}", "#".repeat(level), inline_md(children(node))), prefix);
        }
        "blockquote" => write_blocks(out, children(node), &format!("{prefix}> ")),
        "codeBlock" => {
            let lang = attr(node, "language").and_then(Value::as_str).unwrap_or("");
            let code: String = children(node).iter().filter_map(|t| t.get("text").and_then(Value::as_str)).collect();
            push_lines(out, &format!("```{lang}"), prefix);
            push_lines(out, &code, prefix);
            push_lines(out, "```", prefix);
        }
        "horizontalRule" => push_lines(out, "---", prefix),
        "bulletList" | "orderedList" | "taskList" => write_list(out, node, prefix),
        _ => {
            // Nodo desconocido: se conserva su texto.
            let text = inline_md(children(node));
            if !text.is_empty() {
                push_lines(out, &text, prefix);
            }
        }
    }
}

fn write_list(out: &mut String, list: &Value, prefix: &str) {
    let kind = node_type(list);
    let start = attr(list, "start").and_then(Value::as_u64).unwrap_or(1);
    for (i, item) in children(list).iter().enumerate() {
        let marker = match kind {
            "orderedList" => format!("{}. ", start + i as u64),
            "taskList" => {
                let checked = attr(item, "checked").and_then(Value::as_bool).unwrap_or(false);
                format!("- [{}] ", if checked { "x" } else { " " })
            }
            _ => "- ".to_string(),
        };
        // Sangría de lo anidado: 2 espacios (viñetas y tareas) o el ancho del número.
        let indent = " ".repeat(if kind == "orderedList" { marker.len() } else { 2 });
        let mut first = true;
        for child in children(item) {
            if matches!(node_type(child), "bulletList" | "orderedList" | "taskList") {
                write_list(out, child, &format!("{prefix}{indent}"));
                continue;
            }
            let mut block = String::new();
            write_block(&mut block, child, "");
            for line in block.trim_end_matches('\n').split('\n') {
                out.push_str(prefix);
                out.push_str(if first { &marker } else { &indent });
                out.push_str(line);
                out.push('\n');
                first = false;
            }
        }
        if first {
            out.push_str(prefix);
            out.push_str(marker.trim_end());
            out.push('\n');
        }
    }
}

fn inline_md(nodes: &[Value]) -> String {
    let mut out = String::new();
    for n in nodes {
        match node_type(n) {
            "text" => {
                let mut text = n.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                let marks: Vec<&Value> = n.get("marks").and_then(Value::as_array).map(|m| m.iter().collect()).unwrap_or_default();
                let has = |name: &str| marks.iter().any(|m| node_type(m) == name);
                if has("code") {
                    text = format!("`{text}`");
                } else if has("bold") || has("italic") || has("strike") {
                    // Los espacios de los bordes van fuera: «** hola**» no es negrita en Markdown.
                    let core = text.trim();
                    if !core.is_empty() {
                        let start = text.len() - text.trim_start().len();
                        let (lead, rest) = text.split_at(start);
                        let trail = &rest[core.len()..];
                        let mut inner = core.to_string();
                        if has("bold") {
                            inner = format!("**{inner}**");
                        }
                        if has("italic") {
                            inner = format!("*{inner}*");
                        }
                        if has("strike") {
                            inner = format!("~~{inner}~~");
                        }
                        text = format!("{lead}{inner}{trail}");
                    }
                }
                if let Some(link) = marks.iter().find(|m| node_type(m) == "link") {
                    let href = attr(link, "href").and_then(Value::as_str).unwrap_or("");
                    text = format!("[{text}]({href})");
                }
                out.push_str(&text);
            }
            "mention" => {
                let id = attr(n, "id").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default();
                let label = attr(n, "label").and_then(Value::as_str).unwrap_or("tarea");
                out.push_str(&format!("[@{label}]({MENTION_SCHEME}{id})"));
            }
            "hardBreak" => out.push('\n'),
            _ => out.push_str(&inline_md(children(n))),
        }
    }
    out
}

// =====================================================================
// Texto plano y menciones
// =====================================================================

/// Texto del documento (para buscar), un bloque por línea.
pub fn plain_text(doc: &Value) -> String {
    let mut out = String::new();
    collect_text(doc, &mut out);
    out.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn collect_text(node: &Value, out: &mut String) {
    match node_type(node) {
        "text" => out.push_str(node.get("text").and_then(Value::as_str).unwrap_or("")),
        "mention" => {
            out.push('@');
            out.push_str(attr(node, "label").and_then(Value::as_str).unwrap_or(""));
        }
        "hardBreak" => out.push('\n'),
        t => {
            for c in children(node) {
                collect_text(c, out);
            }
            if !matches!(t, "doc" | "") {
                out.push('\n');
            }
        }
    }
}

/// Ids de las tareas mencionadas.
pub fn mentions(doc: &Value) -> Vec<i64> {
    let mut ids = Vec::new();
    collect_mentions(doc, &mut ids);
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn collect_mentions(node: &Value, ids: &mut Vec<i64>) {
    if node_type(node) == "mention" {
        if let Some(id) = attr(node, "id").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))) {
            ids.push(id);
        }
    }
    for c in children(node) {
        collect_mentions(c, ids);
    }
}

/// ¿Es un documento del editor con forma válida?
pub fn is_doc(v: &Value) -> bool {
    node_type(v) == "doc" && v.get("content").is_none_or(Value::is_array)
}

pub fn empty_doc() -> Value {
    json!({ "type": "doc", "content": [] })
}

// =====================================================================
// Markdown → JSON
// =====================================================================

pub fn from_markdown(md: &str) -> Value {
    let lines: Vec<&str> = md.lines().collect();
    json!({ "type": "doc", "content": parse_blocks(&lines) })
}

/// Añade bloques Markdown al final de un documento.
pub fn append_markdown(doc: &Value, md: &str) -> Value {
    let mut content: Vec<Value> = children(doc).to_vec();
    content.extend(children(&from_markdown(md)).iter().cloned());
    json!({ "type": "doc", "content": content })
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

enum ListKind {
    Bullet,
    Ordered(u64),
    Task(bool),
}

/// Si la línea empieza un elemento de lista: tipo, ancho del marcador y resto.
fn list_marker(line: &str) -> Option<(ListKind, usize, &str)> {
    let t = line.trim_start_matches(' ');
    let lead = line.len() - t.len();
    for m in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] "] {
        if let Some(rest) = t.strip_prefix(m) {
            return Some((ListKind::Task(m.contains('x') || m.contains('X')), lead + m.len(), rest));
        }
    }
    for m in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(m) {
            return Some((ListKind::Bullet, lead + m.len(), rest));
        }
    }
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() < 10 {
        if let Some(rest) = t[digits.len()..].strip_prefix(". ").or_else(|| t[digits.len()..].strip_prefix(") ")) {
            return Some((ListKind::Ordered(digits.parse().unwrap_or(1)), lead + digits.len() + 2, rest));
        }
    }
    None
}

fn is_rule(t: &str) -> bool {
    let c: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    c.len() >= 3 && (c.chars().all(|x| x == '-') || c.chars().all(|x| x == '*') || c.chars().all(|x| x == '_'))
}

fn parse_blocks(lines: &[&str]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim();
        if t.is_empty() {
            i += 1;
            continue;
        }
        // Bloque de código
        if let Some(lang) = t.strip_prefix("```") {
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            i += 1; // cierre
            let mut node = json!({ "type": "codeBlock", "attrs": { "language": if lang.trim().is_empty() { Value::Null } else { json!(lang.trim()) } } });
            let text = code.join("\n");
            if !text.is_empty() {
                node["content"] = json!([{ "type": "text", "text": text }]);
            }
            out.push(node);
            continue;
        }
        // Título
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            out.push(json!({ "type": "heading", "attrs": { "level": hashes }, "content": parse_inline(t[hashes..].trim()) }));
            i += 1;
            continue;
        }
        if is_rule(t) && list_marker(line).is_none() {
            out.push(json!({ "type": "horizontalRule" }));
            i += 1;
            continue;
        }
        // Cita
        if t.starts_with('>') {
            let mut inner = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let l = lines[i].trim_start();
                inner.push(l.strip_prefix("> ").unwrap_or(&l[1..]));
                i += 1;
            }
            out.push(json!({ "type": "blockquote", "content": parse_blocks(&inner) }));
            continue;
        }
        // Lista
        if list_marker(line).is_some() {
            let (node, next) = parse_list(lines, i);
            out.push(node);
            i = next;
            continue;
        }
        // Párrafo: líneas seguidas hasta una vacía o un bloque distinto
        let mut para = vec![t];
        i += 1;
        while i < lines.len() {
            let n = lines[i].trim();
            if n.is_empty() || n.starts_with('#') || n.starts_with("```") || n.starts_with('>') || list_marker(lines[i]).is_some() {
                break;
            }
            para.push(n);
            i += 1;
        }
        out.push(json!({ "type": "paragraph", "content": parse_inline(&para.join(" ")) }));
    }
    out
}

/// Lista que empieza en `start`. Devuelve el nodo y la siguiente línea por leer.
fn parse_list(lines: &[&str], start: usize) -> (Value, usize) {
    let base = indent_of(lines[start]);
    let (first_kind, _, _) = list_marker(lines[start]).expect("marcador");
    let (list_type, item_type) = match first_kind {
        ListKind::Bullet => ("bulletList", "listItem"),
        ListKind::Ordered(_) => ("orderedList", "listItem"),
        ListKind::Task(_) => ("taskList", "taskItem"),
    };
    let mut items = Vec::new();
    let mut i = start;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            // Una línea vacía seguida de otro elemento del mismo nivel continúa la lista.
            if i + 1 < lines.len() && indent_of(lines[i + 1]) == base && list_marker(lines[i + 1]).is_some() {
                i += 1;
                continue;
            }
            break;
        }
        let Some((kind, width, rest)) = list_marker(line) else { break };
        if indent_of(line) != base {
            break;
        }
        let same = matches!(
            (&kind, &first_kind),
            (ListKind::Bullet, ListKind::Bullet) | (ListKind::Ordered(_), ListKind::Ordered(_)) | (ListKind::Task(_), ListKind::Task(_))
        );
        if !same {
            break;
        }
        // Líneas del elemento: la primera y las sangradas que siguen.
        let mut body: Vec<String> = vec![rest.to_string()];
        i += 1;
        while i < lines.len() {
            let l = lines[i];
            if l.trim().is_empty() {
                if i + 1 < lines.len() && indent_of(lines[i + 1]) > base && !lines[i + 1].trim().is_empty() {
                    body.push(String::new());
                    i += 1;
                    continue;
                }
                break;
            }
            if indent_of(l) <= base {
                break;
            }
            let cut = indent_of(l).min(base + width);
            body.push(l[cut..].to_string());
            i += 1;
        }
        let body_refs: Vec<&str> = body.iter().map(String::as_str).collect();
        let content = parse_blocks(&body_refs);
        let mut item = json!({ "type": item_type, "content": if content.is_empty() { json!([{ "type": "paragraph" }]) } else { json!(content) } });
        if let ListKind::Task(checked) = kind {
            item["attrs"] = json!({ "checked": checked });
        }
        items.push(item);
    }
    let mut node = json!({ "type": list_type, "content": items });
    if let ListKind::Ordered(n) = first_kind {
        node["attrs"] = json!({ "start": n });
    }
    (node, i)
}

// ---------- Texto con formato ----------

fn text_node(text: &str, marks: &[Value]) -> Value {
    let mut n = json!({ "type": "text", "text": text });
    if !marks.is_empty() {
        n["marks"] = json!(marks);
    }
    n
}

fn push_text(out: &mut Vec<Value>, text: &str, marks: &[Value]) {
    if text.is_empty() {
        return;
    }
    // Une con el anterior si tiene las mismas marcas.
    if let Some(last) = out.last_mut() {
        if node_type(last) == "text" && last.get("marks").map(|m| m.as_array().map(Vec::as_slice).unwrap_or(&[])).unwrap_or(&[]) == marks {
            let joined = format!("{}{}", last["text"].as_str().unwrap_or(""), text);
            last["text"] = json!(joined);
            return;
        }
    }
    out.push(text_node(text, marks));
}

pub fn parse_inline(s: &str) -> Vec<Value> {
    let mut out = Vec::new();
    inline_into(s, &[], &mut out);
    out
}

fn mark(name: &str) -> Value {
    json!({ "type": name })
}

fn inline_into(s: &str, marks: &[Value], out: &mut Vec<Value>) {
    let mut plain = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        // Código
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                push_text(out, &std::mem::take(&mut plain), marks);
                let mut m = marks.to_vec();
                m.push(mark("code"));
                push_text(out, &after[..end], &m);
                rest = &after[end + 1..];
                continue;
            }
        }
        // Enlace o mención: [texto](url)
        if rest.starts_with('[') {
            if let Some(close) = find_closing(rest) {
                let label = &rest[1..close];
                if let Some(after) = rest[close + 1..].strip_prefix('(') {
                    if let Some(end) = after.find(')') {
                        let href = &after[..end];
                        push_text(out, &std::mem::take(&mut plain), marks);
                        if let Some(id) = href
                            .strip_prefix(MENTION_SCHEME)
                            .or_else(|| href.strip_prefix(LEGACY_MENTION_SCHEME))
                            .and_then(|x| x.parse::<i64>().ok())
                        {
                            let label = label.strip_prefix('@').unwrap_or(label);
                            out.push(json!({ "type": "mention", "attrs": { "id": id.to_string(), "label": label } }));
                        } else {
                            let mut m = marks.to_vec();
                            m.push(json!({ "type": "link", "attrs": { "href": href } }));
                            inline_into(label, &m, out);
                        }
                        rest = &after[end + 1..];
                        continue;
                    }
                }
            }
        }
        // Negrita, tachado, cursiva
        let delims: [(&str, &str); 5] = [("**", "bold"), ("__", "bold"), ("~~", "strike"), ("*", "italic"), ("_", "italic")];
        let mut matched = false;
        for (d, name) in delims {
            if let Some(after) = rest.strip_prefix(d) {
                // `_` solo cuenta al inicio de palabra (no en nombres_de_archivo)
                if d == "_" && plain.chars().last().is_some_and(char::is_alphanumeric) {
                    continue;
                }
                if let Some(end) = after.find(d) {
                    if end > 0 && !after.starts_with(' ') {
                        push_text(out, &std::mem::take(&mut plain), marks);
                        let mut m = marks.to_vec();
                        m.push(mark(name));
                        inline_into(&after[..end], &m, out);
                        rest = &after[end + d.len()..];
                        matched = true;
                        break;
                    }
                }
            }
        }
        if matched {
            continue;
        }
        let ch = rest.chars().next().expect("no vacío");
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    push_text(out, &plain, marks);
}

/// Posición del `]` que cierra el `[` inicial (admite corchetes anidados).
fn find_closing(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Plan del lanzamiento

Objetivo: **publicar** la *beta* el `viernes`. Ver [la guía](https://example.com) y [@Preparar propuesta](elyptia://task/12).

## Pendiente

- [x] Diseño
- [ ] Pruebas
  - [ ] Unitarias

1. Uno
2. Dos

> Cita importante

```rust
fn main() {}
```

---

Fin ~~borrado~~.";

    #[test]
    fn ida_y_vuelta() {
        let doc = from_markdown(SAMPLE);
        assert!(is_doc(&doc));
        let back = to_markdown(&doc);
        assert_eq!(back, SAMPLE, "\n--- obtenido ---\n{back}");
        // Y de nuevo, estable
        assert_eq!(to_markdown(&from_markdown(&back)), back);
    }

    #[test]
    fn estructura() {
        let doc = from_markdown(SAMPLE);
        let blocks = doc["content"].as_array().unwrap();
        let types: Vec<&str> = blocks.iter().map(|b| b["type"].as_str().unwrap()).collect();
        assert_eq!(
            types,
            ["heading", "paragraph", "heading", "taskList", "orderedList", "blockquote", "codeBlock", "horizontalRule", "paragraph"]
        );
        assert_eq!(blocks[3]["content"][0]["attrs"]["checked"], true);
        assert_eq!(blocks[3]["content"][1]["content"][1]["type"], "taskList", "lista anidada");
        assert_eq!(blocks[6]["attrs"]["language"], "rust");
    }

    #[test]
    fn menciones_y_texto() {
        let doc = from_markdown(SAMPLE);
        assert_eq!(mentions(&doc), vec![12]);
        let text = plain_text(&doc);
        assert!(text.contains("Plan del lanzamiento"));
        assert!(text.contains("@Preparar propuesta"));
        assert!(!text.contains("**"));
    }

    #[test]
    fn json_del_editor() {
        // Así guarda TipTap: id de mención como texto, marcas combinadas, saltos de línea.
        let doc = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [
                { "type": "text", "text": "Hola " },
                { "type": "text", "text": "mundo", "marks": [{ "type": "bold" }, { "type": "italic" }] },
                { "type": "hardBreak" },
                { "type": "mention", "attrs": { "id": "7", "label": "Revisar" } }
            ] },
            { "type": "bulletList", "content": [{ "type": "listItem", "content": [{ "type": "paragraph" }] }] }
        ] });
        assert_eq!(to_markdown(&doc), "Hola ***mundo***\n[@Revisar](elyptia://task/7)\n\n-");
        // Espacios en el borde de una marca: fuera de los delimitadores
        let spaced = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
            { "type": "text", "text": "Y B añade" },
            { "type": "text", "text": " est", "marks": [{ "type": "bold" }] },
            { "type": "text", "text": "o y " },
            { "type": "text", "text": "fin ", "marks": [{ "type": "italic" }, { "type": "strike" }] },
        ] }] });
        let md = to_markdown(&spaced);
        assert_eq!(md, "Y B añade **est**o y ~~*fin*~~");
        assert_eq!(to_markdown(&from_markdown(&md)), md);
        assert_eq!(mentions(&doc), vec![7]);
        // Las menciones con el esquema del nombre anterior (orbita://) siguen siendo menciones.
        assert_eq!(to_markdown(&from_markdown("[@Revisar](orbita://task/7)")), "[@Revisar](elyptia://task/7)");
    }

    #[test]
    fn casos_raros() {
        assert_eq!(to_markdown(&from_markdown("")), "");
        assert_eq!(to_markdown(&from_markdown("nombre_de_archivo y 2 * 3")), "nombre_de_archivo y 2 * 3");
        let appended = append_markdown(&from_markdown("Uno"), "Dos");
        assert_eq!(to_markdown(&appended), "Uno\n\nDos");
        assert!(!is_doc(&json!({ "type": "paragraph" })));
    }
}
