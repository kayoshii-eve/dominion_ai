# dominion_ai

An unofficial research project to build an AI that plays Dominion at the level of top human players. The first step is a headless rules engine built for self-play and search: it pauses at every decision, clones whole game states, and exposes per-player observations.

Status: M0 (setup) is done. M1 (base set and probe cards) is in progress. The plan and decisions are written in Japanese in [docs/brief.md](docs/brief.md) and [docs/adr/](docs/adr/).

## Repository layout

- `docs/`: the brief, decisions (`docs/adr/`), research, development process (`docs/dev-process/`), and rules rewritten in our own words (`docs/rules/`).
- `data/cards/`: machine-readable card specifications.
- `tools/`: developer tools.
- `prototypes/`: throwaway language prototypes for measuring.
- `ci/`: the CI entry point and its checks. See [ci/README.md](ci/README.md).
- `sources/`: external material, local only and never committed ([ADR 0007](docs/adr/0007-external-sources-stay-local.md)).

## Disclaimer

This is an unofficial, non-commercial research project. It is not affiliated with, endorsed by, or sponsored by Rio Grande Games, Donald X. Vaccarino, or Shuffle iT. Dominion is a trademark of its respective owner. This repository does not contain card text or card images, and it does not include a client for humans to play the game.

## License

The code in this repository is released under the [MIT License](LICENSE).
