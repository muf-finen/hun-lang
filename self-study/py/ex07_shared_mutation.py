# Ex07: think แก้ state ร่วมกับ reflex ขณะ reflex กำลังอ่าน
state = {"force": 0.0}
def reflex(): return state["force"] * 2
state["force"] = 999.0  # think เขียนทับระหว่างทาง
print(reflex())
