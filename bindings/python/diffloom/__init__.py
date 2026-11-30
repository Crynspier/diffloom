"""Python binding for the Diffloom diff, match, and patch engine."""

from __future__ import annotations

import json
from dataclasses import dataclass
from typing import Optional

from ._native import DiffloomError, NativeLib

DIFF_DELETE = -1
DIFF_EQUAL = 0
DIFF_INSERT = 1

_DEFAULT_LIB: Optional[NativeLib] = None


def _lib() -> NativeLib:
    global _DEFAULT_LIB
    if _DEFAULT_LIB is None:
        _DEFAULT_LIB = NativeLib()
    return _DEFAULT_LIB


@dataclass(frozen=True)
class ApplyResult:
    text: str
    applied: list[bool]


def abi_version() -> int:
    return _lib().abi_version()


def diff(old: str, new: str) -> list[tuple[int, str]]:
    """Compute DMP-compatible `(op, text)` diff tuples (`-1`, `0`, `1`)."""
    items = json.loads(_lib().diff_json(old, new))
    return [(int(item["op"]), str(item["text"])) for item in items]


def match_main(text: str, pattern: str, location: int = 0) -> int:
    """Find best approximate match index, or `-1` if no match exists."""
    return int(_lib().match_str(text, pattern, location))


def patch_make(old: str, new: str) -> str:
    """Create a DMP-format patch string transforming `old` into `new`."""
    return _lib().patch_make(old, new)


def patch_apply(patch_text: str, input_text: str) -> ApplyResult:
    """Parse and apply a DMP-format patch string to `input_text`."""
    data = json.loads(_lib().patch_apply_json(patch_text, input_text))
    return ApplyResult(text=str(data["text"]), applied=[bool(x) for x in data["applied"]])


def patch_inspect(patch_text: str) -> str:
    """Validate a DMP patch string and return its summary."""
    return _lib().patch_inspect(patch_text)


__all__ = [
    "ApplyResult",
    "DIFF_DELETE",
    "DIFF_EQUAL",
    "DIFF_INSERT",
    "DiffloomError",
    "abi_version",
    "diff",
    "match_main",
    "patch_apply",
    "patch_inspect",
    "patch_make",
]
