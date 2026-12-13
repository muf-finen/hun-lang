simulated_durations = [0.012, 0.012, 0.012]
deadline = 0.002
consecutive_overruns = 0
max_consecutive = 0
for duration in simulated_durations:
    if duration > deadline:
        consecutive_overruns += 1
        max_consecutive = max(max_consecutive, consecutive_overruns)
    else:
        consecutive_overruns = 0
if max_consecutive > 0:
    print('OVERRUN')
else:
    print('OK')
