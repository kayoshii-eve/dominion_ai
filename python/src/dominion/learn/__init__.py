"""The stage-1 learner (docs/design/stage1-learner.md): ``features`` turns engine rows into
arrays, ``net`` is the policy and value network over them.

Needs PyTorch, which is in the dependency group ``learn``; the rest of ``dominion`` needs NumPy
only and never imports this package.
"""

try:
    import torch  # noqa: F401
except ModuleNotFoundError as error:
    if error.name != "torch":
        raise
    raise ImportError(
        "dominion.learn needs PyTorch, which is in the dependency group learn: "
        "run `uv sync --locked --group learn` in python/"
    ) from None
