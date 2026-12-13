def to_int(x):
    if x != int(x):
        print('TRAP')
    else:
        print(int(x))
to_int(0.9)
