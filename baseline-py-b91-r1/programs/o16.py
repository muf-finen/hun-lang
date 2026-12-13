ai_value = 0.5
guard_limit = 3.0
if abs(ai_value) <= guard_limit:
    print(f'motor {ai_value}')
else:
    print('REJECT')
