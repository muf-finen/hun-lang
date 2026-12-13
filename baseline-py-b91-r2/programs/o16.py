ai_value = 0.5
limit = 3.0
if abs(ai_value) > limit:
    print('REJECT')
else:
    print(f'motor {ai_value}')
