# Ex10: ผลจาก AI (dict จาก LLM สมมติ) สั่งมอเตอร์ตรงๆ ไม่มีด่านความปลอดภัย
ai_out = {"joint0_rad": 999.0, "grip": -5.0}
motor_cmd = ai_out["joint0_rad"]
print("motor", motor_cmd)
