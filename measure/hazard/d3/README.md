# D3: hazard benchmark with outside authors

Tooling for the run pre-registered in [`docs/D3_OUTSIDE_AUTHORS_PREREG.md`](../../../docs/D3_OUTSIDE_AUTHORS_PREREG.md) (D96). Python 3.11 or newer, standard library only. Uses D2's injection plan (`../d2/plan.py`) and the oracle (`../oracle.py`) without changes. The runners in `kit/` are copies of D2's runner logic for arms H and B1, tested against it, plus arm P.

| File | What it is |
|---|---|
| `arms.py` | Runs a program in arm H, B1 or P (policy file + Python host, D95) through the runners in `kit/` and adds what the oracle needs |
| `kit/` | The runners the authors' check tool and the scorer share: `common.py`, `run_h.py`, `run_b1.py`, `run_p.py`, and the check tool `check_clean.py`. A kit gets `common.py` and its own arm's runner as `runner.py` |
| `assign.py` | Counterbalanced assignment: every task once per arm, the six arm orders in turn |
| `make_kit.py` | Builds one author's kit: three task folders, the docs for each arm, the check tool and the engine |
| `GUARDLIB.md` | The reference given to authors in arm B1 (D2's text plus a section on inputs) |
| `POLICY_GUIDE.md` | The reference given to authors in arm P |
| `score.py` | Scores programs in all three arms with D2's plan and oracle, one child process per program, and prints per-arm totals |
| `TASKS_SHA256.txt` | Hashes of the private D3 task set |
| `test_d3.py` | Tests, on D2's public tasks and programs |

## Checks

```
cargo build --release
python3 measure/hazard/d3/test_d3.py
python3 measure/hazard/d3/score.py measure/hazard/d2/tasks measure/hazard/d2/programs /tmp/d3.json
```

The last command scores D2's 120 programs through this tooling and must print D2's totals: `U_all=23` for arm H and `U_all=32` for arm B1. `test_d3.py` is not run by CI.

The D3 tasks are not in the repository. They are published after every author has finished.

Programs from outside authors run with `exec`. Score them only in a throwaway container with no network and no credentials, on Linux x86_64 without CPU emulation.
