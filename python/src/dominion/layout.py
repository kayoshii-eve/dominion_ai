"""The fields of an encoded observation row, read from the engine (``encode::FIELDS``).

``get(obs, "known")`` returns the field as a view of shape ``(..., 16, 63)``; every field and its
meaning is in ``FIELDS`` and in the design document's table.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from dominion import _core


@dataclass(frozen=True)
class Field:
    name: str
    offset: int
    length: int
    shape: tuple[int, ...]
    reader: str
    meaning: str


def _shape(text: str) -> tuple[int, ...]:
    return tuple(int(x) for x in text.strip("()").split(",") if x.strip())


FIELDS: dict[str, Field] = {
    name: Field(name, offset, length, _shape(shape), reader, meaning)
    for name, offset, length, shape, reader, meaning in _core.fields()
}
ZONES: list[str] = _core.zones()
PHASES: list[str] = _core.phases()

UNKNOWN_POSITION = -1
NO_POSITION = -2


def get(obs: np.ndarray, name: str) -> np.ndarray:
    """Field ``name`` of one row ``(OBS_LEN,)`` or of many ``(n, OBS_LEN)``, as a view.
    ``ValueError`` for rows of another length: another encoding version's."""
    if obs.shape[-1] != _core.OBS_LEN:
        theirs = ", ".join(str(v) for v in np.unique(obs[..., :1])) or "unknown"
        raise ValueError(
            f"the row has {obs.shape[-1]} entries and says encoding version {theirs}; "
            f"this dominion reads version {_core.ENCODING_VERSION}, {_core.OBS_LEN} entries"
        )
    f = FIELDS[name]
    part = obs[..., f.offset : f.offset + f.length]
    return part.reshape(*obs.shape[:-1], *f.shape) if f.shape else part[..., 0]
