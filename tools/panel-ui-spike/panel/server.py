import http.server
import json
import os
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
LOG = sys.argv[2]


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        name = {"/": "page.html", "/video.webm": "video.webm"}.get(self.path.split("?")[0])
        if not name:
            self.send_response(404)
            self.end_headers()
            return
        with open(os.path.join(ROOT, name), "rb") as handle:
            body = handle.read()
        self.send_response(200)
        self.send_header("Content-Type", "text/html" if name.endswith("html") else "video/webm")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        with open(LOG, "a") as handle:
            for event in json.loads(body):
                handle.write(" ".join(str(item) for item in event) + "\n")
        self.send_response(204)
        self.end_headers()


http.server.ThreadingHTTPServer(("0.0.0.0", int(sys.argv[1])), Handler).serve_forever()
