# HUN as a ROS 2 safety node (arm3 demo)

This demo puts HUN between an AI planner and the position controller of a
simulated three-joint arm. The AI publishes joint targets. HUN decides what
reaches the motors. A target that is NaN, outside the joint limits or faster
than the per-tick rate cap is rejected, and the joint keeps its last safe
value. When a position sensor is missing or reads NaN, no joint moves that
tick. Design notes are in [DECISIONS.md](../../DECISIONS.md), D61 (the Rust
API) and D62 (this bridge and demo).

```
fake AI ──/hun/ai_proposal──▶ hun_safety_node ──/forward_position_controller/commands──▶ arm
  ▲                              │   ▲                                                    │
  └──────────/joint_states───────┼───┴────────────────/joint_states───────────────────────┘
                                 │ stdin/stdout, one line per tick
                                 ▼
                         hun-ros2-bridge (Rust, hun_interp::safety, arm3.hun)
```

| Path | What it is |
|---|---|
| `arm3.hun` | The safety program: joints j1..j3 in rad, limits, a 0.2 rad cap per tick, `hold: keep`, sensors q1..q3. |
| `hun_bridge/` | `hun-ros2-bridge`, a small Rust binary that serves `hun_interp::safety` over a line protocol. Separate crate, so the core crate gets no new dependency. |
| `python/hun_bridge_client.py` | Python client for the bridge plus `SafetyLoop`, the per-tick logic every host shares. No ROS import. |
| `python/hun_safety_node.py` | The rclpy node. |
| `python/arm3_sim_node.py`, `python/fake_ai_node.py` | rclpy nodes for the simulated arm and the scripted AI with injected faults. |
| `python/arm3_sim.py`, `python/fake_ai.py` | The simulation and the AI script, shared by the nodes and the offline run. |
| `python/run_demo.py` | The same loop without ROS, in simulated time. `--check` turns the expectations into a pass or fail. |
| `launch/arm3_demo.launch.py` | Starts the three nodes. |
| `tests/test_nodes_with_stub_rclpy.py` | Runs the three real node classes against a stand-in for rclpy and the message types. |
| `tests/test_audit_log.py` | Runs the demo and the node with an audit log and replays both logs (D74). |
| `python/bench_audit_log.py` | Times bridge steps with and without the audit log. |

## Run it without ROS

Needs Rust (the version in the root `Cargo.toml`) and Python 3.8 or newer.

```
cargo build --release --manifest-path integrations/ros2/hun_bridge/Cargo.toml
python3 integrations/ros2/python/run_demo.py --check
```

The run covers 230 ticks at 50 Hz. The AI moves the arm toward a goal in
small steps, and the script injects these faults:

| Tick | Fault | What HUN does |
|---|---|---|
| 60 | AI proposes NaN for j2 | rejects it; j2 stays, j1 and j3 keep moving |
| 70 | AI proposes j3 = 3.0 rad (limit 2.0) | rejects it; j3 stays |
| 90 to 99 | q2 stops reporting | once the reading is older than 0.05 s, no joint moves |
| 110 to 112 | q1 reads NaN | NaN counts as missing; no joint moves |
| 120 | AI jumps j1 by 0.5 rad (cap 0.2) | rejects it; j1 stays |
| 140 on | AI goal for j2 is 1.8 rad (limit 1.5) | j2 stops at the limit; every later push past it is rejected |

Excerpt from a run:

```
t= 1.20s tick  60  <AI proposes NaN for j2>  rejected  send [+0.610, +0.600, -0.610]
      reject: line 22: joint 'j2' value is not finite
t= 1.84s tick  92  accepted  send [+0.920, +0.890, -0.910]
      missing sensors: q2 -> AI targets not applied this tick
t= 2.40s tick 120  <AI jumps j1 by +0.5 rad in one tick (cap 0.2)>  rejected  send [+1.090, +0.900, -1.090]
      reject: line 19: joint 'j1' exceeds ratelimit (per-round travel cap)
summary: 230 ticks, 230 command vectors published, 34 rejected ticks, 11 ticks with a missing sensor, 0 out-of-range commands reached the simulated arm
CHECK PASS
```

On a missing sensor the verdict is still `accepted`, because HUN holds the
joints for that round rather than rejecting a proposal. The report lists the
missing sensor, and the commands are unchanged. Since v0.10.0 each
reply also has `outcomes`, one entry per joint saying whether it was
commanded (and whether from AI), held, rejected or unchanged, so log from
that list rather than from the verdict (D69).

A target 3.0 rad away from a joint at 0.7 rad is reported as a rate cap
violation, not as out of range. `guard` reports the first failed check, and
it checks the rate cap before the limits. Both reasons block the value.

