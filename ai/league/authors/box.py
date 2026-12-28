"""Refuse Claude jobs unless the command prefix actually isolates them."""

import shlex
import socket
import subprocess
from functools import lru_cache
from pathlib import Path
from tempfile import TemporaryDirectory

from .. import build, store

PREFIX = build.TEMPLATE / "boxed-shell.sh"
PROBE = """
import errno, os, pathlib, re, socket, sys
if any(re.search('token|key|secret', k, re.I) for k in os.environ):
    sys.exit(1)
pathlib.Path('inside').write_text('ok')
try:
    pathlib.Path(sys.argv[1]).write_text('outside')
except PermissionError:
    pass
except OSError as error:
    if error.errno != errno.EROFS:
        raise
else:
    sys.exit(2)
with socket.socket() as test:
    test.settimeout(2)
    if test.connect_ex(('127.0.0.1', int(sys.argv[2]))) == 0:
        sys.exit(3)
"""


@lru_cache(maxsize=1)
def available():
    try:
        with TemporaryDirectory(dir=store.WORK) as job, socket.socket() as listener:
            outside = Path(job).with_suffix(".probe")
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            command = shlex.join(["/usr/bin/python3", "-I", "-c", PROBE, str(outside), str(listener.getsockname()[1])])
            try:
                result = subprocess.run([PREFIX, command], cwd=job, timeout=10,
                                        env={"HOME": str(Path.home()), "LEAGUE_JOB": job, "TEST_TOKEN": "dummy"})
                return result.returncode == 0 and (Path(job) / "inside").read_text() == "ok" and not outside.exists()
            finally:
                outside.unlink(missing_ok=True)
    except (OSError, subprocess.TimeoutExpired):
        return False
