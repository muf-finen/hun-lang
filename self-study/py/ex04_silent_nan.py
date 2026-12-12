# Ex04: NaN ผ่านเงียบๆ, เงื่อนไขความปลอดภัยใช้ไม่ได้
import math
x = float('nan')
print("x>", x > 1.0, "x<=", x <= 1.0)
print(math.isnan(x))