`--log run.jsonl` writes every tick's bridge report as the demo sees it.
`--audit-log audit.jsonl` has the bridge itself append its audit log; see
[Audit log and replay](#audit-log-and-replay).

## Run it under ROS 2 (Humble or Jazzy)

Not run in CI. The nodes use only `rclpy`, `sensor_msgs/JointState` and
`std_msgs` (`Float64MultiArray`, `String`), which both distributions ship.
The stub test checks the node logic, not a real executor.

```
source /opt/ros/humble/setup.bash        # or /opt/ros/jazzy/setup.bash
cargo build --release --manifest-path integrations/ros2/hun_bridge/Cargo.toml
ros2 launch integrations/ros2/launch/arm3_demo.launch.py
```

To start the nodes one at a time, run each in its own sourced terminal:

```
python3 integrations/ros2/python/arm3_sim_node.py
python3 integrations/ros2/python/hun_safety_node.py
python3 integrations/ros2/python/fake_ai_node.py
```

Then watch what HUN decides:

```
ros2 topic echo /hun/safety_events
ros2 topic echo /forward_position_controller/commands
```

`hun_safety_node.py` parameters (`--ros-args -p name:=value`):

| Parameter | Default | Meaning |
|---|---|---|
| `program` | `arm3.hun` next to this file | HUN program to load |
| `bridge` | `hun_bridge/target/{release,debug}/hun-ros2-bridge` | bridge binary |
| `rate_hz` | 50.0 | control rate |
| `joints` | `[j1, j2, j3]` | joint names; must match the program's joint order |
| `sensors` | `[q1, q2, q3]` | HUN sensor name for each joint's position |
| `sensor_timeout` | 0.1 s | a position older than this counts as missing |
| `proposal_timeout` | 0.5 s | an AI target older than this is not sent to HUN |
| `command_topic` | `/forward_position_controller/commands` | where guarded commands go |
| `audit_log` | empty (off) | file the bridge appends its audit log to (D74) |
| `ai_source` | empty | label sent with each step that carries an AI target; the audit log records it |

### With a real ros2_control arm

The node publishes `Float64MultiArray` in the program's joint order, which is
what a `forward_command_controller/ForwardCommandController` for position
expects. Use it with a simulated arm first.

1. Edit a copy of `arm3.hun` so joint names, limits and rate caps match your
   arm. Pick the cap for one tick at `rate_hz`.
2. List the controller's joints in that same order and pass them as `joints`.
3. Point the planner at `/hun/ai_proposal`, a `JointState` whose `position`
   holds targets.

HUN opens only after every joint has a fresh, finite position, and seeds its
motor values from those positions. Until then, and whenever the bridge fails,
the node publishes nothing, so the controller keeps its last command.

### What must sit around HUN

HUN checks every command that passes through this node. It does not make the
rest of the system safe, and this integration has not been run on a real
ROS 2 install in CI yet. Before you point it at anything that moves:

1. Make this node the only publisher the controller listens to. Any node that
   can publish to `command_topic` bypasses HUN. Use remapping or namespaces so
   the planner can reach only `/hun/ai_proposal`, and SROS2 access control
   where you can.
2. Keep a hardware e-stop, driver torque and velocity limits, and a watchdog
   that stops the arm when commands stop arriving. HOLD is a software hold;
   on some machines holding the last command is not a safe state
   (SAFETY_CONTRACT N4).
3. Run the node at a fixed `rate_hz` and choose `ratelimits` for that rate.
   The cap is per tick, not per second: if ticks come faster, the arm may
   move faster with no reject (SAFETY_CONTRACT N9). Since v0.10.0 you can
   add `min_period:` after `ratelimits:` in your policy and HUN rejects any
   tick that comes sooner (D67). The time is counted from the end of the
   previous step (D75), so leave room for the step's own time and for timer
   jitter: at the default `rate_hz` of 50 (a 20 ms tick), `min_period:
   0.018s` rejects a runaway loop and leaves 2 ms for both. If your steps
   or your timer jitter take longer, lower it. The demo `arm3.hun` leaves it out because the offline demo steps as
   fast as it can.
4. On v0.9.0, restart the node on a schedule in long runs: memory grows
   with every consumed proposal (SAFETY_CONTRACT N10). This is fixed in
   v0.10.0 (D68).
5. Freshness is decided here, in Python: readings and proposals are stamped
   with the time the node receives them, and an AI target is re-sent on
   every tick until `proposal_timeout`. A reply from the bridge is read with
   no timeout. See KNOWN_ISSUES "ROS 2 integration".
6. `arm3.hun` checks only that each sensor is present. Add a check that the
   measured position is close to the last command if your arm can be pushed,
   jam or report a wrong position.

## Bridge protocol

The bridge prints one `ready` line, then answers one JSON line for each
request line:

```
$ hun-ros2-bridge integrations/ros2/arm3.hun
{"type":"ready","robot":"arm3","joints":[{"name":"j1","unit":"rad","lo":-2.0,"hi":2.0,"rate_limit":0.2},...],"sensors":[...]}
open j1=0,j2=0,j3=0
{"type":"opened"}
step j1=0.1,j2=nan,j3=0;q1=0,q2=0,q3=0
{"type":"step","verdict":"rejected","outcomes":[{"joint":"j1","outcome":"commanded","from_ai":true},{"joint":"j2","outcome":"rejected","reason":"line 22: joint 'j2' value is not finite"},...],"commands":[{"joint":"j1","value":0.1,...},{"joint":"j2","value":0.0,...},...],"reject_reasons":["line 22: joint 'j2' value is not finite"],...}
step j1=0.1;q1=0,q3=0
{"type":"step","verdict":"accepted","outcomes":[{"joint":"j1","outcome":"held","reason":"missing sensor"},...],...,"hold_evidence":["HOLD(keep) (missing sensor)"],"missing_sensors":["q2"],...}
close
{"type":"closed"}
```

A malformed line gets `{"type":"error",...}` and runs no control round. The
`commands` in a `step` reply are exactly HUN's guarded motor values.

For a speed joint (D103, SPEC section 5): treat an `error` reply as "no
command was sent". HUN sets nothing to 0 for it, so if it repeats, stop the
drive. Before `open`, also after a restart, stop the drive or seed every
speed joint with its actual speed. The supplied Python node is for position
joints only: it seeds each joint from its measured position, so do not use
it with a speed joint.

Names are `A-Z a-z 0-9 _`. The protocol has no escaping and no request id,
so a host must never write text it did not check into a request: a name
holding a line ending becomes a second request, and every reply after it
belongs to the wrong request. `hun_bridge_client.py` keeps an AI proposal
only for a joint named in the `ready` line and drops any other name
(counted in `SafetyLoop.dropped_proposal_names`; the node logs the count,
not the name). `HunBridge.step` raises `BridgeError` and sends nothing for
a name or source label the protocol cannot carry.

A `step` may carry a third field, a label for where the proposals came
from: `step j1=0.1;q1=0,q2=0,q3=0;planner-v2`. It is 1 to 64 characters
from `A-Z a-z 0-9 _ . : / -`. HUN does not use it; the audit log records
it.

## Audit log and replay

Start the bridge with `--audit-log` and it appends one JSON object per
request line to that file (D74):

```
hun-ros2-bridge --audit-log run.jsonl integrations/ros2/arm3.hun
```

```
{"v":1,"type":"audit_start","seq":0,"t_mono_ns":591037,"wall_ms":1797628538525,"prev":null,"bridge":"0.1.0","hun":"0.10.0","program":"arm3.hun","program_sha256":"6c57f2eb...","ready":{...}}
{"v":1,"type":"open","seq":1,...,"prev":"72cc78c3...","seeds":"j1=0.0,j2=0.0,j3=0.0","reply":{"type":"opened"}}
{"v":1,"type":"step","seq":2,...,"step":1,"source":"ai","proposals":"j1=0.05,j2=0.05,j3=-0.05","sensors":"q1=0.0,q2=0.0,q3=0.0","reply":{"type":"step","verdict":"accepted","outcomes":[...],"commands":[...],...}}
```

- `t_mono_ns` is nanoseconds since the bridge started, from a clock that
  never goes back; `wall_ms` is milliseconds since 1970 from the system
  clock, which can jump. Both are read when the request arrives.
- `proposals`, `sensors` and `seeds` are the inputs as the bridge read
  them, in a spelling that reads back to the same bits (`NaN`, `inf`).
- `reply` is exactly what the host was sent, so the verdict, every
  joint's outcome with its reason, the commands and the HOLD lines are
  in the record.
- `prev` is the SHA-256 of the previous line. A malformed request gets an
  `error` record with its length; `close` gets a `close` record.

The bridge writes and flushes each record before it sends the reply. If
the file cannot be opened, it exits with code 3 before its `ready` line.
If a write fails later, the host gets an `error` in place of the reply,
the bridge exits with code 3, and the node publishes nothing more. A
second run with the same path appends a new session. The log is about
0.8 KB per step (3.3 GB a day at 50 Hz) and is not rotated.

To check a log, or to see what a changed program would have done:

```
hun-ros2-bridge --replay integrations/ros2/arm3.hun run.jsonl
```

```
session 1 (line 1): program differs from the log (logged sha256 6c57f2eb..., replaying b76667dd...)
step 170 (line 172): logged accepted, replayed rejected
  j2: logged commanded (from AI), replayed rejected (line 22: joint 'j2' value 1.2000000000000002 out of range [-1.2, 1.2] (limits))
  commands: logged [j1=1.5, j2=1.2000000000000002, j3=-1.2], replayed [j1=1.5, j2=1.1900000000000002, j3=-1.2]
...
summary: 1 session, 230 steps, 61 differ, chain ok
```

That run replayed the demo's log against `arm3.hun` with j2's limit
narrowed to 1.2 rad. The replay compares the verdict, each joint's outcome
and the commands; reason texts are shown but not compared, because their
line numbers move when the program changes. It exits 0 when every step
matches, 1 when some differ, and 2 when a line is not a complete record,
the chain or `seq` is broken, or the program does not pass HUN's gate.
For a program with `min_period:`, it waits between steps as the log did,
but never longer than `min_period` per step, which gives the same verdict
as any longer wait.

The chain cannot show that a session's last records, or a whole session,
were removed: what is left still chains. The replay names every session
with no `close` record, for example `session 2 (line 240) is incomplete:
no close record ...`, and the summary ends with `1 incomplete session`.
That alone keeps exit code 0, because a host that ends without `close`
leaves the same picture. A session removed whole leaves no trace.

What the log does not do is in SAFETY_CONTRACT N14.
