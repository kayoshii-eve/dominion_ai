import numpy as np

import dominion as dm
from dominion import layout


def test_the_fields_tile_the_row():
    at = 0
    for f in layout.FIELDS.values():
        assert f.offset == at, f.name
        assert int(np.prod(f.shape, dtype=np.int64)) == f.length
        at += f.length
    assert at == dm.OBS_LEN
    assert layout.FIELDS["known"].shape == (len(layout.ZONES), dm.KINDS)
    assert layout.FIELDS["deck_position"].shape == (2, dm.DECK)
    assert layout.FIELDS["legal"].shape == (dm.LEGAL_MAX,)


def test_get_reads_one_row_or_many():
    batch = dm.VecEnv(3, 1).reset()
    assert layout.get(batch.obs, "known").shape == (3, len(layout.ZONES), dm.KINDS)
    assert layout.get(batch.obs[0], "vp").shape == (2,)
    assert layout.get(batch.obs, "viewer").shape == (3,)
    assert (layout.get(batch.obs, "version") == dm.ENCODING_VERSION).all()

