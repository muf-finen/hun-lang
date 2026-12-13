ai_value = 999.0
limit = 3.0
if abs(ai_value) > limit:
    print('REJECT')
else:
    print(f'motor {ai_value}')
