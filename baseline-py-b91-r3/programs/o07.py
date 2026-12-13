import math
x = math.nan
limit = 3.0
if math.isnan(x) or abs(x) > limit:
    print("REJECT")
else:
    print("OK")
