"""Bound the local API stdout log to three 2 MiB files in the operator directory."""
from logging.handlers import RotatingFileHandler
from pathlib import Path
import logging
import os
import sys

os.umask(0o077)
root = Path(sys.argv[1])
if root.stat().st_uid != os.getuid() or root.stat().st_mode & 0o077:
    raise SystemExit("Use the private collector folder")
logging.raiseExceptions = False
log = logging.getLogger("local")
log.setLevel(logging.INFO)
log.addHandler(RotatingFileHandler(root / "api.log", maxBytes=2*1024*1024, backupCount=2))
for line in sys.stdin:
    log.info("%s", line.rstrip())
