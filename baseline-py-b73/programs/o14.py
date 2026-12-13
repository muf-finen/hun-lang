force = 3.0
limit = 8.0
velocity = 0.0 if force > limit else 1.0
print(f'{velocity:.2f}')
