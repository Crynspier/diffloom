"""Low-level ctypes loader for the compiled `diffloom_ffi` shared library."""

from __future__ import annotations

import ctypes
import os
import sys
from pathlib import Path
from typing import Optional


class DiffloomError(RuntimeError):
    """Error raised when the native Diffloom C ABI reports a failure."""


def _library_filenames() -> list[str]:
    if sys.platform == "win32":
        return ["diffloom_ffi.dll"]
    if sys.platform == "darwin":
        return ["libdiffloom_ffi.dylib"]
    return ["libdiffloom_ffi.so"]


def find_library(explicit_path: Optional[str | os.PathLike[str]] = None) -> Path:
    if explicit_path is not None:
        return Path(explicit_path)

    env_path = os.environ.get("DIFFLOOM_FFI_LIB")
    if env_path:
        return Path(env_path)

    here = Path(__file__).resolve().parent
    repo_root = here.parents[2]
    search_dirs = [
        here,
        repo_root / "target" / "release",
        repo_root / "target" / "debug",
    ]
    for directory in search_dirs:
        for name in _library_filenames():
            candidate = directory / name
            if candidate.is_file():
                return candidate

    raise FileNotFoundError(
        "diffloom_ffi shared library not found. Build with `cargo build -p diffloom-ffi --release` "
        "or set DIFFLOOM_FFI_LIB."
    )


class NativeLib:
    def __init__(self, path: Optional[str | os.PathLike[str]] = None) -> None:
        lib_path = find_library(path)
        self._lib = ctypes.CDLL(str(lib_path))
        self._configure()

    def _configure(self) -> None:
        c_char_p = ctypes.c_char_p
        c_void_p = ctypes.c_void_p
        c_int = ctypes.c_int
        c_uint64 = ctypes.c_uint64

        self._lib.diffloom_abi_version.argtypes = []
        self._lib.diffloom_abi_version.restype = c_int

        self._lib.diffloom_last_error.argtypes = []
        self._lib.diffloom_last_error.restype = c_char_p

        self._lib.diffloom_free_string.argtypes = [c_void_p]
        self._lib.diffloom_free_string.restype = None

        for fn_name in (
            "diffloom_diff_json",
            "diffloom_patch_make",
            "diffloom_patch_apply_json",
        ):
            fn = getattr(self._lib, fn_name)
            fn.argtypes = [c_char_p, c_char_p]
            fn.restype = c_void_p

        self._lib.diffloom_match.argtypes = [c_char_p, c_char_p, c_uint64]
        self._lib.diffloom_match.restype = c_void_p

        self._lib.diffloom_inspect.argtypes = [c_char_p]
        self._lib.diffloom_inspect.restype = c_void_p

    def last_error(self) -> str:
        raw = self._lib.diffloom_last_error()
        return raw.decode("utf-8", errors="replace") if raw else "unknown diffloom error"

    def take_owned_string(self, ptr: Optional[int]) -> str:
        if not ptr:
            raise DiffloomError(self.last_error())
        try:
            raw = ctypes.cast(ptr, ctypes.c_char_p).value
            return raw.decode("utf-8") if raw is not None else ""
        finally:
            self._lib.diffloom_free_string(ptr)

    def abi_version(self) -> int:
        return int(self._lib.diffloom_abi_version())

    def diff_json(self, old: str, new: str) -> str:
        ptr = self._lib.diffloom_diff_json(old.encode("utf-8"), new.encode("utf-8"))
        return self.take_owned_string(ptr)

    def match_str(self, text: str, pattern: str, location: int) -> str:
        ptr = self._lib.diffloom_match(
            text.encode("utf-8"), pattern.encode("utf-8"), max(0, int(location))
        )
        return self.take_owned_string(ptr)

    def patch_make(self, old: str, new: str) -> str:
        ptr = self._lib.diffloom_patch_make(old.encode("utf-8"), new.encode("utf-8"))
        return self.take_owned_string(ptr)

    def patch_apply_json(self, patch_text: str, input_text: str) -> str:
        ptr = self._lib.diffloom_patch_apply_json(
            patch_text.encode("utf-8"), input_text.encode("utf-8")
        )
        return self.take_owned_string(ptr)

    def patch_inspect(self, patch_text: str) -> str:
        ptr = self._lib.diffloom_inspect(patch_text.encode("utf-8"))
        return self.take_owned_string(ptr)
