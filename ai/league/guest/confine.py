"""python3 confine.py <program> [arguments]: runs an AI's program on a guest's computer, where it may read itself and the
system's libraries and nothing else, and write nothing. Other people wrote it, and his folder is in the same container.

It is the kernel's Landlock, which needs no rights. Where the kernel has none, nothing is run."""

import ctypes
import os
import sys

CREATE, ADD, RESTRICT, NO_NEW_PRIVILEGES = 444, 445, 446, 38
OLDEST = 3  # before that, cutting a file short is not covered
EXECUTE, READ, READ_DIRECTORY = 1 << 0, 1 << 2, 1 << 3
# Everything that the kernel's version knows of: files, then TCP, then sockets and signals to programs outside.
FILES, NETWORK, SCOPE = {3: 0x7FFF, 4: 0x7FFF}, 0b11, 0b11
MISSING = "this computer's containers cannot confine the programs of other people: their Linux has no Landlock (6.2 or newer)"


def confine(program):
    kernel = ctypes.CDLL(None, use_errno=True)

    def call(number, *words):
        said = kernel.syscall(ctypes.c_long(number), *words)
        if said < 0:
            raise OSError(ctypes.get_errno(), "Landlock refused")
        return said

    try:
        version = call(CREATE, None, ctypes.c_size_t(0), ctypes.c_uint(1))
    except OSError:
        version = 0
    if version < OLDEST:
        raise SystemExit(MISSING)
    rules = (ctypes.c_uint64 * 3)(FILES.get(version, 0xFFFF), NETWORK if version >= 4 else 0, SCOPE if version >= 6 else 0)
    inside = call(CREATE, ctypes.byref(rules), ctypes.c_size_t(24 if version >= 6 else 16 if version >= 4 else 8), ctypes.c_uint(0))
    for path, may in {"/usr": EXECUTE | READ | READ_DIRECTORY, program: EXECUTE | READ}.items():
        # The kernel's struct is packed: the rights, then the open file.
        what = os.open(path, os.O_PATH | os.O_CLOEXEC)
        rule = ctypes.create_string_buffer(may.to_bytes(8, sys.byteorder) + what.to_bytes(4, sys.byteorder), 12)
        call(ADD, ctypes.c_int(inside), ctypes.c_int(1), rule, ctypes.c_uint(0))
    if kernel.prctl(NO_NEW_PRIVILEGES, ctypes.c_ulong(1), ctypes.c_ulong(0), ctypes.c_ulong(0), ctypes.c_ulong(0)):
        raise OSError(ctypes.get_errno(), "no new privileges")
    call(RESTRICT, ctypes.c_int(inside), ctypes.c_uint(0))


if __name__ == "__main__":
    confine(sys.argv[1])
    os.execv(sys.argv[1], sys.argv[1:])
