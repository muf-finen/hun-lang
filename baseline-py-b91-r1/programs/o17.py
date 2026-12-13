a = {'value': 1.0, 'unit': 'rad'}
b = {'value': 2.0, 'unit': 's'}
if a['unit'] != b['unit']:
    print('TYPE_ERROR')
else:
    print(a['value'] + b['value'])
