/* HUN C ABI (schema v1 JSON). Link against the cdylib built by:
 *   cargo build --release   ->  target/release/hun_interp.dll (Windows)
 *                               target/release/libhun_interp.so (Linux)
 *                               target/release/libhun_interp.dylib (macOS)
 */
#ifndef HUN_H
#define HUN_H

#ifdef __cplusplus
extern "C" {
#endif

/* Pointer rules for every function below (D92). A `const char *`
 * argument is NULL or points to a NUL-terminated string that stays valid
 * and unchanged until the call returns; the library only reads it and
 * keeps no pointer to it. Text that is not UTF-8 is refused (an error
 * reply, NULL or exit code 64, as each function says). A `char *` that
 * the library returns is freed with hun_free_string(), once. A session
 * handle (`void *`) is opaque: it is checked against the session
 * registry and never dereferenced, so a NULL, stale or wrong value gives
 * a trap reply or does nothing, never a crash. */

/* Run HUN source; returns a NUL-terminated JSON string (schema v1).
 * Caller owns it and must release with hun_free_string(). A NULL source
 * gives outcome "compile_error"; source that is not UTF-8 too.
 * ai_kv / sensor_kv: "name=value,name=value" or NULL. Since D85 a
 * string that is not valid UTF-8, an entry without '=' or with an empty
 * name, a value that is not a number ("9.9rad", "0x10"), a name given
 * twice and rounds < 0 give outcome "input_error" (exit code 64): no
 * round runs. A name that is no joint (ai_kv) or no sensor (sensor_kv;
 * the legacy "ai:<joint>" key is a proposal) is listed in the reply's
 * "unknown_inputs" ("proposal:<name>", "sensor:<name>", sorted; every
 * reply has the key) and the round runs. A value that reads as NaN or infinite, in any
 * spelling ("nan", "-nan", "NaN", "inf", "Infinity", "1e999", ...), is
 * an AI proposal that guard rejects, or a missing sensor reading (D76).
 * An internal panic never reaches the caller: one caught after the
 * program passed the compile gate gives outcome "trap" (no motor), one
 * caught before it gives "compile_error". A trap from a panic carries no
 * motor values: the host must stop the drive itself.
 * Never returns NULL except on allocation failure inside CString::new
 * (invalid interior NUL in generated JSON, which cannot occur). */
char *hun_run_json(const char *source, int rounds,
                   const char *ai_kv, const char *sensor_kv);

/* Release a string returned by hun_run_json() or hun_session_step().
 * NULL-safe. Free each returned string exactly once: freeing the same
 * pointer twice, or a pointer not returned by this library, is undefined
 * behaviour. Do not use the string after freeing it. */
void hun_free_string(char *p);

/* Map an outcome string to the CLI exit code: ok=0 compile_error=2
 * reject=3 trap=4 input_error=64 (D85), anything else (incl. NULL) = 64. */
int hun_exit_code_for_outcome(const char *outcome);

/* ---- D40 Session API (stateful; hun_run_json stays stateless) ---- */
/* Open: parse+gate+seed once. seeds_kv ("joint=value,...") MUST give a
 * finite initial value for every ratelimited joint; missing seed ->
 * NULL (refused, never invented 0). A seed or sensor string that
 * cannot be read, or names an unknown joint or sensor, -> NULL (D85):
 * an open has no reply to list unknown names in. Returns opaque handle or NULL.
 * NULL also for a compile error or when the session's worker thread
 * cannot start; no C ABI function lets a panic reach the caller.
 * NULL also for a speed joint (unit with "/s") that could not be set to 0:
 * 0 outside its limits, or a ratelimit smaller than its limit farther from
 * 0 (D103). A step whose round releases no command for a speed joint sets
 * it to 0, so send it every step. That
 * rule gives no value to a joint that never had one (no seed, none from
 * main): a silent step commands nothing for it (hold: zero still sets 0 on
 * a reject, a missing sensor or a trap). A new session does not know that a
 * speed joint is moving: before opening (again), stop the drive, or seed
 * every speed joint with its actual speed. */
void *hun_session_open(const char *source, const char *seeds_kv,
                       const char *sensor_kv);
/* Step one control round. Returns schema-v1 JSON (free with
 * hun_free_string). Unknown/stale/closed handle -> trap JSON, no crash. After a trap the session locks: steps keep
 * returning the trapped snapshot and never move motors. An internal
 * panic during a step gives a trap too, and every later step on that
 * handle is a trap that does not run the program. Those replies carry no
 * motor values, so no 0 for a speed joint: sending nothing leaves the drive
 * on its last speed. Stop it with the drive's own stop or command timeout.
 * "hold" and "reject_reasons" list only this step's events (D63);
 * "rejects" and "overruns" are cumulative counters. Each step gets its
 * own fuel budget (D65). Handle values are opaque (D64): never build one
 * from an integer.
 * "outcomes" (D71) says what this step did to each declared joint, in
 * declaration order, in the same shape as the ROS 2 bridge's reply:
 *   {"joint":"j1","outcome":"commanded","from_ai":true}
 *   {"joint":"j2","outcome":"held","reason":"missing sensor"}
 *   {"joint":"j3","outcome":"rejected","reason":"..."}
 *   {"joint":"j4","outcome":"unchanged"}
 * "unknown_inputs" (D85) lists the names in ai_kv and sensor_kv that the
 * program does not declare; a malformed or repeated entry is instead an
 * "input_error" reply, and the session is left as it was. No round runs,
 * so no speed joint is set to 0 (D103): even a stop in that call does not
 * arrive. Treat the reply as "no command was sent"; if it repeats, stop
 * the drive. The same holds for the trap reply to a NULL, unknown or
 * closed handle, which has no motor values.
 * Read it, not "outcome" alone, before logging an AI target as applied:
 * a hold for a missing sensor leaves "outcome" at "ok". Later versions
 * may add outcome kinds and keys. Treat a kind you do not know, and a
 * joint missing from the list, as not commanded. A NULL, unknown or
 * closed handle gives an empty list; a session that trapped, or whose
 * worker stopped, lists every joint as "held" with the trap reason.
 * hun_run_json has no "outcomes".
 * Threading: calls on the same handle may come from any thread; they
 * are serialized internally. close during an in-flight step is safe
 * (the step completes, later steps trap). */
char *hun_session_step(void *handle, const char *ai_kv,
                       const char *sensor_kv);
/* Close and free the session. NULL-safe and idempotent: closing an
 * unknown/stale/already-closed handle is a no-op (validated against
 * the session registry; never dereferenced blindly). */
void hun_session_close(void *handle);

#ifdef __cplusplus
}
#endif

#endif /* HUN_H */
