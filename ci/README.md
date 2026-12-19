# ci

`ci/run.sh` is the only entry point. GitHub Actions and local runs both call it from the repository root.

- It runs every `ci/checks/*.sh` in sorted name order, prints a header per check, keeps going after a failure, and exits non-zero if any check failed. With no checks it exits zero.
- Name a check `NN-name.sh`. `0x` is repository-wide, `1x` is data, `2x` is the language prototypes, `3x` is the engine, `4x` is the Python package. Set the executable bit (`chmod +x`), or the runner counts the file as a failed check and says so.
- A check exits non-zero on failure and prints why. It may assume `uv`, `python3`, `cargo`, and `rustc` on PATH, and it runs from the repository root.
- Add a check by adding a new file. Do not edit `ci/run.sh` or `.github/workflows/ci.yml` for it.
- Run all checks with `bash ci/run.sh`, or one with `bash ci/checks/<name>.sh`.
- With `--part NAME`, `ci/run.sh` runs only the checks that name that part in a `# ci-part: NAME` line (the workflow runs one job per part); the CI section of [docs/dev-process/README.md](../docs/dev-process/README.md) says how the parts work and what must pass before a merge.
