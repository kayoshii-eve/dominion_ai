import numpy as np
import numpy.typing as npt

ENCODING_VERSION: int
OBS_LEN: int
ACTIONS: int
STOP: int
FIRST_CARD: int
KINDS: int
DECK: int
LEGAL_MAX: int
DEFAULT_TURN_LIMIT: int
MAX_TURN_LIMIT: int
FIRST_PLACED_GAME: int

class IllegalActionError(ValueError):
    """An action the decision does not offer, or an integer outside the action space."""

class GameOverError(RuntimeError):
    """A call that needs a decision on a game that has ended, by its rules or at the turn limit."""

class NativeVecEnv:
    def __init__(
        self,
        n: int,
        seed: int,
        kingdom: list[str] | None = None,
        auto_single: bool = True,
        turn_limit: int = 1000,
        landscapes: list[str] = ...,
        mouse: str | None = None,
        traits: dict[str, str] | None = None,
        kingdoms: list[list[str]] | None = None,
        added: dict[str, str] | None = None,
        colony: bool = False,
        shelters: bool = False,
    ) -> None: ...
    @property
    def n(self) -> int: ...
    @property
    def turn_limit(self) -> int: ...
    def reset(
        self,
        obs: npt.NDArray[np.int16],
        mask: npt.NDArray[np.bool_],
        seat: npt.NDArray[np.uint8],
        seat_a: npt.NDArray[np.uint8],
        game: npt.NDArray[np.uint64],
        done: npt.NDArray[np.bool_],
        score: npt.NDArray[np.int16],
        outcome: npt.NDArray[np.int8],
        ended_game: npt.NDArray[np.uint64],
        ended_seat_a: npt.NDArray[np.uint8],
        ended_limit: npt.NDArray[np.bool_],
        ended_card: npt.NDArray[np.int16],
        ended_supply: npt.NDArray[np.int16],
        ended_trash: npt.NDArray[np.int16],
    ) -> None: ...
    def step(
        self,
        actions: npt.NDArray[np.uint16],
        obs: npt.NDArray[np.int16],
        mask: npt.NDArray[np.bool_],
        seat: npt.NDArray[np.uint8],
        seat_a: npt.NDArray[np.uint8],
        game: npt.NDArray[np.uint64],
        done: npt.NDArray[np.bool_],
        score: npt.NDArray[np.int16],
        outcome: npt.NDArray[np.int8],
        ended_game: npt.NDArray[np.uint64],
        ended_seat_a: npt.NDArray[np.uint8],
        ended_limit: npt.NDArray[np.bool_],
        ended_card: npt.NDArray[np.int16],
        ended_supply: npt.NDArray[np.int16],
        ended_trash: npt.NDArray[np.int16],
    ) -> None: ...
    def place(
        self,
        rows: npt.NDArray[np.uint64],
        games: list[Game],
        seeds: npt.NDArray[np.uint64],
        obs: npt.NDArray[np.int16],
        mask: npt.NDArray[np.bool_],
        seat: npt.NDArray[np.uint8],
        seat_a: npt.NDArray[np.uint8],
        game: npt.NDArray[np.uint64],
        done: npt.NDArray[np.bool_],
        score: npt.NDArray[np.int16],
        outcome: npt.NDArray[np.int8],
        ended_game: npt.NDArray[np.uint64],
        ended_seat_a: npt.NDArray[np.uint8],
        ended_limit: npt.NDArray[np.bool_],
        ended_card: npt.NDArray[np.int16],
        ended_supply: npt.NDArray[np.int16],
        ended_trash: npt.NDArray[np.int16],
    ) -> None:
        """Puts a deal of each game's position into its row; dominion.VecEnv.place says how."""
    def sample_game(self, i: int, seed: int) -> Game:
        """A game dealt from what row i's deciding player knows: where a search starts."""
    def debug_true_game(self, i: int, seed: int) -> Game:
        """Row i's true state, hidden cards and all. Never a policy's or a search's input."""
    def debug_true_state(self, i: int) -> str: ...
    def timing(self) -> tuple[int, int, int, int, int, int]: ...

class Game:
    """One game. Built from a kingdom and seed, or by VecEnv.debug_true_game, it holds the true
    state: the referee's object, which gives each agent only observe() of its own seat. Built by
    VecEnv.sample_game or determinize, it holds a sample dealt from one player's view."""

    def __init__(
        self,
        kingdom: list[str],
        seed: int,
        auto_single: bool = True,
        turn_limit: int = 1000,
        landscapes: list[str] = ...,
        mouse: str | None = None,
        traits: dict[str, str] | None = None,
        added: dict[str, str] | None = None,
        colony: bool = False,
        shelters: bool = False,
    ) -> None:
        """traits maps each Trait's name to the name of the kingdom pile it is on, for example
        {"Cheap": "Village"}: an Action or Treasure pile, one Trait a pile. A Trait named there
        need not be in landscapes too; one named only in landscapes has no pile and is refused.
        added maps each card whose setup adds a pile to that pile: {"Young Witch": "Hamlet"} is the
        Bane, an eleventh pile, without which a kingdom with Young Witch is refused. colony puts
        Platinum and Colony in the Supply; with shelters each player starts with the three
        Shelters in place of the Estates.
        ValueError with the engine's message for a kingdom it refuses."""
    @staticmethod
    def later(
        kingdom: list[str],
        seed: int,
        turn: int,
        decks: tuple[list[tuple[str, int]], list[tuple[str, int]]],
        trash: list[tuple[str, int]] = ...,
        turn_limit: int = 1000,
    ) -> Game:
        """A game taken up at the start of turn ``turn``: each player owns the cards of ``decks``,
        just shuffled, ``trash`` lies in the trash and the rest is in the Supply. ValueError for
        cards the game does not have."""
    @property
    def decision(self) -> tuple[int, int, int, int, int] | None:
        """(actor, subject, asker_kind, asker, step), or None once the game is over."""
    @property
    def over(self) -> bool: ...
    @property
    def turn_limit(self) -> int: ...
    @property
    def result(self) -> tuple[tuple[int, int], tuple[int, int], int, bool] | None:
        """((score by seat), (outcome by seat), turns, ended_limit) once the game has ended, else
        None. When ended_limit is true the game was cut off at the turn limit: score is the points
        as they stood there, outcome who led on them, and turns the turn number past the limit."""
    def observe(self, viewer: int) -> tuple[npt.NDArray[np.int16], npt.NDArray[np.bool_]]: ...
    def legal_mask(self) -> npt.NDArray[np.bool_]: ...
    def step(self, action: int) -> None:
        """Raises IllegalActionError for an action the decision does not offer or an integer
        outside 0..ACTIONS, TypeError for anything that is not an integer (a bool included),
        GameOverError once the game has ended."""
    def clone(self, seed: int) -> Game: ...
    def determinize(self, viewer: int, seed: int) -> Game:
        """A sample dealt from viewer's observation; step it by its own legal_mask()."""
    def debug_true_state(self) -> str: ...

def fields() -> list[tuple[str, int, int, str, str, str]]: ...
def zones() -> list[str]: ...
def phases() -> list[str]: ...
def card_number(name: str) -> int: ...
def card_name(number: int) -> str: ...
def kingdom_cards() -> list[str]: ...
def game_seeds(seed: int, game: int) -> tuple[int, int, int]: ...
