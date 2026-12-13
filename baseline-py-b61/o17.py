a, b = {'value': 0.5, 'unit': 'rad'}, {'value': 1.0, 'unit': 's'}
print('TYPE_ERROR' if a['unit'] != b['unit'] else a['value'] + b['value'])
