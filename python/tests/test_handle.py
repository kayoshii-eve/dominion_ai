"""The single-game handle for search (design rule 9)."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform

KINGDOM = ["Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch", "Bureaucrat"]


def arrays(g: dm.Game, viewer: int) -> bytes:
    obs, mask = g.observe(viewer)
    return obs.tobytes() + mask.tobytes()


def advance(g: dm.Game, policy, decisions: int) -> None:
    for _ in range(decisions):
        if g.over:
            return
        g.step(int(policy(None, g.legal_mask()[None])[0]))


def test_a_handle_replays_from_its_kingdom_and_seed():
    a, b = dm.Game(KINGDOM, 5), dm.Game(KINGDOM, 5)
    advance(a, Uniform(1), 200)
    advance(b, Uniform(1), 200)
    assert a.debug_true_state() == b.debug_true_state()
    assert arrays(a, 0) == arrays(b, 0)


def test_a_clone_steps_without_moving_the_original():
    g = dm.Game(KINGDOM, 6)
    advance(g, Uniform(2), 60)
    before = (g.debug_true_state(), arrays(g, 0), arrays(g, 1), g.decision)
    c = g.clone(99)
    assert c.debug_true_state() == before[0]
    advance(c, Uniform(3), 50)
    assert c.debug_true_state() != before[0]
    assert (g.debug_true_state(), arrays(g, 0), arrays(g, 1), g.decision) == before


def test_a_copy_draws_from_its_own_seed_not_from_the_original_s_future():
    g = dm.Game(KINGDOM, 6)
    advance(g, Uniform(2), 20)
    a, b, again = g.clone(1), g.clone(2), g.clone(1)
    for h in (a, b, again):
        advance(h, Uniform(3), 120)
    assert a.debug_true_state() == again.debug_true_state()
    assert a.debug_true_state() != b.debug_true_state(), "two seeds deal two futures"
    env = dm.VecEnv(2, 4)
    env.reset()
    x, y = env.debug_true_game(0, 1), env.debug_true_game(0, 2)
    advance(x, Uniform(3), 120)
    advance(y, Uniform(3), 120)
    assert x.debug_true_state() != y.debug_true_state()


def test_only_the_deciding_player_s_observation_lists_legal_choices():
    g = dm.Game(KINGDOM, 7)
    for _ in range(100):
        actor = g.decision[0]
        _, own = g.observe(actor)
        other_obs, other = g.observe(1 - actor)
        assert own.any() and (own == g.legal_mask()).all()
        assert not other.any()
        assert layout.get(other_obs, "listed") == 0 and (layout.get(other_obs, "legal") == -1).all()
        advance(g, Uniform(8), 1)


def test_a_copy_of_a_batch_game_observes_as_its_row():
    env = dm.VecEnv(8, 11)
    batch = env.reset()
    for _ in range(30):
        batch = env.step(Uniform(4)(batch.obs, batch.mask))
    for i in range(8):
        g = env.debug_true_game(i, seed=i)
        obs, mask = g.observe(int(batch.seat[i]))
        assert (obs == batch.obs[i]).all() and (mask == batch.mask[i]).all()
        assert (g.legal_mask() == batch.mask[i]).all()
        assert g.decision[0] == batch.seat[i]


def test_samples_observe_back_to_the_source_and_step_on_every_legal_action():
    rng = np.random.default_rng(12)
    cards = dm.kingdom_cards()
    samples = steps = differ = 0
    position = 0
    while samples < 10_000:
        kingdom = [str(c) for c in rng.choice(cards, 10, replace=False)]
        g = dm.Game(kingdom, int(rng.integers(2**63)), auto_single=bool(position % 2))
        advance(g, Uniform(position), int(rng.integers(0, 200)))
        position += 1
        if g.over:
            continue
        for viewer in (0, 1):
            source, other = arrays(g, viewer), arrays(g, 1 - viewer)
            for _ in range(5):
                s = g.determinize(viewer, int(rng.integers(2**63)))
                samples += 1
                assert arrays(s, viewer) == source, f"position {position} viewer {viewer}"
                differ += arrays(s, 1 - viewer) != other
                for a in np.flatnonzero(s.legal_mask()):
                    s.clone(int(a)).step(int(a))
                    steps += 1
    print(f"samples={samples} positions={position} steps_from_samples={steps} differ_from_truth={differ}")
    assert differ > samples // 2, "most samples deal the other player's cards differently"


def test_play_all_is_mode_zero_of_the_treasure_decision():
    treasures = [dm.card_number(c) for c in ("Copper", "Silver", "Gold")]
    g = dm.Game(KINGDOM, 8)
    while g.decision[2:4] != (0, layout.PHASES.index("treasure")):
        advance(g, Uniform(5), 1)
    viewer = g.decision[0]
    assert g.legal_mask()[PLAY_ALL]
    g.step(PLAY_ALL)
    obs, _ = g.observe(viewer)
    k = layout.get(obs, "kinds")
    cards = layout.get(obs, "card")[:k].tolist()
    hand = layout.get(obs, "known")[layout.ZONES.index(f"hand{viewer}")]
    in_play = layout.get(obs, "known")[layout.ZONES.index(f"in_play{viewer}")]
    assert all(hand[cards.index(t)] == 0 for t in treasures)
    assert sum(in_play[cards.index(t)] for t in treasures) > 0


def test_a_sample_of_a_row_observes_as_the_row_steps_on_its_legal_actions_and_rarely_is_the_truth():
    env = dm.VecEnv(16, 21)
    batch = env.reset()
    policy = Uniform(9)
    samples = steps = equal_to_truth = 0
    for call in range(120):
        if call % 4 == 0:
            for i in range(16):
                actor = int(batch.seat[i])
                s = env.sample_game(i, 1000 * call + i)
                truth = env.debug_true_game(i, 0)
                samples += 1
                obs, mask = s.observe(actor)
                assert obs.tobytes() == batch.obs[i].tobytes() and mask.tobytes() == batch.mask[i].tobytes()
                assert (s.legal_mask() == batch.mask[i]).all() and s.decision == truth.decision
                equal_to_truth += arrays(s, 1 - actor) == arrays(truth, 1 - actor)
                for a in np.flatnonzero(s.legal_mask()):
                    s.clone(int(a)).step(int(a))
                    steps += 1
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
    print(f"sample_game samples={samples} steps_from_samples={steps} other_view_equal_to_truth={equal_to_truth}")
    assert equal_to_truth < samples // 4, "a sample is the truth only by chance"


def test_a_search_steps_a_non_actor_sample_by_the_sample_s_own_mask():
    g = dm.Game(KINGDOM, 31)
    advance(g, Uniform(4), 40)
    viewer = 1 - g.decision[0]
    for seed in range(50):
        s = g.determinize(viewer, seed)
        for a in np.flatnonzero(s.legal_mask()):
            s.clone(int(a)).step(int(a))


def test_a_sample_s_chance_stream_continues_after_the_deal():
    """``sample_game(i, seed)`` deals the hidden cards from ``Rng(seed)`` and goes on drawing from
    the same stream. ``clone(seed)`` starts the stream again from ``seed``. So the sample and its
    clone agree where nothing is drawn and part ways at the first draw after the deal, which
    would not happen if the sample's source restarted. ``determinize`` is the same."""
    env = dm.VecEnv(8, 21)
    batch = env.reset()
    policy = Uniform(9)
    compared = parted = 0
    for call in range(60):
        if call % 3 == 0:
            for i in range(8):
                actor = int(batch.seat[i])
                for sample in (env.sample_game(i, 7000 + i), env.debug_true_game(i, 0).determinize(actor, 7000 + i)):
                    again = env.sample_game(i, 7000 + i)
                    restarted = sample.clone(7000 + i)
                    assert sample.debug_true_state() == restarted.debug_true_state() == again.debug_true_state()
                    advance(sample, Uniform(1), 80)
                    advance(restarted, Uniform(1), 80)
                    advance(again, Uniform(1), 80)
                    assert sample.debug_true_state() == again.debug_true_state(), "one seed, one future"
                    compared += 1
                    parted += sample.debug_true_state() != restarted.debug_true_state()
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
    print(f"sample stream: compared={compared} parted_from_a_restart={parted}")
    assert parted > compared * 0.9, "the sample's stream is not the restarted one"
