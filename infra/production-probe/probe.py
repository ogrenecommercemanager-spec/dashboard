import hashlib
import os
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


SECRET_PATH = Path("/var/run/oem-probe/check")
EXPECTED_DIGEST = "f69260eb2db6c411dc466864d1542b50d4bb9777dce3304c9ae463d140db9c4d"


def is_ready():
    try:
        return hashlib.sha256(SECRET_PATH.read_bytes()).hexdigest() == EXPECTED_DIGEST
    except OSError:
        return False


class ProbeHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        status = HTTPStatus.NOT_FOUND
        if self.path == "/readyz":
            status = HTTPStatus.OK if is_ready() else HTTPStatus.SERVICE_UNAVAILABLE
        self.send_response(status)
        self.send_header("Content-Length", "0")
        self.end_headers()


if __name__ == "__main__":
    with ThreadingHTTPServer(("0.0.0.0", int(os.environ.get("PORT", "8080"))), ProbeHandler) as server:
        server.serve_forever()
