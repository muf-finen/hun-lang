import sys
imax = 2**31 - 1
result = imax + 1
print('TRAP' if result > imax else result)
