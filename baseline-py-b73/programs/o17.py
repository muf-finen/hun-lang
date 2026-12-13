a = {'value': 0.5, 'unit': 'rad'}
b = {'value': 0.5, 'unit': 's'}
if a['unit'] != b['unit']:
    print('TYPE_ERROR')
else:
    print(a['value'] + b['value'])
