# API de ClickUp de mentira para el e2e (solo lo necesario). Uso: python3 fake_clickup.py <puerto>
import json, sys, time
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import urlparse, parse_qs

def ms(days):
    return str(int((time.time() + days * 86400) * 1000))

TASKS_L1 = [
    {"id": "t1", "name": "Rediseñar portada", "status": {"status": "in progress", "type": "custom"}, "priority": {"id": "2"},
     "due_date": ms(5), "tags": [{"name": "web"}], "assignees": [{"id": 9}], "creator": {"id": 9}, "parent": None,
     "custom_fields": [{"id": "cf1", "name": "Cliente", "type": "drop_down", "value": 0,
                        "type_config": {"options": [{"id": "o1", "name": "Acme", "orderindex": 0}]}}]},
    {"id": "t2", "name": "Elegir tipografía", "status": {"status": "complete", "type": "closed"}, "parent": "t1",
     "date_done": ms(-1), "tags": [], "assignees": [], "creator": {"id": 5, "username": "marta"}},
]
ROUTES = {
    "/api/v2/user": {"user": {"id": 9, "username": "wil", "email": "wil@example.org"}},
    "/api/v2/team": {"teams": [{"id": "t1", "name": "Mi workspace", "members": []}]},
    "/api/v2/team/t1/space": {"spaces": [{"id": "s1", "name": "Marketing", "color": "#ff7800", "statuses": [
        {"status": "to do", "type": "open", "orderindex": 0, "color": "#d3d3d3"},
        {"status": "in progress", "type": "custom", "orderindex": 1, "color": "#4194f6"},
        {"status": "complete", "type": "closed", "orderindex": 2, "color": "#6bc950"}]},
        {"id": "s2", "name": "Personal CU", "statuses": []}]},
    "/api/v2/space/s1/folder": {"folders": []},
    "/api/v2/space/s1/list": {"lists": [{"id": "l1", "name": "Web", "task_count": 2}]},
    "/api/v2/space/s2/folder": {"folders": []},
    "/api/v2/space/s2/list": {"lists": [{"id": "l9", "name": "Cosas", "task_count": 5}]},
    "/api/v2/list/l1": {"id": "l1"},
    "/api/v2/list/l1/task": {"last_page": True, "tasks": TASKS_L1},
    "/api/v3/workspaces/t1/docs": {"docs": [{"id": "d1", "name": "Guía de marca", "parent": {"id": "s1", "type": 4}}], "next_cursor": ""},
    "/api/v3/workspaces/t1/docs/d1/pages": [{"name": "Guía de marca", "content": "# Colores\n\nNaranja y gris.", "pages": []}],
}

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        u = urlparse(self.path)
        if self.headers.get("Authorization") != "pk_e2e":
            return self.send(401, {"err": "Token invalid"})
        time.sleep(0.15)  # para ver el progreso
        if u.path.startswith("/api/v2/task/"):
            body = {"comments": [{"id": "c1", "comment_text": "¡Me gusta!", "user": {"id": 5, "username": "marta"}, "date": ms(-2)}]} if "/t1/" in u.path else {"comments": []}
            return self.send(200, body)
        if u.path in ROUTES:
            return self.send(200, ROUTES[u.path])
        self.send(404, {"err": "no existe " + u.path})
    def send(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)

HTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
