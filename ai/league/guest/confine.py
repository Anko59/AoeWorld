"""python3 confine.py <program> [arguments]: runs an AI's program on a guest's computer, where it may read itself and the
system's libraries and nothing else, and write nothing. Other people wrote it, and his folder is in the same container.

It is the kernel's Landlock, which needs no rights. Where the kernel has none, nothing is run."""

import ctypes
import os
import platform
import sys

CREATE, ADD, RESTRICT, NO_NEW_PRIVILEGES = 444, 445, 446, 38
OLDEST = 3  # before that, cutting a file short is not covered
EXECUTE, READ, READ_DIRECTORY = 1 << 0, 1 << 2, 1 << 3
# Everything that the kernel's version knows of: files, then TCP, then sockets and signals to programs outside.
FILES, NETWORK, SCOPE = {3: 0x7FFF, 4: 0x7FFF}, 0b11, 0b11
# Landlock leaves metadata changes open. Audit architecture, socket and io_uring_setup,
# then mode, owner, timestamps, set/remove extended attributes (including *at).
DENIED = {
    "x86_64": (0xC000003E, 41, 425, 90, 91, 268, 452, 92, 93, 94, 260, 132, 235, 261, 280,
               188, 189, 190, 197, 198, 199, 463, 466),
    "aarch64": (0xC00000B7, 198, 425, 52, 53, 452, 54, 55, 88, 5, 6, 7, 14, 15, 16, 463, 466),
}
MISSING = "this computer's containers cannot confine the programs of other people: their Linux has no Landlock (6.2 or newer)"


def confine(program, may=EXECUTE | READ):
    """Leaves this process the system's libraries and `program`, a file or with `may` a folder."""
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
    for path, may in {"/usr": EXECUTE | READ | READ_DIRECTORY, program: may}.items():
        # The kernel's struct is packed: the rights, then the open file.
        what = os.open(path, os.O_PATH | os.O_CLOEXEC)
        rule = ctypes.create_string_buffer(may.to_bytes(8, sys.byteorder) + what.to_bytes(4, sys.byteorder), 12)
        call(ADD, ctypes.c_int(inside), ctypes.c_int(1), rule, ctypes.c_uint(0))
    if kernel.prctl(NO_NEW_PRIVILEGES, ctypes.c_ulong(1), ctypes.c_ulong(0), ctypes.c_ulong(0), ctypes.c_ulong(0)):
        raise OSError(ctypes.get_errno(), "no new privileges")
    call(RESTRICT, ctypes.c_int(inside), ctypes.c_uint(0))


def restrict_draw():
    """No metadata changes or sockets. Landlock holds back TCP alone: this also holds back UDP and the sockets
    by which programs of this computer talk, its password store among them."""
    if platform.machine() not in DENIED:
        raise SystemExit("no filter of sockets for this machine")
    arch, *calls = DENIED[platform.machine()]

    class Line(ctypes.Structure):
        _fields_ = [("code", ctypes.c_uint16), ("yes", ctypes.c_uint8), ("no", ctypes.c_uint8), ("k", ctypes.c_uint32)]

    class Program(ctypes.Structure):
        _fields_ = [("length", ctypes.c_uint16), ("lines", ctypes.POINTER(Line))]

    load, equal, at_least, say = 0x20, 0x15, 0x35, 0x06
    allow, refuse, kill = 0x7FFF0000, 0x50000 | 1, 0x80000000  # refused with "operation not permitted"
    lines = [(load, 0, 0, 4), (equal, 1, 0, arch), (say, 0, 0, kill), (load, 0, 0, 0),
             (at_least, 0, 1, 0x40000000), (say, 0, 0, refuse)]  # the other numbering of x86_64
    for number in calls:
        lines += [(equal, 0, 1, number), (say, 0, 0, refuse)]
    lines.append((say, 0, 0, allow))
    filtered = Program(len(lines), (Line * len(lines))(*[Line(*line) for line in lines]))
    kernel = ctypes.CDLL(None, use_errno=True)
    zero = ctypes.c_ulong(0)
    if (kernel.prctl(NO_NEW_PRIVILEGES, ctypes.c_ulong(1), zero, zero, zero)
            or kernel.prctl(22, ctypes.c_ulong(2), ctypes.byref(filtered), zero, zero)):
        raise OSError(ctypes.get_errno(), "no filter of sockets")


if __name__ == "__main__":
    confine(sys.argv[1])
    os.execv(sys.argv[1], sys.argv[1:])
