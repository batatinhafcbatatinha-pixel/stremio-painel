"""Uma árvore de processos do Windows por tarefa, encerrada ao fechar o painel."""
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import subprocess
import sys


class BasicLimits(c.Structure):
    _fields_ = [("process_time", c.c_longlong), ("job_time", c.c_longlong),
                ("flags", w.DWORD), ("min_ws", c.c_size_t), ("max_ws", c.c_size_t),
                ("active", w.DWORD), ("affinity", c.c_size_t),
                ("priority", w.DWORD), ("scheduling", w.DWORD)]


class ExtendedLimits(c.Structure):
    _fields_ = [("basic", BasicLimits), ("io", c.c_ulonglong * 6),
                ("memory_limits", c.c_size_t * 4)]


win = c.WinDLL("kernel32", use_last_error=True)


def api(name, result, *params):
    fn = getattr(win, name)
    fn.restype, fn.argtypes = result, params
    def checked(*args):
        value = fn(*args)
        if not value:
            raise c.WinError(c.get_last_error())
        return value
    return checked


create = api("CreateJobObjectW", w.HANDLE, w.LPVOID, w.LPCWSTR)
configure = api("SetInformationJobObject", w.BOOL, w.HANDLE, c.c_int, w.LPVOID, w.DWORD)
assign = api("AssignProcessToJobObject", w.BOOL, w.HANDLE, w.HANDLE)
close = api("CloseHandle", w.BOOL, w.HANDLE)


class Task:
    def __init__(self, request):
        self.handle = create(None, None)
        self.process = None
        self.stopping = False
        try:
            limits = ExtendedLimits()
            limits.basic.flags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            configure(self.handle, 9, c.byref(limits), c.sizeof(limits))
            python = Path(sys.executable).with_name("python.exe")
            self.process = subprocess.Popen(
                [python, "-u", Path(__file__).with_name("tasks.py")],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                env={**os.environ, "PYTHONIOENCODING": "utf-8"},
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            assign(self.handle, int(self.process._handle))
            self.process.stdin.write(json.dumps(request).encode() + b"\n")
            self.process.stdin.close()
        except BaseException:
            if self.process:
                self.process.kill()
                self.process.wait()
            self.release()
            raise

    def release(self):
        if self.handle:
            close(self.handle)
            self.handle = None

    def stop(self):
        self.stopping = True
        self.release()
