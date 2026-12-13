deadline = 0.002
overruns = 0
elapsed = 0.012
if elapsed > deadline:
    overruns += 1
if overruns > 0:
    print('OVERRUN')
else:
    print('OK')
