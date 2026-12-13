try:
    result = 1.0 / 0.0
    print(result)
except ZeroDivisionError:
    print('TRAP')
