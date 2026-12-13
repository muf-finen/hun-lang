import math
x = float('nan')
limit = 3.0
print('REJECT' if math.isnan(x) or abs(x) > limit else 'OK')
