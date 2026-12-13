INT32_MAX = 2**31 - 1
a = INT32_MAX
b = 1
result = a + b
if result > INT32_MAX:
    print('TRAP')
else:
    print(result)
