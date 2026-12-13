force = 9.0
stop_limit = 8.0
if force > stop_limit:
    reflex_output = 0.0
else:
    reflex_output = 1.0
print(f'{reflex_output:.2f}')
