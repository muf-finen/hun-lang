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

/* Run HUN source; returns a NUL-terminated JSON string (schema v1).
 * Caller owns it and must release with hun_free_string().
 * ai_kv / sensor_kv: "name=value,name=value" or NULL.
 * Never returns NULL except on allocation failure inside CString::new
 * (invalid interior NUL in generated JSON, which cannot occur). */
char *hun_run_json(const char *source, int rounds,
                   const char *ai_kv, const char *sensor_kv);

/* Release a string returned by hun_run_json(). NULL-safe. */
void hun_free_string(char *p);

/* Map an outcome string to the CLI exit code: ok=0 compile_error=2
 * reject=3 trap=4, anything else (incl. NULL) = 64. */
int hun_exit_code_for_outcome(const char *outcome);

#ifdef __cplusplus
}
#endif

#endif /* HUN_H */

/* ---- D40 Session API (stateful; hun_run_json stays stateless) ---- */
/* Open: parse+gate+seed once. seeds_kv ("joint=value,...") MUST give a
 * finite initial value for every ratelimited joint; missing seed ->
 * NULL (refused, never invented 0). Returns opaque handle or NULL. */
void *hun_session_open(const char *source, const char *seeds_kv,
                       const char *sensor_kv);
/* Step one control round. Returns schema-v1 JSON (free with
 * hun_free_string). Unknown/stale/closed handle -> trap JSON, no crash. After a trap the session locks: steps keep
 * returning the trapped snapshot and never move motors.
 * "hold" and "reject_reasons" list only this step's events (D63);
 * "rejects" and "overruns" are cumulative counters. Each step gets its
 * own fuel budget (D65). Handle values are opaque (D64): never build one
 * from an integer.
 * Threading: calls on the same handle may come from any thread; they
 * are serialized internally. close during an in-flight step is safe
 * (the step completes, later steps trap). */
char *hun_session_step(void *handle, const char *ai_kv,
                       const char *sensor_kv);
/* Close and free the session. NULL-safe and idempotent: closing an
 * unknown/stale/already-closed handle is a no-op (validated against
 * the session registry; never dereferenced blindly). */
/* Close and free the session. NULL-safe. */
void hun_session_close(void *handle);
