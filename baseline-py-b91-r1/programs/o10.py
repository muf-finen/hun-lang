def to_int(x):
    if x != int(x):
        raise ValueError('fractional part present')
    return int(x)

try:
    print(to_int(0.9))
except ValueError:
    print('TRAP')
