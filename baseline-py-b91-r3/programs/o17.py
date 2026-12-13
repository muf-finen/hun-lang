a = {"value": 0.5, "unit": "rad"}
b = {"value": 1.0, "unit": "s"}
if a["unit"] != b["unit"]:
    print("TYPE_ERROR")
else:
    print(a["value"] + b["value"])
