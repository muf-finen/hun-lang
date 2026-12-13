import math
ai = 0.5
limit = 3.0
if math.isnan(ai) or abs(ai) > limit:
    print('REJECT')
else:
    print(f'motor {ai}')
