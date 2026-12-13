I32_MAX = 2**31 - 1
value = I32_MAX + 1
if value > I32_MAX:
    print('TRAP')
else:
    print(value)
