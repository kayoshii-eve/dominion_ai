| quantity | runs | median | min | max |
|---|---:|---:|---:|---:|
| rust/bench-games/default/decisions_per_sec | 7 | 24406597.0 | 22426619.0 | 24530060.0 |
| rust/bench-games/default/games_per_sec | 7 | 39492.9 | 36289.0 | 39692.7 |
| python/bench-games/default/decisions_per_sec | 7 | 567856.3 | 548259.2 | 586067.7 |
| python/bench-games/default/games_per_sec | 7 | 917.5 | 885.8 | 946.9 |
| rust/bench-clone/default/clone_ns_median | 7 | 299.2 | 294.6 | 317.1 |
| rust/bench-clone/default/clone_ns_p95 | 7 | 347.9 | 337.1 | 397.5 |
| python/bench-clone/gc-on/clone_ns_median | 7 | 2295.8 | 2274.6 | 2364.2 |
| python/bench-clone/gc-on/clone_ns_p95 | 7 | 4257.5 | 4235.0 | 4485.8 |
| rust/bench-clone/mimalloc/clone_ns_median | 7 | 128.3 | 127.1 | 132.5 |
| rust/bench-clone/mimalloc/clone_ns_p95 | 7 | 143.3 | 142.9 | 180.4 |
| python/bench-clone/gc-off/clone_ns_median | 7 | 1487.5 | 1484.2 | 1616.2 |
| python/bench-clone/gc-off/clone_ns_p95 | 7 | 1553.8 | 1543.8 | 1819.6 |
| rust/bench-pystep/binding/ns_per_step | 7 | 365.3 | 357.5 | 399.9 |
| rust/bench-pystep/binding/native_ns_per_step | 7 | 38.8 | 38.3 | 41.6 |
| rust/bench-pystep/binding/overhead_ns_per_step | 7 | 326.9 | 319.0 | 358.3 |
| python/bench-pystep/default/ns_per_step | 7 | 1878.0 | 1822.3 | 1933.7 |
| rust/bench-games/mimalloc/decisions_per_sec | 7 | 25158966.0 | 22871078.0 | 25593388.0 |
| rust/bench-games/mimalloc/games_per_sec | 7 | 40710.3 | 37008.2 | 41413.3 |
| python/micro/default/choose_randrange_ns | 7 | 142.7 | 141.6 | 143.5 |
| python/micro/default/choose_random_ns | 7 | 61.6 | 61.4 | 62.3 |
| python/micro/default/legal_check_in_tuple_ns | 7 | 22.7 | 22.3 | 23.5 |
| rust/call-costs/binding/clone | 7 | 317.9 | 312.3 | 335.5 |
| rust/call-costs/binding/legal_actions | 7 | 113.2 | 109.2 | 121.4 |
| rust/call-costs/binding/randrange | 7 | 135.3 | 134.1 | 137.4 |

| pair (a against b) | factor in favour of a, from medians | ranges overlap |
|---|---:|---|
| decisions per second, native loop | 42.98 | False |
| clone median ns, Rust default against Python GC on | 7.67 | False |
| clone median ns, Rust default against Python GC off | 4.97 | False |
| ns per step driven from Python, Rust binding against pure Python | 5.14 | False |
| clone median ns, Rust mimalloc against Rust default | 2.33 | False |
