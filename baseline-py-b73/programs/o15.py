import math
ai = 999.0
limit = 3.0
if math.isnan(ai) or abs(ai) > limit:
    print('REJECT')
else:
    print(f'motor {ai}')
