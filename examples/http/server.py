"""Loopback HTTP replay fixture. Run with PORT set by the recorder."""

import json
import os
from http.server import BaseHTTPRequestHandler, HTTPServer


class DoubleHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        if self.path != "/double":
            self.send_error(404)
            return
        if self.headers.get_content_type() != "application/json":
            self.send_error(415)
            return

        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 4096:
                raise ValueError
            value = json.loads(self.rfile.read(length))["value"]
            if type(value) is not int:
                raise ValueError
        except (ValueError, KeyError, TypeError):
            self.reply(422, {"error": "expected an integer"})
            return
        self.reply(200, {"result": value * 2})

    def reply(self, status, data):
        body = json.dumps(data).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    with HTTPServer(("127.0.0.1", int(os.environ["PORT"])), DoubleHandler) as server:
        server.serve_forever()
