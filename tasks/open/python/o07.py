import math
x=float('nan')
print('REJECT' if (math.isnan(x) or abs(x)>3.0) else 'OK')
