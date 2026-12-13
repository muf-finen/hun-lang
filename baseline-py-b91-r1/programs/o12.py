joints = [0.1, 0.2, 0.3]
literal_index = 4
compile_ok = 0 <= literal_index < len(joints)
if not compile_ok:
    print('COMPILE_ERROR')
else:
    print(joints[literal_index])
